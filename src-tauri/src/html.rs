//! Utilidades HTML: texto plano para vista previa/índice, imágenes cid:, cita de respuesta.
use std::sync::LazyLock;

use base64::Engine;
use chrono::{Datelike, Local, TimeZone, Timelike};
use regex::Regex;

use crate::models::FullMessage;

static RE_BLOCKS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)<(head|style|script|title)[^>]*>.*?</(head|style|script|title)>").unwrap());
static RE_COMMENTS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)<!--.*?-->").unwrap());
static RE_BREAKS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)<br\s*/?>|</(p|div|tr|li|h[1-6]|table|blockquote)>").unwrap());
static RE_TAGS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)<[^>]*>").unwrap());
static RE_ENT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"&(#x[0-9a-fA-F]+|#[0-9]+|[a-zA-Z]+);").unwrap());
static RE_SPACES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[ \t\u{a0}]+").unwrap());
static RE_NL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\n\s*\n+").unwrap());
static RE_CID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?i)(["'(])cid:([^"')\s>]+)"#).unwrap());
static RE_URL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(https?://[^\s<"]+)"#).unwrap());
static RE_MEETING: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"https://(?:teams\.microsoft\.com/l/meetup-join/|[\w.-]*zoom\.us/[jw]/|meet\.google\.com/|[\w.-]+\.webex\.com/)[^\s"'<>]*"#)
        .unwrap()
});

/// Enlace de reunión en línea (Teams, Zoom, Meet, Webex) que aparezca en el cuerpo de un evento.
pub fn meeting_link(html: &str) -> String {
    RE_MEETING.find(html).map(|m| m.as_str().replace("&amp;", "&")).unwrap_or_default()
}

fn entity(e: &str) -> String {
    if let Some(hex) = e.strip_prefix("#x").or_else(|| e.strip_prefix("#X")) {
        return u32::from_str_radix(hex, 16).ok().and_then(char::from_u32).map(String::from).unwrap_or_default();
    }
    if let Some(dec) = e.strip_prefix('#') {
        return dec.parse::<u32>().ok().and_then(char::from_u32).map(String::from).unwrap_or_default();
    }
    match e {
        "nbsp" => " ",
        "amp" => "&",
        "lt" => "<",
        "gt" => ">",
        "quot" => "\"",
        "apos" => "'",
        "aacute" => "á",
        "eacute" => "é",
        "iacute" => "í",
        "oacute" => "ó",
        "uacute" => "ú",
        "Aacute" => "Á",
        "Eacute" => "É",
        "Iacute" => "Í",
        "Oacute" => "Ó",
        "Uacute" => "Ú",
        "ntilde" => "ñ",
        "Ntilde" => "Ñ",
        "uuml" => "ü",
        "iexcl" => "¡",
        "iquest" => "¿",
        "euro" => "€",
        "copy" => "©",
        "reg" => "®",
        "hellip" => "…",
        "ndash" => "–",
        "mdash" => "—",
        "laquo" => "«",
        "raquo" => "»",
        "rsquo" | "lsquo" => "'",
        "rdquo" | "ldquo" => "\"",
        _ => " ",
    }
    .to_string()
}

pub fn to_text(html: &str) -> String {
    let s = RE_COMMENTS.replace_all(html, "");
    let s = RE_BLOCKS.replace_all(&s, " ");
    let s = RE_BREAKS.replace_all(&s, "\n");
    let s = RE_TAGS.replace_all(&s, " ");
    let s = RE_ENT.replace_all(&s, |c: &regex::Captures| entity(&c[1]));
    let s = RE_SPACES.replace_all(&s, " ");
    let s = RE_NL.replace_all(&s, "\n");
    s.trim().to_string()
}

pub fn preview(text: &str) -> String {
    let flat: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    flat.chars().take(220).collect()
}

pub fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

pub fn text_to_html(text: &str) -> String {
    let esc = escape(text);
    let linked = RE_URL.replace_all(&esc, r#"<a href="$1">$1</a>"#);
    format!(
        "<div style=\"font-family:'Segoe UI',Arial,sans-serif;font-size:11pt;white-space:pre-wrap\">{linked}</div>"
    )
}

pub fn has_cid(html: &str) -> bool {
    html.to_ascii_lowercase().contains("cid:")
}

static RE_DATA_IMG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?i)(<img\b[^>]*?\bsrc\s*=\s*["'])data:(image/[a-z0-9.+-]+);base64,([a-z0-9+/=\s]+)(["'])"#).unwrap());

/// Imágenes incrustadas como `data:` (GIF animados, imágenes pegadas) → partes `cid:` del mensaje.
/// Muchos programas de correo (Outlook, Gmail) bloquean las `data:`; las `cid:` se ven en todos.
/// Devuelve el HTML nuevo y las partes (content_id, tipo, datos).
pub fn data_images_to_cid(html: &str) -> (String, Vec<(String, String, Vec<u8>)>) {
    let b64 = base64::engine::general_purpose::STANDARD;
    let mut parts: Vec<(String, String, Vec<u8>)> = vec![];
    let stamp = chrono::Utc::now().timestamp_millis();
    let out = RE_DATA_IMG
        .replace_all(html, |c: &regex::Captures| {
            let raw: String = c[3].chars().filter(|ch| !ch.is_whitespace()).collect();
            let Ok(data) = b64.decode(raw.as_bytes()) else { return c[0].to_string() };
            // La misma imagen repetida va una sola vez
            let cid = match parts.iter().find(|(_, _, d)| *d == data) {
                Some((cid, _, _)) => cid.clone(),
                None => {
                    let cid = format!("img{}.{stamp}@globex-mailc", parts.len() + 1);
                    parts.push((cid.clone(), c[2].to_lowercase(), data));
                    cid
                }
            };
            format!("{}cid:{cid}{}", &c[1], &c[4])
        })
        .into_owned();
    (out, parts)
}

/// Sustituye `cid:` por URIs data: con las partes incrustadas (content_id, tipo, datos).
pub fn inline_cids(html: &str, parts: &[(String, String, Vec<u8>)]) -> String {
    if parts.is_empty() {
        return html.to_string();
    }
    let b64 = base64::engine::general_purpose::STANDARD;
    RE_CID
        .replace_all(html, |c: &regex::Captures| {
            let key = c[2].trim_matches(|ch| ch == '<' || ch == '>').to_lowercase();
            match parts.iter().find(|(cid, _, _)| cid.trim_matches(|ch| ch == '<' || ch == '>').to_lowercase() == key) {
                Some((_, ct, data)) => {
                    let ct = if ct.is_empty() { "image/png" } else { ct.as_str() };
                    format!("{}data:{};base64,{}", &c[1], ct, b64.encode(data))
                }
                None => c[0].to_string(),
            }
        })
        .into_owned()
}

const DIAS: [&str; 7] = ["lunes", "martes", "miércoles", "jueves", "viernes", "sábado", "domingo"];
const MESES: [&str; 12] = [
    "enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre",
    "noviembre", "diciembre",
];

pub fn long_date(ts: i64) -> String {
    match Local.timestamp_opt(ts, 0).single() {
        Some(d) => format!(
            "{} {} de {} de {} {:02}:{:02}",
            DIAS[d.weekday().num_days_from_monday() as usize],
            d.day(),
            MESES[d.month0() as usize],
            d.year(),
            d.hour(),
            d.minute()
        ),
        None => String::new(),
    }
}

/// Cabecera "De / Enviado / Para / Asunto" para citar el mensaje original.
pub fn quote_header(m: &FullMessage) -> String {
    let to: Vec<String> = m.to.iter().map(|a| a.full()).collect();
    let cc: Vec<String> = m.cc.iter().map(|a| a.full()).collect();
    let mut rows = vec![
        format!("<b>De:</b> {}", escape(&m.sender.full())),
        format!("<b>Enviado:</b> {}", escape(&long_date(m.received))),
        format!("<b>Para:</b> {}", escape(&to.join("; "))),
    ];
    if !cc.is_empty() {
        rows.push(format!("<b>CC:</b> {}", escape(&cc.join("; "))));
    }
    rows.push(format!("<b>Asunto:</b> {}", escape(&m.subject)));
    format!(
        "<hr style=\"border:none;border-top:1px solid #E1E1E1\"><div style=\"font-family:Calibri,Arial,sans-serif;font-size:11pt\">{}</div><br>",
        rows.join("<br>")
    )
}
