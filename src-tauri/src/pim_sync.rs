//! Sincronización de calendario, contactos y tareas con la caché SQLite.
//!
//! - Calendario: vista de calendario (periodicidades expandidas) del intervalo en caché; se sustituye
//!   por calendario conservando cuerpo y asistentes ya descargados de los eventos sin cambios.
//! - Contactos y tareas: conciliación por Id/ChangeKey; solo se descargan los nuevos o cambiados.
use std::collections::HashSet;
use std::sync::Arc;

use anyhow::{bail, Result};
use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::backends::Backend;
use crate::models::PimFolder;
use crate::state::AccountRuntime;

#[derive(Clone, Serialize)]
struct PimEvent<'a> {
    account: &'a str,
    /// folders, calendar, contacts, tasks
    kind: &'a str,
    /// mensaje de error, vacío si todo fue bien
    error: String,
}

pub fn notify(app: &AppHandle, account: &str, kind: &str) {
    let _ = app.emit("pim-changed", PimEvent { account, kind, error: String::new() });
}

fn notify_error(app: &AppHandle, account: &str, error: String) {
    let _ = app.emit("pim-changed", PimEvent { account, kind: "error", error });
}

async fn sync_folder(rt: &AccountRuntime, backend: &Backend, f: &PimFolder, from: i64, to: i64) -> Result<()> {
    match f.kind.as_str() {
        "calendar" => {
            let events = backend.calendar_view(&f.id, from, to).await?;
            rt.cache.replace_events(&f.id, from, to, &events)?;
        }
        "contacts" => {
            let known = rt.cache.contact_states(&f.id)?;
            let (changed, all) = backend.list_contacts(&f.id, &known).await?;
            let all: HashSet<String> = all.into_iter().collect();
            let gone: Vec<String> = known.keys().filter(|k| !all.contains(*k)).cloned().collect();
            rt.cache.delete_contacts(&gone)?;
            rt.cache.put_contacts(&changed)?;
        }
        _ => {
            let known = rt.cache.task_states(&f.id)?;
            let (changed, all) = backend.list_tasks(&f.id, &known).await?;
            let all: HashSet<String> = all.into_iter().collect();
            let gone: Vec<String> = known.keys().filter(|k| !all.contains(*k)).cloned().collect();
            rt.cache.delete_tasks(&gone)?;
            rt.cache.put_tasks(&changed)?;
        }
    }
    Ok(())
}

/// Sincroniza las carpetas de calendario, contactos y tareas. `only`: limitar a un tipo.
pub async fn sync_pim(app: &AppHandle, rt: &Arc<AccountRuntime>, only: Option<&str>) -> Result<()> {
    let Ok(backend) = rt.backend() else { return Ok(()) };
    let Ok(_guard) = rt.pim_lock.try_lock() else { return Ok(()) };
    let folders = backend.pim_folders().await?;
    rt.cache.replace_pim_folders(&folders)?;
    notify(app, &rt.id, "folders");
    let (from, to) = rt.pim_range();
    rt.cache.purge_events_outside(from, to)?;
    let mut errors = vec![];
    for f in folders.iter().filter(|f| only.is_none_or(|k| k == f.kind)) {
        match sync_folder(rt, &backend, f, from, to).await {
            Ok(()) => notify(app, &rt.id, &f.kind),
            Err(e) => errors.push(format!("{}: {e}", f.name)),
        }
    }
    if only.is_none() {
        rt.mark_pim_synced();
    }
    if let Some(e) = errors.first() {
        bail!("{e}");
    }
    Ok(())
}

pub fn spawn_sync_pim(app: AppHandle, rt: Arc<AccountRuntime>, only: Option<String>) {
    tauri::async_runtime::spawn(async move {
        if let Err(e) = crate::backends::in_background(sync_pim(&app, &rt, only.as_deref())).await {
            notify_error(&app, &rt.id, e.to_string());
        }
    });
}
