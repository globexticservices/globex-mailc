//! Calendario, contactos y tareas (Microsoft To Do) mediante Microsoft Graph.
use std::collections::HashMap;

use anyhow::{anyhow, Result};
use reqwest::Method;
use serde_json::{json, Value};

use super::{addr, ts, GraphClient};
use crate::html;
use crate::models::{Attendee, CalEvent, Contact, EventInput, PimFolder, TaskItem};
use crate::tz;

const EVENT_SELECT: &str = "id,changeKey,subject,location,start,end,isAllDay,organizer,attendees,body,showAs,\
responseStatus,isOrganizer,type,isCancelled,isReminderOn,reminderMinutesBeforeStart,onlineMeeting";
const CONTACT_SELECT: &str = "id,changeKey,displayName,givenName,surname,companyName,jobTitle,department,\
emailAddresses,businessPhones,mobilePhone,homePhones,businessAddress,homeAddress,personalNotes,birthday";
/// Carpeta de contactos predeterminada (Graph no la incluye en /contactFolders).
const DEFAULT_CONTACTS: &str = "default";

fn s(v: &Value) -> String {
    v.as_str().unwrap_or("").to_string()
}

fn response(r: &str) -> String {
    match r {
        "organizer" => "organizer",
        "accepted" => "accepted",
        "tentativelyAccepted" => "tentative",
        "declined" => "declined",
        _ => "none",
    }
    .into()
}

fn show_as(v: &str) -> String {
    match v {
        "free" => "free",
        "tentative" => "tentative",
        "oof" => "oof",
        "workingElsewhere" => "elsewhere",
        _ => "busy",
    }
    .into()
}

fn show_as_graph(v: &str) -> &'static str {
    match v {
        "free" => "free",
        "tentative" => "tentative",
        "oof" => "oof",
        "elsewhere" => "workingElsewhere",
        _ => "busy",
    }
}

fn event(v: &Value, calendar: &str) -> CalEvent {
    let all_day = v["isAllDay"].as_bool().unwrap_or(false);
    let when = |k: &str| {
        let raw = v[k]["dateTime"].as_str().unwrap_or("");
        if all_day {
            tz::parse_date(raw).map(tz::local_midnight).unwrap_or(0)
        } else {
            tz::naive_utc(raw).unwrap_or(0)
        }
    };
    let (start, mut end) = (when("start"), when("end"));
    if all_day && end <= start {
        end = start + 86_400;
    }
    let attendees: Vec<Attendee> = v["attendees"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|x| {
                    let ad = addr(x);
                    Attendee {
                        name: ad.name,
                        email: ad.email,
                        kind: s(&x["type"]),
                        response: response(x["status"]["response"].as_str().unwrap_or("")),
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    let body = s(&v["body"]["content"]);
    let body = if v["body"]["contentType"].as_str().unwrap_or("html").eq_ignore_ascii_case("html") {
        body
    } else {
        html::text_to_html(&body)
    };
    let join = v["onlineMeeting"]["joinUrl"].as_str().map(|s| s.to_string()).unwrap_or_else(|| html::meeting_link(&body));
    CalEvent {
        id: s(&v["id"]),
        changekey: s(&v["changeKey"]),
        calendar_id: calendar.to_string(),
        subject: s(&v["subject"]),
        location: s(&v["location"]["displayName"]),
        start,
        end,
        all_day,
        organizer: addr(&v["organizer"]),
        is_meeting: !attendees.is_empty(),
        attendees,
        body_html: body,
        show_as: show_as(v["showAs"].as_str().unwrap_or("")),
        my_response: if v["isOrganizer"].as_bool().unwrap_or(false) {
            "organizer".into()
        } else {
            response(v["responseStatus"]["response"].as_str().unwrap_or(""))
        },
        is_recurring: v["type"].as_str().is_some_and(|t| t != "singleInstance"),
        is_cancelled: v["isCancelled"].as_bool().unwrap_or(false),
        reminder: if v["isReminderOn"].as_bool().unwrap_or(false) { v["reminderMinutesBeforeStart"].as_i64() } else { None },
        online_url: join,
        has_details: true,
    }
}

fn contact(v: &Value, folder: &str) -> Contact {
    let first = |k: &str| v[k].as_array().and_then(|a| a.first()).map(s).unwrap_or_default();
    let address = if v["businessAddress"].as_object().is_some_and(|o| o.values().any(|x| x.as_str().is_some_and(|s| !s.is_empty()))) {
        &v["businessAddress"]
    } else {
        &v["homeAddress"]
    };
    Contact {
        id: s(&v["id"]),
        changekey: s(&v["changeKey"]),
        folder_id: folder.to_string(),
        display_name: s(&v["displayName"]),
        given_name: s(&v["givenName"]),
        surname: s(&v["surname"]),
        company: s(&v["companyName"]),
        job_title: s(&v["jobTitle"]),
        department: s(&v["department"]),
        emails: v["emailAddresses"]
            .as_array()
            .map(|a| a.iter().map(|e| s(&e["address"])).filter(|e| e.contains('@')).collect())
            .unwrap_or_default(),
        business_phone: first("businessPhones"),
        mobile_phone: s(&v["mobilePhone"]),
        home_phone: first("homePhones"),
        street: s(&address["street"]),
        city: s(&address["city"]),
        state: s(&address["state"]),
        postal_code: s(&address["postalCode"]),
        country: s(&address["countryOrRegion"]),
        notes: s(&v["personalNotes"]),
        birthday: tz::date_part(v["birthday"].as_str().unwrap_or("")),
    }
}

fn status_of(v: &str) -> String {
    match v {
        "inProgress" => "in_progress",
        "completed" => "completed",
        "waitingOnOthers" => "waiting",
        "deferred" => "deferred",
        _ => "not_started",
    }
    .into()
}

fn status_graph(v: &str) -> &'static str {
    match v {
        "in_progress" => "inProgress",
        "completed" => "completed",
        "waiting" => "waitingOnOthers",
        "deferred" => "deferred",
        _ => "notStarted",
    }
}

fn task(v: &Value, list: &str) -> TaskItem {
    let body = s(&v["body"]["content"]);
    let notes = if v["body"]["contentType"].as_str().unwrap_or("text").eq_ignore_ascii_case("html") { html::to_text(&body) } else { body };
    let status = status_of(v["status"].as_str().unwrap_or(""));
    TaskItem {
        id: s(&v["id"]),
        changekey: s(&v["@odata.etag"]),
        list_id: list.to_string(),
        subject: s(&v["title"]),
        notes: notes.trim().to_string(),
        due: tz::date_part(v["dueDateTime"]["dateTime"].as_str().unwrap_or("")),
        completed: if status == "completed" {
            tz::naive_utc(v["completedDateTime"]["dateTime"].as_str().unwrap_or("")).unwrap_or(1)
        } else {
            0
        },
        status,
        importance: v["importance"].as_str().unwrap_or("normal").to_lowercase(),
        created: ts(v["createdDateTime"].as_str()),
    }
}

/// Valor de texto o null (para borrar el campo en Graph).
fn text_or_null(v: &str) -> Value {
    if v.trim().is_empty() { Value::Null } else { json!(v.trim()) }
}

fn graph_tz(iana: &str) -> String {
    tz::windows_tz(iana).map(|s| s.to_string()).unwrap_or_else(|| if iana.is_empty() { "UTC".into() } else { iana.to_string() })
}

impl GraphClient {
    fn contacts_url(folder: &str) -> String {
        if folder == DEFAULT_CONTACTS { "/me/contacts".into() } else { format!("/me/contactFolders/{folder}/contacts") }
    }

    // ------------------------------------------------------------------ carpetas
    pub async fn pim_folders(&self) -> Result<Vec<PimFolder>> {
        let mut out = vec![];
        let mut errors = vec![];
        match self.paged("/me/calendars?$select=id,name,isDefaultCalendar&$top=100", None).await {
            Ok(list) => out.extend(list.iter().map(|c| PimFolder {
                id: s(&c["id"]),
                kind: "calendar".into(),
                name: s(&c["name"]),
                is_default: c["isDefaultCalendar"].as_bool().unwrap_or(false),
                parent_id: None,
            })),
            Err(e) => errors.push(format!("Calendario: {e}")),
        }
        match self.paged("/me/contactFolders?$select=id,displayName&$top=100", None).await {
            Ok(list) => {
                out.push(PimFolder {
                    id: DEFAULT_CONTACTS.into(),
                    kind: "contacts".into(),
                    name: "Contactos".into(),
                    is_default: true,
                    parent_id: None,
                });
                out.extend(list.iter().map(|c| PimFolder {
                    id: s(&c["id"]),
                    kind: "contacts".into(),
                    name: s(&c["displayName"]),
                    is_default: false,
                    parent_id: None,
                }));
            }
            Err(e) => errors.push(format!("Contactos: {e}")),
        }
        // Microsoft To Do no admite listas de otros buzones
        let todo = if self.is_extra() { Ok(vec![]) } else { self.paged("/me/todo/lists?$top=100", None).await };
        match todo {
            Ok(list) => out.extend(list.iter().map(|l| {
                let default = l["wellknownListName"].as_str() == Some("defaultList");
                PimFolder {
                    id: s(&l["id"]),
                    kind: "tasks".into(),
                    name: if default { "Tareas".into() } else { s(&l["displayName"]) },
                    is_default: default,
                    parent_id: None,
                }
            })),
            Err(e) => errors.push(format!("Tareas: {e}")),
        }
        if out.is_empty() && !errors.is_empty() {
            return Err(anyhow!(
                "{}. Compruebe que la aplicación de Entra ID tiene los permisos Calendars.ReadWrite, Contacts.ReadWrite y Tasks.ReadWrite.",
                errors.join(" · ")
            ));
        }
        Ok(out)
    }

    // ------------------------------------------------------------------ calendario
    pub async fn calendar_view(&self, calendar: &str, from: i64, to: i64) -> Result<Vec<CalEvent>> {
        let url = format!(
            "/me/calendars/{calendar}/calendarView?startDateTime={}&endDateTime={}&$select={EVENT_SELECT}&$top=250",
            super::iso(from),
            super::iso(to)
        );
        Ok(self.paged(&url, None).await?.iter().map(|v| event(v, calendar)).collect())
    }

    pub async fn get_event(&self, id: &str) -> Result<CalEvent> {
        let v = self.get(&format!("/me/events/{id}?$select={EVENT_SELECT}")).await?;
        Ok(event(&v, ""))
    }

    pub async fn save_event(&self, ev: &EventInput) -> Result<String> {
        let zone = graph_tz(&ev.tz);
        let mut b = json!({
            "subject": ev.subject,
            "body": {"contentType": "html", "content": ev.body_html},
            "start": {"dateTime": ev.start_local, "timeZone": zone},
            "end": {"dateTime": ev.end_local, "timeZone": zone},
            "isAllDay": ev.all_day,
            "location": {"displayName": ev.location},
            "showAs": show_as_graph(&ev.show_as),
            "isReminderOn": ev.reminder.is_some(),
            "reminderMinutesBeforeStart": ev.reminder.unwrap_or(15),
        });
        if ev.is_organizer || ev.id.is_none() {
            let mut att: Vec<Value> = vec![];
            for (list, kind) in [(&ev.required, "required"), (&ev.optional, "optional")] {
                att.extend(list.iter().map(|a| json!({"emailAddress": {"address": a}, "type": kind})));
            }
            b["attendees"] = Value::Array(att);
        }
        let v = match &ev.id {
            None => self.req(Method::POST, &format!("/me/calendars/{}/events", ev.calendar_id), Some(&b)).await?,
            Some(id) => self.req(Method::PATCH, &format!("/me/events/{id}"), Some(&b)).await?,
        };
        v["id"].as_str().map(|s| s.to_string()).or_else(|| ev.id.clone()).ok_or_else(|| anyhow!("Graph no devolvió el Id del evento"))
    }

    /// Si el usuario organiza la reunión, Graph envía la cancelación a los asistentes.
    pub async fn delete_event(&self, id: &str) -> Result<()> {
        self.req(Method::DELETE, &format!("/me/events/{id}"), None).await?;
        Ok(())
    }

    pub async fn respond_event(&self, id: &str, from_message: bool, response: &str) -> Result<()> {
        let action = match response {
            "accept" => "accept",
            "tentative" => "tentativelyAccept",
            "decline" => "decline",
            r => return Err(anyhow!("Respuesta no válida: {r}")),
        };
        let event_id = if from_message {
            let v = self.get(&format!("/me/messages/{id}?$select=id&$expand=microsoft.graph.eventMessage/event($select=id)")).await?;
            v["event"]["id"].as_str().map(|s| s.to_string()).ok_or_else(|| anyhow!("La convocatoria ya no tiene un evento asociado"))?
        } else {
            id.to_string()
        };
        self.req(Method::POST, &format!("/me/events/{event_id}/{action}"), Some(&json!({"sendResponse": true}))).await?;
        Ok(())
    }

    // ------------------------------------------------------------------ contactos
    pub async fn list_contacts(&self, folder: &str, known: &HashMap<String, String>) -> Result<(Vec<Contact>, Vec<String>)> {
        let url = format!("{}?$select={CONTACT_SELECT}&$top=500", Self::contacts_url(folder));
        let all: Vec<Contact> = self.paged(&url, None).await?.iter().map(|v| contact(v, folder)).collect();
        let ids = all.iter().map(|c| c.id.clone()).collect();
        Ok((all.into_iter().filter(|c| known.get(&c.id) != Some(&c.changekey)).collect(), ids))
    }

    pub async fn save_contact(&self, ct: &Contact) -> Result<String> {
        let name = ct.best_name();
        let emails: Vec<Value> = ct
            .emails
            .iter()
            .filter(|e| !e.trim().is_empty())
            .take(3)
            .map(|e| json!({"address": e.trim(), "name": name}))
            .collect();
        let list = |v: &str| if v.trim().is_empty() { json!([]) } else { json!([v.trim()]) };
        let b = json!({
            "displayName": name,
            "givenName": text_or_null(&ct.given_name),
            "surname": text_or_null(&ct.surname),
            "companyName": text_or_null(&ct.company),
            "jobTitle": text_or_null(&ct.job_title),
            "department": text_or_null(&ct.department),
            "emailAddresses": emails,
            "businessPhones": list(&ct.business_phone),
            "homePhones": list(&ct.home_phone),
            "mobilePhone": text_or_null(&ct.mobile_phone),
            "businessAddress": {
                "street": ct.street.trim(), "city": ct.city.trim(), "state": ct.state.trim(),
                "postalCode": ct.postal_code.trim(), "countryOrRegion": ct.country.trim(),
            },
            "personalNotes": ct.notes,
            "birthday": tz::parse_date(&ct.birthday).map(|d| json!(format!("{}T00:00:00Z", d.format("%Y-%m-%d")))).unwrap_or(Value::Null),
        });
        let v = if ct.id.is_empty() {
            self.req(Method::POST, &Self::contacts_url(&ct.folder_id), Some(&b)).await?
        } else {
            self.req(Method::PATCH, &format!("/me/contacts/{}", ct.id), Some(&b)).await?
        };
        Ok(v["id"].as_str().map(|s| s.to_string()).unwrap_or_else(|| ct.id.clone()))
    }

    /// `hard`: borrar del todo (DELETE lo lleva a Elementos eliminados).
    pub async fn delete_contact(&self, id: &str, hard: bool) -> Result<()> {
        if hard {
            self.req(Method::POST, &format!("/me/contacts/{id}/permanentDelete"), None).await?;
            return Ok(());
        }
        self.req(Method::DELETE, &format!("/me/contacts/{id}"), None).await?;
        Ok(())
    }

    // ------------------------------------------------------------------ tareas (To Do)
    pub async fn list_tasks(&self, list: &str, known: &HashMap<String, String>) -> Result<(Vec<TaskItem>, Vec<String>)> {
        let all: Vec<TaskItem> = self
            .paged(&format!("/me/todo/lists/{list}/tasks?$top=100"), None)
            .await?
            .iter()
            .map(|v| task(v, list))
            .collect();
        let ids = all.iter().map(|t| t.id.clone()).collect();
        Ok((all.into_iter().filter(|t| known.get(&t.id) != Some(&t.changekey)).collect(), ids))
    }

    pub async fn save_task(&self, t: &TaskItem) -> Result<String> {
        let b = json!({
            "title": t.subject,
            "body": {"content": t.notes, "contentType": "text"},
            "importance": match t.importance.as_str() { "high" => "high", "low" => "low", _ => "normal" },
            "status": status_graph(&t.status),
            "dueDateTime": tz::parse_date(&t.due)
                .map(|d| json!({"dateTime": format!("{}T00:00:00", d.format("%Y-%m-%d")), "timeZone": "UTC"}))
                .unwrap_or(Value::Null),
        });
        let base = format!("/me/todo/lists/{}/tasks", t.list_id);
        let v = if t.id.is_empty() {
            self.req(Method::POST, &base, Some(&b)).await?
        } else {
            self.req(Method::PATCH, &format!("{base}/{}", t.id), Some(&b)).await?
        };
        Ok(v["id"].as_str().map(|s| s.to_string()).unwrap_or_else(|| t.id.clone()))
    }

    pub async fn delete_task(&self, list: &str, id: &str) -> Result<()> {
        self.req(Method::DELETE, &format!("/me/todo/lists/{list}/tasks/{id}"), None).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_event_contact_task() {
        let v = json!({
            "id": "E1", "changeKey": "K", "subject": "Comité", "isAllDay": false,
            "start": {"dateTime": "1970-01-01T01:00:00.0000000", "timeZone": "UTC"},
            "end": {"dateTime": "1970-01-01T02:00:00.0000000", "timeZone": "UTC"},
            "location": {"displayName": "Sala 2"}, "showAs": "tentative", "isOrganizer": false,
            "responseStatus": {"response": "tentativelyAccepted"}, "type": "occurrence",
            "isReminderOn": true, "reminderMinutesBeforeStart": 15,
            "organizer": {"emailAddress": {"name": "Ana", "address": "ana@globex.es"}},
            "attendees": [{"emailAddress": {"name": "Luis", "address": "luis@globex.es"}, "type": "required", "status": {"response": "accepted"}}],
            "body": {"contentType": "html", "content": "<a href=\"https://teams.microsoft.com/l/meetup-join/19%3a\">Unirse</a>"}
        });
        let e = event(&v, "CAL");
        assert_eq!((e.start, e.end), (3600, 7200));
        assert_eq!(e.my_response, "tentative");
        assert_eq!(e.show_as, "tentative");
        assert!(e.is_recurring && e.is_meeting);
        assert_eq!(e.reminder, Some(15));
        assert_eq!(e.attendees[0].response, "accepted");
        assert!(e.online_url.starts_with("https://teams.microsoft.com/l/meetup-join/"));

        let c = contact(
            &json!({"id": "C1", "displayName": "", "givenName": "Marta", "surname": "Ruiz",
                "emailAddresses": [{"address": "marta@globex.es"}], "businessPhones": ["+34 600"],
                "businessAddress": {}, "homeAddress": {"city": "Madrid"}, "birthday": "1990-05-12T00:00:00Z"}),
            "default",
        );
        assert_eq!(c.best_name(), "Marta Ruiz");
        assert_eq!(c.business_phone, "+34 600");
        assert_eq!(c.city, "Madrid");
        assert_eq!(c.birthday, "1990-05-12");

        let t = task(
            &json!({"id": "T1", "@odata.etag": "W/1", "title": "Enviar informe", "status": "completed",
                "importance": "high", "dueDateTime": {"dateTime": "2026-12-20T00:00:00.0000000", "timeZone": "UTC"},
                "completedDateTime": {"dateTime": "2026-12-19T10:00:00.0000000", "timeZone": "UTC"},
                "body": {"content": "<p>Hola</p>", "contentType": "html"}}),
            "L",
        );
        assert_eq!(t.due, "2026-12-20");
        assert_eq!(t.status, "completed");
        assert!(t.completed > 0);
        assert_eq!(t.notes, "Hola");
    }
}
