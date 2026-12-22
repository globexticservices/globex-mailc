//! Prueba de integración: cliente EWS contra un servidor simulado que exige NTLM
//! orientado a conexión (como IIS) y responde SOAP.
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use base64::Engine;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use super::{ntlm, EwsClient};
use crate::accounts::AccountConfig;

const B64: base64::engine::GeneralPurpose = base64::engine::general_purpose::STANDARD;
const CHALLENGE: [u8; 8] = [0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88];

fn soap(body: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?><s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/"><s:Body>{body}</s:Body></s:Envelope>"#
    )
}

const NS: &str = r#"xmlns:m="http://schemas.microsoft.com/exchange/services/2006/messages" xmlns:t="http://schemas.microsoft.com/exchange/services/2006/types""#;

/// Cuerpos de las peticiones recibidas (para comprobar lo que envía el cliente).
static REQS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

fn ok(op: &str, inner: &str) -> String {
    soap(&format!(
        r#"<m:{op}Response {NS}><m:ResponseMessages><m:{op}ResponseMessage ResponseClass="Success"><m:ResponseCode>NoError</m:ResponseCode>{inner}</m:{op}ResponseMessage></m:ResponseMessages></m:{op}Response>"#
    ))
}

fn respond_pim(req_body: &str) -> Option<String> {
    if req_body.contains("<m:GetFolder>") && req_body.contains(r#"Id="calendar""#) {
        return Some(soap(&format!(
            r#"<m:GetFolderResponse {NS}><m:ResponseMessages>
            <m:GetFolderResponseMessage ResponseClass="Success"><m:ResponseCode>NoError</m:ResponseCode><m:Folders><t:CalendarFolder><t:FolderId Id="CAL"/><t:DisplayName>Calendario</t:DisplayName></t:CalendarFolder></m:Folders></m:GetFolderResponseMessage>
            <m:GetFolderResponseMessage ResponseClass="Success"><m:ResponseCode>NoError</m:ResponseCode><m:Folders><t:ContactsFolder><t:FolderId Id="CON"/><t:DisplayName>Contactos</t:DisplayName></t:ContactsFolder></m:Folders></m:GetFolderResponseMessage>
            <m:GetFolderResponseMessage ResponseClass="Error"><m:MessageText>No existe</m:MessageText><m:ResponseCode>ErrorFolderNotFound</m:ResponseCode></m:GetFolderResponseMessage>
            </m:ResponseMessages></m:GetFolderResponse>"#
        )));
    }
    if req_body.contains("<m:FindFolder") && req_body.contains(r#"Id="CAL""#) {
        let hidden = r#"<t:ExtendedProperty><t:ExtendedFieldURI PropertyTag="0x10f4" PropertyType="Boolean"/><t:Value>true</t:Value></t:ExtendedProperty>"#;
        return Some(soap(&format!(
            r#"<m:FindFolderResponse {NS}><m:ResponseMessages>
            <m:FindFolderResponseMessage ResponseClass="Success"><m:ResponseCode>NoError</m:ResponseCode><m:RootFolder IncludesLastItemInRange="true"><t:Folders>
              <t:CalendarFolder><t:FolderId Id="CAL2"/><t:ParentFolderId Id="CAL"/><t:FolderClass>IPF.Appointment</t:FolderClass><t:DisplayName>Vacaciones</t:DisplayName></t:CalendarFolder>
              <t:CalendarFolder><t:FolderId Id="HID"/><t:ParentFolderId Id="CAL"/><t:FolderClass>IPF.Appointment</t:FolderClass><t:DisplayName>Oculta</t:DisplayName>{hidden}</t:CalendarFolder>
            </t:Folders></m:RootFolder></m:FindFolderResponseMessage>
            <m:FindFolderResponseMessage ResponseClass="Success"><m:ResponseCode>NoError</m:ResponseCode><m:RootFolder IncludesLastItemInRange="true"><t:Folders>
              <t:ContactsFolder><t:FolderId Id="RC"/><t:ParentFolderId Id="CON"/><t:FolderClass>IPF.Contact.RecipientCache</t:FolderClass><t:DisplayName>Recipient Cache</t:DisplayName></t:ContactsFolder>
              <t:ContactsFolder><t:FolderId Id="CON2"/><t:ParentFolderId Id="CON"/><t:FolderClass>IPF.Contact</t:FolderClass><t:DisplayName>Clientes</t:DisplayName></t:ContactsFolder>
            </t:Folders></m:RootFolder></m:FindFolderResponseMessage>
            </m:ResponseMessages></m:FindFolderResponse>"#
        )));
    }
    if req_body.contains("<m:CalendarView") {
        return Some(ok(
            "FindItem",
            r#"<m:RootFolder TotalItemsInView="2" IncludesLastItemInRange="true"><t:Items>
            <t:CalendarItem><t:ItemId Id="EV1" ChangeKey="K1"/><t:Subject>Comité de dirección</t:Subject><t:ReminderIsSet>true</t:ReminderIsSet><t:ReminderMinutesBeforeStart>15</t:ReminderMinutesBeforeStart>
              <t:Start>2026-12-16T09:00:00Z</t:Start><t:End>2026-12-16T10:30:00Z</t:End><t:IsAllDayEvent>false</t:IsAllDayEvent><t:LegacyFreeBusyStatus>Busy</t:LegacyFreeBusyStatus>
              <t:Location>Sala 3</t:Location><t:IsMeeting>true</t:IsMeeting><t:IsCancelled>false</t:IsCancelled><t:IsRecurring>false</t:IsRecurring><t:CalendarItemType>Single</t:CalendarItemType>
              <t:MyResponseType>Tentative</t:MyResponseType><t:Organizer><t:Mailbox><t:Name>Ana</t:Name><t:EmailAddress>ana@globex.es</t:EmailAddress></t:Mailbox></t:Organizer></t:CalendarItem>
            <t:CalendarItem><t:ItemId Id="EV2" ChangeKey="K2"/><t:Subject>Festivo</t:Subject><t:ReminderIsSet>false</t:ReminderIsSet>
              <t:Start>2026-12-24T23:00:00Z</t:Start><t:End>2026-12-25T23:00:00Z</t:End><t:IsAllDayEvent>true</t:IsAllDayEvent><t:LegacyFreeBusyStatus>OOF</t:LegacyFreeBusyStatus>
              <t:IsMeeting>false</t:IsMeeting><t:CalendarItemType>Occurrence</t:CalendarItemType><t:MyResponseType>Organizer</t:MyResponseType></t:CalendarItem>
            </t:Items></m:RootFolder>"#,
        ));
    }
    if req_body.contains("<m:CreateItem") {
        return Some(ok("CreateItem", r#"<m:Items><t:CalendarItem><t:ItemId Id="NEW1" ChangeKey="N1"/></t:CalendarItem></m:Items>"#));
    }
    None
}

fn respond_to(req_body: &str) -> String {
    REQS.lock().unwrap().push(req_body.to_string());
    if let Some(r) = respond_pim(req_body) {
        return r;
    }
    if req_body.contains("<m:GetFolder>") {
        let ids = ["ROOT", "INBOX", "SENT", "DRAFTS", "DELETED", "JUNK", "OUTBOX"];
        let msgs: String = ids
            .iter()
            .map(|i| format!(r#"<m:GetFolderResponseMessage ResponseClass="Success"><m:ResponseCode>NoError</m:ResponseCode><m:Folders><t:Folder><t:FolderId Id="{i}"/></t:Folder></m:Folders></m:GetFolderResponseMessage>"#))
            .collect();
        return soap(&format!(r#"<m:GetFolderResponse {NS}><m:ResponseMessages>{msgs}</m:ResponseMessages></m:GetFolderResponse>"#));
    }
    if req_body.contains("<m:FindFolder") {
        return soap(&format!(
            r#"<m:FindFolderResponse {NS}><m:ResponseMessages><m:FindFolderResponseMessage ResponseClass="Success"><m:ResponseCode>NoError</m:ResponseCode>
            <m:RootFolder TotalItemsInView="4" IncludesLastItemInRange="true"><t:Folders>
            <t:Folder><t:FolderId Id="INBOX"/><t:ParentFolderId Id="ROOT"/><t:FolderClass>IPF.Note</t:FolderClass><t:DisplayName>Bandeja de entrada</t:DisplayName><t:TotalCount>2</t:TotalCount><t:ChildFolderCount>1</t:ChildFolderCount><t:UnreadCount>1</t:UnreadCount></t:Folder>
            <t:Folder><t:FolderId Id="SUB"/><t:ParentFolderId Id="INBOX"/><t:FolderClass>IPF.Note</t:FolderClass><t:DisplayName>Proyectos</t:DisplayName><t:TotalCount>0</t:TotalCount><t:ChildFolderCount>0</t:ChildFolderCount><t:UnreadCount>0</t:UnreadCount></t:Folder>
            <t:Folder><t:FolderId Id="ARCH"/><t:ParentFolderId Id="ROOT"/><t:FolderClass>IPF.Note</t:FolderClass><t:DisplayName>Archivo</t:DisplayName><t:TotalCount>0</t:TotalCount><t:ChildFolderCount>0</t:ChildFolderCount><t:UnreadCount>0</t:UnreadCount></t:Folder>
            <t:CalendarFolder><t:FolderId Id="CAL"/><t:ParentFolderId Id="ROOT"/><t:FolderClass>IPF.Appointment</t:FolderClass><t:DisplayName>Calendario</t:DisplayName></t:CalendarFolder>
            </t:Folders></m:RootFolder></m:FindFolderResponseMessage></m:ResponseMessages></m:FindFolderResponse>"#
        ));
    }
    if req_body.contains("<m:FindItem") {
        return soap(&format!(
            r#"<m:FindItemResponse {NS}><m:ResponseMessages><m:FindItemResponseMessage ResponseClass="Success"><m:ResponseCode>NoError</m:ResponseCode>
            <m:RootFolder IndexedPagingOffset="2" TotalItemsInView="2" IncludesLastItemInRange="true"><t:Items>
            <t:Message><t:ItemId Id="M1" ChangeKey="C1"/><t:DateTimeReceived>2026-12-12T10:00:00Z</t:DateTimeReceived><t:IsRead>false</t:IsRead></t:Message>
            <t:Message><t:ItemId Id="M2" ChangeKey="C2"/><t:DateTimeReceived>2026-12-11T10:00:00Z</t:DateTimeReceived><t:IsRead>true</t:IsRead></t:Message>
            </t:Items></m:RootFolder></m:FindItemResponseMessage></m:ResponseMessages></m:FindItemResponse>"#
        ));
    }
    if req_body.contains("<m:GetItem>") {
        let items: String = ["M1", "M2"]
            .iter()
            .filter(|id| req_body.contains(&format!("Id=\"{id}\"")))
            .map(|id| format!(
                r#"<m:GetItemResponseMessage ResponseClass="Success"><m:ResponseCode>NoError</m:ResponseCode><m:Items><t:Message><t:ItemId Id="{id}" ChangeKey="C"/><t:ParentFolderId Id="INBOX"/><t:Subject>Asunto {id}</t:Subject><t:Body BodyType="HTML">&lt;p&gt;Cuerpo {id}&lt;/p&gt;</t:Body><t:DateTimeReceived>2026-12-12T10:00:00Z</t:DateTimeReceived><t:IsRead>false</t:IsRead><t:From><t:Mailbox><t:Name>Luis</t:Name><t:EmailAddress>luis@globex.es</t:EmailAddress></t:Mailbox></t:From></t:Message></m:Items></m:GetItemResponseMessage>"#
            ))
            .collect();
        return soap(&format!(r#"<m:GetItemResponse {NS}><m:ResponseMessages>{items}</m:ResponseMessages></m:GetItemResponse>"#));
    }
    if req_body.contains("<m:SendItem") {
        return ok("SendItem", "");
    }
    if req_body.contains("<m:Subscribe>") {
        return ok("Subscribe", "<m:SubscriptionId>SUB1</m:SubscriptionId><m:Watermark>W</m:Watermark>");
    }
    if req_body.contains("<m:UpdateItem") {
        return soap(&format!(r#"<m:UpdateItemResponse {NS}><m:ResponseMessages><m:UpdateItemResponseMessage ResponseClass="Success"><m:ResponseCode>NoError</m:ResponseCode></m:UpdateItemResponseMessage></m:ResponseMessages></m:UpdateItemResponse>"#));
    }
    soap(r#"<s:Fault><faultcode>a:ErrorInvalidRequest</faultcode><faultstring>operación no simulada</faultstring></s:Fault>"#)
}

async fn read_request(s: &mut TcpStream) -> Option<(String, String)> {
    let mut buf = vec![];
    let mut tmp = [0u8; 4096];
    loop {
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            let head = String::from_utf8_lossy(&buf[..pos]).to_string();
            let len: usize = head
                .lines()
                .find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse().unwrap_or(0)))
                .unwrap_or(0);
            while buf.len() < pos + 4 + len {
                let n = s.read(&mut tmp).await.ok()?;
                if n == 0 {
                    return None;
                }
                buf.extend(&tmp[..n]);
            }
            let body = String::from_utf8_lossy(&buf[pos + 4..pos + 4 + len]).to_string();
            return Some((head, body));
        }
        let n = s.read(&mut tmp).await.ok()?;
        if n == 0 {
            return None;
        }
        buf.extend(&tmp[..n]);
    }
}

async fn reply(s: &mut TcpStream, status: &str, headers: &str, body: &str) {
    let r = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/xml; charset=utf-8\r\n{headers}Content-Length: {}\r\n\r\n{body}",
        body.len()
    );
    let _ = s.write_all(r.as_bytes()).await;
}

/// Respuesta normal o, para GetStreamingEvents, una respuesta troceada que Exchange mantiene abierta:
/// un aviso partido en dos trozos y, después, el cierre de la conexión.
async fn answer(s: &mut TcpStream, body: &str) {
    if !body.contains("<m:GetStreamingEvents>") {
        return reply(s, "200 OK", "", &respond_to(body)).await;
    }
    REQS.lock().unwrap().push(body.to_string());
    let ev = soap(&format!(
        r#"<m:GetStreamingEventsResponse {NS}><m:ResponseMessages><m:GetStreamingEventsResponseMessage ResponseClass="Success"><m:ResponseCode>NoError</m:ResponseCode><m:Notifications><m:Notification><t:SubscriptionId>SUB1</t:SubscriptionId><t:NewMailEvent><t:TimeStamp>2026-12-15T10:00:00Z</t:TimeStamp><t:ItemId Id="M9"/><t:ParentFolderId Id="INBOX"/></t:NewMailEvent></m:Notification></m:Notifications></m:GetStreamingEventsResponseMessage></m:ResponseMessages></m:GetStreamingEventsResponse>"#
    ));
    let closed = soap(&format!(
        r#"<m:GetStreamingEventsResponse {NS}><m:ResponseMessages><m:GetStreamingEventsResponseMessage ResponseClass="Success"><m:ResponseCode>NoError</m:ResponseCode><m:ConnectionStatus>Closed</m:ConnectionStatus></m:GetStreamingEventsResponseMessage></m:ResponseMessages></m:GetStreamingEventsResponse>"#
    ));
    let chunk = |d: &str| format!("{:x}\r\n{d}\r\n", d.len());
    let (a, b) = ev.split_at(150);
    let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/xml; charset=utf-8\r\nTransfer-Encoding: chunked\r\n\r\n").await;
    for part in [a, b] {
        let _ = s.write_all(chunk(part).as_bytes()).await;
        let _ = s.flush().await;
        tokio::time::sleep(std::time::Duration::from_millis(60)).await;
    }
    let _ = s.write_all(chunk(&closed).as_bytes()).await;
    let _ = s.write_all(b"0\r\n\r\n").await;
}

async fn serve(listener: TcpListener, connections: Arc<AtomicUsize>, handshakes: Arc<AtomicUsize>) {
    loop {
        let Ok((mut s, _)) = listener.accept().await else { return };
        connections.fetch_add(1, Ordering::SeqCst);
        let hs = handshakes.clone();
        tokio::spawn(async move {
            let mut authed = false;
            while let Some((head, body)) = read_request(&mut s).await {
                let auth = head
                    .lines()
                    .find_map(|l| l.strip_prefix("authorization: ").or_else(|| l.strip_prefix("Authorization: ")))
                    .map(|v| v.to_string());
                // Como IIS: un POST sin Content-Length se rechaza con 411
                if !head.to_ascii_lowercase().contains("\r\ncontent-length:") {
                    reply(&mut s, "411 Length Required", "", "").await;
                    continue;
                }
                if authed {
                    answer(&mut s, &body).await;
                    continue;
                }
                match auth.as_deref().and_then(|a| a.strip_prefix("NTLM ")) {
                    None => reply(&mut s, "401 Unauthorized", "WWW-Authenticate: Negotiate\r\nWWW-Authenticate: NTLM\r\n", "").await,
                    Some(tok) => {
                        let msg = B64.decode(tok).unwrap();
                        let kind = u32::from_le_bytes(msg[8..12].try_into().unwrap());
                        if kind == 1 {
                            let mut ch = b"NTLMSSP\0".to_vec();
                            ch.extend(2u32.to_le_bytes());
                            ch.extend([0u8; 8]);
                            ch.extend(0xE2898215u32.to_le_bytes());
                            ch.extend(CHALLENGE);
                            ch.extend([0u8; 16]);
                            let h = format!("WWW-Authenticate: NTLM {}\r\n", B64.encode(ch));
                            reply(&mut s, "401 Unauthorized", &h, "").await;
                        } else if ntlm::verify(&msg, &CHALLENGE, "secreto") {
                            authed = true;
                            hs.fetch_add(1, Ordering::SeqCst);
                            answer(&mut s, &body).await;
                        } else {
                            reply(&mut s, "401 Unauthorized", "WWW-Authenticate: NTLM\r\n", "").await;
                        }
                    }
                }
            }
        });
    }
}

fn account(url: &str) -> AccountConfig {
    AccountConfig {
        id: "t".into(),
        kind: "ews".into(),
        email: "pedro@globex.es".into(),
        display_name: String::new(),
        username: "GLOBEX\\pedro".into(),
        server: String::new(),
        ews_url: url.into(),
        auth_type: "NTLM".into(),
        verify_ssl: true,
        client_id: String::new(),
        tenant: String::new(),
        cache_months: 12,
        owner: String::new(),
        owner_email: String::new(),
        in_host: String::new(), in_port: 0, in_security: String::new(), smtp_host: String::new(), smtp_port: 0, smtp_security: String::new(),
    }
}

#[tokio::test]
async fn ews_ntlm_end_to_end() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://127.0.0.1:{}/EWS/Exchange.asmx", listener.local_addr().unwrap().port());
    let connections = Arc::new(AtomicUsize::new(0));
    let handshakes = Arc::new(AtomicUsize::new(0));
    tokio::spawn(serve(listener, connections.clone(), handshakes.clone()));

    let c = EwsClient::new(account(&url), "secreto".into()).unwrap();
    c.connect().await.unwrap();
    assert_eq!(c.well_known("inbox").as_deref(), Some("INBOX"));

    let folders = c.list_folders().await.unwrap();
    assert_eq!(folders.len(), 3, "el calendario se excluye");
    let inbox = folders.iter().find(|f| f.id == "INBOX").unwrap();
    assert_eq!(inbox.kind, "inbox");
    assert_eq!(inbox.parent_id, None, "hijo de la raíz -> nivel superior");
    assert_eq!(folders.iter().find(|f| f.id == "SUB").unwrap().parent_id.as_deref(), Some("INBOX"));
    assert_eq!(folders.iter().find(|f| f.id == "ARCH").unwrap().kind, "archive");

    let states = c.list_states("INBOX", Some(1_700_000_000)).await.unwrap();
    assert_eq!(states.len(), 2);
    let items = c.get_items(&["M1".into(), "M2".into()], "INBOX").await.unwrap();
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].body_html, "<p>Cuerpo M1</p>");
    c.set_read(&["M1".into()], true).await.unwrap();

    // NTLM autentica la conexión: un único handshake para todas las peticiones
    assert_eq!(handshakes.load(Ordering::SeqCst), 1, "se reutiliza la conexión autenticada");
    assert_eq!(connections.load(Ordering::SeqCst), 1);

    // Contraseña incorrecta
    let bad = EwsClient::new(account(&url), "mala".into()).unwrap();
    let err = bad.connect().await.unwrap_err().to_string();
    assert!(err.contains("contraseña"), "{err}");

    // Básica contra un servidor que solo ofrece Windows (NTLM/Negotiate), como EWS por defecto
    let mut acc = account(&url);
    acc.auth_type = "Basic".into();
    let basic = EwsClient::new(acc, "secreto".into()).unwrap();
    let err = basic.connect().await.unwrap_err().to_string();
    assert!(err.contains("no acepta autenticación básica"), "{err}");
}

#[tokio::test]
async fn ews_calendar_contacts_tasks() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://127.0.0.1:{}/EWS/Exchange.asmx", listener.local_addr().unwrap().port());
    tokio::spawn(serve(listener, Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0))));
    let c = EwsClient::new(account(&url), "secreto".into()).unwrap();

    // Carpetas: predeterminadas + subcarpetas; se omiten las ocultas, las de sistema y la de tareas inexistente
    let folders = c.pim_folders().await.unwrap();
    let ids: Vec<&str> = folders.iter().map(|f| f.id.as_str()).collect();
    assert_eq!(ids, ["CAL", "CON", "CAL2", "CON2"]);
    assert!(folders[0].is_default && folders[0].kind == "calendar");
    assert_eq!(folders[2].parent_id.as_deref(), Some("CAL"));
    assert_eq!(folders[3].kind, "contacts");

    // Vista de calendario
    let start = crate::backends::ews::xml::parse_ts("2026-12-14T00:00:00Z");
    let evs = c.calendar_view("CAL", start, start + 14 * 86_400).await.unwrap();
    assert_eq!(evs.len(), 2);
    let e1 = &evs[0];
    assert_eq!(e1.subject, "Comité de dirección");
    assert_eq!(e1.end - e1.start, 5400);
    assert_eq!(e1.reminder, Some(15));
    assert_eq!(e1.my_response, "tentative");
    assert_eq!(e1.organizer.email, "ana@globex.es");
    assert!(!e1.has_details, "la vista de calendario no trae cuerpo ni asistentes");
    let e2 = &evs[1];
    assert!(e2.all_day && e2.is_recurring);
    assert_eq!(e2.show_as, "oof");
    assert_eq!(e2.end - e2.start, 86_400, "un día completo");

    // Crear una reunión: zona horaria de Windows en la cabecera y hora local de pared
    let input = crate::models::EventInput {
        id: None,
        calendar_id: "CAL".into(),
        subject: "Revisión <Q1> & cierre".into(),
        location: "Sala 2".into(),
        start_local: "2026-12-17T10:00:00".into(),
        end_local: "2026-12-17T11:00:00".into(),
        start: 0,
        end: 3600,
        all_day: false,
        tz: "Europe/Madrid".into(),
        required: vec!["luis@globex.es".into()],
        optional: vec![],
        body_html: "<p>Orden del día</p>".into(),
        show_as: "busy".into(),
        reminder: Some(15),
        is_organizer: true,
        private: true,
        recurrence: Some(crate::models::RecurrenceInput {
            freq: "weekly".into(),
            interval: 1,
            start_date: "2026-12-17".into(),
            until: String::new(),
            count: 5,
        }),
        teams: false,
    };
    assert_eq!(c.save_event(&input).await.unwrap(), "NEW1");
    let sent = REQS.lock().unwrap().iter().rev().find(|b| b.contains("<m:CreateItem")).cloned().unwrap();
    assert!(sent.contains(r#"<t:TimeZoneDefinition Id="Romance Standard Time"/>"#), "{sent}");
    assert!(sent.contains("<t:Start>2026-12-17T10:00:00</t:Start>"));
    assert!(sent.contains(r#"SendMeetingInvitations="SendToAllAndSaveCopy""#));
    assert!(sent.contains("Revisión &lt;Q1&gt; &amp; cierre"));
    assert!(sent.contains("<t:EmailAddress>luis@globex.es</t:EmailAddress>"));
    // Orden del esquema: Subject, Body, Reminder*, Start, End, IsAllDayEvent, LegacyFreeBusyStatus, Location, RequiredAttendees
    let pos = |t: &str| sent.find(t).unwrap_or_else(|| panic!("falta {t}"));
    let order = ["<t:Subject>", "<t:Sensitivity>Private", "<t:Body", "<t:ReminderIsSet>", "<t:ReminderMinutesBeforeStart>", "<t:Start>", "<t:End>",
        "<t:IsAllDayEvent>", "<t:LegacyFreeBusyStatus>", "<t:Location>", "<t:RequiredAttendees>", "<t:Recurrence>"];
    // 17/12/2026 es jueves: cada semana ese día, 5 veces
    assert!(sent.contains("<t:DaysOfWeek>Thursday</t:DaysOfWeek>") && sent.contains("<t:NumberOfOccurrences>5</t:NumberOfOccurrences>"), "{sent}");
    assert!(order.windows(2).all(|w| pos(w[0]) < pos(w[1])), "orden de elementos incorrecto: {sent}");
}

#[tokio::test]
async fn ews_streaming_notifications() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://127.0.0.1:{}/EWS/Exchange.asmx", listener.local_addr().unwrap().port());
    tokio::spawn(serve(listener, Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0))));
    let c = EwsClient::new(account(&url), "secreto".into()).unwrap();

    let sub = c.subscribe_push(&[]).await.unwrap();
    assert_eq!(sub, "SUB1");
    let req = REQS.lock().unwrap().iter().rev().find(|b| b.contains("<m:Subscribe>")).cloned().unwrap();
    assert!(req.contains(r#"SubscribeToAllFolders="true""#) && req.contains("NewMailEvent"), "{req}");

    let mut got = vec![];
    let end = c.stream_push(&sub, 10, |ev| got.push(ev)).await.unwrap();
    assert_eq!(end, super::StreamEnd::Closed);
    assert_eq!(got.len(), 1, "el aviso partido en dos trozos llega una vez");
    assert!(got[0].new_mail && got[0].folders.contains("INBOX"));
    let req = REQS.lock().unwrap().iter().rev().find(|b| b.contains("<m:GetStreamingEvents>")).cloned().unwrap();
    assert!(req.contains("<t:SubscriptionId>SUB1</t:SubscriptionId>") && req.contains("<m:ConnectionTimeout>10</m:ConnectionTimeout>"));
}
#[tokio::test]
async fn ews_scheduled_send() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://127.0.0.1:{}/EWS/Exchange.asmx", listener.local_addr().unwrap().port());
    tokio::spawn(serve(listener, Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0))));
    let c = EwsClient::new(account(&url), "secreto".into()).unwrap();
    let at = chrono::Utc::now().timestamp() + 86_400;
    let mut m = crate::models::OutgoingMessage {
        subject: "Programado nuevo XYZ".into(),
        body_html: "<p>hola</p>".into(),
        to: vec!["ana@globex.es".into()],
        cc: vec![],
        bcc: vec![],
        attachments: vec![],
        importance: "normal".into(),
        mode: "new".into(),
        reference_id: None,
        send_at: Some(at),
    };
    c.send(&m, &[]).await.unwrap();
    let reqs = REQS.lock().unwrap().clone();
    let create = reqs.iter().find(|r| r.contains("Programado nuevo XYZ")).expect("CreateItem");
    assert!(create.contains("SendAndSaveCopy") && create.contains(r#"PropertyTag="0x3FEF""#));
    let i_imp = create.find("<t:Importance>").unwrap();
    let i_ext = create.find("<t:ExtendedProperty>").unwrap();
    let i_to = create.find("<t:ToRecipients>").unwrap();
    assert!(i_imp < i_ext && i_ext < i_to, "orden del esquema de EWS");

    // Respuesta programada: borrador, UpdateItem con la hora y SendItem (ReplyToItem no admite la propiedad)
    m.subject = "Programado respuesta XYZ".into();
    m.mode = "reply".into();
    m.reference_id = Some("M1".into());
    let _ = c.send(&m, &[]).await;
    let reqs = REQS.lock().unwrap().clone();
    let pos = reqs.iter().position(|r| r.contains("Programado respuesta XYZ")).expect("ReplyToItem");
    assert!(reqs[pos].contains(r#"MessageDisposition="SaveOnly""#) && !reqs[pos].contains("0x3FEF"));
    assert!(reqs[pos..].iter().any(|r| r.contains("<m:UpdateItem") && r.contains("0x3FEF")), "UpdateItem con la hora");
    assert!(reqs[pos..].iter().any(|r| r.contains("<m:SendItem")));
}
