//! Motor de sincronización (modo de intercambio en caché).
//!
//! Para cada carpeta se obtiene del servidor la lista de elementos dentro de la ventana de caché
//! (id, ChangeKey, leído, marca) y se concilia con SQLite: se descargan los nuevos (más recientes
//! primero), se actualizan los cambiados y se eliminan los que ya no existen. Todo lo descargado
//! se indexa en Tantivy para la búsqueda instantánea.
use std::collections::HashSet;
use std::sync::Arc;

use anyhow::Result;
use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::backends::Backend;
use crate::html;
use crate::models::{Folder, FullMessage};
use crate::state::AccountRuntime;

#[derive(Clone, Serialize)]
struct Progress<'a> {
    account: &'a str,
    text: String,
    busy: bool,
}

#[derive(Clone, Serialize)]
pub struct Changed<'a> {
    pub account: &'a str,
    pub folder: &'a str,
}

pub fn progress(app: &AppHandle, rt: &AccountRuntime, text: impl Into<String>, busy: bool) {
    let _ = app.emit("sync-progress", Progress { account: &rt.id, text: text.into(), busy });
}

pub fn notify_folders(app: &AppHandle, account: &str) {
    let _ = app.emit("folders-changed", Changed { account, folder: "" });
}

pub fn notify_messages(app: &AppHandle, account: &str, folder: &str) {
    let _ = app.emit("messages-changed", Changed { account, folder });
}

fn kind_rank(k: &str) -> u8 {
    match k {
        "inbox" => 0,
        "sent" => 1,
        "drafts" => 2,
        "archive" => 3,
        "folder" => 4,
        "deleted" => 5,
        "junk" => 6,
        _ => 7,
    }
}

/// Prepara mensajes para la caché: texto plano (vista previa e índice).
pub fn prepare(items: Vec<FullMessage>) -> Vec<(FullMessage, String)> {
    items
        .into_iter()
        .map(|m| {
            let text = html::to_text(&m.body_html);
            (m, text)
        })
        .collect()
}

pub fn store_messages(rt: &AccountRuntime, items: Vec<FullMessage>) -> Result<()> {
    let prepared = prepare(items);
    let for_cache: Vec<(FullMessage, String)> =
        prepared.iter().map(|(m, t)| (m.clone(), html::preview(t))).collect();
    rt.cache.insert_messages(&for_cache)?;
    rt.index.add(&prepared)?;
    rt.index.commit()?;
    // Libreta de direcciones: remitentes y destinatarios de todo lo descargado
    let own = rt.email();
    let mut uses = vec![];
    for (m, _) in &prepared {
        let rcpt: Vec<_> = m.to.iter().chain(m.cc.iter()).cloned().collect();
        uses.extend(crate::addressbook::usages(&m.sender, &rcpt, m.received, &own));
    }
    let _ = rt.book.record(&uses);
    Ok(())
}

/// Reconstruye el índice de búsqueda desde la caché si no contiene todos los mensajes
/// (índice de una versión anterior, dañado o interrumpido por un cierre inesperado).
pub fn reindex_if_needed(app: &AppHandle, rt: &AccountRuntime) -> Result<bool> {
    let (total, _) = rt.cache.stats();
    if rt.index.num_docs() as i64 == total {
        return Ok(false);
    }
    rt.index.clear()?;
    let mut offset = 0;
    loop {
        let batch = rt.cache.for_index(offset, 500)?;
        if batch.is_empty() {
            break;
        }
        offset += batch.len() as i64;
        rt.index.add(&prepare(batch))?;
        if offset % 5000 == 0 {
            rt.index.commit()?;
            progress(app, rt, format!("Indexando para la búsqueda ({offset} de {total})…"), true);
        }
    }
    rt.index.commit()?;
    progress(app, rt, format!("Índice de búsqueda actualizado: {total} mensajes."), false);
    Ok(true)
}

/// Aplica la ventana de caché: elimina los mensajes anteriores a la fecha límite.
pub fn apply_window(rt: &AccountRuntime) -> Result<usize> {
    if let Some(cutoff) = rt.cutoff() {
        let removed = rt.cache.purge_older_than(cutoff)?;
        if !removed.is_empty() {
            rt.index.delete(&removed);
            rt.index.commit()?;
        }
        return Ok(removed.len());
    }
    Ok(0)
}

/// Revisión rápida: solo el correo recibido en estos últimos días.
const RECENT_SECS: i64 = 3 * 86400;

/// Última revisión completa de una carpeta: cuántos elementos (y no leídos) tiene el servidor que
/// no están en la caché (los anteriores a la ventana de caché) y cuándo se hizo. Si la caché sigue
/// cuadrando con los contadores del servidor, no ha cambiado nada antiguo y basta con revisar lo
/// reciente.
struct Listed {
    off_total: i64,
    off_unread: i64,
    at: i64,
}

fn listed_key(folder_id: &str) -> String {
    format!("listed:{folder_id}")
}

fn get_listed(rt: &AccountRuntime, folder_id: &str) -> Option<Listed> {
    let v = rt.cache.meta_get(&listed_key(folder_id))?;
    let mut it = v.split(',').map(|x| x.parse::<i64>().ok());
    Some(Listed { off_total: it.next()??, off_unread: it.next()??, at: it.next()?? })
}

fn put_listed(rt: &AccountRuntime, folder_id: &str, l: &Listed) {
    let _ = rt.cache.meta_set(&listed_key(folder_id), &format!("{},{},{}", l.off_total, l.off_unread, l.at));
}

fn consistent(rt: &AccountRuntime, f: &Folder, l: &Listed) -> bool {
    let (n, u) = rt.cache.local_counts(&f.id);
    f.total - n == l.off_total && f.unread - u == l.off_unread
}

/// Revisión completa de una carpeta: todo lo que hay dentro de la ventana de caché.
pub async fn sync_folder(app: &AppHandle, rt: &Arc<AccountRuntime>, backend: &Backend, folder: &Folder) -> Result<()> {
    list_folder(app, rt, backend, folder, None).await?;
    let (n, u) = rt.cache.local_counts(&folder.id);
    put_listed(rt, &folder.id, &Listed { off_total: folder.total - n, off_unread: folder.unread - u, at: chrono::Utc::now().timestamp() });

    // Respondido / reenviado del correo que ya había en la Bandeja de entrada (una sola vez y solo
    // lo más reciente: el resto se va completando al abrirlo o cuando cambia)
    let fill_key = format!("verbfill:{}", folder.id);
    if folder.kind == "inbox" && rt.cache.meta_get(&fill_key).is_none() {
        rt.cache.meta_set(&fill_key, "1")?;
        let ids = rt.cache.unverbed_ids(&folder.id, 500)?;
        if !ids.is_empty() {
            if let Ok(found) = backend.verbs(&ids).await {
                let mut any = false;
                for (id, verb, when) in found.into_iter().filter(|x| x.1 != 0) {
                    rt.cache.set_verb(&id, verb, when)?;
                    any = true;
                }
                if any {
                    notify_messages(app, &rt.id, &folder.id);
                }
            }
        }
    }
    Ok(())
}

/// Revisión rápida: solo lo recibido en los últimos días (nuevos, leídos, marcas, respondidos).
async fn sync_recent(app: &AppHandle, rt: &Arc<AccountRuntime>, backend: &Backend, folder: &Folder) -> Result<()> {
    list_folder(app, rt, backend, folder, Some(chrono::Utc::now().timestamp() - RECENT_SECS)).await
}

/// En la sincronización automática: lo reciente y, si la caché ya no cuadra con los contadores del
/// servidor (se ha borrado, leído o movido algo antiguo), la carpeta entera. Con contadores que
/// cuadran solo se revisa lo reciente de la Bandeja de entrada y de la carpeta abierta (`recent`).
pub async fn sync_folder_auto(app: &AppHandle, rt: &Arc<AccountRuntime>, backend: &Backend, f: &Folder, recent: bool) -> Result<()> {
    let now = chrono::Utc::now().timestamp();
    let Some(l) = get_listed(rt, &f.id).filter(|l| now - l.at < recheck_secs(rt)) else {
        return sync_folder(app, rt, backend, f).await;
    };
    if consistent(rt, f, &l) {
        return if recent { sync_recent(app, rt, backend, f).await } else { Ok(()) };
    }
    sync_recent(app, rt, backend, f).await?;
    if consistent(rt, f, &l) {
        return Ok(());
    }
    sync_folder(app, rt, backend, f).await
}

/// Concilia la caché con el servidor. `window`: solo lo recibido desde entonces (revisión rápida);
/// si no, todo lo que hay dentro de la ventana de caché.
async fn list_folder(app: &AppHandle, rt: &Arc<AccountRuntime>, backend: &Backend, folder: &Folder, window: Option<i64>) -> Result<()> {
    let cutoff = rt.cutoff();
    let since = match (window, cutoff) {
        (Some(w), Some(c)) => Some(w.max(c)),
        (Some(w), None) => Some(w),
        (None, c) => c,
    };
    let remote = backend.list_states(&folder.id, since).await?;
    // En la revisión rápida solo se comparan (y se dan por borrados) los del mismo periodo
    let local = rt.cache.local_states(&folder.id, if window.is_some() { since } else { None })?;
    let remote_ids: HashSet<&str> = remote.iter().map(|r| r.id.as_str()).collect();

    let deleted: Vec<String> = local.keys().filter(|k| !remote_ids.contains(k.as_str())).cloned().collect();
    let mut changed = vec![];
    let mut new_items = vec![];
    for r in &remote {
        match local.get(&r.id) {
            Some(l) => {
                // Un 0 del servidor no borra el respondido que ya se conoce (algunos servidores no lo
                // devuelven al listar)
                if l.changekey != r.changekey || l.is_read != r.is_read || l.flagged != r.flagged || (r.verb != 0 && l.verb != r.verb) {
                    changed.push(r);
                }
            }
            None => new_items.push(r),
        }
    }
    if !deleted.is_empty() {
        rt.cache.delete_messages(&deleted)?;
        rt.index.delete(&deleted);
        rt.index.commit()?;
    }
    if !changed.is_empty() {
        rt.cache.update_states(&changed)?;
    }
    if !deleted.is_empty() || !changed.is_empty() {
        notify_messages(app, &rt.id, &folder.id);
    }

    new_items.sort_by(|a, b| b.received.cmp(&a.received));
    let total = new_items.len();
    let mut done = 0;
    for chunk in new_items.chunks(backend.fetch_batch()) {
        let ids: Vec<String> = chunk.iter().map(|s| s.id.clone()).collect();
        let mut items = backend.get_items(&ids, &folder.id).await?;
        for m in items.iter_mut() {
            m.folder_id = folder.id.clone();
        }
        done += chunk.len();
        if folder.kind == "inbox" {
            crate::notify::emit_new_mail(app, &rt.id, &items);
        }
        // Base de datos, índice de búsqueda y texto: trabajo pesado y bloqueante, fuera de los hilos
        // que atienden a la interfaz
        let rt2 = rt.clone();
        tauri::async_runtime::spawn_blocking(move || store_messages(&rt2, items)).await.map_err(|e| anyhow::anyhow!("{e}"))??;
        notify_messages(app, &rt.id, &folder.id);
        progress(app, rt, format!("Actualizando {} ({done} de {total})…", folder.name), true);
    }
    rt.cache.set_folder_synced(&folder.id, chrono::Utc::now().timestamp())?;

    // Respondido / reenviado: si el servidor no lo devuelve al listar, se pide aparte para los
    // mensajes que han cambiado (responder desde Outlook o el móvil cambia el mensaje)
    let ids: Vec<String> = changed
        .iter()
        .filter(|r| r.verb == 0 && local.get(&r.id).is_some_and(|l| l.verb == 0 && l.changekey != r.changekey))
        .map(|r| r.id.clone())
        .take(100)
        .collect();
    if !ids.is_empty() {
        if let Ok(found) = backend.verbs(&ids).await {
            let mut any = false;
            for (id, verb, when) in found {
                if verb != 0 {
                    rt.cache.set_verb(&id, verb, when)?;
                    any = true;
                }
            }
            if any {
                notify_messages(app, &rt.id, &folder.id);
            }
        }
    }
    Ok(())
}

/// Árbol de carpetas y contadores del servidor (una petición), guardados en la caché.
pub async fn refresh_folders(app: &AppHandle, rt: &Arc<AccountRuntime>, backend: &Backend) -> Result<Vec<Folder>> {
    let folders = backend.list_folders().await?;
    // Salvaguarda: una lista vacía casi siempre es un fallo del servidor, no un buzón sin carpetas.
    // Sustituir por ella borraría toda la caché.
    if folders.is_empty() && !rt.cache.folders()?.is_empty() {
        anyhow::bail!("El servidor no devolvió ninguna carpeta; se conserva la caché local");
    }
    let removed = rt.cache.replace_folders(&folders)?;
    if !removed.is_empty() {
        rt.index.delete(&removed);
        rt.index.commit()?;
    }
    notify_folders(app, &rt.id);
    Ok(folders)
}

/// Sincroniza una cuenta. `full`: todas las carpetas; si no, carpeta activa y Bandeja de entrada.
/// `skip_unchanged`: en la completa, saltar las carpetas cuyos contadores no han cambiado (la
/// automática; «Enviar y recibir» las revisa todas).
pub async fn sync_account(app: &AppHandle, rt: &Arc<AccountRuntime>, full: bool, skip_unchanged: bool) -> Result<()> {
    let Ok(backend) = rt.backend() else { return Ok(()) };
    let Ok(_guard) = rt.sync_lock.try_lock() else { return Ok(()) };

    // Lo que sale ahora de la ventana de caché sigue en el servidor: pasa a contar como «no está en
    // la caché» en cada carpeta, para que no parezca un cambio y obligue a revisarla entera
    let aging = rt.cutoff().map(|c| rt.cache.counts_older_than(c)).unwrap_or_default();
    if apply_window(rt)? > 0 {
        for (id, (n, u)) in aging {
            if let Some(mut l) = get_listed(rt, &id) {
                l.off_total += n;
                l.off_unread += u;
                put_listed(rt, &id, &l);
            }
        }
        notify_messages(app, &rt.id, "");
    }
    progress(app, rt, "Actualizando carpetas…", true);
    // Contadores anteriores: en la sincronización completa se saltan las carpetas que no han cambiado
    let before: std::collections::HashMap<String, (i64, i64)> =
        rt.cache.folders()?.into_iter().map(|f| (f.id, (f.unread, f.total))).collect();
    let folders = refresh_folders(app, rt, &backend).await?;

    let active = rt.active_folder.lock().unwrap().clone();
    let mut list: Vec<&Folder> = folders
        .iter()
        .filter(|f| full || f.kind == "inbox" || Some(&f.id) == active.as_ref())
        .collect();
    list.sort_by_key(|f| (Some(&f.id) != active.as_ref(), kind_rank(&f.kind), f.name.to_lowercase()));

    let mut errors = vec![];
    for f in list {
        let main = f.kind == "inbox" || Some(&f.id) == active.as_ref();
        let r = if !full {
            // Cada minuto: solo lo reciente de la Bandeja de entrada y la carpeta abierta (en las
            // carpetas grandes, repasarlas enteras eran decenas de peticiones cada minuto)
            sync_recent(app, rt, &backend, f).await
        } else if skip_unchanged {
            // Cada 10 minutos: entera solo si la caché ya no cuadra con el servidor o hace una hora
            if !main && before.get(&f.id) == Some(&(f.unread, f.total)) && get_listed(rt, &f.id).is_some_and(|l| chrono::Utc::now().timestamp() - l.at < recheck_secs(rt)) {
                continue;
            }
            sync_folder_auto(app, rt, &backend, f, main).await
        } else {
            // «Enviar y recibir» y el arranque: todo
            sync_folder(app, rt, &backend, f).await
        };
        if let Err(e) = r {
            errors.push(format!("{}: {e}", f.name));
        }
    }
    if full {
        rt.mark_full_synced();
        // Calendario, contactos y tareas en paralelo, sin bloquear el correo
        crate::pim_sync::spawn_sync_pim(app.clone(), rt.clone(), None);
        // Direcciones del correo antiguo que queda fuera de la caché (una sola vez por cuenta)
        crate::harvest::spawn_harvest(app.clone(), rt.clone());
    }
    if errors.is_empty() {
        progress(app, rt, "Todas las carpetas están actualizadas.", false);
        rt.set_status(app, "connected", "");
    } else {
        progress(app, rt, format!("Error al sincronizar: {}", errors[0]), false);
    }
    Ok(())
}

pub async fn sync_one(app: &AppHandle, rt: &Arc<AccountRuntime>, folder_id: &str) -> Result<()> {
    let Ok(backend) = rt.backend() else { return Ok(()) };
    let Ok(_guard) = rt.sync_lock.try_lock() else { return Ok(()) };
    let folders = rt.cache.folders()?;
    if let Some(f) = folders.iter().find(|f| f.id == folder_id) {
        let r = sync_folder(app, rt, &backend, f).await;
        progress(app, rt, "Todas las carpetas están actualizadas.", false);
        r?;
    }
    Ok(())
}

/// Actualiza una carpeta tras una acción del usuario (mover, eliminar…). A diferencia de
/// sync_one, si hay otra sincronización en curso espera a que termine en lugar de omitirla:
/// así la carpeta de destino (p. ej. Elementos eliminados) muestra siempre el elemento.
///
/// Con los avisos en tiempo real abiertos no hace falta: Exchange avisa en un segundo del cambio en
/// las dos carpetas y se actualizan solas. Sin avisos: contadores del servidor (una petición) y solo
/// lo que no cuadra.
pub async fn sync_after_action(app: &AppHandle, rt: &Arc<AccountRuntime>, folder_ids: &[String]) -> Result<()> {
    if folder_ids.is_empty() || push_live(rt) {
        return Ok(());
    }
    let Ok(backend) = rt.backend() else { return Ok(()) };
    let _guard = rt.sync_lock.lock().await;
    let r = async {
        let folders = refresh_folders(app, rt, &backend).await?;
        for f in folders.iter().filter(|f| folder_ids.contains(&f.id)) {
            sync_folder_auto(app, rt, &backend, f, true).await?;
        }
        anyhow::Ok(())
    }
    .await;
    progress(app, rt, "Todas las carpetas están actualizadas.", false);
    r
}

/// Al abrir una carpeta: lo reciente si se revisó entera hace poco; si no, entera. Con los avisos
/// en tiempo real abiertos, la carpeta ya está al día: si la caché cuadra con los contadores del
/// servidor no se pregunta nada.
pub async fn sync_open(app: &AppHandle, rt: &Arc<AccountRuntime>, folder_id: &str) -> Result<()> {
    let Ok(backend) = rt.backend() else { return Ok(()) };
    let Ok(_guard) = rt.sync_lock.try_lock() else { return Ok(()) };
    let folders = rt.cache.folders()?;
    if let Some(f) = folders.iter().find(|f| f.id == folder_id) {
        let listed = get_listed(rt, &f.id).filter(|l| chrono::Utc::now().timestamp() - l.at < recheck_secs(rt));
        let r = match listed {
            Some(l) if push_live(rt) && consistent(rt, f, &l) => Ok(()),
            Some(_) => sync_recent(app, rt, &backend, f).await,
            None => sync_folder(app, rt, &backend, f).await,
        };
        // Siempre se da por terminada (si no, el indicador se quedaría girando)
        progress(app, rt, "Todas las carpetas están actualizadas.", false);
        r?;
    }
    Ok(())
}

fn push_live(rt: &AccountRuntime) -> bool {
    rt.push_live.load(std::sync::atomic::Ordering::SeqCst)
}

/// Cada cuánto se revisa entera una carpeta aunque cuadre. Con avisos en tiempo real, Exchange
/// avisa de todos los cambios de todas las carpetas: basta con una vez cada 12 horas.
fn recheck_secs(rt: &AccountRuntime) -> i64 {
    if push_live(rt) {
        12 * 3600
    } else {
        FULL_RECHECK_SECS
    }
}

pub fn spawn_sync_open(app: AppHandle, rt: Arc<AccountRuntime>, folder: String) {
    tauri::async_runtime::spawn(async move {
        if let Err(e) = sync_open(&app, &rt, &folder).await {
            progress(&app, &rt, format!("Error: {e}"), false);
        }
    });
}

/// Revisión completa de cada carpeta aunque la caché cuadre (marcas en correo antiguo, etc.)
const FULL_RECHECK_SECS: i64 = 3600;
/// Tiempo máximo de una sincronización. Las peticiones ya tienen su propio límite (2 min); esto es
/// solo una red de seguridad y debe dar de sobra para la primera descarga de un buzón grande (si
/// cortara una sincronización larga pero sana, volvería a empezar una y otra vez).
const SYNC_LIMIT: std::time::Duration = std::time::Duration::from_secs(90 * 60);

/// Sincronización de fondo con tiempo límite.
async fn guarded_sync(app: &AppHandle, rt: &Arc<AccountRuntime>, full: bool, skip_unchanged: bool) -> Result<()> {
    match tokio::time::timeout(SYNC_LIMIT, crate::backends::in_background(sync_account(app, rt, full, skip_unchanged))).await {
        Ok(r) => r,
        Err(_) => anyhow::bail!("La sincronización tardaba demasiado y se ha interrumpido; se reintentará en un minuto."),
    }
}

pub fn spawn_sync(app: AppHandle, rt: Arc<AccountRuntime>, full: bool) {
    tauri::async_runtime::spawn(async move {
        if let Err(e) = guarded_sync(&app, &rt, full, false).await {
            progress(&app, &rt, format!("Error: {e}"), false);
            rt.set_status(&app, "error", &e.to_string());
        }
    });
}

pub fn spawn_sync_one(app: AppHandle, rt: Arc<AccountRuntime>, folder: String) {
    tauri::async_runtime::spawn(async move {
        if let Err(e) = sync_one(&app, &rt, &folder).await {
            progress(&app, &rt, format!("Error: {e}"), false);
        }
    });
}

/// Bucle en segundo plano: rápida cada 60 s y completa cada 10 min. Con avisos en tiempo real
/// (Exchange por EWS) solo la completa, cada 30 min, como red de seguridad.
pub fn start_background(app: AppHandle, state: Arc<crate::state::AppState>) {
    // Avisos en tiempo real en cuanto cada cuenta está conectada (sin esperar al primer minuto)
    {
        let (app, state) = (app.clone(), state.clone());
        tauri::async_runtime::spawn(async move {
            let mut tick = tokio::time::interval(std::time::Duration::from_secs(10));
            loop {
                tick.tick().await;
                for rt in state.all().iter().filter(|rt| rt.connected()) {
                    crate::push::ensure(&app, &state, rt);
                }
            }
        });
    }
    tauri::async_runtime::spawn(async move {
        let mut tick = tokio::time::interval(std::time::Duration::from_secs(60));
        tick.tick().await;
        loop {
            tick.tick().await;
            // Cada cuenta por su lado: una que no responde no detiene a las demás (si la anterior
            // sincronización de una cuenta sigue en curso, esta se omite)
            for rt in state.all() {
                if rt.connected() {
                    // Exchange (EWS): avisos en tiempo real. Con la conexión de avisos abierta no se
                    // pregunta cada minuto; solo una revisión de seguridad cada 30 minutos.
                    crate::push::ensure(&app, &state, &rt);
                    let live = rt.push_live.load(std::sync::atomic::Ordering::SeqCst);
                    let full = rt.needs_full_sync(if live { 1800 } else { 600 });
                    if live && !full {
                        continue;
                    }
                    let app = app.clone();
                    tauri::async_runtime::spawn(async move {
                        if let Err(e) = guarded_sync(&app, &rt, full, true).await {
                            progress(&app, &rt, format!("Error: {e}"), false);
                        }
                    });
                }
            }
        }
    });
}
