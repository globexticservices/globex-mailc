//! Envíos programados de las cuentas IMAP y POP3.
//!
//! En Exchange (EWS y Graph) el mensaje se entrega al servidor con la hora de envío y es el
//! servidor quien lo retiene en la Bandeja de salida, aunque MailC esté cerrado. IMAP y SMTP no
//! tienen nada parecido: el mensaje se guarda en el equipo (carpeta «programados») y MailC lo envía
//! a su hora; si estaba cerrado, al abrirlo.
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use base64::Engine;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::accounts::Store;
use crate::models::{FileData, OutgoingMessage};
use crate::state::AppState;

const B64: base64::engine::GeneralPurpose = base64::engine::general_purpose::STANDARD;
const TICK: Duration = Duration::from_secs(30);

#[derive(Serialize, Deserialize)]
struct StoredFile {
    name: String,
    content_type: String,
    data: String,
    content_id: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct Job {
    id: String,
    account: String,
    message: OutgoingMessage,
    files: Vec<StoredFile>,
    #[serde(default)]
    last_error: String,
}

/// Lo que ve la interfaz de un envío programado.
#[derive(Serialize)]
pub struct Scheduled {
    pub id: String,
    pub account: String,
    pub subject: String,
    pub to: Vec<String>,
    pub send_at: i64,
    pub last_error: String,
}

fn dir(store: &Store) -> PathBuf {
    store.dir.join("programados")
}

pub fn queue(store: &Store, account: &str, m: &OutgoingMessage, files: &[FileData]) -> Result<()> {
    let d = dir(store);
    std::fs::create_dir_all(&d)?;
    let job = Job {
        id: uuid::Uuid::new_v4().simple().to_string(),
        account: account.to_string(),
        message: m.clone(),
        files: files
            .iter()
            .map(|f| StoredFile { name: f.name.clone(), content_type: f.content_type.clone(), data: B64.encode(&f.data), content_id: f.content_id.clone() })
            .collect(),
        last_error: String::new(),
    };
    std::fs::write(d.join(format!("{}.json", job.id)), serde_json::to_vec(&job)?)?;
    Ok(())
}

fn load(store: &Store) -> Vec<(PathBuf, Job)> {
    let Ok(rd) = std::fs::read_dir(dir(store)) else { return vec![] };
    rd.flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| {
            let p = e.path();
            let job: Job = serde_json::from_slice(&std::fs::read(&p).ok()?).ok()?;
            Some((p, job))
        })
        .collect()
}

pub fn list(store: &Store) -> Vec<Scheduled> {
    let mut v: Vec<Scheduled> = load(store)
        .into_iter()
        .map(|(_, j)| Scheduled {
            id: j.id,
            account: j.account,
            subject: j.message.subject.clone(),
            to: j.message.to.clone(),
            send_at: j.message.send_at.unwrap_or(0),
            last_error: j.last_error,
        })
        .collect();
    v.sort_by_key(|s| s.send_at);
    v
}

pub fn cancel(store: &Store, id: &str) -> Result<()> {
    let id: String = id.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    std::fs::remove_file(dir(store).join(format!("{id}.json")))?;
    Ok(())
}

/// Envía los mensajes cuya hora ha llegado. Los que fallan se reintentan en la siguiente vuelta.
async fn run_due(app: &AppHandle, state: &Arc<AppState>) {
    let now = chrono::Utc::now().timestamp();
    for (path, mut job) in load(&state.store) {
        if job.message.send_at.unwrap_or(0) > now {
            continue;
        }
        let Ok(rt) = state.get(&job.account) else {
            // La cuenta ya no existe
            let _ = std::fs::remove_file(&path);
            continue;
        };
        let Ok(backend) = rt.backend() else { continue }; // sin conexión todavía
        let files: Vec<FileData> = job
            .files
            .iter()
            .map(|f| FileData { name: f.name.clone(), content_type: f.content_type.clone(), data: B64.decode(&f.data).unwrap_or_default(), content_id: f.content_id.clone() })
            .collect();
        let mut msg = job.message.clone();
        msg.send_at = None;
        match backend.send(&msg, &files).await {
            Ok(()) => {
                let _ = std::fs::remove_file(&path);
                let _ = app.emit("scheduled-sent", serde_json::json!({ "account": job.account, "subject": msg.subject }));
            }
            Err(e) => {
                job.last_error = e.to_string();
                if let Ok(b) = serde_json::to_vec(&job) {
                    let _ = std::fs::write(&path, b);
                }
            }
        }
    }
}

pub fn spawn(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(TICK).await;
            let state = app.state::<Arc<AppState>>().inner().clone();
            run_due(&app, &state).await;
        }
    });
}
