//! PubliDetector: remitentes de la Bandeja de entrada a los que nunca se ha contestado.
//!
//! Un remitente se considera «contestado» si alguna vez se le ha escrito a él, o a alguna de las
//! personas que iban en copia (CC) en alguno de sus mensajes. Lo que se ha escrito se obtiene de
//! Elementos enviados (en caché) y de la libreta de direcciones, que incluye el correo enviado
//! antiguo que solo está en el servidor.
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use anyhow::{anyhow, Result};
use serde::Serialize;
use tauri::AppHandle;

use crate::models::{Address, FullMessage, MailRule};
use crate::state::AccountRuntime;

/// Nombre de la regla del servidor que reúne a los remitentes enviados siempre a No deseado.
pub const RULE_NAME: &str = "PubliDetector";

#[derive(Debug, Clone, Serialize)]
pub struct PubliSender {
    pub email: String,
    pub name: String,
    pub count: usize,
    pub last: i64,
    /// asuntos de los mensajes más recientes (hasta 3)
    pub subjects: Vec<String>,
    /// mismo dominio que la cuenta
    pub internal: bool,
    /// está en los contactos
    pub contact: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct PubliReport {
    pub senders: Vec<PubliSender>,
    pub examined: usize,
    pub replied_addresses: usize,
    /// la cuenta tiene una carpeta de correo no deseado
    pub has_junk: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct PubliApplied {
    pub moved: usize,
    pub deleted: usize,
    pub ruled: usize,
}

fn low(s: &str) -> String {
    s.trim().to_lowercase()
}

fn domain(e: &str) -> &str {
    e.rsplit_once('@').map(|(_, d)| d).unwrap_or("")
}

/// Agrupa la Bandeja de entrada por remitente y deja solo los que nunca se han contestado.
pub fn analyze(inbox: &[FullMessage], replied: &HashSet<String>, own: &str, contacts: &HashSet<String>) -> Vec<PubliSender> {
    let own = low(own);
    let mut groups: HashMap<String, (PubliSender, bool, Vec<(i64, String)>)> = HashMap::new();
    for m in inbox {
        let e = low(&m.sender.email);
        if e.is_empty() || !e.contains('@') || e.starts_with('/') || e == own {
            continue;
        }
        let answered = replied.contains(&e) || m.cc.iter().any(|a| replied.contains(&low(&a.email)));
        let g = groups.entry(e.clone()).or_insert_with(|| {
            (
                PubliSender {
                    internal: !own.is_empty() && domain(&e) == domain(&own),
                    contact: contacts.contains(&e),
                    email: e.clone(),
                    name: String::new(),
                    count: 0,
                    last: 0,
                    subjects: vec![],
                },
                false,
                vec![],
            )
        });
        g.1 |= answered;
        g.0.count += 1;
        if m.received >= g.0.last {
            g.0.last = m.received;
            if !m.sender.name.trim().is_empty() {
                g.0.name = m.sender.name.trim().to_string();
            }
        }
        g.2.push((m.received, m.subject.clone()));
    }
    let mut out: Vec<PubliSender> = groups
        .into_values()
        .filter(|(_, answered, _)| !answered)
        .map(|(mut s, _, mut subj)| {
            subj.sort_by(|a, b| b.0.cmp(&a.0));
            let mut seen = HashSet::new();
            s.subjects = subj.into_iter().map(|(_, t)| t).filter(|t| seen.insert(t.clone())).take(3).collect();
            s
        })
        .collect();
    out.sort_by(|a, b| b.count.cmp(&a.count).then(b.last.cmp(&a.last)));
    out
}

/// Direcciones a las que se ha escrito alguna vez: Elementos enviados en caché + libreta de direcciones.
pub fn replied_addresses(rt: &AccountRuntime) -> Result<HashSet<String>> {
    let folders = rt.cache.folders()?;
    let mut replied = rt.book.sent_addresses()?;
    for f in folders.iter().filter(|f| f.kind == "sent") {
        let mut offset = 0;
        loop {
            let rows = rt.cache.header_rows(&f.id, offset, 2000)?;
            if rows.is_empty() {
                break;
            }
            offset += rows.len() as i64;
            for m in rows {
                replied.extend(m.to.iter().chain(m.cc.iter()).map(|a| low(&a.email)).filter(|e| !e.is_empty()));
            }
        }
    }
    Ok(replied)
}

pub fn detect(rt: &AccountRuntime) -> Result<PubliReport> {
    let folders = rt.cache.folders()?;
    let inbox = folders.iter().find(|f| f.kind == "inbox").ok_or_else(|| anyhow!("No se encuentra la Bandeja de entrada"))?;
    let replied = replied_addresses(rt)?;
    let mut msgs = vec![];
    let mut offset = 0;
    loop {
        let rows = rt.cache.header_rows(&inbox.id, offset, 2000)?;
        if rows.is_empty() {
            break;
        }
        offset += rows.len() as i64;
        msgs.extend(rows);
    }
    let contacts = rt.cache.all_contact_emails().unwrap_or_default();
    let has_junk = folders.iter().any(|f| f.kind == "junk");
    Ok(PubliReport {
        senders: analyze(&msgs, &replied, &rt.email(), &contacts),
        examined: msgs.len(),
        replied_addresses: replied.len(),
        has_junk,
    })
}

fn junk_id(rt: &AccountRuntime) -> Result<String> {
    rt.cache
        .folders()?
        .into_iter()
        .find(|f| f.kind == "junk")
        .map(|f| f.id)
        .ok_or_else(|| anyhow!("Esta cuenta no tiene carpeta de Correo no deseado."))
}

/// Añade los remitentes a la regla «PubliDetector» del servidor (la crea si no existe).
pub async fn add_to_rule(rt: &AccountRuntime, senders: &[Address], force: bool) -> Result<usize> {
    if senders.is_empty() {
        return Ok(0);
    }
    let backend = rt.backend()?;
    let junk = junk_id(rt)?;
    let rules = backend.get_rules().await?;
    let existing = rules.iter().find(|r| r.name == RULE_NAME && r.editable).cloned();
    let mut rule = existing.unwrap_or_else(|| MailRule {
        name: RULE_NAME.into(),
        enabled: true,
        stop: true,
        priority: rules.iter().map(|r| r.priority).max().unwrap_or(0) + 1,
        editable: true,
        ..Default::default()
    });
    let mut have: HashSet<String> = rule.from.iter().map(|a| low(&a.email)).collect();
    let mut added = 0;
    for a in senders {
        if have.insert(low(&a.email)) {
            rule.from.push(Address { name: a.name.clone(), email: low(&a.email) });
            added += 1;
        }
    }
    rule.move_to = junk;
    rule.delete = false;
    rule.enabled = true;
    if added > 0 || !rule.id.is_empty() {
        backend.save_rule(&rule, force).await?;
    }
    Ok(added)
}

/// Elimina (a Elementos eliminados) todo el correo de esos remitentes que hay en la Bandeja de
/// entrada, incluido el antiguo que solo está en el servidor.
pub async fn delete_mail(app: &AppHandle, rt: &Arc<AccountRuntime>, senders: &[Address]) -> Result<usize> {
    if senders.is_empty() {
        return Ok(0);
    }
    let inbox = rt
        .cache
        .folders()?
        .into_iter()
        .find(|f| f.kind == "inbox")
        .map(|f| f.id)
        .ok_or_else(|| anyhow!("No se encuentra la Bandeja de entrada"))?;
    let rule = MailRule {
        name: RULE_NAME.into(),
        from: senders.iter().map(|a| Address { name: a.name.clone(), email: low(&a.email) }).collect(),
        delete: true,
        ..Default::default()
    };
    Ok(crate::rules::run(app, rt, &rule, &inbox, true).await?.matched)
}

/// Mueve a No deseado todo el correo de esos remitentes que hay en la Bandeja de entrada
/// (incluido el antiguo que solo está en el servidor).
pub async fn move_to_junk(app: &AppHandle, rt: &Arc<AccountRuntime>, senders: &[Address]) -> Result<usize> {
    if senders.is_empty() {
        return Ok(0);
    }
    let junk = junk_id(rt)?;
    let inbox = rt
        .cache
        .folders()?
        .into_iter()
        .find(|f| f.kind == "inbox")
        .map(|f| f.id)
        .ok_or_else(|| anyhow!("No se encuentra la Bandeja de entrada"))?;
    let rule = MailRule {
        name: RULE_NAME.into(),
        from: senders.iter().map(|a| Address { name: a.name.clone(), email: low(&a.email) }).collect(),
        move_to: junk,
        ..Default::default()
    };
    Ok(crate::rules::run(app, rt, &rule, &inbox, true).await?.matched)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(from: &str, cc: &[&str], subject: &str, t: i64) -> FullMessage {
        FullMessage {
            sender: Address { name: format!("N {from}"), email: from.into() },
            cc: cc.iter().map(|c| Address { name: String::new(), email: c.to_string() }).collect(),
            subject: subject.into(),
            received: t,
            ..Default::default()
        }
    }

    #[test]
    fn never_answered_senders() {
        let inbox = vec![
            m("ofertas@tienda.com", &[], "Rebajas", 10),
            m("ofertas@tienda.com", &[], "Rebajas", 20),
            m("Ofertas@Tienda.com", &[], "Black Friday", 30),
            m("ana@cliente.com", &[], "Pedido", 5),          // se le escribió
            m("luis@cliente.com", &["marta@cliente.com"], "Presupuesto", 6), // se escribió a quien iba en CC
            m("boletin@prensa.es", &["nadie@prensa.es"], "Noticias", 7),
            m("compa@globex.es", &[], "Café", 8),
            m("yo@globex.es", &[], "Nota", 9),
            m("/o=Exchange/cn=x", &[], "x", 9),
        ];
        let replied: HashSet<String> = ["ana@cliente.com", "marta@cliente.com"].iter().map(|s| s.to_string()).collect();
        let contacts: HashSet<String> = ["boletin@prensa.es".to_string()].into();
        let r = analyze(&inbox, &replied, "Yo@globex.es", &contacts);
        let emails: Vec<&str> = r.iter().map(|s| s.email.as_str()).collect();
        assert_eq!(emails, vec!["ofertas@tienda.com", "compa@globex.es", "boletin@prensa.es"]);
        assert_eq!(r[0].count, 3);
        assert_eq!(r[0].last, 30);
        assert_eq!(r[0].subjects, vec!["Black Friday", "Rebajas"]);
        assert!(r[1].internal && !r[0].internal);
        assert!(r[2].contact);
    }
}
