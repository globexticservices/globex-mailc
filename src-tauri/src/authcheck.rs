//! SPF, DKIM y DMARC comprobados por el propio programa («Ver cabecera»).
//!
//! Hace falta cuando el servidor no deja el resultado en la cabecera, como Exchange Server con ESET
//! Mail Security. Se usa lo que hay en la cabecera del mensaje y el DNS:
//! - **SPF**: la IP del servidor que entregó el correo a la organización (la de ESET, `IPC=` en
//!   `X-ESET-AS`, o la del primer `Received` con IP pública), su HELO y el dominio del `Return-Path`.
//! - **DKIM**: la firma `DKIM-Signature`, verificada con el mensaje original (MIME) que se descarga del
//!   servidor y la clave pública del DNS. Exchange regenera el MIME al guardarlo, así que una firma que
//!   no cuadra aquí no prueba que el correo sea falso: se informa como «no verificable».
//! - **DMARC**: la política `_dmarc` del dominio del remitente y su alineación con SPF y DKIM.
//!
//! El resultado es el de hoy, no el del momento en que llegó: un dominio puede haber cambiado su SPF o
//! sus claves desde entonces. Se guarda en memoria por mensaje para no repetir las consultas.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use mail_auth::dmarc::verify::DmarcParameters;
use mail_auth::spf::verify::SpfParameters;
use mail_auth::{AuthenticatedMessage, DkimResult, DmarcResult, MessageAuthenticator, SpfResult};
use serde::Serialize;

/// Resultado de una comprobación. `res`: pass, fail, softfail, neutral, none, temperror, permerror o
/// unverifiable (DKIM que no cuadra con el mensaje regenerado por Exchange, o DMARC que depende de él).
#[derive(Serialize, Clone, Debug, Default)]
pub struct Check {
    pub res: String,
    pub domain: String,
    /// Explicación corta del resultado (vacía si basta con el texto de la interfaz)
    pub detail: String,
    /// De dónde sale cada dato
    pub sources: Vec<String>,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct AuthLocal {
    pub spf: Check,
    pub dkim: Check,
    pub dmarc: Check,
    /// Servidor DNS usado
    pub dns: String,
}

/// Comprobador con el DNS del equipo; si no se puede leer su configuración (p. ej. en Android), el
/// de Cloudflare (1.1.1.1).
fn authenticator() -> Option<&'static (MessageAuthenticator, &'static str)> {
    static A: OnceLock<Option<(MessageAuthenticator, &'static str)>> = OnceLock::new();
    A.get_or_init(|| {
        MessageAuthenticator::new_system_conf()
            .map(|a| (a, "servidor DNS del equipo"))
            .or_else(|_| MessageAuthenticator::new_cloudflare().map(|a| (a, "DNS de Cloudflare (1.1.1.1)")))
            .ok()
    })
    .as_ref()
}

fn cache() -> &'static Mutex<HashMap<String, AuthLocal>> {
    static C: OnceLock<Mutex<HashMap<String, AuthLocal>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Cabecera separada en (nombre en minúsculas, valor), con las líneas de continuación unidas.
fn parse_headers(raw: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = vec![];
    for line in raw.lines() {
        if line.starts_with([' ', '\t']) {
            if let Some(last) = out.last_mut() {
                last.1.push(' ');
                last.1.push_str(line.trim());
            }
        } else if let Some((k, v)) = line.split_once(':') {
            out.push((k.trim().to_ascii_lowercase(), v.trim().to_string()));
        }
    }
    out
}

fn is_public(ip: &IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => {
            let o = v.octets();
            !(v.is_private() || v.is_loopback() || v.is_link_local() || v.is_unspecified() || (o[0] == 100 && (64..128).contains(&o[1])))
        }
        IpAddr::V6(v) => {
            let s = v.segments()[0];
            !(v.is_loopback() || v.is_unspecified() || (s & 0xfe00) == 0xfc00 || (s & 0xffc0) == 0xfe80)
        }
    }
}

/// IPs que aparecen en un texto (entre paréntesis o corchetes).
fn ips_in(s: &str) -> Vec<IpAddr> {
    s.split(|c: char| !(c.is_ascii_hexdigit() || c == '.' || c == ':'))
        .filter(|t| t.len() >= 7)
        .filter_map(|t| t.trim_matches(':').parse::<IpAddr>().ok())
        .collect()
}

/// IP y HELO del servidor que entregó el correo a la organización, y de dónde se ha sacado.
fn connecting(h: &[(String, String)]) -> Option<(IpAddr, String, String)> {
    // Los «Received» van del más reciente (nuestros servidores) al más antiguo
    let received: Vec<&str> = h.iter().filter(|(k, _)| k == "received").map(|(_, v)| v.as_str()).collect();
    let helo_of = |r: &str| r.strip_prefix("from ").and_then(|x| x.split_whitespace().next()).unwrap_or("").to_string();
    // ESET Mail Security deja la IP con la que habló en X-ESET-AS: «…;IPC=207.54.67.73;…»
    if let Some(ip) = h
        .iter()
        .filter(|(k, _)| k == "x-eset-as")
        .find_map(|(_, v)| v.split(';').find_map(|p| p.trim().strip_prefix("IPC=").and_then(|x| x.trim().parse::<IpAddr>().ok())))
        .filter(is_public)
    {
        let helo = received
            .iter()
            .find(|r| r.split(" by ").next().is_some_and(|f| ips_in(f).contains(&ip)))
            .map(|r| helo_of(r))
            .unwrap_or_default();
        return Some((ip, helo, "según ESET Mail Security, línea X-ESET-AS".into()));
    }
    for r in &received {
        let from = r.split(" by ").next().unwrap_or("");
        if let Some(ip) = ips_in(from).into_iter().find(is_public) {
            return Some((ip, helo_of(r), "según la primera línea «Received» con una IP de Internet".into()));
        }
    }
    None
}

/// «Nombre <a@b.com>» → «a@b.com».
fn addr(v: &str) -> String {
    let v = v.trim();
    let a = match (v.find('<'), v.find('>')) {
        (Some(i), Some(j)) if j > i => &v[i + 1..j],
        _ => v,
    };
    a.trim().trim_matches('"').to_ascii_lowercase()
}

fn domain_of(a: &str) -> String {
    a.rsplit_once('@').map(|(_, d)| d.to_ascii_lowercase()).unwrap_or_default()
}

/// Comprueba SPF, DKIM y DMARC de un mensaje. `mime`: el mensaje completo, si se pudo descargar.
pub async fn check(key: &str, headers: &str, mime: Option<Vec<u8>>) -> Result<AuthLocal, String> {
    if let Some(hit) = cache().lock().unwrap().get(key) {
        return Ok(hit.clone());
    }
    let (auth, dns) = authenticator().ok_or("No se pudo preparar la consulta al DNS.")?;
    let h = parse_headers(headers);
    let first = |n: &str| h.iter().find(|(k, _)| k == n).map(|(_, v)| v.clone()).unwrap_or_default();
    let mut out = AuthLocal { dns: dns.to_string(), ..Default::default() };

    // ---- SPF
    let ret = addr(&first("return-path"));
    let conn = connecting(&h);
    let mail_from_domain;
    let mut spf_output = mail_auth::SpfOutput::default();
    match &conn {
        None => {
            mail_from_domain = domain_of(&ret);
            out.spf = Check {
                res: "none".into(),
                domain: mail_from_domain.clone(),
                detail: "No se encuentra en la cabecera la IP del servidor que entregó el correo.".into(),
                sources: vec!["Líneas «Received» y X-ESET-AS de la cabecera".into()],
            };
        }
        Some((ip, helo, ip_src)) => {
            // Remitente vacío (avisos de entrega): se comprueba el HELO
            let sender = if ret.contains('@') { ret.clone() } else { format!("postmaster@{helo}") };
            mail_from_domain = domain_of(&sender);
            let helo_s = if helo.is_empty() { mail_from_domain.clone() } else { helo.clone() };
            spf_output = auth.verify_spf(SpfParameters::mail_from(*ip, &helo_s, "globex-mailc.local", &sender)).await;
            let spf = &spf_output;
            out.spf = Check {
                res: match spf.result() {
                    SpfResult::Pass => "pass",
                    SpfResult::Fail => "fail",
                    SpfResult::SoftFail => "softfail",
                    SpfResult::Neutral => "neutral",
                    SpfResult::TempError => "temperror",
                    SpfResult::PermError => "permerror",
                    SpfResult::None => "none",
                }
                .into(),
                domain: mail_from_domain.clone(),
                detail: String::new(),
                sources: vec![
                    format!("Registro SPF de {mail_from_domain} consultado en el DNS ({dns})"),
                    format!("IP que entregó el correo: {ip}, {ip_src}"),
                    format!("Remitente técnico: {sender} (Return-Path)"),
                ],
            };
            out.spf.detail = format!("IP {ip}");
        }
    }

    // ---- DKIM (con el mensaje original; si no, solo la cabecera, para saber el remitente)
    let header_msg = format!("{}\r\n\r\n", headers.trim_end().replace("\r\n", "\n").replace('\n', "\r\n"));
    let raw: Vec<u8> = mime.clone().filter(|m| !m.is_empty()).unwrap_or_else(|| header_msg.clone().into_bytes());
    let msg = AuthenticatedMessage::parse(&raw).or_else(|| AuthenticatedMessage::parse(header_msg.as_bytes()));
    let signed = h.iter().any(|(k, _)| k == "dkim-signature");
    let mut dkim_unverifiable = false;
    let dkim_out = match (&msg, signed, mime.is_some()) {
        (Some(m), true, true) => auth.verify_dkim(m).await,
        _ => vec![],
    };
    let sig_desc = |d: &str, s: &str| format!("Firma DKIM-Signature del mensaje (d={d}, s={s}); clave pública {s}._domainkey.{d} consultada en el DNS ({dns})");
    if !signed {
        out.dkim = Check { res: "none".into(), detail: "El mensaje no viene firmado.".into(), sources: vec!["Cabecera del mensaje: no tiene DKIM-Signature".into()], ..Default::default() };
    } else if mime.is_none() {
        out.dkim = Check {
            res: "temperror".into(),
            detail: "No se pudo descargar el mensaje original del servidor para verificar la firma.".into(),
            sources: vec!["Cabecera del mensaje: tiene DKIM-Signature".into()],
            ..Default::default()
        };
    } else if let Some(p) = dkim_out.iter().find(|o| o.result() == &DkimResult::Pass) {
        let s = p.signature().map(|s| (s.d.clone(), s.s.clone())).unwrap_or_default();
        out.dkim = Check { res: "pass".into(), domain: s.0.clone(), detail: String::new(), sources: vec![sig_desc(&s.0, &s.1), "Mensaje original descargado del servidor".into()] };
    } else {
        let o = dkim_out.first();
        let s = o.and_then(|o| o.signature()).map(|s| (s.d.clone(), s.s.clone())).unwrap_or_default();
        let (res, detail) = match o.map(|o| o.result()) {
            Some(DkimResult::PermError(_)) => ("permerror", format!("La clave pública de la firma no está publicada en el DNS de {}.", s.0)),
            Some(DkimResult::TempError(_)) => ("temperror", "No se pudo consultar la clave pública en el DNS.".to_string()),
            _ => {
                dkim_unverifiable = true;
                ("unverifiable", "La firma no cuadra con el mensaje guardado en Exchange. Es frecuente, porque Exchange lo reescribe al guardarlo, y no prueba que sea falso.".to_string())
            }
        };
        out.dkim = Check { res: res.into(), domain: s.0.clone(), detail, sources: vec![sig_desc(&s.0, &s.1), "Mensaje original descargado del servidor (Exchange puede haberlo modificado al guardarlo)".into()] };
    }

    // ---- DMARC
    match &msg {
        None => out.dmarc = Check { res: "none".into(), detail: "No se pudo leer el remitente (From).".into(), ..Default::default() },
        Some(m) => {
            let from_dom = domain_of(&addr(&first("from")));
            let d = auth.verify_dmarc(DmarcParameters::new(m, &dkim_out, &mail_from_domain, &spf_output)).await;
            let policy = format!("{:?}", d.policy()).to_lowercase();
            let spf_aligned = matches!(d.spf_result(), DmarcResult::Pass);
            let (res, detail) = match d.result() {
                DmarcResult::Pass => ("pass", format!("Política p={policy}")),
                DmarcResult::Fail(_) if dkim_unverifiable && !spf_aligned => {
                    ("unverifiable", "Depende de la firma DKIM, que no se ha podido verificar en el equipo.".to_string())
                }
                DmarcResult::Fail(_) => ("fail", format!("Política p={policy}")),
                DmarcResult::TempError(_) => ("temperror", "No se pudo consultar el DNS.".to_string()),
                DmarcResult::PermError(_) => ("permerror", "El registro DMARC del dominio no es válido.".to_string()),
                DmarcResult::None => ("none", format!("{from_dom} no publica política DMARC.")),
            };
            let dom = if d.domain().is_empty() { from_dom.clone() } else { d.domain().to_string() };
            out.dmarc = Check {
                res: res.into(),
                domain: dom.clone(),
                detail,
                sources: vec![
                    format!("Política _dmarc.{dom} consultada en el DNS ({dns})"),
                    format!("Remitente visible: {} (From)", addr(&first("from"))),
                    "Alineación con el SPF y el DKIM de arriba".into(),
                ],
            };
        }
    }
    if out.spf.res != "temperror" && out.dmarc.res != "temperror" {
        cache().lock().unwrap().insert(key.to_string(), out.clone());
    }
    Ok(out)
}

/// Lo mismo con un límite de tiempo, para no dejar la ventana esperando si el DNS no responde.
pub async fn check_timeout(key: &str, headers: &str, mime: Option<Vec<u8>>) -> Result<AuthLocal, String> {
    tokio::time::timeout(Duration::from_secs(25), check(key, headers, mime))
        .await
        .map_err(|_| "El DNS no ha respondido a tiempo.".to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    const H: &str = "Received: from Saavyk.globex.local (172.23.4.4) by Saavyk.globex.local\r\n (172.23.4.4) with Microsoft SMTP Server id 15.2.2562.17 via Mailbox Transport; Thu, 17 Dec 2026 18:14:04 +0100\r\nReceived: from esa1.hc31-11.eu.iphmx.com (207.54.67.73) by vulcano.globex.es\r\n (172.23.4.4) with Microsoft SMTP Server; Thu, 17 Dec 2026 18:14:03 +0100\r\nReceived: from unknown (HELO ejemplo.com) ([45.148.220.20])\r\n  by ob1.hc31-11.eu.iphmx.com with ESMTP; 17 Dec 2026 18:12:49 +0100\r\nReturn-Path: avisos@ejemplo.com\r\nFrom: <avisos@ejemplo.com>\r\nX-ESET-AS: R=OK;S=0;OP=CALC;TIME=1797527644;VERSION=8022;IPC=207.54.67.73;SP=0\r\n";

    #[test]
    fn ip_de_eset_y_helo() {
        let h = parse_headers(H);
        let (ip, helo, src) = connecting(&h).unwrap();
        assert_eq!(ip.to_string(), "207.54.67.73");
        assert_eq!(helo, "esa1.hc31-11.eu.iphmx.com");
        assert!(src.contains("ESET"));
    }

    #[test]
    fn ip_sin_eset() {
        let h = parse_headers(&H.replace("X-ESET-AS", "X-Otra"));
        let (ip, helo, _) = connecting(&h).unwrap();
        assert_eq!(ip.to_string(), "207.54.67.73");
        assert_eq!(helo, "esa1.hc31-11.eu.iphmx.com");
    }

    /// Consulta de verdad el DNS: `cargo test --release dns_real -- --ignored --nocapture`
    #[tokio::test]
    #[ignore]
    async fn dns_real() {
        let h = "Received: from esa1.hc31-11.eu.iphmx.com (207.54.67.73) by vulcano.globex.es\r\n (172.23.4.4) with Microsoft SMTP Server; Thu, 17 Dec 2026 18:14:03 +0100\r\nReturn-Path: bsmovil@bancsabadell.com\r\nFrom: <bsmovil@bancsabadell.com>\r\nX-ESET-AS: R=OK;S=0;IPC=207.54.67.73\r\nDKIM-Signature: v=1; a=rsa-sha256; d=bancsabadell.com; s=key2022; b=AAAA\r\n";
        let r = check("prueba", h, None).await.unwrap();
        println!("{r:#?}");
        assert!(!r.spf.res.is_empty());
    }

    #[test]
    fn direcciones() {
        assert_eq!(addr("Banco <Avisos@Ejemplo.com>"), "avisos@ejemplo.com");
        assert_eq!(domain_of("avisos@ejemplo.com"), "ejemplo.com");
    }
}
