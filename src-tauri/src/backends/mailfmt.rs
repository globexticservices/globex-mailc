//! Mensajes de Internet (RFC 5322 / MIME) para las cuentas IMAP y POP3: leerlos con mail-parser
//! y crearlos con mail-builder.
use base64::Engine;
use mail_builder::headers::raw::Raw;
use mail_builder::MessageBuilder;
use mail_parser::{Message, MessageParser};

use crate::html;
use crate::models::{Address, AttachmentInfo, FileData, FullMessage, MessageSummary, OutgoingMessage};

const B64: base64::engine::GeneralPurpose = base64::engine::general_purpose::STANDARD;

fn addrs(list: Option<mail_parser::AddressList<'_>>) -> Vec<Address> {
    list.map(|l| {
        l.mailboxes()
            .filter_map(|m| {
                let email = m.address()?.to_string();
                Some(Address { name: m.name().unwrap_or("").trim().to_string(), email })
            })
            .collect()
    })
    .unwrap_or_default()
}

fn importance(m: &Message<'_>) -> String {
    let h = m.headers();
    let imp = h.value("Importance").and_then(|v| v.as_text().map(|s| s.to_ascii_lowercase())).unwrap_or_default();
    let prio = h.value("X-Priority").and_then(|v| v.as_text().map(|s| s.trim().chars().next().unwrap_or('3'))).unwrap_or('3');
    if imp.contains("high") || prio == '1' || prio == '2' {
        "high".into()
    } else if imp.contains("low") || prio == '4' || prio == '5' {
        "low".into()
    } else {
        "normal".into()
    }
}

/// Datos de cabecera que hacen falta para responder.
pub struct Threading {
    pub message_id: String,
    pub references: Vec<String>,
}

pub fn threading(raw: &[u8]) -> Threading {
    let p = MessageParser::default();
    let Some(m) = p.parse_headers(raw) else { return Threading { message_id: String::new(), references: vec![] } };
    let mut references: Vec<String> = m.references().map(|r| r.iter().map(|s| s.to_string()).collect()).unwrap_or_default();
    let message_id = m.message_id().unwrap_or("").to_string();
    if !message_id.is_empty() {
        references.push(message_id.clone());
    }
    Threading { message_id, references }
}

/// Mensaje completo. Las imágenes incrustadas (cid:) quedan dentro del HTML como data:, así se
/// ven sin conexión y no hace falta pedirlas aparte.
pub fn parse_full(raw: &[u8], id: &str, folder: &str, received: i64) -> FullMessage {
    let p = MessageParser::default();
    let Some(m) = p.parse(raw) else {
        return FullMessage {
            id: id.into(),
            folder_id: folder.into(),
            subject: "(mensaje que no se puede leer)".into(),
            received,
            body_html: html::text_to_html(&String::from_utf8_lossy(raw)),
            size: raw.len() as i64,
            importance: "normal".into(),
            ..Default::default()
        };
    };
    let mut body = m
        .body_html(0)
        .map(|s| s.to_string())
        .or_else(|| m.body_text(0).map(|t| html::text_to_html(&t)))
        .unwrap_or_default();
    let mut attachments = vec![];
    for (i, part) in m.attachments().enumerate() {
        let ct = part
            .content_type()
            .map(|c| format!("{}/{}", c.ctype(), c.subtype().unwrap_or("octet-stream")))
            .unwrap_or_else(|| "application/octet-stream".into())
            .to_ascii_lowercase();
        let cid = part.content_id().map(|c| c.trim_matches(|ch| ch == '<' || ch == '>').to_string());
        if let Some(c) = cid.as_deref().filter(|c| !c.is_empty() && body.contains(&format!("cid:{c}"))) {
            let data = part.decoded();
            body = body.replace(&format!("cid:{c}"), &format!("data:{ct};base64,{}", B64.encode(&data)));
            continue;
        }
        let name = part.attachment_name().map(|s| s.to_string()).unwrap_or_else(|| {
            if part.is_message() { "mensaje.eml".into() } else { format!("adjunto{}", i + 1) }
        });
        attachments.push(AttachmentInfo {
            id: i.to_string(),
            name,
            content_type: ct,
            size: part.decoded_len() as i64,
            is_inline: false,
            content_id: cid,
        });
    }
    let date = m.date().map(|d| d.to_timestamp()).unwrap_or(0);
    FullMessage {
        id: id.into(),
        changekey: String::new(),
        folder_id: folder.into(),
        subject: m.subject().unwrap_or("").to_string(),
        sender: addrs(m.from()).into_iter().next().unwrap_or_default(),
        to: addrs(m.to()),
        cc: addrs(m.cc()),
        received: if received > 0 { received } else { date },
        has_attachments: !attachments.is_empty(),
        importance: importance(&m),
        body_html: body,
        size: raw.len() as i64,
        attachments,
        ..Default::default()
    }
}

/// Resumen para la lista a partir de la cabecera.
pub fn parse_summary(header: &[u8], id: &str, folder: &str, received: i64, size: i64) -> MessageSummary {
    let p = MessageParser::default();
    let Some(m) = p.parse_headers(header) else {
        return MessageSummary { id: id.into(), folder_id: folder.into(), received, size, online: true, importance: "normal".into(), ..Default::default() };
    };
    let to = addrs(m.to());
    let ct = m.content_type().map(|c| format!("{}/{}", c.ctype(), c.subtype().unwrap_or(""))).unwrap_or_default().to_ascii_lowercase();
    MessageSummary {
        id: id.into(),
        folder_id: folder.into(),
        subject: m.subject().unwrap_or("").to_string(),
        sender: addrs(m.from()).into_iter().next().unwrap_or_default(),
        received: if received > 0 { received } else { m.date().map(|d| d.to_timestamp()).unwrap_or(0) },
        has_attachments: ct == "multipart/mixed",
        importance: importance(&m),
        online: true,
        size,
        to: to.first().map(|a| if a.name.is_empty() { a.email.clone() } else { a.name.clone() }).unwrap_or_default(),
        ..Default::default()
    }
}

/// Destinatarios de la cabecera (Para y CC) y su fecha.
pub fn recipients(header: &[u8]) -> (Vec<Address>, i64) {
    let p = MessageParser::default();
    match p.parse_headers(header) {
        Some(m) => {
            let mut v = addrs(m.to());
            v.extend(addrs(m.cc()));
            (v, m.date().map(|d| d.to_timestamp()).unwrap_or(0))
        }
        None => (vec![], 0),
    }
}

/// Un adjunto del mensaje por su número (el `id` de `AttachmentInfo`).
pub fn attachment(raw: &[u8], idx: usize) -> Option<Vec<u8>> {
    let p = MessageParser::default();
    let m = p.parse(raw)?;
    let part = m.attachments().nth(idx)?;
    Some(part.decoded().to_vec())
}

/// Adjuntos del original que se reenvían (sin las imágenes, que ya van dentro del HTML).
pub fn forward_files(raw: &[u8]) -> Vec<FileData> {
    let p = MessageParser::default();
    let Some(m) = p.parse(raw) else { return vec![] };
    let full = parse_full(raw, "", "", 0);
    m.attachments()
        .enumerate()
        .filter_map(|(i, part)| {
            let info = full.attachments.iter().find(|a| a.id == i.to_string())?;
            Some(FileData { name: info.name.clone(), content_type: info.content_type.clone(), data: part.decoded().to_vec(), content_id: None })
        })
        .collect()
}

pub struct Built {
    pub data: Vec<u8>,
    /// todos los destinatarios (Para, CC y CCO) para el sobre SMTP
    pub rcpts: Vec<String>,
}

/// Crea el mensaje que se envía. `body_html` ya lleva la cita del original si es una respuesta.
pub fn build(
    from_name: &str,
    from_email: &str,
    m: &OutgoingMessage,
    body_html: &str,
    files: &[FileData],
    thread: Option<&Threading>,
) -> anyhow::Result<Built> {
    let domain = from_email.rsplit('@').next().filter(|d| !d.is_empty()).unwrap_or("globex-mailc.local");
    let mid = format!("{}@{}", uuid::Uuid::new_v4().simple(), domain);
    let mut b = MessageBuilder::new()
        .message_id(mid)
        .from((from_name.to_string(), from_email.to_string()))
        .subject(m.subject.clone())
        .date(chrono::Utc::now().timestamp())
        .header("X-Mailer", Raw::new(format!("Globex MailC {}", env!("CARGO_PKG_VERSION"))))
        .html_body(body_html.to_string())
        .text_body(html::to_text(body_html));
    if !m.to.is_empty() {
        b = b.to(m.to.clone());
    }
    if !m.cc.is_empty() {
        b = b.cc(m.cc.clone());
    }
    match m.importance.as_str() {
        "high" => b = b.header("Importance", Raw::new("high")).header("X-Priority", Raw::new("1")),
        "low" => b = b.header("Importance", Raw::new("low")).header("X-Priority", Raw::new("5")),
        _ => {}
    }
    if let Some(t) = thread.filter(|t| !t.message_id.is_empty()) {
        b = b.in_reply_to(t.message_id.trim_matches(|c| c == '<' || c == '>').to_string());
        b = b.references(t.references.iter().map(|r| r.trim_matches(|c| c == '<' || c == '>').to_string()).collect::<Vec<_>>());
    }
    for f in files {
        b = match &f.content_id {
            Some(cid) => b.inline(f.content_type.clone(), cid.clone(), f.data.clone()),
            None => b.attachment(f.content_type.clone(), f.name.clone(), f.data.clone()),
        };
    }
    let data = b.write_to_vec()?;
    let rcpts = m.to.iter().chain(&m.cc).chain(&m.bcc).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
    Ok(Built { data, rcpts })
}

// ---------------------------------------------------------------- UTF-7 modificado (nombres IMAP)

/// Nombre de carpeta IMAP («&AOk-» …) a texto.
pub fn utf7_decode(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i + 1..];
        let end = rest.find('-').unwrap_or(rest.len());
        let chunk = &rest[..end];
        if chunk.is_empty() {
            out.push('&');
        } else {
            let b64 = chunk.replace(',', "/");
            let pad = (4 - b64.len() % 4) % 4;
            let bytes = base64::engine::general_purpose::STANDARD.decode(format!("{b64}{}", "=".repeat(pad))).unwrap_or_default();
            let units: Vec<u16> = bytes.chunks(2).filter(|c| c.len() == 2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
            out.push_str(&String::from_utf16_lossy(&units));
        }
        rest = rest.get(end + 1..).unwrap_or("");
    }
    out.push_str(rest);
    out
}

/// Texto a nombre de carpeta IMAP.
pub fn utf7_encode(s: &str) -> String {
    let mut out = String::new();
    let mut pending: Vec<u16> = vec![];
    let flush = |pending: &mut Vec<u16>, out: &mut String| {
        if pending.is_empty() {
            return;
        }
        let bytes: Vec<u8> = pending.iter().flat_map(|u| u.to_be_bytes()).collect();
        let enc = base64::engine::general_purpose::STANDARD_NO_PAD.encode(bytes).replace('/', ",");
        out.push('&');
        out.push_str(&enc);
        out.push('-');
        pending.clear();
    };
    for ch in s.chars() {
        if (' '..='~').contains(&ch) {
            flush(&mut pending, &mut out);
            if ch == '&' {
                out.push_str("&-");
            } else {
                out.push(ch);
            }
        } else {
            let mut buf = [0u16; 2];
            pending.extend_from_slice(ch.encode_utf16(&mut buf));
        }
    }
    flush(&mut pending, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf7_roundtrip() {
        for s in ["Elementos enviados", "Papelera & más", "Correo no deseado", "Énfasis/Año", "日本語"] {
            assert_eq!(utf7_decode(&utf7_encode(s)), s);
        }
        assert_eq!(utf7_decode("Entw&APw-rfe"), "Entwürfe");
        assert_eq!(utf7_encode("Entwürfe"), "Entw&APw-rfe");
    }

    #[test]
    fn parse_basic_with_inline_image() {
        let raw = b"From: Ana <ana@example.com>\r\nTo: pedro@example.com\r\nSubject: =?utf-8?q?Hola_se=C3=B1or?=\r\nDate: Tue, 22 Dec 2026 10:00:00 +0100\r\nMIME-Version: 1.0\r\nContent-Type: multipart/related; boundary=\"b\"\r\n\r\n--b\r\nContent-Type: text/html; charset=utf-8\r\n\r\n<p>Hola <img src=\"cid:img1\"></p>\r\n--b\r\nContent-Type: image/png\r\nContent-ID: <img1>\r\nContent-Transfer-Encoding: base64\r\n\r\niVBORw0KGgo=\r\n--b--\r\n";
        let m = parse_full(raw, "1", "INBOX", 0);
        assert_eq!(m.subject, "Hola señor");
        assert_eq!(m.sender.email, "ana@example.com");
        assert!(m.body_html.contains("data:image/png;base64,"));
        assert!(m.attachments.is_empty());
        assert!(m.received > 0);
    }

    #[test]
    fn build_reply() {
        let m = OutgoingMessage {
            subject: "Re: Hola".into(),
            body_html: "<p>Gracias</p>".into(),
            to: vec!["ana@example.com".into()],
            cc: vec![],
            bcc: vec!["oculto@example.com".into()],
            attachments: vec![],
            importance: "high".into(),
            mode: "reply".into(),
            reference_id: None,
            send_at: None,
        };
        let t = Threading { message_id: "abc@example.com".into(), references: vec!["abc@example.com".into()] };
        let b = build("Pedro", "pedro@example.com", &m, "<p>Gracias</p>", &[], Some(&t)).unwrap();
        let s = String::from_utf8_lossy(&b.data);
        assert!(s.contains("In-Reply-To: <abc@example.com>"));
        assert!(!s.to_lowercase().contains("oculto@"));
        assert_eq!(b.rcpts.len(), 2);
        assert!(s.contains("X-Priority: 1"));
    }
}
