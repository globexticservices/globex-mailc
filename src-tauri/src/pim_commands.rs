//! Comandos de calendario, contactos y tareas invocados desde la interfaz.
use std::sync::Arc;

use serde::Serialize;
use tauri::{AppHandle, State};

use crate::models::{CalEvent, Contact, EventInput, PimFolder, TaskItem};
use crate::pim_sync::{self, notify};
use crate::state::{AccountRuntime, AppState};
use crate::sync;

type Res<T> = Result<T, String>;
type St<'a> = State<'a, Arc<AppState>>;

fn e<E: std::fmt::Display>(err: E) -> String {
    err.to_string()
}

#[tauri::command]
pub fn pim_folders(state: St, account: String) -> Res<Vec<PimFolder>> {
    state.get(&account)?.cache.pim_folders().map_err(e)
}

/// Sincroniza ya (todas las cuentas si `account` es None). `max_age`: solo si la última fue hace más de N s.
#[tauri::command]
pub fn sync_pim(app: AppHandle, state: St, account: Option<String>, kind: Option<String>, max_age: Option<i64>) {
    for rt in state.all() {
        if account.as_ref().is_none_or(|a| a == &rt.id) && rt.connected() && max_age.is_none_or(|m| rt.pim_age() > m) {
            pim_sync::spawn_sync_pim(app.clone(), rt, kind.clone());
        }
    }
}

// ====================================================================== calendario
#[derive(Serialize)]
pub struct EventsResult {
    events: Vec<CalEvent>,
    /// true si el intervalo está fuera de la caché y se ha consultado al servidor
    online: bool,
}

#[tauri::command]
pub async fn list_events(state: St<'_>, account: String, calendars: Vec<String>, from: i64, to: i64) -> Res<EventsResult> {
    let rt = state.get(&account)?;
    let (cf, ct) = rt.pim_range();
    if (from < cf || to > ct) && rt.connected() {
        let b = rt.backend().map_err(e)?;
        let mut events = vec![];
        for c in &calendars {
            events.extend(b.calendar_view(c, from, to).await.map_err(e)?);
        }
        return Ok(EventsResult { events, online: true });
    }
    Ok(EventsResult { events: rt.cache.events(&calendars, from, to).map_err(e)?, online: false })
}

/// Evento con cuerpo y asistentes (se descargan y guardan en caché si aún no estaban).
#[tauri::command]
pub async fn get_event(state: St<'_>, account: String, id: String) -> Res<CalEvent> {
    let rt = state.get(&account)?;
    let cached = rt.cache.event(&id).map_err(e)?;
    if let Some(ev) = &cached {
        if ev.has_details || !rt.connected() {
            return Ok(ev.clone());
        }
    }
    let b = rt.backend().map_err(e)?;
    let mut ev = b.get_event(&id).await.map_err(e)?;
    if let Some(c) = &cached {
        if ev.calendar_id.is_empty() || !rt.cache.pim_folders().map_err(e)?.iter().any(|f| f.id == ev.calendar_id) {
            ev.calendar_id = c.calendar_id.clone();
        }
        // En las repeticiones, la hora de la caché es la de esta ocurrencia
        if ev.start == 0 {
            ev.start = c.start;
            ev.end = c.end;
        }
        rt.cache.put_event(&ev).map_err(e)?;
    }
    Ok(ev)
}

/// Guarda el evento en el servidor, lo vuelve a leer y lo deja en la caché.
async fn refresh_event(app: &AppHandle, rt: &Arc<AccountRuntime>, id: &str, calendar: &str) {
    if let Ok(b) = rt.backend() {
        if let Ok(mut ev) = b.get_event(id).await {
            if ev.calendar_id.is_empty() || ev.calendar_id != calendar {
                ev.calendar_id = calendar.to_string();
            }
            let _ = rt.cache.put_event(&ev);
            notify(app, &rt.id, "calendar");
        }
    }
    // Las repeticiones y excepciones se recalculan con la vista de calendario
    pim_sync::spawn_sync_pim(app.clone(), rt.clone(), Some("calendar".into()));
}

#[tauri::command]
pub async fn save_event(app: AppHandle, state: St<'_>, account: String, event: EventInput) -> Res<String> {
    let rt = state.get(&account)?;
    let b = rt.backend().map_err(e)?;
    if event.end < event.start {
        return Err("La hora de finalización es anterior a la de inicio".into());
    }
    let id = b.save_event(&event).await.map_err(e)?;
    if let Some(old) = &event.id {
        if old != &id {
            let _ = rt.cache.delete_event(old);
        }
    }
    refresh_event(&app, &rt, &id, &event.calendar_id).await;
    Ok(id)
}

/// Mueve o estira un evento (arrastrándolo en el calendario): solo cambian inicio y fin.
/// `event` lleva el Id, el calendario y las horas nuevas; el resto de campos no se usa.
#[tauri::command]
pub async fn move_event(app: AppHandle, state: St<'_>, account: String, event: EventInput, notify_attendees: bool) -> Res<String> {
    let rt = state.get(&account)?;
    let b = rt.backend().map_err(e)?;
    let id = event.id.clone().ok_or("Falta el evento")?;
    if event.end <= event.start {
        return Err("La hora de finalización debe ser posterior a la de inicio".into());
    }
    // Se refleja ya en la caché para que el calendario no «salte» mientras llega la respuesta
    if let Some(mut ev) = rt.cache.event(&id).map_err(e)? {
        ev.start = event.start;
        ev.end = event.end;
        ev.all_day = event.all_day;
        let _ = rt.cache.put_event(&ev);
    }
    let new_id = match b.move_event(&id, &event, notify_attendees).await {
        Ok(x) => x,
        Err(err) => {
            // Se deshace: vuelve a leerse del servidor
            refresh_event(&app, &rt, &id, &event.calendar_id).await;
            return Err(e(err));
        }
    };
    if new_id != id {
        let _ = rt.cache.delete_event(&id);
    }
    refresh_event(&app, &rt, &new_id, &event.calendar_id).await;
    Ok(new_id)
}

/// Ocupación de los asistentes entre `from` y `to` (asistente para programación).
#[tauri::command]
pub async fn free_busy(state: St<'_>, account: String, emails: Vec<String>, from: i64, to: i64) -> Res<Vec<crate::models::FreeBusy>> {
    let rt = state.get(&account)?;
    let b = rt.backend().map_err(e)?;
    let emails: Vec<String> = emails.into_iter().map(|x| x.trim().to_string()).filter(|x| x.contains('@')).take(20).collect();
    if emails.is_empty() {
        return Ok(vec![]);
    }
    b.free_busy(&emails, from, to).await.map_err(e)
}

#[tauri::command]
pub async fn delete_event(app: AppHandle, state: St<'_>, account: String, id: String, notify_attendees: bool) -> Res<()> {
    let rt = state.get(&account)?;
    let b = rt.backend().map_err(e)?;
    b.delete_event(&id, notify_attendees).await.map_err(e)?;
    rt.cache.delete_event(&id).map_err(e)?;
    notify(&app, &account, "calendar");
    Ok(())
}

/// Acepta, acepta provisionalmente o rechaza una convocatoria (desde el calendario o desde el correo).
#[tauri::command]
pub async fn respond_event(app: AppHandle, state: St<'_>, account: String, id: String, response: String, from_message: bool) -> Res<()> {
    let rt = state.get(&account)?;
    let b = rt.backend().map_err(e)?;
    b.respond_event(&id, from_message, &response).await.map_err(e)?;
    if !from_message {
        if let Some(mut ev) = rt.cache.event(&id).map_err(e)? {
            ev.my_response = match response.as_str() {
                "accept" => "accepted",
                "tentative" => "tentative",
                _ => "declined",
            }
            .into();
            let _ = rt.cache.put_event(&ev);
            notify(&app, &account, "calendar");
        }
    } else {
        // Exchange retira la convocatoria de la Bandeja de entrada al responder
        sync::spawn_sync(app.clone(), rt.clone(), false);
    }
    pim_sync::spawn_sync_pim(app, rt, Some("calendar".into()));
    Ok(())
}

#[tauri::command]
pub fn search_events(state: St, account: String, query: String) -> Res<Vec<CalEvent>> {
    state.get(&account)?.cache.search_events(&query, 200).map_err(e)
}

#[derive(Serialize)]
pub struct Reminder {
    account: String,
    event: CalEvent,
}

/// Eventos con aviso cuya hora de aviso ya ha llegado y que no han terminado (todas las cuentas).
#[tauri::command]
pub fn due_reminders(state: St) -> Vec<Reminder> {
    let now = chrono::Utc::now().timestamp();
    let mut out = vec![];
    for rt in state.all() {
        let cals: Vec<String> =
            rt.cache.pim_folders().unwrap_or_default().into_iter().filter(|f| f.kind == "calendar").map(|f| f.id).collect();
        for ev in rt.cache.events(&cals, now - 86_400, now + 15 * 86_400).unwrap_or_default() {
            let Some(min) = ev.reminder else { continue };
            if ev.is_cancelled || ev.my_response == "declined" || ev.end <= now {
                continue;
            }
            if ev.start - min * 60 <= now + 30 {
                out.push(Reminder { account: rt.id.clone(), event: ev });
            }
        }
    }
    out.sort_by_key(|r| r.event.start);
    out
}

// ====================================================================== contactos
#[tauri::command]
pub fn list_contacts(state: St, account: String, folder: String, query: String) -> Res<Vec<Contact>> {
    state.get(&account)?.cache.contacts(&folder, &query).map_err(e)
}

#[tauri::command]
pub async fn save_contact(app: AppHandle, state: St<'_>, account: String, contact: Contact) -> Res<Contact> {
    let rt = state.get(&account)?;
    let b = rt.backend().map_err(e)?;
    let mut ct = contact;
    ct.emails.retain(|x| !x.trim().is_empty());
    if ct.best_name().is_empty() {
        return Err("Escriba al menos un nombre, una empresa o un correo electrónico".into());
    }
    ct.id = b.save_contact(&ct).await.map_err(e)?;
    ct.changekey.clear(); // se volverá a leer del servidor en la próxima sincronización
    if ct.display_name.trim().is_empty() {
        ct.display_name = ct.best_name();
    }
    rt.cache.put_contacts(std::slice::from_ref(&ct)).map_err(e)?;
    notify(&app, &account, "contacts");
    pim_sync::spawn_sync_pim(app, rt, Some("contacts".into()));
    Ok(ct)
}

#[tauri::command]
pub async fn delete_contact(app: AppHandle, state: St<'_>, account: String, id: String, hard: Option<bool>) -> Res<()> {
    let rt = state.get(&account)?;
    rt.backend().map_err(e)?.delete_contact(&id, hard.unwrap_or(false)).await.map_err(e)?;
    rt.cache.delete_contacts(&[id]).map_err(e)?;
    notify(&app, &account, "contacts");
    Ok(())
}

// ====================================================================== tareas
#[tauri::command]
pub fn list_tasks(state: St, account: String, list: String) -> Res<Vec<TaskItem>> {
    state.get(&account)?.cache.tasks(&list).map_err(e)
}

#[tauri::command]
pub async fn save_task(app: AppHandle, state: St<'_>, account: String, task: TaskItem) -> Res<TaskItem> {
    let rt = state.get(&account)?;
    let b = rt.backend().map_err(e)?;
    let mut t = task;
    if t.subject.trim().is_empty() {
        return Err("La tarea necesita un asunto".into());
    }
    if t.importance.is_empty() {
        t.importance = "normal".into();
    }
    if t.status.is_empty() {
        t.status = "not_started".into();
    }
    t.id = b.save_task(&t).await.map_err(e)?;
    t.changekey.clear();
    let now = chrono::Utc::now().timestamp();
    t.completed = if t.status == "completed" { if t.completed > 0 { t.completed } else { now } } else { 0 };
    if t.created == 0 {
        t.created = now;
    }
    rt.cache.put_tasks(std::slice::from_ref(&t)).map_err(e)?;
    notify(&app, &account, "tasks");
    pim_sync::spawn_sync_pim(app, rt, Some("tasks".into()));
    Ok(t)
}

#[tauri::command]
pub async fn delete_task(app: AppHandle, state: St<'_>, account: String, list: String, id: String, hard: Option<bool>) -> Res<()> {
    let rt = state.get(&account)?;
    rt.backend().map_err(e)?.delete_task(&list, &id, hard.unwrap_or(false)).await.map_err(e)?;
    rt.cache.delete_tasks(&[id]).map_err(e)?;
    notify(&app, &account, "tasks");
    Ok(())
}
