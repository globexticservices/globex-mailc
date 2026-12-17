//! SpamCleaner: puntúa de 0 a 100 cada mensaje (en caché) de una carpeta según lo probable que sea
//! spam o fraude, con los motivos. Todo se calcula en este equipo: no se envía nada a ningún servicio.
//!
//! Suma puntos por señales de spam (remitente que imita una marca o muestra otra dirección, dominios
//! raros, palabras de fraude o publicidad, adjuntos peligrosos, enlaces engañosos…) y los resta por
//! señales de confianza (remitente de su dominio, en sus contactos, al que ha escrito, mensaje
//! respondido o marcado). Es orientativo: la decisión es del usuario.
//!
//! Además aprende (filtro bayesiano, también en este equipo): lo que el usuario elimina o mueve a No
//! deseado desde SpamCleaner cuenta como spam, y lo que marca «No es spam» o ha respondido, como
//! correo bueno. Las palabras, remitentes, dominios y enlaces de cada lado suben o bajan la nota.
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use anyhow::{anyhow, Result};
use regex::Regex;
use rusqlite::params;
use serde::Serialize;

use crate::models::Address;
use crate::state::AccountRuntime;

/// Por debajo de esta puntuación el mensaje no se devuelve
const MIN_SCORE: i32 = 10;
/// Como mucho se devuelven estos (los de más puntuación)
const MAX_ITEMS: usize = 5000;
/// Del cuerpo se miran los primeros bytes (enlaces, formularios, baja de suscripción)
const BODY_BYTES: i64 = 16_000;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Reason {
    pub pts: i32,
    pub text: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SpamItem {
    pub id: String,
    pub subject: String,
    pub sender: Address,
    pub received: i64,
    pub is_read: bool,
    pub has_attachments: bool,
    pub preview: String,
    pub score: i32,
    pub reasons: Vec<Reason>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SpamReport {
    pub folder: String,
    pub folder_name: String,
    pub examined: usize,
    pub items: Vec<SpamItem>,
    /// lo aprendido hasta ahora en esta cuenta
    pub learned: Learned,
}

/// Mensajes de los que ha aprendido SpamCleaner en una cuenta.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Learned {
    /// marcados como spam
    pub spam: usize,
    /// marcados «No es spam»
    pub ham: usize,
    /// aprendidos solos como buenos (los que ha respondido o reenviado)
    pub auto_ham: usize,
}

/// Lo que se mira de cada mensaje.
#[derive(Debug, Clone, Default)]
pub struct Input {
    pub id: String,
    pub subject: String,
    pub sender: Address,
    pub to: Vec<Address>,
    pub cc: Vec<Address>,
    pub received: i64,
    pub is_read: bool,
    pub flagged: bool,
    pub has_attachments: bool,
    pub importance: String,
    pub preview: String,
    pub body: String,
    pub verb: i64,
    pub attachments: Vec<String>,
}

/// Lo que se sabe del usuario para puntuar.
pub struct Ctx<'a> {
    pub own: String,
    pub replied: &'a HashSet<String>,
    pub contacts: &'a HashSet<String>,
    /// mensajes de cada remitente en la carpeta
    pub per_sender: HashMap<String, usize>,
    /// lo aprendido de lo que ha marcado el usuario (None: nada todavía)
    pub model: Option<&'a Model>,
}

/// minúsculas y sin tildes, para comparar palabras
fn fold(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            c => c,
        })
        .collect()
}

fn domain(e: &str) -> &str {
    e.rsplit_once('@').map(|(_, d)| d).unwrap_or("")
}

/// «mail.news.acme.com» → «acme.com» (y «x.acme.co.uk» → «acme.co.uk»)
fn base_domain(d: &str) -> String {
    let p: Vec<&str> = d.split('.').filter(|s| !s.is_empty()).collect();
    if p.len() <= 2 {
        return p.join(".");
    }
    let two = p[p.len() - 2..].join(".");
    let sld = p[p.len() - 2];
    if matches!(sld, "co" | "com" | "org" | "net" | "gob" | "edu" | "ac") && p[p.len() - 1].len() == 2 {
        p[p.len() - 3..].join(".")
    } else {
        two
    }
}

fn re(s: &str) -> Regex {
    Regex::new(s).unwrap()
}

/// (expresión sobre el texto plegado, puntos en el asunto, puntos en el texto, descripción)
static WORDS: LazyLock<Vec<(Regex, i32, i32, &'static str)>> = LazyLock::new(|| {
    vec![
        (
            re(r"\b(verifi(que|car|ca|que) (su|tu) (cuenta|identidad)|confirm(e|a|ar) (sus|tus) datos|actualic?e? (sus|tus) datos|cuenta (suspendida|bloqueada|desactivada|restringida|sera cerrada)|contrasena (caduca|expira|ha caducado|ha expirado)|su (buzon|correo) (esta lleno|ha alcanzado|sera)|cuota de (buzon|correo)|(acceso|inicio de sesion) (inusual|sospechoso)|factura (pendiente|impagada|vencida)|pago (pendiente|rechazado|fallido)|tarjeta (bloqueada|caducada)|paquete (retenido|pendiente|en espera)|entrega (fallida|pendiente)|no (hemos|se ha) podido entregar|gastos de (envio|aduana)|reembolso pendiente|devolucion de impuestos|verify your (account|identity)|account (suspended|locked|disabled|on hold)|password (expires|expired)|unusual sign.?in|mailbox (is )?(full|quota)|payment (failed|declined|pending)|invoice (overdue|pending)|delivery (failed|attempt)|your parcel|confirm your (details|payment))\b"),
            24,
            14,
            "Expresiones típicas de suplantación (phishing): cuenta, contraseña, pagos o paquetes",
        ),
        (
            re(r"\b(has ganado|ha ganado|ganador|premio|loteria|sorteo|herencia|millones de (dolares|euros)|bitcoin|criptomoneda|inversion garantizada|ganar dinero|ingresos extra|trabaja desde casa|prestamo (rapido|inmediato)|credito rapido|beneficiario|you (have )?won|winner|lottery|inheritance|prize|crypto|investment opportunity|make money|wire transfer)\b"),
            24,
            12,
            "Promesas de dinero, premios o inversiones",
        ),
        (
            re(r"\b(viagra|cialis|farmacia online|pharmacy|casino|apuestas|bono de bienvenida|adelgazar|perder peso|weight loss|enlargement|sexy|xxx|onlyfans)\b"),
            26,
            12,
            "Farmacia, apuestas o contenido para adultos",
        ),
        (
            re(r"(\b(urgente|inmediatamente|ultimo aviso|accion requerida|action required|immediately|final notice|expira hoy|caduca hoy)\b|\b(24|48) horas\b)"),
            10,
            5,
            "Mete prisa (urgente, último aviso, 24 horas…)",
        ),
        (
            re(r"(\b(ofertas?|descuentos?|rebajas|gratis|free|promo|promocion|black friday|cyber monday|ultima oportunidad|solo hoy|cupon|codigo promocional|envio gratis|no te lo pierdas|aprovecha|newsletter|boletin|webinar|outlet|sale)\b|\d+ ?% ?(dto|de descuento|off)\b)"),
            8,
            4,
            "Lenguaje publicitario (ofertas, descuentos, gratis…)",
        ),
    ]
});

static RE_UNSUB: LazyLock<Regex> = LazyLock::new(|| {
    re(r"(unsubscribe|darse de baja|dar de baja|date de baja|cancelar (la |su |tu )?suscripcion|no (desea|deseas|quiere|quieres) recibir|manage (your )?preferences|preferencias de (correo|comunicacion))")
});
static RE_ANCHOR: LazyLock<Regex> =
    LazyLock::new(|| re(r#"(?is)<a\b[^>]*?\bhref\s*=\s*["']([^"']+)["'][^>]*>(.*?)</a>"#));
static RE_TAG: LazyLock<Regex> = LazyLock::new(|| re(r"(?s)<[^>]*>"));
static RE_URL_HOST: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^\s*(?:https?://)?(?:www\.)?([a-z0-9-]+(?:\.[a-z0-9-]+)+)(?:[/:?#]|\s*$)"));
static RE_IP_URL: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)https?://\d{1,3}\.\d{1,3}\.\d{1,3}\.\d{1,3}"));
static RE_SHORT: LazyLock<Regex> =
    LazyLock::new(|| re(r"(?i)https?://(bit\.ly|tinyurl\.com|t\.co|goo\.gl|is\.gd|cutt\.ly|rebrand\.ly|ow\.ly|shorturl\.at|rb\.gy|t\.ly|tiny\.cc)/"));
static RE_EMAIL: LazyLock<Regex> = LazyLock::new(|| re(r"[a-z0-9._%+-]+@[a-z0-9.-]+\.[a-z]{2,}"));

/// Marcas que se suelen suplantar: (palabra en el nombre del remitente, fragmentos válidos del dominio)
const BRANDS: &[(&str, &[&str])] = &[
    ("paypal", &["paypal"]),
    ("amazon", &["amazon"]),
    ("microsoft", &["microsoft", "office", "outlook", "live", "sharepoint", "onmicrosoft"]),
    ("office 365", &["microsoft", "office", "outlook", "onmicrosoft"]),
    ("outlook", &["microsoft", "outlook", "office", "live"]),
    ("onedrive", &["microsoft", "onedrive", "sharepoint", "live"]),
    ("sharepoint", &["microsoft", "sharepoint"]),
    ("apple", &["apple", "icloud"]),
    ("icloud", &["apple", "icloud"]),
    ("netflix", &["netflix"]),
    ("dhl", &["dhl"]),
    ("fedex", &["fedex"]),
    ("ups", &["ups"]),
    ("seur", &["seur"]),
    ("correos", &["correos"]),
    ("mrw", &["mrw"]),
    ("gls", &["gls"]),
    ("santander", &["santander"]),
    ("bbva", &["bbva"]),
    ("caixabank", &["caixabank", "lacaixa"]),
    ("la caixa", &["caixabank", "lacaixa"]),
    ("bankinter", &["bankinter"]),
    ("sabadell", &["sabadell"]),
    ("unicaja", &["unicaja"]),
    ("abanca", &["abanca"]),
    ("kutxabank", &["kutxabank"]),
    ("agencia tributaria", &["agenciatributaria", "aeat"]),
    ("hacienda", &["agenciatributaria", "aeat", "hacienda"]),
    ("seguridad social", &["seg-social", "segsocial"]),
    ("dgt", &["dgt"]),
    ("endesa", &["endesa"]),
    ("iberdrola", &["iberdrola"]),
    ("naturgy", &["naturgy"]),
    ("movistar", &["movistar", "telefonica"]),
    ("vodafone", &["vodafone"]),
    ("docusign", &["docusign"]),
    ("dropbox", &["dropbox"]),
    ("wetransfer", &["wetransfer"]),
    ("google", &["google", "youtube"]),
    ("facebook", &["facebook", "facebookmail", "meta"]),
    ("instagram", &["instagram", "facebookmail", "meta"]),
    ("whatsapp", &["whatsapp", "meta"]),
    ("linkedin", &["linkedin"]),
];

const BAD_TLDS: &[&str] = &[
    "xyz", "top", "click", "loan", "work", "buzz", "icu", "cyou", "rest", "monster", "su", "tk", "ml", "ga", "cf", "gq", "pw",
    "cam", "bid", "win", "date", "racing", "review", "stream", "download", "country", "kim", "men", "party", "science", "trade",
    "accountant", "faith", "cricket", "zip", "mov", "lol", "sbs", "bond", "quest",
];

fn ext(name: &str) -> &str {
    name.rsplit_once('.').map(|(_, e)| e).unwrap_or("")
}

/// Puntos por el adjunto más peligroso: (puntos, motivo)
fn attachment_risk(names: &[String], unknown: bool) -> Option<(i32, String)> {
    let mut best: Option<(i32, String)> = None;
    for n in names {
        let l = n.trim().to_lowercase();
        let e = ext(&l);
        let inner = ext(l.strip_suffix(&format!(".{e}")).unwrap_or(""));
        let exe = matches!(
            e,
            "exe" | "scr" | "js" | "jse" | "vbs" | "vbe" | "bat" | "cmd" | "com" | "pif" | "jar" | "hta" | "wsf" | "msi" | "ps1" | "lnk"
                | "reg" | "cpl"
        );
        let r = if exe && !inner.is_empty() && matches!(inner, "pdf" | "doc" | "docx" | "xls" | "xlsx" | "jpg" | "png" | "txt" | "zip") {
            Some((40, format!("Adjunto con doble extensión, típico de virus ({n})")))
        } else if exe {
            Some((35, format!("Adjunto ejecutable, peligroso ({n})")))
        } else if matches!(e, "iso" | "img" | "vhd" | "vhdx") {
            Some((25, format!("Adjunto de imagen de disco, usado para colar virus ({n})")))
        } else if matches!(e, "htm" | "html" | "shtml" | "svg") {
            Some((20, format!("Adjunto web: suele imitar una página para robar la contraseña ({n})")))
        } else if matches!(e, "docm" | "xlsm" | "pptm" | "dotm" | "xlsb") {
            Some((15, format!("Documento con macros ({n})")))
        } else if unknown && matches!(e, "zip" | "rar" | "7z" | "gz" | "ace" | "arj") {
            Some((8, format!("Archivo comprimido de un remitente desconocido ({n})")))
        } else {
            None
        };
        if let Some(r) = r {
            if best.as_ref().is_none_or(|b| r.0 > b.0) {
                best = Some(r);
            }
        }
    }
    best
}

fn host_of(url: &str) -> Option<String> {
    RE_URL_HOST.captures(url).map(|c| c[1].to_lowercase())
}

/// Puntuación de un mensaje (0–100) y sus motivos, de más a menos importantes.
pub fn score(m: &Input, cx: &Ctx) -> (i32, Vec<Reason>) {
    let mut rs: Vec<Reason> = vec![];
    let mut add = |pts: i32, text: String| rs.push(Reason { pts, text });

    let email = m.sender.email.trim().to_lowercase();
    let own = cx.own.trim().to_lowercase();
    let dom = domain(&email).to_string();
    let base = base_domain(&dom);
    let internal = !own.is_empty() && !dom.is_empty() && base == base_domain(domain(&own));
    let contact = cx.contacts.contains(&email);
    let replied = cx.replied.contains(&email);
    let known = internal || contact || replied;

    // --- Confianza
    if internal {
        add(-40, "Remitente de su propio dominio".into());
    }
    if contact {
        add(-30, "El remitente está en sus contactos".into());
    }
    if replied {
        add(-35, "Ha escrito alguna vez a este remitente".into());
    }
    if m.verb > 0 {
        add(-40, "Respondió o reenvió este mensaje".into());
    }
    if m.flagged {
        add(-20, "Está marcado para seguimiento".into());
    }

    // --- Remitente
    if email.is_empty() || !email.contains('@') {
        if !email.starts_with('/') {
            add(15, "No tiene dirección de remitente".into());
        }
    } else if !known {
        add(6, "Remitente desconocido: nunca le ha escrito y no está en sus contactos".into());
        let n = cx.per_sender.get(&email).copied().unwrap_or(0);
        if n >= 5 {
            add(5, format!("Envío masivo: {n} mensajes de este remitente sin respuesta"));
        }
    }
    let name = fold(&m.sender.name);
    if let Some(shown) = RE_EMAIL.find(&name).map(|x| x.as_str().to_string()) {
        if shown != email && !email.is_empty() {
            add(25, format!("El nombre muestra otra dirección ({shown}) distinta de la real ({email})"));
        }
    }
    if !internal && !dom.is_empty() {
        let flat: String = dom.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
        let padded = format!(" {} ", name.replace(|c: char| !c.is_alphanumeric(), " "));
        if let Some((brand, _)) = BRANDS
            .iter()
            .find(|(b, oks)| padded.contains(&format!(" {b} ")) && !oks.iter().any(|ok| flat.contains(&ok.replace('-', ""))))
        {
            add(30, format!("El nombre dice «{brand}» pero el correo viene de otro dominio ({dom})"));
        }
        let tld = dom.rsplit('.').next().unwrap_or("");
        if BAD_TLDS.contains(&tld) {
            add(12, format!("Dominio con terminación muy usada por el spam (.{tld})"));
        } else if matches!(tld, "ru" | "cn") {
            add(8, format!("Dominio de un país del que llega mucho spam (.{tld})"));
        }
        let local = email.split('@').next().unwrap_or("");
        let digits = local.chars().filter(|c| c.is_ascii_digit()).count();
        if local.len() >= 16 && local.chars().all(|c| c.is_ascii_hexdigit()) || digits >= 5 {
            add(8, "La dirección parece generada al azar".into());
        }
        let label = base.split('.').next().unwrap_or("");
        if label.matches('-').count() >= 2 || label.chars().filter(|c| c.is_ascii_digit()).count() >= 3 {
            add(6, format!("Nombre de dominio raro ({base})"));
        }
    }

    // --- Destinatarios
    if !own.is_empty() && !internal {
        let all: Vec<String> = m.to.iter().chain(&m.cc).map(|a| a.email.trim().to_lowercase()).collect();
        if all.is_empty() {
            add(10, "Destinatarios ocultos".into());
        } else if !all.contains(&own) {
            add(6, "No va dirigido a usted (copia oculta o lista)".into());
        }
        if all.len() >= 20 {
            add(5, format!("Enviado a muchas personas a la vez ({})", all.len()));
        }
    }

    // --- Asunto
    let subj = m.subject.trim();
    let fsubj = fold(subj);
    if subj.is_empty() {
        add(6, "Sin asunto".into());
    }
    let letters: Vec<char> = subj.chars().filter(|c| c.is_alphabetic()).collect();
    if letters.len() >= 10 && letters.iter().all(|c| !c.is_lowercase()) {
        add(8, "Asunto todo en mayúsculas".into());
    }
    if subj.matches(['!', '¡']).count() >= 3 || subj.contains("$$") || subj.contains("€€") || subj.contains("!!") {
        add(6, "Asunto con muchos signos de exclamación o de dinero".into());
    }
    if subj.chars().any(|c| matches!(c as u32, 0x1F300..=0x1FAFF | 0x2600..=0x27BF)) {
        add(4, "Asunto con emojis".into());
    }
    if !known && (fsubj.starts_with("re:") || fsubj.starts_with("rv:") || fsubj.starts_with("fw:") || fsubj.starts_with("fwd:")) {
        add(8, "Finge ser una respuesta, pero nunca ha escrito a este remitente".into());
    }

    // --- Palabras (asunto y comienzo del texto)
    let ftext = fold(&m.preview);
    for (rx, ps, pt, what) in WORDS.iter() {
        if rx.is_match(&fsubj) {
            add(*ps, format!("{what} en el asunto"));
        } else if rx.is_match(&ftext) {
            add(*pt, format!("{what} en el texto"));
        }
    }

    // --- Cuerpo HTML (comienzo)
    if !m.body.is_empty() {
        let low = fold(&m.body);
        if RE_UNSUB.is_match(&low) || RE_UNSUB.is_match(&ftext) {
            add(if known { 2 } else { 8 }, "Envío masivo (tiene enlace para darse de baja)".into());
        }
        if RE_IP_URL.is_match(&low) {
            add(15, "Enlaces a una dirección IP en lugar de a una web".into());
        }
        if RE_SHORT.is_match(&low) {
            add(8, "Enlaces acortados que ocultan el destino".into());
        }
        let mut links = 0;
        let mut fake: Option<(String, String)> = None;
        for c in RE_ANCHOR.captures_iter(&low) {
            links += 1;
            if fake.is_some() {
                continue;
            }
            let href = &c[1];
            if !href.starts_with("http") {
                continue;
            }
            let text = RE_TAG.replace_all(&c[2], "");
            let text = text.trim().replace("&amp;", "&");
            if !(text.starts_with("http") || text.starts_with("www.")) {
                continue;
            }
            if let (Some(shown), Some(real)) = (host_of(&text), host_of(href)) {
                if base_domain(&shown) != base_domain(&real) {
                    fake = Some((shown, real));
                }
            }
        }
        if let Some((shown, real)) = fake {
            add(20, format!("Un enlace muestra {shown} pero lleva a {real}"));
        }
        if links >= 30 {
            add(4, format!("Muchos enlaces ({links})"));
        }
        if low.contains("<form") {
            add(12, "Contiene un formulario dentro del correo".into());
        }
        if low.contains("<script") {
            add(8, "Contiene código (script)".into());
        }
        if low.contains("<img") && m.preview.trim().chars().count() < 40 {
            add(8, "Casi todo es una imagen, con muy poco texto".into());
        }
    }

    // --- Adjuntos e importancia
    if let Some((p, t)) = attachment_risk(&m.attachments, !known) {
        add(if known { p / 2 } else { p }, t);
    }
    if !known && m.importance.eq_ignore_ascii_case("high") {
        add(5, "Marcado como importante por un remitente desconocido".into());
    }

    // --- Lo aprendido de lo que ha marcado el usuario
    if let Some(model) = cx.model {
        for (p, t) in model.judge(m) {
            add(p, t);
        }
    }

    let total: i32 = rs.iter().map(|r| r.pts).sum();
    rs.sort_by(|a, b| b.pts.cmp(&a.pts));
    (total.clamp(0, 100), rs)
}

const INPUT_COLS: &str = "id,subject,sender_name,sender_email,to_json,cc_json,received,is_read,flagged,has_attachments,importance,
                preview,COALESCE(substr(body_html,1,?2),''),verb";

fn input_row(r: &rusqlite::Row) -> rusqlite::Result<Input> {
    Ok(Input {
        id: r.get(0)?,
        subject: r.get(1)?,
        sender: Address { name: r.get(2)?, email: r.get(3)? },
        to: serde_json::from_str(&r.get::<_, String>(4)?).unwrap_or_default(),
        cc: serde_json::from_str(&r.get::<_, String>(5)?).unwrap_or_default(),
        received: r.get(6)?,
        is_read: r.get::<_, i64>(7)? != 0,
        flagged: r.get::<_, i64>(8)? != 0,
        has_attachments: r.get::<_, i64>(9)? != 0,
        importance: r.get(10)?,
        preview: r.get(11)?,
        body: r.get(12)?,
        verb: r.get(13)?,
        attachments: vec![],
    })
}

fn load(rt: &AccountRuntime, folder: &str) -> Result<Vec<Input>> {
    let c = rt.cache.c();
    let mut atts: HashMap<String, Vec<String>> = HashMap::new();
    {
        let mut st = c.prepare(
            "SELECT a.message_id, a.name FROM attachments a JOIN messages m ON m.id=a.message_id
             WHERE m.folder_id=?1 AND a.is_inline=0",
        )?;
        let rows = st.query_map(params![folder], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        for r in rows.flatten() {
            atts.entry(r.0).or_default().push(r.1);
        }
    }
    let mut st = c.prepare(&format!("SELECT {INPUT_COLS} FROM messages WHERE folder_id=?1"))?;
    let v = st.query_map(params![folder, BODY_BYTES], input_row)?.collect::<rusqlite::Result<Vec<_>>>()?;
    drop(st);
    drop(c);
    Ok(v.into_iter()
        .map(|mut m| {
            m.attachments = atts.remove(&m.id).unwrap_or_default();
            m
        })
        .collect())
}

/// Unos mensajes concretos de la caché (los que no estén se saltan).
fn load_ids(c: &rusqlite::Connection, ids: &[String]) -> Result<Vec<Input>> {
    let mut st = c.prepare(&format!("SELECT {INPUT_COLS} FROM messages WHERE id=?1"))?;
    let mut sa = c.prepare("SELECT name FROM attachments WHERE message_id=?1 AND is_inline=0")?;
    let mut out = vec![];
    for id in ids {
        if let Some(mut m) = st.query_map(params![id, BODY_BYTES], input_row)?.next().transpose()? {
            m.attachments = sa.query_map(params![id], |r| r.get(0))?.collect::<rusqlite::Result<Vec<String>>>()?;
            out.push(m);
        }
    }
    Ok(out)
}

// ====================================================================== aprendizaje (bayesiano)

/// Etiquetas guardadas por mensaje
const L_HAM: i64 = 0;
const L_SPAM: i64 = 1;
/// bueno aprendido solo (lo respondió o reenvió)
const L_AUTO_HAM: i64 = 2;
/// Como mucho se aprenden solos tantos mensajes buenos en cada análisis
const AUTO_HAM_PER_SCAN: usize = 400;
/// Hacen falta al menos tantos mensajes de cada lado para usar las palabras
const MIN_PER_SIDE: f64 = 5.0;

fn ensure_tables(c: &rusqlite::Connection) -> rusqlite::Result<()> {
    c.execute_batch(
        "CREATE TABLE IF NOT EXISTS spam_tok(tok TEXT PRIMARY KEY, s INTEGER NOT NULL DEFAULT 0, h INTEGER NOT NULL DEFAULT 0);
         CREATE TABLE IF NOT EXISTS spam_lbl(id TEXT PRIMARY KEY, label INTEGER NOT NULL);",
    )
}

/// Rasgos de un mensaje que se aprenden: palabras del asunto y del texto, remitente, dominio,
/// webs de los enlaces y tipos de adjunto.
pub fn tokens(m: &Input) -> HashSet<String> {
    let mut out = HashSet::new();
    let words = |text: &str, pre: &str, max: usize, out: &mut HashSet<String>| {
        let mut n = 0;
        for w in fold(text).split(|c: char| !c.is_alphanumeric()) {
            let len = w.chars().count();
            if (3..=24).contains(&len) && !w.chars().all(|c| c.is_ascii_digit()) && out.insert(format!("{pre}{w}")) {
                n += 1;
                if n >= max {
                    break;
                }
            }
        }
    };
    words(&m.subject, "s:", 40, &mut out);
    let body = RE_TAG.replace_all(&m.body, " ");
    words(&format!("{} {}", m.preview, body), "w:", 250, &mut out);
    let email = m.sender.email.trim().to_lowercase();
    if email.contains('@') {
        out.insert(format!("f:{email}"));
        out.insert(format!("d:{}", base_domain(domain(&email))));
    }
    for c in RE_ANCHOR.captures_iter(&m.body.to_lowercase()).take(60) {
        if let Some(h) = host_of(&c[1]) {
            out.insert(format!("h:{}", base_domain(&h)));
        }
    }
    for a in &m.attachments {
        let e = ext(&a.to_lowercase()).to_string();
        if !e.is_empty() {
            out.insert(format!("a:{e}"));
        }
    }
    out
}

/// Lo aprendido en una cuenta.
#[derive(Debug, Default)]
pub struct Model {
    spam_n: f64,
    ham_n: f64,
    /// rasgo → (veces en spam, veces en bueno)
    tok: HashMap<String, (u32, u32)>,
    /// mensaje → etiqueta
    labels: HashMap<String, i64>,
}

impl Model {
    fn load(c: &rusqlite::Connection) -> Result<Self> {
        ensure_tables(c)?;
        let mut m = Model::default();
        let mut st = c.prepare("SELECT tok, s, h FROM spam_tok")?;
        for r in st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, u32>(1)?, r.get::<_, u32>(2)?)))?.flatten() {
            m.tok.insert(r.0, (r.1, r.2));
        }
        let mut st = c.prepare("SELECT id, label FROM spam_lbl")?;
        for (id, l) in st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?.flatten() {
            if l == L_SPAM {
                m.spam_n += 1.0;
            } else {
                m.ham_n += 1.0;
            }
            m.labels.insert(id, l);
        }
        Ok(m)
    }

    fn learned(&self) -> Learned {
        let n = |l| self.labels.values().filter(|x| **x == l).count();
        Learned { spam: n(L_SPAM), ham: n(L_HAM), auto_ham: n(L_AUTO_HAM) }
    }

    /// Para pruebas: aprende en memoria.
    #[cfg(test)]
    fn train_mem(&mut self, m: &Input, spam: bool) {
        for t in tokens(m) {
            let e = self.tok.entry(t).or_default();
            if spam {
                e.0 += 1;
            } else {
                e.1 += 1;
            }
        }
        if spam {
            self.spam_n += 1.0;
        } else {
            self.ham_n += 1.0;
        }
        self.labels.insert(m.id.clone(), if spam { L_SPAM } else { L_HAM });
    }

    /// Probabilidad (0–1) de que un rasgo sea de spam, suavizada (Robinson) hacia 0,5 si se ha visto poco.
    fn p_token(&self, s: u32, h: u32) -> f64 {
        let ps = (s as f64 / self.spam_n.max(1.0)).min(1.0);
        let ph = (h as f64 / self.ham_n.max(1.0)).min(1.0);
        if ps + ph == 0.0 {
            return 0.5;
        }
        let p = ps / (ps + ph);
        let n = (s + h) as f64;
        ((0.5 + n * p) / (1.0 + n)).clamp(0.01, 0.99)
    }

    /// Puntos por lo aprendido: (puntos, motivo).
    pub fn judge(&self, m: &Input) -> Vec<(i32, String)> {
        let mut out = vec![];
        match self.labels.get(&m.id) {
            Some(&L_HAM) => {
                out.push((-100, "Usted marcó que este mensaje no es spam".to_string()));
                return out;
            }
            Some(&L_SPAM) => {
                out.push((60, "Usted ya marcó este mensaje como spam".to_string()));
                return out;
            }
            _ => {}
        }
        // El remitente, aunque haya poco aprendido
        let email = m.sender.email.trim().to_lowercase();
        if let Some(&(s, h)) = self.tok.get(&format!("f:{email}")) {
            if s > 0 && h == 0 {
                out.push((25, format!("Ya marcó como spam {s} mensaje{} de este remitente", if s == 1 { "" } else { "s" })));
            } else if h > 0 && s == 0 {
                out.push((-25, "Correo de este remitente le resultó bueno antes".to_string()));
            }
        }
        if self.spam_n < MIN_PER_SIDE || self.ham_n < MIN_PER_SIDE {
            return out;
        }
        // Los rasgos más claros (lejos de 0,5), sin contar el remitente (ya puntuado arriba)
        let mut ps: Vec<f64> = tokens(m)
            .iter()
            .filter(|t| !t.starts_with("f:"))
            .filter_map(|t| self.tok.get(t).map(|&(s, h)| self.p_token(s, h)))
            .filter(|p| (p - 0.5).abs() >= 0.1)
            .collect();
        if ps.len() < 3 {
            return out;
        }
        ps.sort_by(|a, b| (b - 0.5).abs().total_cmp(&(a - 0.5).abs()));
        ps.truncate(20);
        let logit: f64 = ps.iter().map(|p| (p / (1.0 - p)).ln()).sum();
        let prob = 1.0 / (1.0 + (-logit).exp());
        let pct = (prob * 100.0).round() as i32;
        if prob >= 0.8 {
            out.push(((10.0 + (prob - 0.8) * 150.0).round() as i32, format!("Se parece al correo que usted ha marcado como spam ({pct} %)")));
        } else if prob <= 0.2 {
            out.push((-((10.0 + (0.2 - prob) * 150.0).round() as i32), format!("Se parece al correo que usted considera bueno ({} %)", 100 - pct)));
        }
        out
    }
}

/// Suma (o resta, con `sign` = -1) los rasgos de un mensaje a un lado.
fn apply(tx: &rusqlite::Transaction, m: &Input, spam: bool, sign: i64) -> rusqlite::Result<()> {
    let col = if spam { "s" } else { "h" };
    let mut up = tx.prepare_cached(&format!(
        "INSERT INTO spam_tok(tok,{col}) VALUES(?1, MAX(?2,0)) ON CONFLICT(tok) DO UPDATE SET {col}=MAX({col}+?2,0)"
    ))?;
    for t in tokens(m) {
        up.execute(params![t, sign])?;
    }
    Ok(())
}

/// Aprende que estos mensajes son spam (o que no lo son). Si ya estaban aprendidos al revés, se corrige.
pub fn learn(rt: &AccountRuntime, ids: &[String], spam: bool) -> Result<Learned> {
    let mut c = rt.cache.c();
    let model = Model::load(&c)?;
    let msgs = load_ids(&c, ids)?;
    let new = if spam { L_SPAM } else { L_HAM };
    let tx = c.transaction()?;
    for m in &msgs {
        match model.labels.get(&m.id).copied() {
            Some(l) if l == new => continue,
            Some(old) => apply(&tx, m, old == L_SPAM, -1)?,
            None => {}
        }
        apply(&tx, m, spam, 1)?;
        tx.execute("INSERT OR REPLACE INTO spam_lbl(id,label) VALUES(?1,?2)", params![m.id, new])?;
    }
    tx.execute("DELETE FROM spam_tok WHERE s=0 AND h=0", [])?;
    tx.commit()?;
    Ok(Model::load(&c)?.learned())
}

/// Olvida todo lo aprendido.
pub fn forget(rt: &AccountRuntime) -> Result<()> {
    let c = rt.cache.c();
    ensure_tables(&c)?;
    c.execute_batch("DELETE FROM spam_tok; DELETE FROM spam_lbl;")?;
    Ok(())
}

/// Aprende solos como buenos los mensajes que el usuario ha respondido o reenviado (los más recientes).
fn auto_ham(rt: &AccountRuntime, msgs: &[Input], model: &Model) -> Result<bool> {
    let mut todo: Vec<&Input> = msgs.iter().filter(|m| m.verb > 0 && !model.labels.contains_key(&m.id)).collect();
    if todo.is_empty() {
        return Ok(false);
    }
    todo.sort_by(|a, b| b.received.cmp(&a.received));
    todo.truncate(AUTO_HAM_PER_SCAN);
    let mut c = rt.cache.c();
    let tx = c.transaction()?;
    for m in todo {
        apply(&tx, m, false, 1)?;
        tx.execute("INSERT OR IGNORE INTO spam_lbl(id,label) VALUES(?1,?2)", params![m.id, L_AUTO_HAM])?;
    }
    tx.commit()?;
    Ok(true)
}

/// Analiza los mensajes en caché de una carpeta.
pub fn scan(rt: &AccountRuntime, folder: &str) -> Result<SpamReport> {
    let f = rt.cache.folders()?.into_iter().find(|f| f.id == folder).ok_or_else(|| anyhow!("No se encuentra la carpeta"))?;
    let msgs = load(rt, folder)?;
    let replied = crate::publi::replied_addresses(rt)?;
    let contacts = rt.cache.all_contact_emails().unwrap_or_default();
    let mut per_sender: HashMap<String, usize> = HashMap::new();
    for m in &msgs {
        *per_sender.entry(m.sender.email.trim().to_lowercase()).or_default() += 1;
    }
    let mut model = Model::load(&rt.cache.c())?;
    if auto_ham(rt, &msgs, &model).unwrap_or(false) {
        model = Model::load(&rt.cache.c())?;
    }
    let learned = model.learned();
    let use_model = !model.labels.is_empty();
    let cx = Ctx { own: rt.email(), replied: &replied, contacts: &contacts, per_sender, model: use_model.then_some(&model) };
    let mut items: Vec<SpamItem> = msgs
        .iter()
        .filter_map(|m| {
            let (score, reasons) = score(m, &cx);
            (score >= MIN_SCORE).then(|| SpamItem {
                id: m.id.clone(),
                subject: m.subject.clone(),
                sender: m.sender.clone(),
                received: m.received,
                is_read: m.is_read,
                has_attachments: m.has_attachments,
                preview: m.preview.chars().take(160).collect(),
                score,
                reasons,
            })
        })
        .collect();
    items.sort_by(|a, b| b.score.cmp(&a.score).then(b.received.cmp(&a.received)));
    items.truncate(MAX_ITEMS);
    Ok(SpamReport { folder: f.id, folder_name: f.name, examined: msgs.len(), items, learned })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(name: &str, email: &str) -> Address {
        Address { name: name.into(), email: email.into() }
    }

    #[test]
    fn scores_spam_above_legit() {
        let replied: HashSet<String> = ["ana@cliente.com".to_string()].into();
        let contacts: HashSet<String> = ["luis@proveedor.es".to_string()].into();
        let cx = Ctx { own: "yo@globex.es".into(), replied: &replied, contacts: &contacts, per_sender: HashMap::new(), model: None };
        let me = vec![a("Yo", "yo@globex.es")];
        let phish = Input {
            subject: "URGENTE: verifique su cuenta".into(),
            sender: a("PayPal Seguridad", "alerta@pp-secure-login.xyz"),
            preview: "Su cuenta ha sido suspendida. Haga clic aquí".into(),
            body: r#"<a href="http://185.22.1.9/login">https://www.paypal.com/signin</a>"#.into(),
            attachments: vec!["factura.pdf.exe".into()],
            ..Default::default()
        };
        let (s, r) = score(&phish, &cx);
        assert_eq!(s, 100, "{r:?}");
        assert!(r.iter().any(|x| x.text.contains("«paypal»")));
        assert!(r.iter().any(|x| x.text.contains("lleva a 185.22.1.9")));
        assert!(r.iter().any(|x| x.text.contains("doble extensión")));

        let promo = Input {
            subject: "¡¡Black Friday!! 50% de descuento".into(),
            sender: a("Tienda", "news@tienda.com"),
            to: me.clone(),
            body: "<p>Ofertas</p><a href='https://tienda.com/baja'>Darse de baja</a>".into(),
            preview: "Ofertas de la semana".into(),
            ..Default::default()
        };
        let (sp, _) = score(&promo, &cx);
        assert!((20..60).contains(&sp), "publicidad: {sp}");

        let client = Input { subject: "Re: Pedido".into(), sender: a("Ana", "ana@cliente.com"), to: me.clone(), ..Default::default() };
        assert_eq!(score(&client, &cx).0, 0);
        let mate = Input { subject: "Reunión".into(), sender: a("Compi", "compi@globex.es"), ..Default::default() };
        assert_eq!(score(&mate, &cx).0, 0);
        // Microsoft desde su dominio: no es suplantación
        let ms = Input { sender: a("Microsoft Outlook", "no-reply@microsoft.com"), to: me, subject: "Aviso".into(), ..Default::default() };
        assert!(!score(&ms, &cx).1.iter().any(|x| x.text.contains("«")));
    }

    #[test]
    fn learns_from_marks() {
        let empty: HashSet<String> = HashSet::new();
        let me = vec![a("Yo", "yo@globex.es")];
        let msg = |id: &str, from: &str, subj: &str, text: &str| Input {
            id: id.into(),
            subject: subj.into(),
            sender: a("", from),
            to: me.clone(),
            preview: text.into(),
            ..Default::default()
        };
        let mut model = Model::default();
        for i in 0..6 {
            model.train_mem(&msg(&format!("s{i}"), &format!("x{i}@seguros-ya.com"), "Póliza de seguro barata", "Contrate su póliza de seguro hoy mismo"), true);
            model.train_mem(&msg(&format!("h{i}"), &format!("p{i}@proveedor.es"), "Albarán del pedido", "Le adjunto el albarán del pedido de material"), false);
        }
        let cx = |m| Ctx { own: "yo@globex.es".into(), replied: &empty, contacts: &empty, per_sender: HashMap::new(), model: m };
        let new_spam = msg("n1", "otro@seguros-ya.com", "Seguro de hogar: póliza barata", "Su póliza de seguro al mejor precio");
        let before = score(&new_spam, &cx(None)).0;
        let (after, r) = score(&new_spam, &cx(Some(&model)));
        assert!(after >= before + 10, "{before} → {after} {r:?}");
        assert!(r.iter().any(|x| x.text.contains("marcado como spam")));
        let new_ham = msg("n2", "nuevo@proveedor.es", "Albarán del pedido 42", "Adjunto el albarán del pedido");
        assert!(score(&new_ham, &cx(Some(&model))).1.iter().any(|x| x.pts < 0 && x.text.contains("bueno")));
        // Remitente ya marcado como spam y mensaje marcado «No es spam»
        assert!(score(&msg("z", "x1@seguros-ya.com", "Hola", ""), &cx(Some(&model))).1.iter().any(|x| x.text.contains("de este remitente")));
        assert_eq!(score(&msg("h1", "p1@proveedor.es", "URGENTE has ganado", ""), &cx(Some(&model))).0, 0);
    }

    #[test]
    fn helpers() {
        assert_eq!(base_domain("mail.news.acme.co.uk"), "acme.co.uk");
        assert_eq!(base_domain("a.b.acme.com"), "acme.com");
        assert_eq!(attachment_risk(&["x.ZIP".into()], false), None);
        assert_eq!(attachment_risk(&["x.zip".into(), "y.html".into()], true).unwrap().0, 20);
        assert_eq!(fold("Contraseña CADUCÁ"), "contrasena caduca");
    }
}
