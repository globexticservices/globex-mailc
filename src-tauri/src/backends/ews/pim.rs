//! Calendario, contactos y tareas mediante EWS.
use std::collections::{HashMap, HashSet};

use anyhow::{anyhow, Result};
use roxmltree::Node;

use super::xml::*;
use super::EwsClient;
use crate::models::{Attendee, CalEvent, Contact, EventInput, PimFolder, TaskItem};
use crate::tz;

const CAL_PROPS: &str = concat!(
    r#"<t:FieldURI FieldURI="item:Subject"/><t:FieldURI FieldURI="item:ParentFolderId"/>"#,
    r#"<t:FieldURI FieldURI="item:ReminderIsSet"/><t:FieldURI FieldURI="item:ReminderMinutesBeforeStart"/>"#,
    r#"<t:FieldURI FieldURI="calendar:Start"/><t:FieldURI FieldURI="calendar:End"/>"#,
    r#"<t:FieldURI FieldURI="calendar:IsAllDayEvent"/><t:FieldURI FieldURI="calendar:LegacyFreeBusyStatus"/>"#,
    r#"<t:FieldURI FieldURI="calendar:Location"/><t:FieldURI FieldURI="calendar:IsMeeting"/>"#,
    r#"<t:FieldURI FieldURI="calendar:IsCancelled"/><t:FieldURI FieldURI="calendar:IsRecurring"/>"#,
    r#"<t:FieldURI FieldURI="calendar:CalendarItemType"/><t:FieldURI FieldURI="calendar:MyResponseType"/>"#,
    r#"<t:FieldURI FieldURI="calendar:Organizer"/><t:FieldURI FieldURI="item:Sensitivity"/>"#
);

/// Repetición en el formato de EWS (va después de los asistentes en el CalendarItem).
fn ews_recurrence(r: &crate::models::RecurrenceInput) -> String {
    use chrono::Datelike;
    let Ok(d) = chrono::NaiveDate::parse_from_str(&r.start_date, "%Y-%m-%d") else { return String::new() };
    let full = |w: chrono::Weekday| match w {
        chrono::Weekday::Mon => "Monday",
        chrono::Weekday::Tue => "Tuesday",
        chrono::Weekday::Wed => "Wednesday",
        chrono::Weekday::Thu => "Thursday",
        chrono::Weekday::Fri => "Friday",
        chrono::Weekday::Sat => "Saturday",
        chrono::Weekday::Sun => "Sunday",
    };
    const MONTHS: [&str; 12] =
        ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    let i = r.interval.max(1);
    let pattern = match r.freq.as_str() {
        "daily" => format!("<t:DailyRecurrence><t:Interval>{i}</t:Interval></t:DailyRecurrence>"),
        "weekdays" => "<t:WeeklyRecurrence><t:Interval>1</t:Interval><t:DaysOfWeek>Monday Tuesday Wednesday Thursday Friday</t:DaysOfWeek></t:WeeklyRecurrence>".into(),
        "weekly" => format!("<t:WeeklyRecurrence><t:Interval>{i}</t:Interval><t:DaysOfWeek>{}</t:DaysOfWeek></t:WeeklyRecurrence>", full(d.weekday())),
        "monthly" => format!("<t:AbsoluteMonthlyRecurrence><t:Interval>{i}</t:Interval><t:DayOfMonth>{}</t:DayOfMonth></t:AbsoluteMonthlyRecurrence>", d.day()),
        "yearly" => format!(
            "<t:AbsoluteYearlyRecurrence><t:DayOfMonth>{}</t:DayOfMonth><t:Month>{}</t:Month></t:AbsoluteYearlyRecurrence>",
            d.day(),
            MONTHS[d.month0() as usize]
        ),
        _ => return String::new(),
    };
    let sd = &r.start_date;
    let range = if r.count > 0 {
        format!("<t:NumberedRecurrence><t:StartDate>{sd}</t:StartDate><t:NumberOfOccurrences>{}</t:NumberOfOccurrences></t:NumberedRecurrence>", r.count)
    } else if !r.until.is_empty() {
        format!("<t:EndDateRecurrence><t:StartDate>{sd}</t:StartDate><t:EndDate>{}</t:EndDate></t:EndDateRecurrence>", esc(&r.until))
    } else {
        format!("<t:NoEndRecurrence><t:StartDate>{sd}</t:StartDate></t:NoEndRecurrence>")
    };
    format!("<t:Recurrence>{pattern}{range}</t:Recurrence>")
}

/// Zona horaria UTC para GetUserAvailability (las horas van y vuelven en UTC).
const UTC_TZ: &str = "<t:TimeZone><t:Bias>0</t:Bias><t:StandardTime><t:Bias>0</t:Bias><t:Time>00:00:00</t:Time><t:DayOrder>1</t:DayOrder><t:Month>1</t:Month><t:DayOfWeek>Sunday</t:DayOfWeek></t:StandardTime><t:DaylightTime><t:Bias>0</t:Bias><t:Time>00:00:00</t:Time><t:DayOrder>1</t:DayOrder><t:Month>1</t:Month><t:DayOfWeek>Sunday</t:DayOfWeek></t:DaylightTime></t:TimeZone>";

/// PidTagAttributeHidden: carpetas ocultas del sistema.
const HIDDEN: &str = r#"<t:ExtendedFieldURI PropertyTag="0x10F4" PropertyType="Boolean"/>"#;

// ---------------------------------------------------------------------- análisis
fn response(s: &str) -> String {
    match s {
        "Organizer" => "organizer",
        "Accept" => "accepted",
        "Tentative" => "tentative",
        "Decline" => "declined",
        _ => "none",
    }
    .into()
}

fn show_as(s: &str) -> String {
    match s {
        "Free" => "free",
        "Tentative" => "tentative",
        "OOF" => "oof",
        "WorkingElsewhere" => "elsewhere",
        _ => "busy",
    }
    .into()
}

fn show_as_ews(s: &str) -> &'static str {
    match s {
        "free" => "Free",
        "tentative" => "Tentative",
        "oof" => "OOF",
        "elsewhere" => "WorkingElsewhere",
        _ => "Busy",
    }
}

fn body_of(n: Node) -> Option<String> {
    let b = child(n, "Body")?;
    let t = b.text().unwrap_or("").to_string();
    Some(if b.attribute("BodyType").unwrap_or("HTML") == "HTML" { t } else { crate::html::text_to_html(&t) })
}

pub(super) fn cal_item(n: Node, calendar: &str) -> CalEvent {
    let (id, changekey) = item_id(n);
    let all_day = text(n, "IsAllDayEvent") == "true";
    let mut start = parse_ts(&text(n, "Start"));
    let mut end = parse_ts(&text(n, "End"));
    if all_day {
        start = tz::all_day(start);
        end = tz::all_day(end);
        if end <= start {
            end = start + 86_400;
        }
    }
    let mut attendees = vec![];
    for (tag, kind) in [("RequiredAttendees", "required"), ("OptionalAttendees", "optional"), ("Resources", "resource")] {
        if let Some(list) = child(n, tag) {
            for a in children(list, "Attendee") {
                let m = mailbox(Some(a));
                attendees.push(Attendee { name: m.name, email: m.email, kind: kind.into(), response: response(&text(a, "ResponseType")) });
            }
        }
    }
    let body = body_of(n);
    let item_type = text(n, "CalendarItemType");
    let folder = child(n, "ParentFolderId").and_then(|p| p.attribute("Id")).unwrap_or(calendar);
    CalEvent {
        id,
        changekey,
        calendar_id: if calendar.is_empty() { folder.to_string() } else { calendar.to_string() },
        subject: text(n, "Subject"),
        location: text(n, "Location"),
        start,
        end,
        all_day,
        organizer: mailbox(child(n, "Organizer")),
        attendees,
        online_url: body.as_deref().map(crate::html::meeting_link).unwrap_or_default(),
        has_details: body.is_some(),
        body_html: body.unwrap_or_default(),
        show_as: show_as(&text(n, "LegacyFreeBusyStatus")),
        my_response: response(&text(n, "MyResponseType")),
        is_meeting: text(n, "IsMeeting") == "true",
        is_recurring: text(n, "IsRecurring") == "true" || item_type == "Occurrence" || item_type == "Exception",
        is_cancelled: text(n, "IsCancelled") == "true",
        reminder: if text(n, "ReminderIsSet") == "true" { text(n, "ReminderMinutesBeforeStart").parse().ok() } else { None },
        private: matches!(text(n, "Sensitivity").as_str(), "Private" | "Confidential"),
    }
}

fn entries<'a, 'i>(n: Node<'a, 'i>, tag: &str) -> Vec<(String, Node<'a, 'i>)> {
    match child(n, tag) {
        Some(list) => children(list, "Entry").map(|e| (e.attribute("Key").unwrap_or("").to_string(), e)).collect(),
        None => vec![],
    }
}

fn date_of(ts_text: &str) -> String {
    if ts_text.is_empty() {
        return String::new();
    }
    tz::date_only(parse_ts(ts_text)).format("%Y-%m-%d").to_string()
}

pub(super) fn contact(n: Node, folder: &str) -> Contact {
    let (id, changekey) = item_id(n);
    let mut emails: Vec<(String, String)> = entries(n, "EmailAddresses")
        .into_iter()
        .map(|(k, e)| {
            let v = e.text().unwrap_or("").trim();
            let v = if v.len() > 5 && v[..5].eq_ignore_ascii_case("smtp:") { &v[5..] } else { v };
            (k, v.to_string())
        })
        .filter(|(_, v)| v.contains('@'))
        .collect();
    emails.sort();
    let phone = |key: &str| {
        entries(n, "PhoneNumbers").into_iter().find(|(k, _)| k == key).and_then(|(_, e)| e.text().map(|s| s.trim().to_string())).unwrap_or_default()
    };
    let addrs = entries(n, "PhysicalAddresses");
    let addr = ["Business", "Home", "Other"].iter().find_map(|k| addrs.iter().find(|(key, _)| key == k).map(|(_, e)| *e));
    let a = |tag: &str| addr.map(|e| text(e, tag)).unwrap_or_default();
    let mut display = text(n, "DisplayName");
    if display.is_empty() {
        display = text(n, "FileAs");
    }
    Contact {
        id,
        changekey,
        folder_id: folder.to_string(),
        display_name: display,
        given_name: text(n, "GivenName"),
        surname: text(n, "Surname"),
        company: text(n, "CompanyName"),
        job_title: text(n, "JobTitle"),
        department: text(n, "Department"),
        emails: emails.into_iter().map(|(_, v)| v).collect(),
        business_phone: phone("BusinessPhone"),
        mobile_phone: phone("MobilePhone"),
        home_phone: phone("HomePhone"),
        street: a("Street"),
        city: a("City"),
        state: a("State"),
        postal_code: a("PostalCode"),
        country: a("CountryOrRegion"),
        notes: child(n, "Body").and_then(|b| b.text()).unwrap_or("").trim().to_string(),
        birthday: date_of(&text(n, "Birthday")),
    }
}

fn status_of(s: &str) -> String {
    match s {
        "InProgress" => "in_progress",
        "Completed" => "completed",
        "WaitingOnOthers" => "waiting",
        "Deferred" => "deferred",
        _ => "not_started",
    }
    .into()
}

fn status_ews(s: &str) -> &'static str {
    match s {
        "in_progress" => "InProgress",
        "completed" => "Completed",
        "waiting" => "WaitingOnOthers",
        "deferred" => "Deferred",
        _ => "NotStarted",
    }
}

fn importance_ews(s: &str) -> &'static str {
    match s {
        "high" => "High",
        "low" => "Low",
        _ => "Normal",
    }
}

pub(super) fn task(n: Node, list: &str) -> TaskItem {
    let (id, changekey) = item_id(n);
    let status = status_of(&text(n, "Status"));
    TaskItem {
        id,
        changekey,
        list_id: list.to_string(),
        subject: text(n, "Subject"),
        notes: child(n, "Body").and_then(|b| b.text()).unwrap_or("").trim().to_string(),
        due: date_of(&text(n, "DueDate")),
        completed: if status == "completed" { parse_ts(&text(n, "CompleteDate")).max(1) } else { 0 },
        status,
        importance: text(n, "Importance").to_lowercase(),
        created: parse_ts(&text(n, "DateTimeCreated")),
    }
}

/// Fecha "YYYY-MM-DD" como instante EWS (mediodía UTC: el mismo día en cualquier zona de ±12 h).
fn ews_date(d: &str) -> Option<String> {
    tz::parse_date(d).map(|d| format!("{}T12:00:00Z", d.format("%Y-%m-%d")))
}

fn opt(tag: &str, v: &str) -> String {
    if v.trim().is_empty() { String::new() } else { format!("<t:{tag}>{}</t:{tag}>", esc(v.trim())) }
}

fn attendees_xml(tag: &str, list: &[String]) -> String {
    if list.is_empty() {
        return String::new();
    }
    let inner: String = list
        .iter()
        .map(|a| format!("<t:Attendee><t:Mailbox><t:EmailAddress>{}</t:EmailAddress></t:Mailbox></t:Attendee>", esc(a)))
        .collect();
    format!("<t:{tag}>{inner}</t:{tag}>")
}

/// Cambios de UpdateItem.
struct Changes {
    kind: &'static str,
    out: String,
}

impl Changes {
    fn new(kind: &'static str) -> Self {
        Self { kind, out: String::new() }
    }
    fn set(&mut self, uri: &str, inner: &str) {
        self.out.push_str(&format!(
            r#"<t:SetItemField><t:FieldURI FieldURI="{uri}"/><t:{k}>{inner}</t:{k}></t:SetItemField>"#,
            k = self.kind
        ));
    }
    fn del(&mut self, uri: &str) {
        self.out.push_str(&format!(r#"<t:DeleteItemField><t:FieldURI FieldURI="{uri}"/></t:DeleteItemField>"#));
    }
    /// Campo simple: se fija si tiene valor y se borra si está vacío.
    fn text(&mut self, uri: &str, tag: &str, v: &str) {
        if v.trim().is_empty() { self.del(uri) } else { self.set(uri, &format!("<t:{tag}>{}</t:{tag}>", esc(v.trim()))) }
    }
    fn indexed(&mut self, uri: &str, index: &str, inner: Option<String>) {
        match inner {
            Some(inner) => self.out.push_str(&format!(
                r#"<t:SetItemField><t:IndexedFieldURI FieldURI="{uri}" FieldIndex="{index}"/><t:{k}>{inner}</t:{k}></t:SetItemField>"#,
                k = self.kind
            )),
            None => self.out.push_str(&format!(
                r#"<t:DeleteItemField><t:IndexedFieldURI FieldURI="{uri}" FieldIndex="{index}"/></t:DeleteItemField>"#
            )),
        }
    }
}

fn first_item_id(doc: &roxmltree::Document) -> Result<String> {
    let rm = response_messages(doc, true)?;
    rm.first()
        .and_then(|n| find(*n, "ItemId"))
        .and_then(|n| n.attribute("Id"))
        .map(|s| s.to_string())
        .ok_or_else(|| anyhow!("Exchange no devolvió el identificador del elemento"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn first<'a>(doc: &'a roxmltree::Document) -> Node<'a, 'a> {
        doc.descendants().find(|n| is(n, "Contact") || is(n, "Task") || is(n, "CalendarItem")).unwrap()
    }

    #[test]
    fn parse_contact_and_task() {
        let xml = r#"<t:Contact xmlns:t="http://schemas.microsoft.com/exchange/services/2006/types">
          <t:ItemId Id="C1" ChangeKey="K"/><t:Body BodyType="Text">Cliente preferente
</t:Body><t:FileAs>Ruiz, Marta</t:FileAs><t:DisplayName>Marta Ruiz</t:DisplayName><t:GivenName>Marta</t:GivenName>
          <t:CompanyName>ACME</t:CompanyName>
          <t:EmailAddresses><t:Entry Key="EmailAddress2">SMTP:marta@acme.com</t:Entry><t:Entry Key="EmailAddress1">marta.ruiz@globex.es</t:Entry><t:Entry Key="EmailAddress3">/o=ExchangeLabs/cn=x</t:Entry></t:EmailAddresses>
          <t:PhysicalAddresses><t:Entry Key="Home"><t:City>Sevilla</t:City></t:Entry><t:Entry Key="Business"><t:Street>Gran Vía 1</t:Street><t:City>Madrid</t:City><t:PostalCode>28013</t:PostalCode><t:CountryOrRegion>España</t:CountryOrRegion></t:Entry></t:PhysicalAddresses>
          <t:PhoneNumbers><t:Entry Key="MobilePhone">+34 600 000 000</t:Entry><t:Entry Key="BusinessPhone">91 000 00 00</t:Entry></t:PhoneNumbers>
          <t:Birthday>1990-05-12T11:00:00Z</t:Birthday><t:JobTitle>Directora</t:JobTitle><t:Surname>Ruiz</t:Surname></t:Contact>"#;
        let doc = roxmltree::Document::parse(xml).unwrap();
        let c = contact(first(&doc), "CON");
        assert_eq!(c.display_name, "Marta Ruiz");
        assert_eq!(c.emails, ["marta.ruiz@globex.es", "marta@acme.com"], "ordenados, sin SMTP: ni direcciones X.500");
        assert_eq!((c.street.as_str(), c.city.as_str(), c.postal_code.as_str()), ("Gran Vía 1", "Madrid", "28013"));
        assert_eq!(c.mobile_phone, "+34 600 000 000");
        assert_eq!(c.birthday, "1990-05-12");
        assert_eq!(c.notes, "Cliente preferente");

        let xml = r#"<t:Task xmlns:t="http://schemas.microsoft.com/exchange/services/2006/types"><t:ItemId Id="T1" ChangeKey="K"/>
          <t:Subject>Preparar informe</t:Subject><t:Importance>High</t:Importance><t:DateTimeCreated>2026-12-01T08:00:00Z</t:DateTimeCreated>
          <t:CompleteDate>2026-12-10T09:00:00Z</t:CompleteDate><t:DueDate>2026-12-11T12:00:00Z</t:DueDate><t:Status>Completed</t:Status></t:Task>"#;
        let doc = roxmltree::Document::parse(xml).unwrap();
        let t = task(first(&doc), "TL");
        assert_eq!(t.status, "completed");
        assert_eq!(t.importance, "high");
        assert_eq!(t.due, "2026-12-11");
        assert!(t.completed > 0 && t.created > 0);
    }

    #[test]
    fn calendar_item_with_attendees() {
        let xml = r#"<t:CalendarItem xmlns:t="http://schemas.microsoft.com/exchange/services/2006/types"><t:ItemId Id="E" ChangeKey="K"/>
          <t:ParentFolderId Id="CAL"/><t:Subject>Comité</t:Subject>
          <t:Body BodyType="HTML">&lt;a href="https://teams.microsoft.com/l/meetup-join/19%3ameeting_X?context=1&amp;amp;b=2"&gt;Unirse&lt;/a&gt;</t:Body>
          <t:Start>2026-12-16T09:00:00Z</t:Start><t:End>2026-12-16T10:00:00Z</t:End><t:MyResponseType>Organizer</t:MyResponseType>
          <t:RequiredAttendees><t:Attendee><t:Mailbox><t:Name>Luis</t:Name><t:EmailAddress>luis@globex.es</t:EmailAddress></t:Mailbox><t:ResponseType>Accept</t:ResponseType></t:Attendee></t:RequiredAttendees>
          <t:OptionalAttendees><t:Attendee><t:Mailbox><t:EmailAddress>it@globex.es</t:EmailAddress></t:Mailbox><t:ResponseType>NoResponseReceived</t:ResponseType></t:Attendee></t:OptionalAttendees></t:CalendarItem>"#;
        let doc = roxmltree::Document::parse(xml).unwrap();
        let e = cal_item(first(&doc), "");
        assert_eq!(e.calendar_id, "CAL");
        assert!(e.has_details);
        assert_eq!(e.my_response, "organizer");
        assert_eq!(e.attendees.len(), 2);
        assert_eq!((e.attendees[0].kind.as_str(), e.attendees[0].response.as_str()), ("required", "accepted"));
        assert_eq!(e.attendees[1].response, "none");
        assert_eq!(e.online_url, "https://teams.microsoft.com/l/meetup-join/19%3ameeting_X?context=1&b=2");
    }

    #[test]
    fn update_changes() {
        let mut c = Changes::new("Contact");
        c.text("contacts:GivenName", "GivenName", "Ana & Co");
        c.text("contacts:Surname", "Surname", "  ");
        c.indexed("contacts:EmailAddress", "EmailAddress2", None);
        assert!(c.out.contains(r#"<t:SetItemField><t:FieldURI FieldURI="contacts:GivenName"/><t:Contact><t:GivenName>Ana &amp; Co</t:GivenName></t:Contact></t:SetItemField>"#));
        assert!(c.out.contains(r#"<t:DeleteItemField><t:FieldURI FieldURI="contacts:Surname"/></t:DeleteItemField>"#));
        assert!(c.out.contains(r#"<t:DeleteItemField><t:IndexedFieldURI FieldURI="contacts:EmailAddress" FieldIndex="EmailAddress2"/></t:DeleteItemField>"#));
        assert_eq!(ews_date("2026-12-11").as_deref(), Some("2026-12-11T12:00:00Z"));
        assert_eq!(ews_date(""), None);
    }
}

impl EwsClient {
    // ------------------------------------------------------------------ carpetas
    pub async fn pim_folders(&self) -> Result<Vec<PimFolder>> {
        const KINDS: [(&str, &str, &str); 3] =
            [("calendar", "calendar", "IPF.Appointment"), ("contacts", "contacts", "IPF.Contact"), ("tasks", "tasks", "IPF.Task")];
        let ids: String = KINDS.iter().map(|(d, _, _)| format!(r#"<t:DistinguishedFolderId Id="{d}"/>"#)).collect();
        let body = format!(
            r#"<m:GetFolder><m:FolderShape><t:BaseShape>IdOnly</t:BaseShape><t:AdditionalProperties><t:FieldURI FieldURI="folder:DisplayName"/></t:AdditionalProperties></m:FolderShape><m:FolderIds>{ids}</m:FolderIds></m:GetFolder>"#
        );
        let resp = self.call(&body).await?;
        let doc = roxmltree::Document::parse(&resp)?;
        response_messages(&doc, false)?; // SOAP Fault
        let mut out: Vec<PimFolder> = vec![];
        let mut roots: Vec<(String, &str, &str)> = vec![]; // (id, kind, clase)
        let msgs = doc.descendants().filter(|n| is(n, "GetFolderResponseMessage"));
        for (i, m) in msgs.enumerate() {
            if m.attribute("ResponseClass") != Some("Success") || i >= KINDS.len() {
                continue; // p. ej. buzón sin carpeta de tareas
            }
            let Some(fid) = find(m, "FolderId").and_then(|n| n.attribute("Id")) else { continue };
            let name = find(m, "DisplayName").and_then(|n| n.text()).unwrap_or("").to_string();
            out.push(PimFolder { id: fid.into(), kind: KINDS[i].1.into(), name, is_default: true, parent_id: None });
            roots.push((fid.to_string(), KINDS[i].1, KINDS[i].2));
        }
        if roots.is_empty() {
            return Ok(out);
        }
        let parents: String = roots.iter().map(|(id, _, _)| format!(r#"<t:FolderId Id="{}"/>"#, esc(id))).collect();
        let body = format!(
            r#"<m:FindFolder Traversal="Deep"><m:FolderShape><t:BaseShape>IdOnly</t:BaseShape><t:AdditionalProperties><t:FieldURI FieldURI="folder:DisplayName"/><t:FieldURI FieldURI="folder:ParentFolderId"/><t:FieldURI FieldURI="folder:FolderClass"/>{HIDDEN}</t:AdditionalProperties></m:FolderShape><m:ParentFolderIds>{parents}</m:ParentFolderIds></m:FindFolder>"#
        );
        let resp = self.call(&body).await?;
        let doc = roxmltree::Document::parse(&resp)?;
        response_messages(&doc, false)?;
        let msgs = doc.descendants().filter(|n| is(n, "FindFolderResponseMessage"));
        for (i, m) in msgs.enumerate() {
            let Some((_, kind, class)) = roots.get(i) else { break };
            if m.attribute("ResponseClass") != Some("Success") {
                continue;
            }
            for f in m.descendants().filter(|n| n.is_element() && n.tag_name().name().ends_with("Folder") && child(*n, "FolderId").is_some()) {
                let fc = text(f, "FolderClass");
                let hidden = children(f, "ExtendedProperty").any(|ep| text(ep, "Value") == "true");
                if hidden || fc != *class {
                    continue;
                }
                let id = child(f, "FolderId").and_then(|n| n.attribute("Id")).unwrap_or("").to_string();
                let parent = child(f, "ParentFolderId").and_then(|n| n.attribute("Id")).map(|s| s.to_string());
                out.push(PimFolder { id, kind: kind.to_string(), name: text(f, "DisplayName"), is_default: false, parent_id: parent });
            }
        }
        let ids: HashSet<String> = out.iter().map(|f| f.id.clone()).collect();
        for f in out.iter_mut() {
            if f.parent_id.as_ref().is_some_and(|p| !ids.contains(p)) {
                f.parent_id = None;
            }
        }
        Ok(out)
    }

    // ------------------------------------------------------------------ calendario
    /// Eventos de [from, to) con las periodicidades expandidas (CalendarView).
    pub async fn calendar_view(&self, calendar: &str, from: i64, to: i64) -> Result<Vec<CalEvent>> {
        let mut ranges = vec![];
        let mut s = from;
        while s < to {
            let e = (s + 92 * 86_400).min(to);
            ranges.push((s, e));
            s = e;
        }
        ranges.reverse();
        let mut seen = HashSet::new();
        let mut out = vec![];
        while let Some((a, b)) = ranges.pop() {
            let body = format!(
                r#"<m:FindItem Traversal="Shallow"><m:ItemShape><t:BaseShape>IdOnly</t:BaseShape><t:AdditionalProperties>{CAL_PROPS}</t:AdditionalProperties></m:ItemShape><m:CalendarView MaxEntriesReturned="1000" StartDate="{}" EndDate="{}"/><m:ParentFolderIds><t:FolderId Id="{}"/></m:ParentFolderIds></m:FindItem>"#,
                iso(a),
                iso(b),
                esc(calendar)
            );
            let resp = self.call(&body).await?;
            let doc = roxmltree::Document::parse(&resp)?;
            let split = |ranges: &mut Vec<(i64, i64)>| {
                let m = a + (b - a) / 2;
                ranges.push((m, b));
                ranges.push((a, m));
            };
            if let Err(e) = response_messages(&doc, true) {
                let msg = e.to_string();
                if b - a > 2 * 86_400 && (msg.contains("FindCountLimit") || msg.contains("CalendarView") || msg.contains("TooBig")) {
                    split(&mut ranges);
                    continue;
                }
                return Err(e);
            }
            let Some(root) = find(doc.root(), "RootFolder") else { continue };
            if root.attribute("IncludesLastItemInRange") == Some("false") && b - a > 2 * 86_400 {
                split(&mut ranges);
                continue;
            }
            if let Some(items) = child(root, "Items") {
                for it in elements(items) {
                    let ev = cal_item(it, calendar);
                    if seen.insert(ev.id.clone()) {
                        out.push(ev);
                    }
                }
            }
        }
        Ok(out)
    }

    pub async fn get_event(&self, id: &str) -> Result<CalEvent> {
        let body = format!(
            r#"<m:GetItem><m:ItemShape><t:BaseShape>AllProperties</t:BaseShape><t:BodyType>HTML</t:BodyType></m:ItemShape><m:ItemIds>{}</m:ItemIds></m:GetItem>"#,
            item_ids(&[id.to_string()])
        );
        let resp = self.call(&body).await?;
        let doc = roxmltree::Document::parse(&resp)?;
        let rm = response_messages(&doc, true)?;
        let item = rm
            .first()
            .and_then(|n| child(*n, "Items"))
            .and_then(|i| elements(i).next())
            .ok_or_else(|| anyhow!("El evento ya no existe"))?;
        let mut ev = cal_item(item, "");
        ev.has_details = true;
        Ok(ev)
    }

    pub async fn save_event(&self, ev: &EventInput) -> Result<String> {
        let wtz = tz::windows_tz(&ev.tz);
        // Con zona de Windows conocida: hora local de pared; si no, instantes UTC
        let (start, end) = match wtz {
            Some(_) => (ev.start_local.clone(), ev.end_local.clone()),
            None => (iso(ev.start), iso(ev.end)),
        };
        let show = show_as_ews(&ev.show_as);
        let has_attendees = !ev.required.is_empty() || !ev.optional.is_empty();
        let reminder_set = ev.reminder.is_some();
        let reminder_min = ev.reminder.map(|m| format!("<t:ReminderMinutesBeforeStart>{m}</t:ReminderMinutesBeforeStart>")).unwrap_or_default();
        let body_html = esc(&ev.body_html);
        let sensitivity = if ev.private { "Private" } else { "Normal" };
        let resp = match &ev.id {
            None => {
                // Orden del esquema: Subject, Sensitivity, Body, Reminder*, Start…, asistentes, Recurrence
                let item = format!(
                    r#"<t:CalendarItem><t:Subject>{}</t:Subject><t:Sensitivity>{sensitivity}</t:Sensitivity><t:Body BodyType="HTML">{body_html}</t:Body><t:ReminderIsSet>{reminder_set}</t:ReminderIsSet>{reminder_min}<t:Start>{start}</t:Start><t:End>{end}</t:End><t:IsAllDayEvent>{}</t:IsAllDayEvent><t:LegacyFreeBusyStatus>{show}</t:LegacyFreeBusyStatus>{}{}{}{}</t:CalendarItem>"#,
                    esc(&ev.subject),
                    ev.all_day,
                    opt("Location", &ev.location),
                    attendees_xml("RequiredAttendees", &ev.required),
                    attendees_xml("OptionalAttendees", &ev.optional),
                    ev.recurrence.as_ref().map(ews_recurrence).unwrap_or_default(),
                );
                let send = if has_attendees { "SendToAllAndSaveCopy" } else { "SendToNone" };
                let body = format!(
                    r#"<m:CreateItem SendMeetingInvitations="{send}"><m:SavedItemFolderId><t:FolderId Id="{}"/></m:SavedItemFolderId><m:Items>{item}</m:Items></m:CreateItem>"#,
                    esc(&ev.calendar_id)
                );
                self.call_tz(&body, wtz).await?
            }
            Some(id) => {
                let mut c = Changes::new("CalendarItem");
                c.set("item:Subject", &format!("<t:Subject>{}</t:Subject>", esc(&ev.subject)));
                c.set("item:Sensitivity", &format!("<t:Sensitivity>{sensitivity}</t:Sensitivity>"));
                c.set("item:Body", &format!(r#"<t:Body BodyType="HTML">{body_html}</t:Body>"#));
                c.set("item:ReminderIsSet", &format!("<t:ReminderIsSet>{reminder_set}</t:ReminderIsSet>"));
                if reminder_set {
                    c.set("item:ReminderMinutesBeforeStart", &reminder_min);
                }
                c.set("calendar:Start", &format!("<t:Start>{start}</t:Start>"));
                c.set("calendar:End", &format!("<t:End>{end}</t:End>"));
                c.set("calendar:IsAllDayEvent", &format!("<t:IsAllDayEvent>{}</t:IsAllDayEvent>", ev.all_day));
                c.set("calendar:LegacyFreeBusyStatus", &format!("<t:LegacyFreeBusyStatus>{show}</t:LegacyFreeBusyStatus>"));
                c.text("calendar:Location", "Location", &ev.location);
                if ev.is_organizer {
                    for (uri, tag, list) in [
                        ("calendar:RequiredAttendees", "RequiredAttendees", &ev.required),
                        ("calendar:OptionalAttendees", "OptionalAttendees", &ev.optional),
                    ] {
                        if list.is_empty() { c.del(uri) } else { c.set(uri, &attendees_xml(tag, list)) }
                    }
                }
                let send = if ev.is_organizer && has_attendees { "SendToAllAndSaveCopy" } else { "SendToNone" };
                let body = format!(
                    r#"<m:UpdateItem ConflictResolution="AlwaysOverwrite" SendMeetingInvitationsOrCancellations="{send}"><m:ItemChanges><t:ItemChange><t:ItemId Id="{}"/><t:Updates>{}</t:Updates></t:ItemChange></m:ItemChanges></m:UpdateItem>"#,
                    esc(id),
                    c.out
                );
                self.call_tz(&body, wtz).await?
            }
        };
        let doc = roxmltree::Document::parse(&resp)?;
        match &ev.id {
            Some(id) => {
                response_messages(&doc, true)?;
                // El Id puede cambiar al convertir una repetición en excepción
                Ok(find(doc.root(), "ItemId").and_then(|n| n.attribute("Id")).unwrap_or(id).to_string())
            }
            None => first_item_id(&doc),
        }
    }

    /// Cambia solo la hora (arrastrar en el calendario). `notify`: enviar la actualización a los asistentes.
    pub async fn move_event(&self, id: &str, ev: &EventInput, notify: bool) -> Result<String> {
        let wtz = tz::windows_tz(&ev.tz);
        let (start, end) = match wtz {
            Some(_) => (ev.start_local.clone(), ev.end_local.clone()),
            None => (iso(ev.start), iso(ev.end)),
        };
        let mut c = Changes::new("CalendarItem");
        c.set("calendar:Start", &format!("<t:Start>{start}</t:Start>"));
        c.set("calendar:End", &format!("<t:End>{end}</t:End>"));
        c.set("calendar:IsAllDayEvent", &format!("<t:IsAllDayEvent>{}</t:IsAllDayEvent>", ev.all_day));
        let send = if notify { "SendToAllAndSaveCopy" } else { "SendToNone" };
        let body = format!(
            r#"<m:UpdateItem ConflictResolution="AlwaysOverwrite" SendMeetingInvitationsOrCancellations="{send}"><m:ItemChanges><t:ItemChange><t:ItemId Id="{}"/><t:Updates>{}</t:Updates></t:ItemChange></m:ItemChanges></m:UpdateItem>"#,
            esc(id),
            c.out
        );
        let resp = self.call_tz(&body, wtz).await?;
        let doc = roxmltree::Document::parse(&resp)?;
        response_messages(&doc, true)?;
        Ok(find(doc.root(), "ItemId").and_then(|n| n.attribute("Id")).unwrap_or(id).to_string())
    }

    /// Ocupación de varias personas entre `from` y `to` (asistente para programación).
    pub async fn free_busy(&self, emails: &[String], from: i64, to: i64) -> Result<Vec<crate::models::FreeBusy>> {
        let naive = |t: i64| iso(t).trim_end_matches('Z').to_string();
        let mbx: String = emails
            .iter()
            .map(|e| format!("<t:MailboxData><t:Email><t:Address>{}</t:Address></t:Email><t:AttendeeType>Required</t:AttendeeType><t:ExcludeConflicts>false</t:ExcludeConflicts></t:MailboxData>", esc(e)))
            .collect();
        let body = format!(
            r#"<m:GetUserAvailabilityRequest>{UTC_TZ}<m:MailboxDataArray>{mbx}</m:MailboxDataArray><t:FreeBusyViewOptions><t:TimeWindow><t:StartTime>{}</t:StartTime><t:EndTime>{}</t:EndTime></t:TimeWindow><t:MergedFreeBusyIntervalInMinutes>30</t:MergedFreeBusyIntervalInMinutes><t:RequestedView>FreeBusy</t:RequestedView></t:FreeBusyViewOptions></m:GetUserAvailabilityRequest>"#,
            naive(from),
            naive(to)
        );
        let resp = self.call(&body).await?;
        let doc = roxmltree::Document::parse(&resp)?;
        let responses: Vec<_> = doc.descendants().filter(|n| is(n, "FreeBusyResponse")).collect();
        Ok(emails
            .iter()
            .enumerate()
            .map(|(i, email)| {
                let Some(r) = responses.get(i) else {
                    return crate::models::FreeBusy { email: email.clone(), error: "Sin datos".into(), ..Default::default() };
                };
                let err = find(*r, "ResponseMessage")
                    .filter(|m| m.attribute("ResponseClass") == Some("Error"))
                    .map(|m| text(m, "MessageText"))
                    .unwrap_or_default();
                let busy = r
                    .descendants()
                    .filter(|n| is(n, "CalendarEvent"))
                    .filter_map(|ce| {
                        let st = match text(ce, "BusyType").as_str() {
                            "Free" | "NoData" => return None,
                            "Tentative" => "tentative",
                            "OOF" => "oof",
                            "WorkingElsewhere" => "elsewhere",
                            _ => "busy",
                        };
                        Some((tz::naive_utc(&text(ce, "StartTime"))?, tz::naive_utc(&text(ce, "EndTime"))?, st.to_string()))
                    })
                    .collect();
                crate::models::FreeBusy { email: email.clone(), busy, error: err }
            })
            .collect())
    }

    pub async fn delete_event(&self, id: &str, notify: bool) -> Result<()> {
        let send = if notify { "SendToAllAndSaveCopy" } else { "SendToNone" };
        let body = format!(
            r#"<m:DeleteItem DeleteType="MoveToDeletedItems" SendMeetingCancellations="{send}"><m:ItemIds>{}</m:ItemIds></m:DeleteItem>"#,
            item_ids(&[id.to_string()])
        );
        let resp = self.call(&body).await?;
        let doc = roxmltree::Document::parse(&resp)?;
        response_messages(&doc, true)?;
        Ok(())
    }

    /// Responde a una convocatoria (sirve el Id del evento o el del mensaje de convocatoria).
    pub async fn respond_event(&self, id: &str, response: &str) -> Result<()> {
        let tag = match response {
            "accept" => "AcceptItem",
            "tentative" => "TentativelyAcceptItem",
            "decline" => "DeclineItem",
            r => return Err(anyhow!("Respuesta no válida: {r}")),
        };
        let ck = self.fresh_changekey(id).await?;
        let body = format!(
            r#"<m:CreateItem MessageDisposition="SendAndSaveCopy"><m:Items><t:{tag}><t:ReferenceItemId Id="{}" ChangeKey="{}"/></t:{tag}></m:Items></m:CreateItem>"#,
            esc(id),
            esc(&ck)
        );
        let resp = self.call(&body).await?;
        let doc = roxmltree::Document::parse(&resp)?;
        response_messages(&doc, true)?;
        Ok(())
    }

    // ------------------------------------------------------------------ contactos y tareas
    /// (Id, ChangeKey) de los elementos de una carpeta cuyo tipo XML es `tag`.
    async fn find_ids(&self, folder: &str, tag: &str) -> Result<Vec<(String, String)>> {
        let mut out = vec![];
        let mut offset = 0usize;
        loop {
            let body = format!(
                r#"<m:FindItem Traversal="Shallow"><m:ItemShape><t:BaseShape>IdOnly</t:BaseShape></m:ItemShape><m:IndexedPageItemView MaxEntriesReturned="1000" Offset="{offset}" BasePoint="Beginning"/><m:ParentFolderIds><t:FolderId Id="{}"/></m:ParentFolderIds></m:FindItem>"#,
                esc(folder)
            );
            let resp = self.call(&body).await?;
            let doc = roxmltree::Document::parse(&resp)?;
            response_messages(&doc, true)?;
            let Some(root) = find(doc.root(), "RootFolder") else { break };
            let mut n = 0;
            if let Some(items) = child(root, "Items") {
                for it in elements(items) {
                    n += 1;
                    if is(&it, tag) {
                        out.push(item_id(it));
                    }
                }
            }
            offset += n;
            if n == 0 || root.attribute("IncludesLastItemInRange") == Some("true") {
                break;
            }
        }
        Ok(out)
    }

    async fn get_all(&self, ids: &[String]) -> Result<String> {
        let body = format!(
            r#"<m:GetItem><m:ItemShape><t:BaseShape>AllProperties</t:BaseShape><t:BodyType>Text</t:BodyType></m:ItemShape><m:ItemIds>{}</m:ItemIds></m:GetItem>"#,
            item_ids(ids)
        );
        self.call(&body).await
    }

    /// Contactos nuevos o cambiados respecto a `known` (Id → ChangeKey) y todos los Id actuales.
    pub async fn list_contacts(&self, folder: &str, known: &HashMap<String, String>) -> Result<(Vec<Contact>, Vec<String>)> {
        let ids = self.find_ids(folder, "Contact").await?;
        let need: Vec<String> = ids.iter().filter(|(i, ck)| known.get(i) != Some(ck)).map(|(i, _)| i.clone()).collect();
        let mut out = vec![];
        for chunk in need.chunks(50) {
            let resp = self.get_all(chunk).await?;
            let doc = roxmltree::Document::parse(&resp)?;
            for rm in response_messages(&doc, false)? {
                if let Some(items) = child(rm, "Items") {
                    out.extend(elements(items).filter(|n| is(n, "Contact")).map(|n| contact(n, folder)));
                }
            }
        }
        Ok((out, ids.into_iter().map(|(i, _)| i).collect()))
    }

    pub async fn save_contact(&self, ct: &Contact) -> Result<String> {
        let name = ct.best_name();
        let birthday = ews_date(&ct.birthday);
        let emails: Vec<&String> = ct.emails.iter().filter(|e| !e.trim().is_empty()).take(3).collect();
        let phones = [("BusinessPhone", &ct.business_phone), ("MobilePhone", &ct.mobile_phone), ("HomePhone", &ct.home_phone)];
        let address = [
            ("Street", &ct.street),
            ("City", &ct.city),
            ("State", &ct.state),
            ("CountryOrRegion", &ct.country),
            ("PostalCode", &ct.postal_code),
        ];
        if ct.id.is_empty() {
            let mut x = String::new();
            if !ct.notes.trim().is_empty() {
                x += &format!(r#"<t:Body BodyType="Text">{}</t:Body>"#, esc(&ct.notes));
            }
            x += &opt("FileAs", &name);
            x += &opt("DisplayName", &name);
            x += &opt("GivenName", &ct.given_name);
            x += &opt("CompanyName", &ct.company);
            if !emails.is_empty() {
                let e: String = emails
                    .iter()
                    .enumerate()
                    .map(|(i, v)| format!(r#"<t:Entry Key="EmailAddress{}">{}</t:Entry>"#, i + 1, esc(v.trim())))
                    .collect();
                x += &format!("<t:EmailAddresses>{e}</t:EmailAddresses>");
            }
            if address.iter().any(|(_, v)| !v.trim().is_empty()) {
                let a: String = address.iter().map(|(t, v)| opt(t, v)).collect();
                x += &format!(r#"<t:PhysicalAddresses><t:Entry Key="Business">{a}</t:Entry></t:PhysicalAddresses>"#);
            }
            if phones.iter().any(|(_, v)| !v.trim().is_empty()) {
                let p: String = phones
                    .iter()
                    .filter(|(_, v)| !v.trim().is_empty())
                    .map(|(k, v)| format!(r#"<t:Entry Key="{k}">{}</t:Entry>"#, esc(v.trim())))
                    .collect();
                x += &format!("<t:PhoneNumbers>{p}</t:PhoneNumbers>");
            }
            if let Some(b) = &birthday {
                x += &format!("<t:Birthday>{b}</t:Birthday>");
            }
            x += &opt("Department", &ct.department);
            x += &opt("JobTitle", &ct.job_title);
            x += &opt("Surname", &ct.surname);
            let body = format!(
                r#"<m:CreateItem><m:SavedItemFolderId><t:FolderId Id="{}"/></m:SavedItemFolderId><m:Items><t:Contact>{x}</t:Contact></m:Items></m:CreateItem>"#,
                esc(&ct.folder_id)
            );
            let resp = self.call(&body).await?;
            return first_item_id(&roxmltree::Document::parse(&resp)?);
        }
        let mut c = Changes::new("Contact");
        c.set("item:Body", &format!(r#"<t:Body BodyType="Text">{}</t:Body>"#, esc(&ct.notes)));
        c.text("contacts:FileAs", "FileAs", &name);
        c.text("contacts:DisplayName", "DisplayName", &name);
        c.text("contacts:GivenName", "GivenName", &ct.given_name);
        c.text("contacts:Surname", "Surname", &ct.surname);
        c.text("contacts:CompanyName", "CompanyName", &ct.company);
        c.text("contacts:JobTitle", "JobTitle", &ct.job_title);
        c.text("contacts:Department", "Department", &ct.department);
        match &birthday {
            Some(b) => c.set("contacts:Birthday", &format!("<t:Birthday>{b}</t:Birthday>")),
            None => c.del("contacts:Birthday"),
        }
        for i in 0..3 {
            let key = format!("EmailAddress{}", i + 1);
            let inner = emails.get(i).map(|v| {
                format!(r#"<t:EmailAddresses><t:Entry Key="{key}">{}</t:Entry></t:EmailAddresses>"#, esc(v.trim()))
            });
            c.indexed("contacts:EmailAddress", &key, inner);
        }
        for (key, v) in phones {
            let inner = (!v.trim().is_empty())
                .then(|| format!(r#"<t:PhoneNumbers><t:Entry Key="{key}">{}</t:Entry></t:PhoneNumbers>"#, esc(v.trim())));
            c.indexed("contacts:PhoneNumber", key, inner);
        }
        for (sub, v) in address {
            let inner = (!v.trim().is_empty()).then(|| {
                format!(r#"<t:PhysicalAddresses><t:Entry Key="Business"><t:{sub}>{}</t:{sub}></t:Entry></t:PhysicalAddresses>"#, esc(v.trim()))
            });
            c.indexed(&format!("contacts:PhysicalAddress:{sub}"), "Business", inner);
        }
        self.update_item(&ct.id, &c.out).await?;
        Ok(ct.id.clone())
    }

    pub async fn list_tasks(&self, list: &str, known: &HashMap<String, String>) -> Result<(Vec<TaskItem>, Vec<String>)> {
        let ids = self.find_ids(list, "Task").await?;
        let need: Vec<String> = ids.iter().filter(|(i, ck)| known.get(i) != Some(ck)).map(|(i, _)| i.clone()).collect();
        let mut out = vec![];
        for chunk in need.chunks(50) {
            let resp = self.get_all(chunk).await?;
            let doc = roxmltree::Document::parse(&resp)?;
            for rm in response_messages(&doc, false)? {
                if let Some(items) = child(rm, "Items") {
                    out.extend(elements(items).filter(|n| is(n, "Task")).map(|n| task(n, list)));
                }
            }
        }
        Ok((out, ids.into_iter().map(|(i, _)| i).collect()))
    }

    pub async fn save_task(&self, t: &TaskItem) -> Result<String> {
        let due = ews_date(&t.due);
        let status = status_ews(&t.status);
        let importance = importance_ews(&t.importance);
        if t.id.is_empty() {
            let body_xml = if t.notes.trim().is_empty() {
                String::new()
            } else {
                format!(r#"<t:Body BodyType="Text">{}</t:Body>"#, esc(&t.notes))
            };
            let due_xml = due.as_ref().map(|d| format!("<t:DueDate>{d}</t:DueDate>")).unwrap_or_default();
            let body = format!(
                r#"<m:CreateItem><m:SavedItemFolderId><t:FolderId Id="{}"/></m:SavedItemFolderId><m:Items><t:Task><t:Subject>{}</t:Subject>{body_xml}<t:Importance>{importance}</t:Importance>{due_xml}<t:Status>{status}</t:Status></t:Task></m:Items></m:CreateItem>"#,
                esc(&t.list_id),
                esc(&t.subject)
            );
            let resp = self.call(&body).await?;
            return first_item_id(&roxmltree::Document::parse(&resp)?);
        }
        let mut c = Changes::new("Task");
        c.set("item:Subject", &format!("<t:Subject>{}</t:Subject>", esc(&t.subject)));
        c.set("item:Body", &format!(r#"<t:Body BodyType="Text">{}</t:Body>"#, esc(&t.notes)));
        c.set("item:Importance", &format!("<t:Importance>{importance}</t:Importance>"));
        match &due {
            Some(d) => c.set("task:DueDate", &format!("<t:DueDate>{d}</t:DueDate>")),
            None => c.del("task:DueDate"),
        }
        c.set("task:Status", &format!("<t:Status>{status}</t:Status>"));
        match t.status.as_str() {
            "completed" => c.set("task:PercentComplete", "<t:PercentComplete>100</t:PercentComplete>"),
            "not_started" => c.set("task:PercentComplete", "<t:PercentComplete>0</t:PercentComplete>"),
            _ => {}
        }
        self.update_item(&t.id, &c.out).await?;
        Ok(t.id.clone())
    }

    /// UpdateItem para elementos que no son mensajes (contactos, tareas).
    async fn update_item(&self, id: &str, changes: &str) -> Result<()> {
        let body = format!(
            r#"<m:UpdateItem ConflictResolution="AlwaysOverwrite"><m:ItemChanges><t:ItemChange><t:ItemId Id="{}"/><t:Updates>{changes}</t:Updates></t:ItemChange></m:ItemChanges></m:UpdateItem>"#,
            esc(id)
        );
        let resp = self.call(&body).await?;
        let doc = roxmltree::Document::parse(&resp)?;
        response_messages(&doc, true)?;
        Ok(())
    }
}
