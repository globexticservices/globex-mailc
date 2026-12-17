//! Notificaciones en tiempo real de Exchange (EWS streaming, Exchange 2010 SP1 o posterior).
//!
//! En lugar de preguntar al servidor cada minuto si hay correo nuevo, se abre una suscripción y una
//! conexión que Exchange mantiene abierta y por la que avisa en el momento de cada cambio (correo
//! nuevo, leído, movido, borrado…). Son una o dos peticiones cada 10 minutos, en vez de varias por
//! minuto, y el correo nuevo aparece en segundos.
use std::collections::HashSet;
use std::time::Duration;

use anyhow::{anyhow, bail, Result};
use reqwest::StatusCode;

use super::xml::*;
use super::{server_busy, EwsClient};

/// Cambios avisados por Exchange en un mensaje de la conexión.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct PushEvent {
    /// Carpetas con elementos nuevos, cambiados, movidos o borrados
    pub folders: HashSet<String>,
    /// Ha llegado correo nuevo
    pub new_mail: bool,
    /// Se han creado, renombrado, movido o borrado carpetas
    pub tree: bool,
    /// Exchange avisa de que se han perdido avisos: hay que revisar todo
    pub missed: bool,
}

impl PushEvent {
    pub fn is_empty(&self) -> bool {
        self.folders.is_empty() && !self.tree && !self.missed
    }
    pub fn merge(&mut self, o: PushEvent) {
        self.folders.extend(o.folders);
        self.new_mail |= o.new_mail;
        self.tree |= o.tree;
        self.missed |= o.missed;
    }
}

/// Por qué terminó la conexión de avisos.
#[derive(Debug, PartialEq)]
pub enum StreamEnd {
    /// Se cumplió el tiempo de la conexión: volver a conectar con la misma suscripción
    Closed,
    /// La suscripción ya no vale (caducada, servidor reiniciado…): suscribirse de nuevo
    Expired,
}

const EVENTS: [&str; 6] = ["NewMailEvent", "CreatedEvent", "DeletedEvent", "ModifiedEvent", "MovedEvent", "CopiedEvent"];
const EXPIRED: [&str; 4] = ["ErrorSubscriptionNotFound", "ErrorInvalidSubscription", "ErrorExpiredSubscription", "ErrorSubscriptionUnsubscribed"];

/// Analiza un sobre SOAP de GetStreamingEvents. Devuelve los cambios y, si la conexión termina, por qué.
pub fn parse_envelope(xml: &str) -> Result<(PushEvent, Option<StreamEnd>)> {
    let doc = roxmltree::Document::parse(xml)?;
    if let Some(fault) = doc.descendants().find(|n| is(n, "Fault")) {
        bail!("Exchange: {}", find(fault, "faultstring").and_then(|n| n.text()).unwrap_or("error SOAP"));
    }
    let mut ev = PushEvent::default();
    let mut end = None;
    for m in doc.descendants().filter(|n| is(n, "GetStreamingEventsResponseMessage")) {
        if m.attribute("ResponseClass") == Some("Error") {
            let code = text(m, "ResponseCode");
            if code == "ErrorMissedNotificationEvents" {
                ev.missed = true;
                end = Some(StreamEnd::Expired);
            } else if EXPIRED.contains(&code.as_str()) {
                end = Some(StreamEnd::Expired);
            } else if server_busy(&code).is_some() || code == "ErrorServerBusy" {
                bail!("Exchange está ocupado");
            } else {
                bail!("Exchange: {} {}", code, text(m, "MessageText"));
            }
        }
        for e in m.descendants().filter(|n| n.is_element() && EVENTS.contains(&n.tag_name().name())) {
            let folder_ev = child(e, "FolderId").is_some();
            if e.tag_name().name() == "NewMailEvent" {
                ev.new_mail = true;
            }
            if folder_ev {
                ev.tree = true;
            }
            for p in ["ParentFolderId", "OldParentFolderId"] {
                if let Some(id) = child(e, p).and_then(|n| n.attribute("Id")) {
                    ev.folders.insert(id.to_string());
                }
            }
            // Cambio en una carpeta (no en un mensaje): sus contadores
            if let Some(id) = child(e, "FolderId").and_then(|n| n.attribute("Id")) {
                ev.folders.insert(id.to_string());
            }
        }
        if text(m, "ConnectionStatus") == "Closed" && end.is_none() {
            end = Some(StreamEnd::Closed);
        }
    }
    Ok((ev, end))
}

/// Posición del final del primer sobre SOAP completo del búfer («</…Envelope>»), si lo hay.
pub fn envelope_end(buf: &[u8]) -> Option<usize> {
    let pat = b"Envelope>";
    let mut from = 0;
    while let Some(i) = buf[from..].windows(pat.len()).position(|w| w == pat).map(|i| i + from) {
        let lt = buf[..i].iter().rposition(|&c| c == b'<')?;
        if buf.get(lt + 1) == Some(&b'/') {
            return Some(i + pat.len());
        }
        from = i + pat.len();
    }
    None
}

impl EwsClient {
    /// Se suscribe a los avisos de cambios. En el buzón propio, de todas las carpetas; en uno
    /// compartido o delegado, de las carpetas indicadas (las que se ven de ese buzón).
    pub async fn subscribe_push(&self, folders: &[String]) -> Result<String> {
        let types: String = EVENTS.iter().map(|e| format!("<t:EventType>{e}</t:EventType>")).collect();
        let req = if self.extra_mailbox().is_some() {
            if folders.is_empty() {
                bail!("No hay carpetas a las que suscribirse");
            }
            let ids: String = folders.iter().take(500).map(|f| format!(r#"<t:FolderId Id="{}"/>"#, esc(f))).collect();
            format!(r#"<m:StreamingSubscriptionRequest><t:FolderIds>{ids}</t:FolderIds><t:EventTypes>{types}</t:EventTypes></m:StreamingSubscriptionRequest>"#)
        } else {
            format!(r#"<m:StreamingSubscriptionRequest SubscribeToAllFolders="true"><t:EventTypes>{types}</t:EventTypes></m:StreamingSubscriptionRequest>"#)
        };
        let env = envelope(&format!("<m:Subscribe>{req}</m:Subscribe>"));
        let url = self.url();
        let resp = self.auth_response(&self.stream_http, &url, &env).await?;
        let status = resp.status();
        if status == StatusCode::UNAUTHORIZED {
            return Err(self.unauthorized(&Self::schemes(&resp)));
        }
        let body = resp.text().await?;
        if server_busy(&body).is_some() {
            bail!("Exchange está ocupado");
        }
        let doc = roxmltree::Document::parse(&body).map_err(|_| anyhow!("Exchange respondió {status}"))?;
        response_messages(&doc, true)?;
        let id = find(doc.root(), "SubscriptionId").and_then(|n| n.text()).unwrap_or("").trim().to_string();
        if id.is_empty() {
            bail!("Exchange no devolvió la suscripción");
        }
        Ok(id)
    }

    /// Abre la conexión de avisos durante `minutes` minutos y llama a `on` con cada cambio según llega.
    pub async fn stream_push(&self, sub: &str, minutes: u32, mut on: impl FnMut(PushEvent)) -> Result<StreamEnd> {
        let env = envelope(&format!(
            "<m:GetStreamingEvents><m:SubscriptionIds><t:SubscriptionId>{}</t:SubscriptionId></m:SubscriptionIds><m:ConnectionTimeout>{minutes}</m:ConnectionTimeout></m:GetStreamingEvents>",
            esc(sub)
        ));
        let url = self.url();
        let mut resp = self.auth_response(&self.stream_http, &url, &env).await?;
        let status = resp.status();
        if status == StatusCode::UNAUTHORIZED {
            return Err(self.unauthorized(&Self::schemes(&resp)));
        }
        if !status.is_success() && status != StatusCode::INTERNAL_SERVER_ERROR {
            bail!("Exchange respondió {status}");
        }
        // Margen sobre el tiempo pedido: si no llega nada en ese plazo, la conexión está muerta
        let limit = Duration::from_secs(minutes as u64 * 60 + 120);
        let mut buf: Vec<u8> = Vec::new();
        loop {
            let chunk = match tokio::time::timeout(limit, resp.chunk()).await {
                Err(_) => bail!("La conexión de avisos dejó de responder"),
                Ok(r) => r.map_err(super::super::net_err)?,
            };
            let Some(chunk) = chunk else {
                // Fin de la respuesta sin «Closed» (proxy o servidor que corta): volver a conectar
                return Ok(StreamEnd::Closed);
            };
            buf.extend_from_slice(&chunk);
            while let Some(end) = envelope_end(&buf) {
                let part: Vec<u8> = buf.drain(..end).collect();
                let s = String::from_utf8_lossy(&part);
                let s = s.trim_start_matches(|c: char| c != '<');
                let (ev, fin) = parse_envelope(s)?;
                if !ev.is_empty() {
                    on(ev);
                }
                if let Some(f) = fin {
                    return Ok(f);
                }
            }
            if buf.len() > 8 * 1024 * 1024 {
                bail!("Respuesta de avisos demasiado grande");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENV: &str = r#"<?xml version="1.0" encoding="utf-8"?><soap:Envelope xmlns:soap="http://schemas.xmlsoap.org/soap/envelope/"><soap:Body><m:GetStreamingEventsResponse xmlns:m="http://schemas.microsoft.com/exchange/services/2006/messages" xmlns:t="http://schemas.microsoft.com/exchange/services/2006/types"><m:ResponseMessages><m:GetStreamingEventsResponseMessage ResponseClass="Success"><m:ResponseCode>NoError</m:ResponseCode><m:Notifications><m:Notification><t:SubscriptionId>S1</t:SubscriptionId><t:CreatedEvent><t:TimeStamp>2026-12-15T10:00:00Z</t:TimeStamp><t:ItemId Id="I1" ChangeKey="C"/><t:ParentFolderId Id="INBOX" ChangeKey="C"/></t:CreatedEvent><t:NewMailEvent><t:TimeStamp>2026-12-15T10:00:00Z</t:TimeStamp><t:ItemId Id="I1" ChangeKey="C"/><t:ParentFolderId Id="INBOX" ChangeKey="C"/></t:NewMailEvent><t:MovedEvent><t:TimeStamp>2026-12-15T10:00:00Z</t:TimeStamp><t:ItemId Id="I2"/><t:ParentFolderId Id="ARCH"/><t:OldItemId Id="I0"/><t:OldParentFolderId Id="INBOX"/></t:MovedEvent></m:Notification></m:Notifications></m:GetStreamingEventsResponseMessage></m:ResponseMessages></m:GetStreamingEventsResponse></soap:Body></soap:Envelope>"#;

    #[test]
    fn parses_events_and_envelopes() {
        let (ev, end) = parse_envelope(ENV).unwrap();
        assert!(ev.new_mail && !ev.tree && end.is_none());
        let mut f: Vec<_> = ev.folders.into_iter().collect();
        f.sort();
        assert_eq!(f, vec!["ARCH", "INBOX"]);

        let closed = ENV.replace("<m:Notifications>", "<m:ConnectionStatus>Closed</m:ConnectionStatus><m:Notifications>");
        assert_eq!(parse_envelope(&closed).unwrap().1, Some(StreamEnd::Closed));
        let expired = r#"<s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/"><s:Body><m:GetStreamingEventsResponse xmlns:m="m"><m:ResponseMessages><m:GetStreamingEventsResponseMessage ResponseClass="Error"><m:MessageText>x</m:MessageText><m:ResponseCode>ErrorSubscriptionNotFound</m:ResponseCode></m:GetStreamingEventsResponseMessage></m:ResponseMessages></m:GetStreamingEventsResponse></s:Body></s:Envelope>"#;
        assert_eq!(parse_envelope(expired).unwrap().1, Some(StreamEnd::Expired));

        // Dos sobres seguidos en el mismo trozo, el segundo a medias
        let two = format!("{ENV}{}", &ENV[..200]);
        let end = envelope_end(two.as_bytes()).unwrap();
        assert_eq!(end, ENV.len());
        assert!(envelope_end(&two.as_bytes()[end..]).is_none());
    }
}
