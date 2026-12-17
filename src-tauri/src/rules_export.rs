//! Copia de seguridad de las reglas: todas las reglas de todas las cuentas y buzones en un archivo
//! JSON legible. Se guarda sola, en la carpeta del programa, cada vez que se crea, modifica o
//! elimina una regla desde la aplicación (y a petición desde Configuración → Exportar reglas).
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use anyhow::Result;
use serde::Serialize;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager};

use crate::models::Folder;
use crate::state::AppState;

pub const FILE_NAME: &str = "Globex MailC - reglas.json";

type Res<T> = std::result::Result<T, String>;

/// Carpeta del programa (donde está el .exe).
fn exe_dir() -> Option<PathBuf> {
    std::env::current_exe().ok()?.parent().map(Path::to_path_buf)
}

/// Si la carpeta del programa no admite escritura (instalación en Archivos de programa), la de datos.
fn fallback_dir(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_data_dir().ok()
}

/// «Bandeja de entrada/Clientes/ACME» a partir del id de la carpeta.
fn folder_path(folders: &[Folder], id: &str) -> String {
    let by_id: HashMap<&str, &Folder> = folders.iter().map(|f| (f.id.as_str(), f)).collect();
    let mut parts = vec![];
    let mut cur = by_id.get(id).copied();
    let mut guard = 0;
    while let Some(f) = cur {
        parts.push(f.name.clone());
        cur = f.parent_id.as_deref().and_then(|p| by_id.get(p).copied());
        guard += 1;
        if guard > 50 {
            break;
        }
    }
    parts.reverse();
    parts.join("/")
}

/// Documento con las reglas de todas las cuentas. Si una cuenta no responde, se conservan las
/// reglas que tenía en la exportación anterior (`previous`), para no perderlas de la copia.
async fn build(state: &AppState, version: &str, previous: Option<&Value>) -> Value {
    let prev_of = |id: &str| -> Option<Value> {
        previous?["cuentas"].as_array()?.iter().find(|c| c["id"] == id).cloned()
    };
    let mut cuentas = vec![];
    for rt in state.all() {
        let rules = match rt.backend() {
            Ok(b) => b.get_rules().await.map_err(|e| e.to_string()),
            Err(e) => Err(e.to_string()),
        };
        let name = rt.name.lock().unwrap().clone();
        match rules {
            Ok(list) => {
                let folders = rt.cache.folders().unwrap_or_default();
                let reglas: Vec<Value> = list
                    .iter()
                    .map(|r| {
                        let mut v = serde_json::to_value(r).unwrap_or(Value::Null);
                        if !r.move_to.is_empty() {
                            v["carpeta_destino"] = json!(folder_path(&folders, &r.move_to));
                        }
                        v
                    })
                    .collect();
                cuentas.push(json!({ "id": rt.id, "nombre": name, "buzon": rt.email(), "reglas": reglas }));
            }
            Err(err) => {
                let mut v = prev_of(&rt.id).unwrap_or_else(|| json!({ "id": rt.id, "nombre": name, "buzon": rt.email(), "reglas": [] }));
                v["aviso"] = json!(format!("No se pudieron leer las reglas al exportar ({err}); se conservan las de la exportación anterior."));
                cuentas.push(v);
            }
        }
    }
    json!({
        "aplicacion": "Globex MailC",
        "version": version,
        "exportado": chrono::Local::now().format("%d/%m/%Y %H:%M:%S").to_string(),
        "cuentas": cuentas,
    })
}

/// Escribe el archivo en `dir` (primero en un temporal: un corte a medias no estropea la copia anterior).
async fn write_to(app: &AppHandle, dir: &Path) -> Result<PathBuf> {
    let state = app.state::<Arc<AppState>>().inner().clone();
    let path = dir.join(FILE_NAME);
    let previous: Option<Value> = std::fs::read_to_string(&path).ok().and_then(|s| serde_json::from_str(&s).ok());
    let doc = build(&state, &app.package_info().version.to_string(), previous.as_ref()).await;
    let tmp = dir.join(format!("{FILE_NAME}.tmp"));
    std::fs::write(&tmp, serde_json::to_string_pretty(&doc)?)?;
    std::fs::rename(&tmp, &path)?;
    Ok(path)
}

/// Exportación automática: carpeta del programa o, si no se puede escribir en ella, la de datos.
async fn export_auto(app: &AppHandle) -> Result<PathBuf> {
    let mut last = anyhow::anyhow!("No se encuentra la carpeta del programa.");
    for dir in [exe_dir(), fallback_dir(app)].into_iter().flatten() {
        match write_to(app, &dir).await {
            Ok(p) => return Ok(p),
            Err(e) => last = e,
        }
    }
    Err(last)
}

#[derive(Clone, Serialize)]
struct Exported {
    path: String,
    error: String,
}

static GEN: AtomicU64 = AtomicU64::new(0);
static RUNNING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Exporta en segundo plano tras un cambio en las reglas (varios cambios seguidos, una sola vez).
pub fn schedule(app: &AppHandle) {
    let mine = GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(3)).await;
        if GEN.load(Ordering::SeqCst) != mine {
            return;
        }
        let _g = RUNNING.lock().await;
        let r = crate::backends::in_background(export_auto(&app)).await;
        let ev = match r {
            Ok(p) => Exported { path: p.display().to_string(), error: String::new() },
            Err(e) => Exported { path: String::new(), error: e.to_string() },
        };
        let _ = app.emit("rules-exported", ev);
    });
}

#[derive(Serialize)]
pub struct ExportInfo {
    /// Carpeta de la exportación automática
    pub dir: String,
    /// Archivo, si ya existe
    pub file: String,
    /// Fecha de la última exportación (segundos desde 1970), 0 si no hay
    pub modified: i64,
}

/// Dónde está (o estará) la exportación automática.
#[tauri::command]
pub fn rules_export_info(app: AppHandle) -> ExportInfo {
    let dirs: Vec<PathBuf> = [exe_dir(), fallback_dir(&app)].into_iter().flatten().collect();
    for d in &dirs {
        let p = d.join(FILE_NAME);
        if let Ok(meta) = std::fs::metadata(&p) {
            let modified = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            return ExportInfo { dir: d.display().to_string(), file: p.display().to_string(), modified };
        }
    }
    ExportInfo { dir: dirs.first().map(|d| d.display().to_string()).unwrap_or_default(), file: String::new(), modified: 0 }
}

/// Exporta ahora: a `dir` o, sin él, a la carpeta de la exportación automática. Devuelve el archivo.
#[tauri::command]
pub async fn export_rules(app: AppHandle, dir: Option<String>) -> Res<String> {
    let _g = RUNNING.lock().await;
    let r = match dir.filter(|d| !d.trim().is_empty()) {
        Some(d) => write_to(&app, Path::new(&d)).await,
        None => export_auto(&app).await,
    };
    r.map(|p| p.display().to_string()).map_err(|e| format!("No se pudo exportar: {e}"))
}

/// Muestra el archivo en el Explorador de Windows.
#[tauri::command]
pub fn reveal_path(path: String) -> Res<()> {
    tauri_plugin_opener::reveal_item_in_dir(&path).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_paths() {
        let f = |id: &str, parent: Option<&str>, name: &str| Folder { id: id.into(), parent_id: parent.map(Into::into), name: name.into(), kind: "folder".into(), unread: 0, total: 0 };
        let list = vec![f("in", None, "Bandeja de entrada"), f("cl", Some("in"), "Clientes"), f("ac", Some("cl"), "ACME")];
        assert_eq!(folder_path(&list, "ac"), "Bandeja de entrada/Clientes/ACME");
        assert_eq!(folder_path(&list, "in"), "Bandeja de entrada");
        assert_eq!(folder_path(&list, "x"), "");
    }
}
