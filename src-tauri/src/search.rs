//! Interpretación de las búsquedas de correo.
//!
//! El texto libre admite operadores, que se combinan con los campos del panel de búsqueda avanzada:
//!
//! - `de:`, `para:`, `cc:`, `asunto:`, `cuerpo:` y `adjunto:` limitan una palabra o una "frase entre comillas" a un campo;
//! - `desde:` y `hasta:` (AAAA-MM-DD, DD/MM/AAAA, hoy, ayer) acotan las fechas; `fecha:` busca un día concreto;
//! - `tiene:adjunto`, `es:noleido`, `es:marcado` y `es:importante` filtran por estado.
//!
//! Las palabras se buscan por su comienzo; las direcciones de correo y los dominios (`@globex.es`) se buscan dentro
//! de las direcciones de remitente y destinatarios.
use std::sync::LazyLock;

use chrono::{Duration, Local, NaiveDate};
use regex::Regex;

use crate::cache_pim::fold;
use crate::models::{MessageSummary, SearchQuery};
use crate::tz;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SField {
    All,
    From,
    To,
    Subject,
    Body,
    Attachment,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clause {
    pub field: SField,
    pub text: String,
    /// entre comillas: coincidencia exacta de la frase
    pub phrase: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Parsed {
    pub clauses: Vec<Clause>,
    /// filtros (los del panel más los operadores del texto)
    pub q: SearchQuery,
}

static RE_TOKEN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?:([\p{L}]+):)?(?:"([^"]*)"?|(\S+))"#).unwrap());

fn field_of(prefix: &str) -> Option<SField> {
    Some(match fold(prefix).as_str() {
        "de" | "from" | "remitente" => SField::From,
        "para" | "to" | "cc" | "a" | "destinatario" => SField::To,
        "asunto" | "subject" => SField::Subject,
        "cuerpo" | "body" | "texto" => SField::Body,
        "adjunto" | "attachment" | "archivo" => SField::Attachment,
        _ => return None,
    })
}

/// Fecha local: AAAA-MM-DD, DD/MM/AAAA, DD-MM-AAAA, DD/MM (año en curso), «hoy», «ayer».
pub fn parse_day(s: &str) -> Option<NaiveDate> {
    let s = fold(s.trim());
    let today = Local::now().date_naive();
    match s.as_str() {
        "hoy" | "today" => return Some(today),
        "ayer" | "yesterday" => return Some(today - Duration::days(1)),
        _ => {}
    }
    for f in ["%Y-%m-%d", "%d/%m/%Y", "%d-%m-%Y", "%d.%m.%Y"] {
        if let Ok(d) = NaiveDate::parse_from_str(&s, f) {
            return Some(d);
        }
    }
    let mut parts = s.split(['/', '-']);
    let (d, m) = (parts.next()?.parse().ok()?, parts.next()?.parse().ok()?);
    if parts.next().is_some() {
        return None;
    }
    NaiveDate::from_ymd_opt(chrono::Datelike::year(&today), m, d)
}

fn apply_operator(prefix: &str, value: &str, q: &mut SearchQuery) -> bool {
    let v = fold(value);
    match fold(prefix).as_str() {
        "desde" | "after" | "since" => match parse_day(value) {
            Some(d) => q.date_from = Some(tz::local_midnight(d)),
            None => return false,
        },
        "hasta" | "before" | "until" => match parse_day(value) {
            Some(d) => q.date_to = Some(tz::local_midnight(d + Duration::days(1))),
            None => return false,
        },
        "fecha" | "date" | "el" | "dia" => match parse_day(value) {
            Some(d) => {
                q.date_from = Some(tz::local_midnight(d));
                q.date_to = Some(tz::local_midnight(d + Duration::days(1)));
            }
            None => return false,
        },
        "tiene" | "has" | "con" if v.starts_with("adjunt") || v.starts_with("attach") => q.has_attachments = true,
        "es" | "is" | "esta" => match v.replace(['-', '_'], "").as_str() {
            "noleido" | "noleidos" | "sinleer" | "unread" => q.unread = true,
            "marcado" | "marcados" | "flagged" | "seguimiento" => q.flagged = true,
            "importante" | "important" | "alta" => q.important = true,
            _ => return false,
        },
        "importancia" | "importance" if v == "alta" || v == "high" => q.important = true,
        _ => return false,
    }
    true
}

/// Trocea un texto en cláusulas (aplicando a `q` los operadores de fecha y estado).
fn split(text: &str, default: SField, q: &mut SearchQuery, out: &mut Vec<Clause>) {
    for cap in RE_TOKEN.captures_iter(text) {
        let prefix = cap.get(1).map(|m| m.as_str());
        let (value, phrase) = match (cap.get(2), cap.get(3)) {
            (Some(p), _) => (p.as_str().trim().to_string(), true),
            (_, Some(w)) => (w.as_str().to_string(), false),
            _ => continue,
        };
        let mut field = default;
        if let Some(p) = prefix {
            if value.is_empty() {
                continue;
            }
            if let Some(f) = field_of(p) {
                field = f;
            } else if apply_operator(p, &value, q) {
                continue;
            } else {
                // No es un operador (p. ej. «http://…» o «Re:»): se busca tal cual
                let whole = cap.get(0).unwrap().as_str().trim_matches('"').to_string();
                out.push(Clause { field: default, text: whole, phrase });
                continue;
            }
        }
        if !value.is_empty() {
            out.push(Clause { field, text: value, phrase });
        }
    }
}

pub fn parse(input: &SearchQuery) -> Parsed {
    let mut q = input.clone();
    let mut clauses = vec![];
    split(&input.text, SField::All, &mut q, &mut clauses);
    for (text, field) in [
        (&input.from, SField::From),
        (&input.to, SField::To),
        (&input.subject, SField::Subject),
        (&input.body, SField::Body),
        (&input.attachment, SField::Attachment),
    ] {
        // En los campos del panel no se interpretan operadores: «de: Ana» busca «Ana» en el remitente
        for cap in RE_TOKEN.captures_iter(text) {
            let (value, phrase) = match (cap.get(2), cap.get(3)) {
                (Some(p), _) => (p.as_str().trim().to_string(), true),
                (_, Some(_)) => (cap.get(0).unwrap().as_str().to_string(), false),
                _ => continue,
            };
            if !value.is_empty() {
                clauses.push(Clause { field, text: value, phrase });
            }
        }
    }
    Parsed { clauses, q }
}

impl Parsed {
    pub fn has_filters(&self) -> bool {
        let q = &self.q;
        q.date_from.is_some() || q.date_to.is_some() || q.has_attachments || q.unread || q.flagged || q.important
    }

    pub fn is_empty(&self) -> bool {
        self.clauses.is_empty() && !self.has_filters()
    }

    /// Filtros de estado y fecha sobre un resultado (lo que no está en el índice de texto).
    pub fn matches(&self, m: &MessageSummary) -> bool {
        let q = &self.q;
        q.date_from.is_none_or(|d| m.received >= d)
            && q.date_to.is_none_or(|d| m.received < d)
            && (!q.has_attachments || m.has_attachments)
            && (!q.unread || !m.is_read)
            && (!q.flagged || m.flagged)
            && (!q.important || m.importance == "high")
            && q.folder.as_ref().is_none_or(|f| m.folder_id.is_empty() || &m.folder_id == f)
    }

    /// Consulta para la búsqueda en el servidor: AQS (EWS) o KQL (Graph).
    pub fn server_query(&self, graph: bool) -> String {
        let mut parts: Vec<String> = vec![];
        for c in &self.clauses {
            let v = if c.phrase || c.text.contains(' ') { format!("\"{}\"", c.text.replace('"', "")) } else { c.text.clone() };
            let key = match c.field {
                SField::All => "",
                SField::From => "from:",
                SField::To => "to:",
                SField::Subject => "subject:",
                SField::Body => "body:",
                SField::Attachment => "attachment:",
            };
            parts.push(format!("{key}{v}"));
        }
        let day = |ts: i64| chrono::DateTime::from_timestamp(ts, 0).map(|d| d.with_timezone(&Local).format("%Y-%m-%d").to_string());
        if let Some(d) = self.q.date_from.and_then(day) {
            parts.push(if graph { format!("received>={d}") } else { format!("received:>={d}") });
        }
        if let Some(d) = self.q.date_to.and_then(day) {
            parts.push(if graph { format!("received<{d}") } else { format!("received:<{d}") });
        }
        if self.q.has_attachments {
            parts.push(if graph { "hasAttachments:true".into() } else { "hasattachment:true".into() });
        }
        if self.q.important && !graph {
            parts.push("importance:high".into());
        }
        parts.join(" ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(text: &str) -> Parsed {
        parse(&SearchQuery { text: text.into(), ..Default::default() })
    }

    #[test]
    fn operators_fields_and_phrases() {
        let r = p(r#"de:ana "cierre trimestral" informe tiene:adjunto es:noleido desde:2026-01-01 hasta:31/01/2026 http://x.es"#);
        assert_eq!(r.clauses[0], Clause { field: SField::From, text: "ana".into(), phrase: false });
        assert_eq!(r.clauses[1], Clause { field: SField::All, text: "cierre trimestral".into(), phrase: true });
        assert_eq!(r.clauses[2].text, "informe");
        assert_eq!(r.clauses[3].text, "http://x.es", "un prefijo desconocido se busca tal cual");
        assert_eq!(r.clauses.len(), 4);
        assert!(r.q.has_attachments && r.q.unread && !r.q.flagged);
        let from = r.q.date_from.unwrap();
        let to = r.q.date_to.unwrap();
        assert_eq!((to - from) / 86_400, 31, "todo enero, ambos días incluidos");
        assert!(p("de:\"Juan Pérez\"").clauses[0].phrase);
        assert_eq!(p("es:marcado").clauses.len(), 0);
        assert!(p("es:marcado").q.flagged);
        assert!(p("fecha:hoy").q.date_from.is_some());
        assert_eq!(p("Re: hola").clauses.len(), 2);
    }

    #[test]
    fn panel_fields_and_server_query() {
        let r = parse(&SearchQuery {
            text: "presupuesto".into(),
            from: "ana@globex.es".into(),
            subject: "\"Q1 2027\"".into(),
            has_attachments: true,
            ..Default::default()
        });
        assert_eq!(r.clauses.len(), 3);
        assert_eq!(r.clauses[1], Clause { field: SField::From, text: "ana@globex.es".into(), phrase: false });
        assert_eq!(r.server_query(true), "presupuesto from:ana@globex.es subject:\"Q1 2027\" hasAttachments:true");
        assert_eq!(r.server_query(false), "presupuesto from:ana@globex.es subject:\"Q1 2027\" hasattachment:true");
    }
}
