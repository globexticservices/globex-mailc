//! Recopilación de direcciones para la libreta de autocompletado.
//!
//! 1. Desde la caché local (una vez por cuenta, al arrancar): todo el correo ya descargado.
//! 2. Desde el servidor (una vez por cuenta, tras la primera sincronización completa): el correo más antiguo que
//!    queda fuera del periodo en caché. De las carpetas de correo recibido basta con el remitente (consulta ligera);
//!    de Elementos enviados se leen los destinatarios.
//!
//! Después, cada mensaje que se sincroniza o se envía actualiza la libreta.
use std::collections::HashSet;
use std::sync::{Arc, LazyLock, Mutex};

use anyhow::Result;
use tauri::{AppHandle, Emitter};

use crate::addressbook::usages;
use crate::state::AccountRuntime;

/// Máximo de mensajes por carpeta que se recorren en el servidor.
const MAX_PER_FOLDER: usize = 20_000;
const PAGE: usize = 250;

static RUNNING: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(|| Mutex::new(HashSet::new()));

pub fn backfill_from_cache(rt: &AccountRuntime) -> Result<()> {
    let key = format!("cache:{}", rt.id);
    if rt.book.is_done(&key) {
        return Ok(());
    }
    let own = rt.email();
    let mut offset = 0;
    loop {
        let rows = rt.cache.address_rows(offset, 2000)?;
        if rows.is_empty() {
            break;
        }
        offset += rows.len() as i64;
        let mut uses = vec![];
        for (sender, rcpt, ts) in &rows {
            uses.extend(usages(sender, rcpt, *ts, &own));
        }
        rt.book.record(&uses)?;
    }
    rt.book.set_done(&key);
    Ok(())
}

async fn harvest_server(app: &AppHandle, rt: &AccountRuntime) -> Result<()> {
    let key = format!("server:{}", rt.id);
    // Con todo el buzón en caché no hay correo antiguo que recorrer
    let Some(cutoff) = rt.cutoff() else {
        rt.book.set_done(&key);
        return Ok(());
    };
    if rt.book.is_done(&key) {
        return Ok(());
    }
    let backend = rt.backend()?;
    let own = rt.email();
    let me = crate::models::Address { name: String::new(), email: own.clone() };
    let before = rt.book.count();
    for f in rt.cache.folders()? {
        if matches!(f.kind.as_str(), "deleted" | "junk" | "drafts" | "outbox") {
            continue;
        }
        let mut offset = 0;
        while offset < MAX_PER_FOLDER {
            let uses: Vec<_> = if f.kind == "sent" {
                let page = backend.sent_recipients(&f.id, Some(cutoff), offset, PAGE).await?;
                offset += page.len();
                if page.is_empty() {
                    break;
                }
                page.iter().flat_map(|(rcpt, ts)| usages(&me, rcpt, *ts, &own)).collect()
            } else {
                let page = backend.list_older(&f.id, Some(cutoff), offset, PAGE).await?;
                offset += page.len();
                if page.is_empty() {
                    break;
                }
                page.iter().flat_map(|m| usages(&m.sender, &[], m.received, &own)).collect()
            };
            rt.book.record(&uses)?;
        }
    }
    rt.book.set_done(&key);
    let added = rt.book.count() - before;
    if added > 0 {
        let _ = app.emit(
            "sync-progress",
            serde_json::json!({ "account": rt.id, "text": format!("Libreta de direcciones: {added} direcciones nuevas del correo antiguo."), "busy": false }),
        );
    }
    Ok(())
}

pub fn spawn_harvest(app: AppHandle, rt: Arc<AccountRuntime>) {
    if rt.book.is_done(&format!("server:{}", rt.id)) || !RUNNING.lock().unwrap().insert(rt.id.clone()) {
        return;
    }
    tauri::async_runtime::spawn(async move {
        if let Err(e) = crate::backends::in_background(harvest_server(&app, &rt)).await {
            eprintln!("Recopilación de direcciones de {}: {e}", rt.id);
        }
        RUNNING.lock().unwrap().remove(&rt.id);
    });
}
