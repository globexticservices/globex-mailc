//! Comandos Tauri invocados desde la interfaz.
use std::path::PathBuf;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};
#[cfg(desktop)]
use tauri::{WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

use crate::accounts::{uses_password, AccountConfig, AUTH_GOOGLE, TYPE_EWS, TYPE_GRAPH, TYPE_IMAP, TYPE_POP3};
use crate::backends::{ews::EwsClient, google::GoogleAuth, graph::GraphClient, imap::ImapClient, oauth::Opener, pop3::Pop3Client, Backend};
use crate::html;
use crate::models::{FileData, Folder, MailRule, MessageSummary, MessageView, OutgoingMessage, RuleRun, SearchQuery, Suggestion};
use crate::state::{AccountRuntime, AccountView, AppState};
use crate::sync;

type Res<T> = Result<T, String>;
type St<'a> = State<'a, Arc<AppState>>;

fn e<E: std::fmt::Display>(err: E) -> String {
    err.to_string()
}

fn opener(app: &AppHandle) -> Opener {
    let app = app.clone();
    Arc::new(move |url: String| {
        let _ = app.opener().open_url(url, None::<&str>);
    })
}

fn make_backend(app: &AppHandle, state: &AppState, cfg: &AccountConfig, password: Option<String>) -> anyhow::Result<Backend> {
    Ok(match cfg.kind.as_str() {
        TYPE_EWS => Backend::Ews(EwsClient::new(cfg.clone(), password.unwrap_or_default())?),
        TYPE_GRAPH => Backend::Graph(GraphClient::new(cfg.clone(), state.store.clone(), opener(app))?),
        TYPE_IMAP => {
            let google = (cfg.auth_type == AUTH_GOOGLE)
                .then(|| GoogleAuth::new(state.store.clone(), cfg.secret_id(), cfg.login_email(), opener(app)))
                .transpose()?;
            Backend::Imap(ImapClient::new(cfg.clone(), password.unwrap_or_default(), google)?)
        }
        TYPE_POP3 => Backend::Pop3(Pop3Client::new(cfg.clone(), password.unwrap_or_default(), state.store.account_dir(&cfg.id))?),
        k => anyhow::bail!("Tipo de cuenta desconocido: {k}"),
    })
}

/// Conecta una cuenta ya cargada. Para EWS sin contraseña guardada devuelve estado "needs_password".
pub async fn connect_runtime(app: &AppHandle, state: &AppState, rt: &Arc<AccountRuntime>, password: Option<String>) -> anyhow::Result<()> {
    let cfg = rt.cfg();
    let password = if uses_password(&cfg) {
        match password.or_else(|| state.store.get_secret(cfg.secret_id(), "password")) {
            Some(p) => Some(p),
            None => {
                rt.set_status(app, "needs_password", "Escriba la contraseña para conectar");
                return Ok(());
            }
        }
    } else {
        None
    };
    rt.set_status(app, "connecting", "Conectando…");
    let backend = make_backend(app, state, &cfg, password)?;
    match backend.connect().await {
        Ok(name) => {
            *rt.name.lock().unwrap() = name;
            *rt.backend.write().unwrap() = Some(Arc::new(backend));
            rt.set_status(app, "connected", "");
            sync::spawn_sync(app.clone(), rt.clone(), true);
            Ok(())
        }
        Err(err) => {
            rt.set_status(app, "error", &err.to_string());
            Err(err)
        }
    }
}

// ====================================================================== cuentas
#[tauri::command]
pub fn list_accounts(state: St) -> Vec<AccountView> {
    state.all().iter().map(|a| a.view()).collect()
}

#[derive(Deserialize)]
pub struct NewAccount {
    kind: String,
    email: String,
    #[serde(default)]
    display_name: String,
    #[serde(default)]
    username: String,
    #[serde(default)]
    password: String,
    #[serde(default)]
    server: String,
    #[serde(default)]
    ews_url: String,
    #[serde(default)]
    auth_type: String,
    #[serde(default = "yes")]
    verify_ssl: bool,
    #[serde(default)]
    client_id: String,
    #[serde(default)]
    tenant: String,
    #[serde(default = "twelve")]
    cache_months: u32,
    #[serde(default = "yes")]
    remember_password: bool,
    #[serde(default)]
    in_host: String,
    #[serde(default)]
    in_port: u16,
    #[serde(default)]
    in_security: String,
    #[serde(default)]
    smtp_host: String,
    #[serde(default)]
    smtp_port: u16,
    #[serde(default)]
    smtp_security: String,
}
fn yes() -> bool {
    true
}
fn twelve() -> u32 {
    12
}

#[tauri::command]
pub async fn add_account(app: AppHandle, state: St<'_>, input: NewAccount) -> Res<AccountView> {
    let email = input.email.trim().to_string();
    if state
        .all()
        .iter()
        .any(|a| a.cfg().email.eq_ignore_ascii_case(&email) && a.cfg().kind == input.kind && !a.cfg().is_extra())
    {
        return Err("Esa cuenta ya está configurada".into());
    }
    let cfg = AccountConfig {
        id: uuid::Uuid::new_v4().simple().to_string(),
        kind: input.kind.clone(),
        email,
        display_name: input.display_name.trim().into(),
        username: input.username.trim().into(),
        server: input.server.trim().into(),
        ews_url: input.ews_url.trim().into(),
        auth_type: if input.auth_type.is_empty() { "NTLM".into() } else { input.auth_type.clone() },
        verify_ssl: input.verify_ssl,
        client_id: input.client_id.trim().into(),
        tenant: if input.tenant.trim().is_empty() { "organizations".into() } else { input.tenant.trim().into() },
        cache_months: input.cache_months,
        owner: String::new(),
        owner_email: String::new(),
        in_host: input.in_host.trim().into(),
        in_port: input.in_port,
        in_security: input.in_security.clone(),
        smtp_host: input.smtp_host.trim().into(),
        smtp_port: input.smtp_port,
        smtp_security: input.smtp_security.clone(),
    };
    let pw = uses_password(&cfg).then(|| input.password.clone());
    let backend = make_backend(&app, &state, &cfg, pw.clone()).map_err(e)?;
    let name = match backend.connect().await {
        Ok(n) => n,
        Err(err) => {
            state.store.delete_secrets(&cfg.id);
            return Err(err.to_string());
        }
    };
    if let Some(p) = pw.filter(|_| input.remember_password) {
        state.store.set_secret(&cfg.id, "password", &p).map_err(e)?;
    }
    let rt = AccountRuntime::open(&state.store, cfg.clone(), state.book.clone()).map_err(e)?;
    *rt.name.lock().unwrap() = name;
    *rt.backend.write().unwrap() = Some(Arc::new(backend));
    state.accounts.write().unwrap().insert(cfg.id.clone(), rt.clone());
    state.order.write().unwrap().push(cfg.id.clone());
    state.save().map_err(e)?;
    rt.set_status(&app, "connected", "");
    sync::spawn_sync(app.clone(), rt.clone(), true);
    Ok(rt.view())
}

#[tauri::command]
pub async fn connect_account(app: AppHandle, state: St<'_>, id: String, password: Option<String>, remember: bool) -> Res<AccountView> {
    let rt = state.get(&id)?;
    let secret_id = rt.cfg().secret_id().to_string();
    if let (Some(p), true) = (&password, remember) {
        state.store.set_secret(&secret_id, "password", p).map_err(e)?;
    }
    connect_runtime(&app, &state, &rt, password.clone()).await.map_err(e)?;
    // Los buzones adicionales de la misma cuenta (y la principal) usan las mismas credenciales
    for other in state.all() {
        let c = other.cfg();
        if other.id != id && c.secret_id() == secret_id && !other.connected() {
            let (app, state, pw) = (app.clone(), state.inner().clone(), password.clone());
            tauri::async_runtime::spawn(async move {
                let _ = connect_runtime(&app, &state, &other, pw).await;
            });
        }
    }
    Ok(rt.view())
}

#[tauri::command]
pub async fn remove_account(state: St<'_>, id: String) -> Res<()> {
    // Al quitar una cuenta principal se quitan también sus buzones adicionales
    let extras: Vec<String> = state.all().iter().filter(|a| a.cfg().owner == id).map(|a| a.id.clone()).collect();
    for x in extras {
        Box::pin(remove_account(state.clone(), x)).await?;
    }
    let rt = state.accounts.write().unwrap().remove(&id);
    state.order.write().unwrap().retain(|x| x != &id);
    state.save().map_err(e)?;
    state.store.delete_secrets(&id);
    if let Some(rt) = rt {
        let _guard = rt.sync_lock.lock().await;
        drop(_guard);
        drop(rt);
    }
    let _ = std::fs::remove_dir_all(state.store.account_dir(&id));
    Ok(())
}

#[derive(Deserialize)]
pub struct AccountSettings {
    display_name: Option<String>,
    cache_months: Option<u32>,
}

#[tauri::command]
pub async fn update_account(app: AppHandle, state: St<'_>, id: String, settings: AccountSettings) -> Res<AccountView> {
    let rt = state.get(&id)?;
    let mut resync = false;
    {
        let mut cfg = rt.cfg.write().unwrap();
        if let Some(n) = settings.display_name {
            cfg.display_name = n.trim().to_string();
            if !cfg.display_name.is_empty() {
                *rt.name.lock().unwrap() = cfg.display_name.clone();
            }
        }
        if let Some(m) = settings.cache_months {
            if m != cfg.cache_months {
                cfg.cache_months = m;
                resync = true;
            }
        }
    }
    state.save().map_err(e)?;
    if resync {
        sync::apply_window(&rt).map_err(e)?;
        rt.cache.vacuum();
        sync::notify_messages(&app, &id, "");
        sync::spawn_sync(app.clone(), rt.clone(), true);
    }
    rt.set_status(&app, if rt.connected() { "connected" } else { "disconnected" }, "");
    Ok(rt.view())
}

#[tauri::command]
pub async fn rebuild_cache(app: AppHandle, state: St<'_>, id: String) -> Res<()> {
    let rt = state.get(&id)?;
    {
        let _g = rt.sync_lock.lock().await;
        let _p = rt.pim_lock.lock().await;
        rt.cache.clear_messages().map_err(e)?;
        rt.cache.clear_pim().map_err(e)?;
        rt.index.clear().map_err(e)?;
        rt.cache.vacuum();
    }
    sync::notify_messages(&app, &id, "");
    sync::spawn_sync(app, rt, true);
    Ok(())
}

#[derive(Serialize)]
pub struct CacheInfo {
    path: String,
    size_bytes: u64,
    messages: i64,
    oldest: i64,
    indexed: u64,
    cutoff: Option<i64>,
    events: i64,
    contacts: i64,
    tasks: i64,
}

#[tauri::command]
pub fn cache_info(state: St, id: String) -> Res<CacheInfo> {
    let rt = state.get(&id)?;
    let dir = state.store.account_dir(&id);
    let size = dir_size(&dir);
    let (messages, oldest) = rt.cache.stats();
    let (events, contacts, tasks) = rt.cache.pim_stats();
    Ok(CacheInfo {
        events,
        contacts,
        tasks,
        path: dir.join("cache.sqlite").display().to_string(),
        size_bytes: size,
        messages,
        oldest,
        indexed: rt.index.num_docs(),
        cutoff: rt.cutoff(),
    })
}

fn dir_size(p: &std::path::Path) -> u64 {
    let Ok(rd) = std::fs::read_dir(p) else { return 0 };
    rd.flatten()
        .map(|en| {
            let path = en.path();
            if path.is_dir() { dir_size(&path) } else { en.metadata().map(|m| m.len()).unwrap_or(0) }
        })
        .sum()
}

#[tauri::command]
pub fn sync_now(app: AppHandle, state: St, id: Option<String>) {
    for rt in state.all() {
        if id.as_ref().is_none_or(|i| i == &rt.id) {
            sync::spawn_sync(app.clone(), rt, true);
        }
    }
}

// ====================================================================== carpetas y lista
#[tauri::command]
pub fn get_folders(state: St, account: String) -> Res<Vec<Folder>> {
    state.get(&account)?.cache.folders().map_err(e)
}

#[tauri::command]
pub fn set_active_folder(app: AppHandle, state: St, account: String, folder: String) -> Res<()> {
    let rt = state.get(&account)?;
    *rt.active_folder.lock().unwrap() = Some(folder.clone());
    let last = rt.cache.folder_last_sync(&folder);
    if rt.connected() && chrono::Utc::now().timestamp() - last > 30 {
        sync::spawn_sync_open(app, rt, folder);
    }
    Ok(())
}

#[derive(Serialize)]
pub struct ListResult {
    items: Vec<MessageSummary>,
    total_cached: i64,
    server_total: i64,
    cutoff: Option<i64>,
}

#[tauri::command]
/// `sort`: date, from, to, subject, size, importance, flagged, attachments, unread. `dir`: asc o desc.
pub fn list_messages(state: St, account: String, folder: String, filter: String, offset: i64, limit: i64, sort: Option<String>, dir: Option<String>) -> Res<ListResult> {
    let rt = state.get(&account)?;
    let items = rt.cache.list(&folder, &filter, sort.as_deref().unwrap_or("date"), dir.as_deref().unwrap_or("desc"), offset, limit).map_err(e)?;
    let total_cached = rt.cache.count(&folder, &filter).map_err(e)?;
    let server_total = rt
        .cache
        .folders()
        .map_err(e)?
        .into_iter()
        .find(|f| f.id == folder)
        .map(|f| f.total)
        .unwrap_or(0);
    Ok(ListResult { items, total_cached, server_total, cutoff: rt.cutoff() })
}

#[tauri::command]
pub async fn list_older(state: St<'_>, account: String, folder: String, offset: usize, limit: usize) -> Res<Vec<MessageSummary>> {
    let rt = state.get(&account)?;
    let b = rt.backend().map_err(e)?;
    b.list_older(&folder, rt.cutoff(), offset, limit).await.map_err(e)
}

/// Búsqueda en la caché local: texto (Tantivy) más filtros de fecha y estado.
#[tauri::command]
pub fn search(state: St, account: String, query: SearchQuery) -> Res<Vec<MessageSummary>> {
    let rt = state.get(&account)?;
    let p = crate::search::parse(&query);
    if p.is_empty() {
        return Ok(vec![]);
    }
    let mut items = match rt.index.search_parsed(&p, 5000).map_err(e)? {
        Some(ids) => {
            let mut v = rt.cache.summaries(&ids).map_err(e)?;
            v.retain(|m| p.matches(m));
            v
        }
        None => rt.cache.filter_search(&p.q, 500).map_err(e)?,
    };
    items.sort_by(|a, b| b.received.cmp(&a.received));
    items.truncate(500);
    Ok(items)
}

/// Búsqueda en el servidor (incluye el correo fuera de la caché), con los mismos criterios.
#[tauri::command]
pub async fn search_server(state: St<'_>, account: String, query: SearchQuery) -> Res<Vec<MessageSummary>> {
    let rt = state.get(&account)?;
    let b = rt.backend().map_err(e)?;
    let p = crate::search::parse(&query);
    let q = p.server_query(b.is_graph());
    if q.trim().is_empty() {
        return Err("Para buscar en el servidor indique alguna palabra, remitente, destinatario, asunto, fecha o adjuntos.".into());
    }
    let all: Vec<String> = rt.cache.folders().map_err(e)?.into_iter().map(|f| f.id).collect();
    let mut items = b.search(&q, query.folder.as_deref(), &all).await.map_err(e)?;
    items.retain(|m| p.matches(m));
    Ok(items)
}

/// Autocompletado de destinatarios: contactos primero y después la libreta de direcciones
/// (todas las direcciones del correo enviado y recibido), sin repetir.
#[tauri::command]
pub fn suggest_addresses(state: St, prefix: String) -> Vec<Suggestion> {
    let prefix = prefix.trim();
    if prefix.is_empty() {
        return vec![];
    }
    let mut out: Vec<Suggestion> = vec![];
    for rt in state.all() {
        for a in rt.cache.contact_addresses(prefix, 8).unwrap_or_default() {
            let ad = crate::addressbook::parse_address(&a);
            out.push(Suggestion { name: ad.name, email: ad.email, source: "contact".into() });
        }
    }
    out.extend(state.book.suggest(prefix, 12).unwrap_or_default());
    let mut seen = std::collections::HashSet::new();
    out.retain(|s| !s.email.is_empty() && seen.insert(s.email.to_lowercase()));
    out.truncate(10);
    out
}

/// Quita una dirección de la libreta de autocompletado.
#[tauri::command]
pub fn forget_address(state: St, email: String) -> Res<()> {
    state.book.forget(&email).map_err(e)
}

/// Correo recibido en un intervalo (el día en curso, para la vista «Hoy»), sin enviados, borradores,
/// eliminados ni correo no deseado.
#[tauri::command]
pub fn today_messages(state: St, account: String, from: i64, to: i64) -> Res<Vec<MessageSummary>> {
    let rt = state.get(&account)?;
    rt.cache.between(from, to, &["sent", "drafts", "deleted", "junk", "outbox"]).map_err(e)
}

// ====================================================================== lectura
#[tauri::command]
pub async fn get_message(state: St<'_>, account: String, id: String) -> Res<MessageView> {
    let rt = state.get(&account)?;
    let cached = rt.cache.get(&id).map_err(e)?.filter(|m| !m.body_html.is_empty());
    let from_cache = cached.is_some();
    let m = match cached {
        Some(m) => m,
        None => {
            let b = rt.backend().map_err(e)?;
            let m = b.get_message(&id).await.map_err(e)?;
            let in_window = rt.cutoff().is_none_or(|c| m.received >= c);
            if in_window && rt.cache.folder_kind(&m.folder_id).is_some() {
                let _ = sync::store_messages(&rt, vec![m.clone()]);
            }
            m
        }
    };
    let mut body = m.body_html.clone();
    if html::has_cid(&body) {
        let mut parts = rt.cache.inline_parts(&m.id).unwrap_or_default();
        if parts.is_empty() {
            if let Ok(b) = rt.backend() {
                if let Ok(p) = b.inline_parts(&m).await {
                    if rt.cache.exists(&m.id) {
                        let _ = rt.cache.put_inline_parts(&m.id, &p);
                    }
                    parts = p;
                }
            }
        }
        body = html::inline_cids(&body, &parts);
    }
    let visible = m
        .attachments
        .iter()
        .filter(|a| !(a.is_inline && (a.content_id.as_ref().is_some_and(|c| body.contains(c.as_str())) || html::has_cid(&m.body_html))))
        .cloned()
        .collect();
    let sender_in_contacts = rt.cache.all_contact_emails().map(|s| s.contains(&m.sender.email.trim().to_lowercase())).unwrap_or(false);
    Ok(MessageView {
        id: m.id,
        folder_id: m.folder_id,
        subject: m.subject,
        sender: m.sender,
        to: m.to,
        cc: m.cc,
        received: m.received,
        is_read: m.is_read,
        flagged: m.flagged,
        importance: m.importance,
        body_html: body,
        attachments: visible,
        from_cache,
        meeting: m.meeting,
        sender_in_contacts,
        own_email: rt.email(),
        verb: m.verb,
        verb_time: m.verb_time,
    })
}

#[tauri::command]
pub async fn open_attachment(app: AppHandle, state: St<'_>, account: String, message: String, attachment: String, name: String, save_to: Option<String>) -> Res<String> {
    let rt = state.get(&account)?;
    let b = rt.backend().map_err(e)?;
    let data = b.get_attachment(&message, &attachment).await.map_err(e)?;
    let safe: String = name
        .chars()
        .map(|c| if "\\/:*?\"<>|".contains(c) || c.is_control() { '_' } else { c })
        .collect();
    let path = match save_to {
        Some(p) => PathBuf::from(p),
        None => {
            let dir = std::env::temp_dir().join("GlobexMailC").join(uuid::Uuid::new_v4().simple().to_string());
            std::fs::create_dir_all(&dir).map_err(e)?;
            dir.join(if safe.is_empty() { "adjunto".into() } else { safe })
        }
    };
    std::fs::write(&path, data).map_err(e)?;
    let p = path.display().to_string();
    if state_is_temp(&path) {
        app.opener().open_path(p.clone(), None::<&str>).map_err(e)?;
    }
    Ok(p)
}

fn state_is_temp(p: &std::path::Path) -> bool {
    p.starts_with(std::env::temp_dir().join("GlobexMailC"))
}

// ====================================================================== acciones
fn spawn_server<F>(app: AppHandle, rt: Arc<AccountRuntime>, folders: Vec<String>, fut: F)
where
    F: std::future::Future<Output = anyhow::Result<()>> + Send + 'static,
{
    tauri::async_runtime::spawn(async move {
        if let Err(err) = fut.await {
            use tauri::Emitter;
            let _ = app.emit("action-error", err.to_string());
            for f in &folders {
                sync::spawn_sync_one(app.clone(), rt.clone(), f.clone());
            }
        } else {
            let _ = sync::sync_after_action(&app, &rt, &folders).await;
        }
    });
}

#[tauri::command]
pub fn set_read(app: AppHandle, state: St, account: String, ids: Vec<String>, read: bool) -> Res<()> {
    let rt = state.get(&account)?;
    rt.cache.set_read(&ids, read).map_err(e)?;
    sync::notify_folders(&app, &account);
    let b = rt.backend().map_err(e)?;
    spawn_server(app, rt, vec![], async move { b.set_read(&ids, read).await });
    Ok(())
}

#[tauri::command]
pub fn set_flag(app: AppHandle, state: St, account: String, ids: Vec<String>, flagged: bool) -> Res<()> {
    let rt = state.get(&account)?;
    rt.cache.set_flag(&ids, flagged).map_err(e)?;
    let b = rt.backend().map_err(e)?;
    spawn_server(app, rt, vec![], async move { b.set_flag(&ids, flagged).await });
    Ok(())
}

fn remove_local(rt: &AccountRuntime, ids: &[String]) -> Res<()> {
    rt.cache.remove_with_counts(ids).map_err(e)?;
    rt.index.delete(ids);
    rt.index.commit().map_err(e)?;
    Ok(())
}

#[tauri::command]
/// Supr: a Elementos eliminados. Mayús+Supr (`hard`), o Supr dentro de Elementos eliminados: borrado definitivo.
pub fn delete_messages(app: AppHandle, state: St, account: String, ids: Vec<String>, folder: String, hard: Option<bool>) -> Res<()> {
    let rt = state.get(&account)?;
    let b = rt.backend().map_err(e)?;
    let hard = hard.unwrap_or(false) || rt.cache.folder_kind(&folder).as_deref() == Some("deleted");
    remove_local(&rt, &ids)?;
    sync::notify_folders(&app, &account);
    let dest: Vec<String> = b.well_known("deleted").into_iter().filter(|_| !hard).collect();
    spawn_server(app, rt, dest, async move { b.delete(&ids, hard).await });
    Ok(())
}

#[tauri::command]
pub fn move_messages(app: AppHandle, state: St, account: String, ids: Vec<String>, dest: String) -> Res<()> {
    let rt = state.get(&account)?;
    let b = rt.backend().map_err(e)?;
    remove_local(&rt, &ids)?;
    sync::notify_folders(&app, &account);
    let d = dest.clone();
    spawn_server(app, rt, vec![dest], async move { b.move_items(&ids, &d).await });
    Ok(())
}

#[tauri::command]
pub fn archive_messages(app: AppHandle, state: St, account: String, ids: Vec<String>) -> Res<()> {
    let rt = state.get(&account)?;
    let arch = rt
        .cache
        .folders()
        .map_err(e)?
        .into_iter()
        .find(|f| f.kind == "archive")
        .ok_or("No existe la carpeta Archivo en este buzón. Use «Mover a».")?;
    move_messages(app, state, account, ids, arch.id)
}

fn mime_for(path: &str) -> &'static str {
    let ext = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "pdf" => "application/pdf",
        "doc" => "application/msword",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xls" => "application/vnd.ms-excel",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "ppt" => "application/vnd.ms-powerpoint",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "svg" => "image/svg+xml",
        "txt" | "log" => "text/plain",
        "csv" => "text/csv",
        "htm" | "html" => "text/html",
        "xml" => "application/xml",
        "json" => "application/json",
        "zip" => "application/zip",
        "7z" => "application/x-7z-compressed",
        "eml" => "message/rfc822",
        "msg" => "application/vnd.ms-outlook",
        "mp3" => "audio/mpeg",
        "mp4" => "video/mp4",
        _ => "application/octet-stream",
    }
}

#[tauri::command]
pub async fn send_message(app: AppHandle, state: St<'_>, account: String, message: OutgoingMessage) -> Res<()> {
    let rt = state.get(&account)?;
    let b = rt.backend().map_err(e)?;
    let mut files = vec![];
    // GIF e imágenes pegadas en el cuerpo: van como imágenes incrustadas (cid:)
    let mut message = message;
    let (body, images) = html::data_images_to_cid(&message.body_html);
    message.body_html = body;
    for (i, (cid, ct, data)) in images.into_iter().enumerate() {
        let ext = ct.rsplit('/').next().unwrap_or("png").replace("jpeg", "jpg");
        files.push(FileData { name: format!("imagen{}.{ext}", i + 1), content_type: ct, data, content_id: Some(cid) });
    }
    for a in &message.attachments {
        let data = std::fs::read(&a.path).map_err(|err| format!("No se pudo leer {}: {err}", a.path))?;
        let name = std::path::Path::new(&a.path)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "adjunto".into());
        files.push(FileData { name, content_type: mime_for(&a.path).into(), data, content_id: None });
    }
    let now = chrono::Utc::now().timestamp();
    // IMAP y POP3: el envío programado lo hace MailC a su hora (Exchange lo retiene en el servidor)
    if b.is_internet() && message.send_at.is_some_and(|t| t > now + 30) {
        crate::outbox::queue(&state.store, &account, &message, &files).map_err(e)?;
        return Ok(());
    }
    b.send(&message, &files).await.map_err(e)?;
    // El original queda marcado como respondido o reenviado al momento (el servidor ya lo ha marcado;
    // la próxima sincronización lo confirma)
    let verb = match message.mode.as_str() {
        "reply" => 102,
        "reply_all" => 103,
        "forward" => 104,
        _ => 0,
    };
    if let (true, Some(orig)) = (verb != 0, message.reference_id.as_deref()) {
        if let Ok(Some(folder)) = rt.cache.set_verb(orig, verb, now) {
            sync::notify_messages(&app, &rt.id, &folder);
        }
    }
    // Los destinatarios pasan a la libreta de direcciones como «enviados»
    let uses: Vec<_> = message
        .to
        .iter()
        .chain(message.cc.iter())
        .chain(message.bcc.iter())
        .map(|s| (crate::addressbook::parse_address(s), crate::addressbook::Usage::Sent, now))
        .collect();
    let _ = rt.book.record(&uses);
    if let Some(sent) = b.well_known("sent") {
        let app2 = app.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(3)).await;
            // Con avisos en tiempo real, Enviados se actualiza solo; si no, solo lo que no cuadra
            let _ = sync::sync_after_action(&app2, &rt, &[sent]).await;
        });
    }
    Ok(())
}

// ====================================================================== ventanas y diálogos
#[tauri::command]
pub async fn open_compose(
    app: AppHandle,
    mode: String,
    account: String,
    message: Option<String>,
    to: Option<String>,
    subject: Option<String>,
) -> Res<()> {
    let q = format!(
        "compose.html?mode={}&account={}&id={}&to={}&subject={}",
        urlencoding::encode(&mode),
        urlencoding::encode(&account),
        urlencoding::encode(message.as_deref().unwrap_or("")),
        urlencoding::encode(to.as_deref().unwrap_or("")),
        urlencoding::encode(subject.as_deref().unwrap_or(""))
    );
    new_window(&app, "compose", q, "Mensaje nuevo - Globex MailC".into(), (960.0, 780.0), Some((640.0, 480.0)))
}

#[tauri::command]
pub async fn open_message_window(app: AppHandle, account: String, message: String, subject: String) -> Res<()> {
    let q = format!("view.html?account={}&id={}", urlencoding::encode(&account), urlencoding::encode(&message));
    new_window(&app, "view", q, if subject.is_empty() { "(sin asunto)".to_string() } else { subject }, (920.0, 780.0), None)
}

/// Enlaces que el contenido de un correo intenta abrir en una ventana nueva (target="_blank"):
/// van al navegador. En macOS y Linux (WebKit) el iframe aislado del correo no ejecuta el
/// manejador de clics de la página, así que el enlace llega por aquí.
#[cfg(desktop)]
pub fn external_links<'a, M: Manager<tauri::Wry>>(
    app: &AppHandle,
    b: WebviewWindowBuilder<'a, tauri::Wry, M>,
) -> WebviewWindowBuilder<'a, tauri::Wry, M> {
    let app = app.clone();
    b.on_new_window(move |url, _features| {
        let s = url.to_string();
        if s.starts_with("http://") || s.starts_with("https://") || s.starts_with("mailto:") {
            let _ = open_url(app.clone(), s);
        }
        tauri::webview::NewWindowResponse::Deny
    })
}

/// Ventana principal (se crea aquí y no desde tauri.conf.json para poder vigilar sus enlaces).
pub fn create_main_window(app: &AppHandle) -> anyhow::Result<()> {
    let cfg = app.config().app.windows.iter().find(|w| w.label == "main").cloned().ok_or_else(|| anyhow::anyhow!("sin ventana main"))?;
    let b = tauri::WebviewWindowBuilder::from_config(app, &cfg)?;
    #[cfg(desktop)]
    let b = external_links(app, b);
    b.build()?;
    Ok(())
}

/// Ventana nueva del programa (redactar, ver un mensaje).
#[cfg(desktop)]
fn new_window(app: &AppHandle, kind: &str, url: String, title: String, size: (f64, f64), min: Option<(f64, f64)>) -> Res<()> {
    let label = format!("{kind}-{}", uuid::Uuid::new_v4().simple());
    let mut b = WebviewWindowBuilder::new(app, label, WebviewUrl::App(url.into()))
        .title(title)
        .inner_size(size.0, size.1)
        .disable_drag_drop_handler();
    if let Some((w, h)) = min {
        b = b.min_inner_size(w, h);
    }
    external_links(app, b).build().map_err(e)?;
    Ok(())
}

/// En Android solo hay una ventana: la interfaz abre esas páginas dentro de ella (ui/mobile.js).
#[cfg(mobile)]
fn new_window(_app: &AppHandle, _kind: &str, _url: String, _title: String, _size: (f64, f64), _min: Option<(f64, f64)>) -> Res<()> {
    Err("En el móvil no se abren ventanas nuevas".into())
}

#[tauri::command]
pub async fn pick_files(app: AppHandle) -> Vec<String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog().file().set_title("Adjuntar archivos").pick_files(move |paths| {
        let _ = tx.send(paths.unwrap_or_default().into_iter().map(|p| p.to_string()).collect::<Vec<_>>());
    });
    rx.await.unwrap_or_default()
}

/// Elegir una carpeta (p. ej. la de las actualizaciones). start: carpeta en la que se abre.
#[tauri::command]
pub async fn pick_folder(app: AppHandle, title: String, start: Option<String>) -> Option<String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    #[cfg(desktop)]
    {
        let mut d = app.dialog().file().set_title(title);
        if let Some(s) = start.filter(|s| std::path::Path::new(s).is_dir()) {
            d = d.set_directory(s);
        }
        d.pick_folder(move |p| {
            let _ = tx.send(p.map(|p| p.to_string()));
        });
    }
    // Android no deja elegir carpetas así (y las de red no existen en el móvil)
    #[cfg(mobile)]
    {
        let _ = (&app, title, start);
        drop(tx);
    }
    rx.await.ok().flatten()
}

#[derive(Serialize, Clone)]
pub struct MyAddresses {
    pub name: String,
    pub addresses: Vec<String>,
}

static MY_ADDRESSES: std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<String, MyAddresses>>> =
    std::sync::LazyLock::new(Default::default);

/// Direcciones propias ya conocidas de una cuenta (alias incluidos), sin preguntar al servidor.
pub fn known_addresses(account: &str) -> Vec<String> {
    MY_ADDRESSES.lock().unwrap().get(account).map(|v| v.addresses.clone()).unwrap_or_default()
}

/// Direcciones propias de una cuenta (para quitarse a uno mismo al responder a todos). Si el
/// servidor no responde, al menos la dirección de la cuenta.
#[tauri::command]
pub async fn my_addresses(state: St<'_>, account: String) -> Res<MyAddresses> {
    if let Some(v) = MY_ADDRESSES.lock().unwrap().get(&account) {
        return Ok(v.clone());
    }
    let rt = state.get(&account)?;
    let email = rt.email();
    let got = match rt.backend() {
        Ok(b) => b.my_addresses().await.ok(),
        Err(_) => None,
    };
    let (name, mut addresses) = got.clone().unwrap_or_else(|| (String::new(), vec![email.clone()]));
    addresses.push(email);
    let mut seen = std::collections::HashSet::new();
    addresses = addresses.into_iter().map(|a| a.trim().to_lowercase()).filter(|a| !a.is_empty() && seen.insert(a.clone())).collect();
    let v = MyAddresses { name, addresses };
    if got.is_some() {
        MY_ADDRESSES.lock().unwrap().insert(account, v.clone());
    }
    Ok(v)
}

/// Encabezados de Internet completos de un mensaje (Ver cabecera).
#[tauri::command]
pub async fn get_headers(state: St<'_>, account: String, id: String) -> Res<String> {
    let rt = state.get(&account)?;
    let b = rt.backend().map_err(e)?;
    b.headers(&id).await.map_err(e)
}

/// SPF, DKIM y DMARC comprobados por el programa (DNS y mensaje original), para «Ver cabecera».
/// `headers`: la cabecera ya obtenida con `get_headers`.
#[tauri::command]
pub async fn auth_check(state: St<'_>, account: String, id: String, headers: String) -> Res<crate::authcheck::AuthLocal> {
    // Solo hace falta el mensaje original si está firmado (para verificar la firma DKIM)
    let signed = headers.lines().any(|l| l.to_ascii_lowercase().starts_with("dkim-signature:"));
    let mime = if signed {
        match state.get(&account).and_then(|rt| rt.backend().map_err(e)) {
            Ok(b) => tokio::time::timeout(std::time::Duration::from_secs(20), b.mime(&id)).await.ok().and_then(|r| r.ok()),
            Err(_) => None,
        }
    } else {
        None
    };
    crate::authcheck::check_timeout(&format!("{account}\u{1}{id}"), &headers, mime).await
}

/// Versión instalada de la aplicación.
#[tauri::command]
pub fn app_version(app: AppHandle) -> String {
    app.package_info().version.to_string()
}

/// Si la aplicación lleva el cliente OAuth de Google: las cuentas de Gmail inician sesión con Google.
#[tauri::command]
pub fn google_builtin_client() -> bool {
    crate::backends::google::client().is_some()
}

/// Si la aplicación lleva su propio registro de Entra ID: las cuentas de Microsoft 365 no necesitan
/// indicar un Id. de aplicación.
#[tauri::command]
pub fn graph_builtin_client() -> bool {
    !crate::backends::oauth::builtin_client_id().is_empty()
}

#[tauri::command]
pub async fn pick_save_path(app: AppHandle, name: String) -> Option<String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog().file().set_title("Guardar adjunto").set_file_name(name).save_file(move |p| {
        let _ = tx.send(p.map(|p| p.to_string()));
    });
    rx.await.ok().flatten()
}

#[tauri::command]
pub fn open_url(app: AppHandle, url: String) -> Res<()> {
    let lower = url.to_ascii_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("mailto:")) {
        return Err("Enlace no permitido".into());
    }
    if let Some(addr) = url.strip_prefix("mailto:") {
        let main = app.get_webview_window("main");
        if let Some(w) = main {
            use tauri::Emitter;
            let _ = w.emit("compose-to", addr.split('?').next().unwrap_or("").to_string());
            return Ok(());
        }
    }
    app.opener().open_url(url, None::<&str>).map_err(e)
}

#[tauri::command]
pub fn quote_header(state: St, account: String, id: String) -> Res<String> {
    let rt = state.get(&account)?;
    match rt.cache.get(&id).map_err(e)? {
        Some(m) => Ok(html::quote_header(&m)),
        None => Ok(String::new()),
    }
}

// ====================================================================== reglas
fn check_rule(r: &MailRule) -> Res<()> {
    if r.name.trim().is_empty() {
        return Err("Escriba un nombre para la regla.".into());
    }
    if !r.has_conditions() {
        return Err("Indique al menos una condición: sin condiciones la regla se aplicaría a todo el correo que llega.".into());
    }
    if !r.has_actions() {
        return Err("Indique qué hacer con los mensajes: mover a una carpeta, marcar como leído o eliminar.".into());
    }
    Ok(())
}

#[tauri::command]
pub async fn list_rules(state: St<'_>, account: String) -> Res<Vec<MailRule>> {
    let rt = state.get(&account)?;
    rt.backend().map_err(e)?.get_rules().await.map_err(e)
}

/// Crea una carpeta (o subcarpeta, con `parent`) y pone al día la lista de carpetas. Devuelve su id.
#[tauri::command]
pub async fn create_folder(app: AppHandle, state: St<'_>, account: String, parent: Option<String>, name: String) -> Res<String> {
    let name = name.trim().to_string();
    if name.is_empty() {
        return Err("Escriba el nombre de la carpeta.".into());
    }
    let rt = state.get(&account)?;
    let b = rt.backend().map_err(e)?;
    let id = b.create_folder(parent.as_deref(), &name).await.map_err(e)?;
    if let Ok(folders) = b.list_folders().await {
        if !folders.is_empty() {
            if let Ok(removed) = rt.cache.replace_folders(&folders) {
                if !removed.is_empty() {
                    rt.index.delete(&removed);
                    let _ = rt.index.commit();
                }
            }
        }
    }
    sync::notify_folders(&app, &rt.id);
    Ok(id)
}

/// Crea o modifica una regla. Si es nueva, se coloca al final.
#[tauri::command]
pub async fn save_rule(app: AppHandle, state: St<'_>, account: String, rule: MailRule, force: bool) -> Res<()> {
    let rt = state.get(&account)?;
    let b = rt.backend().map_err(e)?;
    let mut rule = rule;
    rule.name = rule.name.trim().to_string();
    check_rule(&rule)?;
    if rule.id.is_empty() && rule.priority <= 0 {
        rule.priority = b.get_rules().await.map_err(e)?.iter().map(|r| r.priority).max().unwrap_or(0) + 1;
    }
    b.save_rule(&rule, force).await.map_err(e)?;
    crate::rules_export::schedule(&app);
    Ok(())
}

/// Activa o desactiva una regla, o cambia su orden.
#[tauri::command]
pub async fn update_rule_state(app: AppHandle, state: St<'_>, account: String, rule: MailRule, force: bool) -> Res<()> {
    let rt = state.get(&account)?;
    rt.backend().map_err(e)?.update_rule_state(&rule, force).await.map_err(e)?;
    crate::rules_export::schedule(&app);
    Ok(())
}

#[tauri::command]
pub async fn delete_rule(app: AppHandle, state: St<'_>, account: String, id: String, force: bool) -> Res<()> {
    let rt = state.get(&account)?;
    rt.backend().map_err(e)?.delete_rule(&id, force).await.map_err(e)?;
    crate::rules_export::schedule(&app);
    Ok(())
}

/// Aplica ya una regla a los mensajes de una carpeta (correo en caché y, opcionalmente, el más antiguo del servidor).
#[tauri::command]
pub async fn run_rule(app: AppHandle, state: St<'_>, account: String, rule: MailRule, folder: String, include_server: bool) -> Res<RuleRun> {
    let rt = state.get(&account)?;
    crate::rules::run(&app, &rt, &rule, &folder, include_server).await.map_err(e)
}

/// Aplica en el momento las acciones de una regla a estos mensajes (los de la caché que cumplen sus
/// condiciones): se quitan de la lista al instante y el servidor se actualiza detrás. Devuelve los
/// ids a los que se ha aplicado.
#[tauri::command]
pub fn rule_apply_ids(app: AppHandle, state: St, account: String, rule: MailRule, ids: Vec<String>) -> Res<Vec<String>> {
    let rt = state.get(&account)?;
    if !rule.has_conditions() || !rule.has_actions() {
        return Ok(vec![]);
    }
    let hit: Vec<crate::models::FullMessage> = ids
        .iter()
        .filter_map(|id| rt.cache.get(id).ok().flatten())
        .filter(|m| {
            let body = if rule.body_contains.is_empty() { String::new() } else { crate::html::to_text(&m.body_html) };
            crate::rules::matches(&rule, m, &body)
        })
        .collect();
    // Por carpeta de origen (puede haber seleccionados de varias, p. ej. en una búsqueda)
    let mut done = vec![];
    let mut by_folder: std::collections::BTreeMap<String, Vec<String>> = Default::default();
    for m in &hit {
        by_folder.entry(m.folder_id.clone()).or_default().push(m.id.clone());
    }
    let b = rt.backend().map_err(e)?;
    for (folder, ids) in by_folder {
        let moving = rule.delete || (!rule.move_to.is_empty() && rule.move_to != folder);
        if !moving && !rule.mark_read {
            continue;
        }
        if rule.mark_read {
            rt.cache.set_read(&ids, true).map_err(e)?;
        }
        let hard = rule.delete && rt.cache.folder_kind(&folder).as_deref() == Some("deleted");
        let dest: Vec<String> = if rule.delete { b.well_known("deleted").into_iter().filter(|_| !hard).collect() } else if moving { vec![rule.move_to.clone()] } else { vec![] };
        if moving {
            remove_local(&rt, &ids)?;
        }
        done.extend(ids.iter().cloned());
        let (b2, r2, f2) = (b.clone(), rule.clone(), folder.clone());
        // En orden: marcar como leído antes de mover (al mover, EWS cambia el id)
        spawn_server(app.clone(), rt.clone(), dest.into_iter().chain(std::iter::once(folder)).collect(), async move {
            if r2.mark_read {
                b2.set_read(&ids, true).await?;
            }
            if r2.delete {
                b2.delete(&ids, hard).await?;
            } else if !r2.move_to.is_empty() && r2.move_to != f2 {
                b2.move_items(&ids, &r2.move_to).await?;
            }
            Ok(())
        });
    }
    if !done.is_empty() {
        sync::notify_folders(&app, &account);
    }
    Ok(done)
}

/// Vuelve a iniciar sesión en Microsoft 365 para conceder los permisos nuevos (reglas).
#[tauri::command]
pub async fn reauthorize(state: St<'_>, account: String) -> Res<()> {
    let rt = state.get(&account)?;
    rt.backend().map_err(e)?.reauthorize().await.map_err(e)
}

// ====================================================================== PubliDetector
/// Remitentes de la Bandeja de entrada a los que nunca se ha contestado (ni a ellos ni a quien iba en CC).
#[tauri::command]
pub async fn publi_detect(state: St<'_>, account: String) -> Res<crate::publi::PubliReport> {
    let rt = state.get(&account)?;
    tauri::async_runtime::spawn_blocking(move || crate::publi::detect(&rt)).await.map_err(e)?.map_err(e)
}

/// Mueve a No deseado el correo de `move_senders`, elimina el de `delete_senders` y añade `rule_senders` a la regla «PubliDetector».
/// Primero la regla: si el servidor pide confirmación (reglas de Outlook, permiso), aún no se ha movido nada.
#[tauri::command]
pub async fn publi_apply(
    app: AppHandle,
    state: St<'_>,
    account: String,
    move_senders: Vec<crate::models::Address>,
    rule_senders: Vec<crate::models::Address>,
    delete_senders: Option<Vec<crate::models::Address>>,
    force: bool,
) -> Res<crate::publi::PubliApplied> {
    let rt = state.get(&account)?;
    let ruled = crate::publi::add_to_rule(&rt, &rule_senders, force).await.map_err(e)?;
    let moved = crate::publi::move_to_junk(&app, &rt, &move_senders).await.map_err(e)?;
    let deleted = crate::publi::delete_mail(&app, &rt, &delete_senders.unwrap_or_default()).await.map_err(e)?;
    Ok(crate::publi::PubliApplied { moved, deleted, ruled })
}

/// Cambia las direcciones internas de Exchange («/O=…/CN=…», sin @) por su dirección SMTP, para
/// poder responder. Se busca en el directorio del servidor, por la dirección interna y si no por el
/// nombre. Las que no se encuentran se devuelven como estaban.
#[tauri::command]
pub async fn resolve_addresses(state: St<'_>, account: String, addresses: Vec<crate::models::Address>) -> Res<Vec<crate::models::Address>> {
    let rt = state.get(&account)?;
    let backend = rt.backend().ok();
    let mut out = Vec::with_capacity(addresses.len());
    for a in addresses {
        if a.email.contains('@') {
            out.push(a);
            continue;
        }
        let mut found = None;
        if let Some(b) = &backend {
            if !a.email.trim().is_empty() {
                found = b.resolve_smtp(a.email.trim()).await.ok().flatten();
            }
            if found.is_none() && !a.name.trim().is_empty() {
                found = b.resolve_smtp(a.name.trim()).await.ok().flatten();
            }
        }
        out.push(match found {
            Some(f) => crate::models::Address { name: if a.name.trim().is_empty() { f.name } else { a.name }, email: f.email },
            None => a,
        });
    }
    Ok(out)
}

// ====================================================================== SpamCleaner
/// Puntuación de spam (0–100) de los mensajes en caché de una carpeta, de más a menos probable.
#[tauri::command]
pub async fn spam_scan(state: St<'_>, account: String, folder: String) -> Res<crate::spamclean::SpamReport> {
    let rt = state.get(&account)?;
    tauri::async_runtime::spawn_blocking(move || crate::spamclean::scan(&rt, &folder)).await.map_err(e)?.map_err(e)
}

/// SpamCleaner aprende: estos mensajes son spam (`spam`) o no lo son. Se guarda en este equipo.
#[tauri::command]
pub async fn spam_learn(state: St<'_>, account: String, ids: Vec<String>, spam: bool) -> Res<crate::spamclean::Learned> {
    let rt = state.get(&account)?;
    tauri::async_runtime::spawn_blocking(move || crate::spamclean::learn(&rt, &ids, spam)).await.map_err(e)?.map_err(e)
}

/// SpamCleaner olvida todo lo aprendido en esta cuenta.
#[tauri::command]
pub async fn spam_forget(state: St<'_>, account: String) -> Res<()> {
    let rt = state.get(&account)?;
    tauri::async_runtime::spawn_blocking(move || crate::spamclean::forget(&rt)).await.map_err(e)?.map_err(e)
}

// ====================================================================== buzones adicionales
#[derive(Serialize)]
pub struct MailboxOffer {
    name: String,
    email: String,
    /// ya está agregado
    added: bool,
}

/// Buzones compartidos o delegados que Exchange asigna automáticamente a la cuenta (los que Outlook
/// abre solo). En Microsoft 365 no hay forma de obtenerlos con Graph: la lista sale vacía.
#[tauri::command]
pub async fn discover_mailboxes(state: St<'_>, account: String) -> Res<Vec<MailboxOffer>> {
    let rt = state.get(&account)?;
    let found = rt.backend().map_err(e)?.discover_mailboxes().await.map_err(e)?;
    let have: Vec<String> = state.all().iter().filter(|a| a.cfg().owner == account).map(|a| a.email().to_lowercase()).collect();
    Ok(found
        .into_iter()
        .filter(|a| !a.email.eq_ignore_ascii_case(&rt.email()))
        .map(|a| MailboxOffer { added: have.contains(&a.email.to_lowercase()), name: a.name, email: a.email })
        .collect())
}

/// Agrega a una cuenta otro buzón al que tiene acceso (compartido o con permisos delegados).
/// Usa las credenciales de la cuenta principal y tiene su propia caché, índice y carpetas.
#[tauri::command]
pub async fn add_mailbox(app: AppHandle, state: St<'_>, owner: String, email: String, display_name: String, cache_months: Option<u32>) -> Res<AccountView> {
    let main = state.get(&owner)?;
    let oc = main.cfg();
    if oc.is_extra() {
        return Err("Elija la cuenta principal.".into());
    }
    let email = email.trim().to_lowercase();
    if !email.contains('@') {
        return Err("Escriba la dirección de correo del buzón.".into());
    }
    if email.eq_ignore_ascii_case(&oc.email) {
        return Err("Ese es el buzón de la propia cuenta.".into());
    }
    if state.all().iter().any(|a| a.cfg().owner == owner && a.email().eq_ignore_ascii_case(&email)) {
        return Err("Ese buzón ya está agregado a la cuenta.".into());
    }
    let cfg = AccountConfig {
        id: uuid::Uuid::new_v4().simple().to_string(),
        kind: oc.kind.clone(),
        email: email.clone(),
        display_name: display_name.trim().into(),
        username: oc.username.clone(),
        server: oc.server.clone(),
        // EWS: la URL resuelta de la cuenta principal (evita repetir Autodiscover)
        ews_url: match &*main.backend.read().unwrap() {
            Some(b) => b.ews_url().unwrap_or(oc.ews_url.clone()),
            None => oc.ews_url.clone(),
        },
        auth_type: oc.auth_type.clone(),
        verify_ssl: oc.verify_ssl,
        client_id: oc.client_id.clone(),
        tenant: oc.tenant.clone(),
        cache_months: cache_months.unwrap_or(oc.cache_months),
        owner: owner.clone(),
        owner_email: oc.email.clone(),
        in_host: oc.in_host.clone(),
        in_port: oc.in_port,
        in_security: oc.in_security.clone(),
        smtp_host: oc.smtp_host.clone(),
        smtp_port: oc.smtp_port,
        smtp_security: oc.smtp_security.clone(),
    };
    if matches!(cfg.kind.as_str(), TYPE_IMAP | TYPE_POP3) {
        return Err("Las cuentas IMAP y POP3 no tienen buzones compartidos: agregue la otra dirección como una cuenta más.".into());
    }
    let pw = if cfg.kind == TYPE_EWS {
        Some(state.store.get_secret(&owner, "password").ok_or("Conecte primero la cuenta principal guardando la contraseña.")?)
    } else {
        None
    };
    let backend = make_backend(&app, &state, &cfg, pw).map_err(e)?;
    let name = backend.connect().await.map_err(e)?;
    let rt = AccountRuntime::open(&state.store, cfg.clone(), state.book.clone()).map_err(e)?;
    *rt.name.lock().unwrap() = name;
    *rt.backend.write().unwrap() = Some(Arc::new(backend));
    state.accounts.write().unwrap().insert(cfg.id.clone(), rt.clone());
    {
        // Justo después de la cuenta principal y de sus otros buzones
        let mut order = state.order.write().unwrap();
        let accs = state.accounts.read().unwrap();
        let pos = order
            .iter()
            .rposition(|x| *x == owner || accs.get(x).is_some_and(|a| a.cfg().owner == owner))
            .map(|p| p + 1)
            .unwrap_or(order.len());
        order.insert(pos, cfg.id.clone());
    }
    state.save().map_err(e)?;
    rt.set_status(&app, "connected", "");
    sync::spawn_sync(app.clone(), rt.clone(), true);
    Ok(rt.view())
}

// ====================================================================== orden de los buzones y envíos programados
/// Nuevo orden de las cuentas y buzones en el panel de carpetas (arrastrándolos).
#[tauri::command]
pub fn reorder_accounts(state: St, ids: Vec<String>) -> Res<()> {
    {
        let mut order = state.order.write().unwrap();
        let mut next: Vec<String> = ids.into_iter().filter(|i| order.contains(i)).collect();
        next.dedup();
        for id in order.iter() {
            if !next.contains(id) {
                next.push(id.clone());
            }
        }
        *order = next;
    }
    state.save().map_err(e)
}

/// Envíos programados que guarda MailC (cuentas IMAP y POP3).
#[tauri::command]
pub fn list_scheduled(state: St) -> Vec<crate::outbox::Scheduled> {
    crate::outbox::list(&state.store)
}

#[tauri::command]
pub fn cancel_scheduled(state: St, id: String) -> Res<()> {
    crate::outbox::cancel(&state.store, &id).map_err(e)
}
