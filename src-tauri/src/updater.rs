//! Actualizaciones. Primero desde GitHub (ver más abajo, `gh_check_update`); si no hay Internet,
//! desde una carpeta de red (solo Windows).
//!
//! Actualización desde una carpeta de red: al arrancar se mira qué versión tiene el instalador
//! publicado (p. ej. `Z:\TECNICO DPTO\Globex MailC_2.0.3_x64-setup.exe`) y, si no es la instalada,
//! se copia al equipo, se instala sin preguntas (`/S`) y la aplicación se vuelve a abrir (`/R`).
//!
//! La versión se lee del propio instalador (recurso de versión del ejecutable); si no se puede, del
//! nombre del archivo. Una unidad de red desconectada puede bloquear el acceso durante mucho tiempo,
//! por eso todo acceso a la carpeta se hace en un hilo aparte con tiempo límite.
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use tauri::AppHandle;

type Res<T> = Result<T, String>;

const PREFIX: &str = "Globex MailC_";
/// Un intento de actualizar a la misma versión no se repite antes de este tiempo (evita bucles si la
/// instalación falla).
const RETRY_SECS: i64 = 15 * 60;

#[derive(serde::Serialize, Clone, Debug, PartialEq)]
pub struct UpdateInfo {
    pub current: String,
    /// Versión del instalador en la carpeta (None si no se encontró ninguno)
    pub available: Option<String>,
    pub file: Option<String>,
    /// Hay que actualizar: la versión publicada es distinta de la instalada
    pub update: bool,
    /// Explicación para el usuario cuando no se actualiza (carpeta no accesible, ya intentado…)
    pub note: String,
}

/// «2.0.13» → (2, 0, 13). Acepta 2, 3 o 4 partes (las de más se ignoran).
fn parse_version(s: &str) -> Option<(u32, u32, u32)> {
    let mut it = s.trim().split('.').map(|p| p.trim().parse::<u32>());
    let a = it.next()?.ok()?;
    let b = it.next().unwrap_or(Ok(0)).ok()?;
    let c = it.next().unwrap_or(Ok(0)).ok()?;
    Some((a, b, c))
}

fn fmt_version(v: (u32, u32, u32)) -> String {
    format!("{}.{}.{}", v.0, v.1, v.2)
}

/// Versión del ejecutable según su recurso VS_FIXEDFILEINFO (versión de producto).
/// Solo se leen los primeros megas: el recurso está en la cabecera del instalador.
fn pe_version(bytes: &[u8]) -> Option<(u32, u32, u32)> {
    const SIG: [u8; 4] = 0xFEEF04BDu32.to_le_bytes();
    let pos = bytes.windows(4).position(|w| w == SIG)?;
    let rd = |o: usize| -> Option<u32> { bytes.get(pos + o..pos + o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])) };
    // dwSignature, dwStrucVersion, dwFileVersionMS, dwFileVersionLS, dwProductVersionMS, dwProductVersionLS
    let ms = rd(16)?;
    let ls = rd(20)?;
    Some((ms >> 16, ms & 0xFFFF, ls >> 16))
}

/// «Globex MailC_2.0.3_x64-setup.exe» → 2.0.3
fn name_version(name: &str) -> Option<(u32, u32, u32)> {
    let rest = name.strip_prefix(PREFIX)?;
    parse_version(rest.split('_').next()?)
}

fn read_head(path: &Path) -> std::io::Result<Vec<u8>> {
    use std::io::Read;
    let mut f = std::fs::File::open(path)?;
    let mut buf = vec![0u8; 2 * 1024 * 1024];
    let mut n = 0;
    while n < buf.len() {
        let r = f.read(&mut buf[n..])?;
        if r == 0 {
            break;
        }
        n += r;
    }
    buf.truncate(n);
    Ok(buf)
}

/// Instaladores de la carpeta (o el archivo indicado) con su versión; el de versión más alta primero.
fn scan(source: &Path) -> std::io::Result<Vec<(PathBuf, (u32, u32, u32))>> {
    let files: Vec<PathBuf> = if source.is_file() {
        vec![source.to_path_buf()]
    } else {
        std::fs::read_dir(source)?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| {
                let n = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                n.starts_with(PREFIX) && n.to_ascii_lowercase().ends_with("-setup.exe")
            })
            .collect()
    };
    let mut out = vec![];
    for p in files {
        let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let v = read_head(&p).ok().and_then(|b| pe_version(&b)).or_else(|| name_version(&name));
        if let Some(v) = v {
            out.push((p, v));
        }
    }
    out.sort_by(|a, b| b.1.cmp(&a.1));
    Ok(out)
}

/// Ejecuta `f` en otro hilo con tiempo límite (una unidad de red caída puede tardar minutos en fallar).
pub(crate) fn with_timeout<T: Send + 'static>(secs: u64, f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(f());
    });
    rx.recv_timeout(Duration::from_secs(secs)).ok()
}

fn attempt_file(app: &AppHandle) -> Option<PathBuf> {
    use tauri::Manager;
    app.path().app_data_dir().ok().map(|d| d.join("update-attempt.txt"))
}

/// La aplicación instalada (no una compilación de desarrollo en `target\`).
fn is_installed() -> bool {
    std::env::current_exe()
        .map(|p| !p.components().any(|c| c.as_os_str().eq_ignore_ascii_case("target")))
        .unwrap_or(false)
}

fn decide(current: &str, found: Option<&(PathBuf, (u32, u32, u32))>, recent_attempt: Option<&str>) -> UpdateInfo {
    let mut info = UpdateInfo { current: current.to_string(), available: None, file: None, update: false, note: String::new() };
    let Some((path, v)) = found else {
        info.note = "No hay ningún instalador de Globex MailC en la carpeta.".into();
        return info;
    };
    let available = fmt_version(*v);
    info.available = Some(available.clone());
    info.file = Some(path.to_string_lossy().to_string());
    if parse_version(current) == Some(*v) {
        info.note = "Tiene la versión publicada.".into();
    } else if recent_attempt == Some(available.as_str()) {
        info.note = format!("Ya se intentó instalar la versión {available} hace poco y no se completó. Se volverá a intentar más tarde.");
    } else {
        info.update = true;
    }
    info
}

/// Raíz de red que la unidad Z: tiene conectada en los equipos de Globex.
pub const NET_ROOT: &str = r"\\globex.local\dfs\GLOBEX";

/// La carpeta por la ruta de red completa (funciona aunque el equipo no tenga la unidad Z:
/// conectada) y por Z:, en ese orden. Otras rutas, tal cual.
pub fn alternates(source: &str) -> Vec<String> {
    let s = source.trim();
    let low = s.to_lowercase();
    let root_low = NET_ROOT.to_lowercase();
    if low.starts_with("z:\\") {
        vec![format!("{NET_ROOT}\\{}", &s[3..]), s.to_string()]
    } else if low.starts_with(&format!("{root_low}\\")) {
        vec![s.to_string(), format!("Z:\\{}", &s[NET_ROOT.len() + 1..])]
    } else {
        vec![s.to_string()]
    }
}

/// Comprueba la versión publicada en `source` (carpeta o archivo del instalador).
#[tauri::command]
pub async fn check_update(app: AppHandle, source: String) -> Res<UpdateInfo> {
    let current = app.package_info().version.to_string();
    let source = source.trim().trim_matches('"').to_string();
    if source.is_empty() {
        return Err("No se ha indicado la carpeta de actualizaciones.".into());
    }
    // La misma carpeta por la ruta de red completa y por la unidad Z: (la que responda primero)
    let mut list = None;
    let mut err = String::new();
    for alt in alternates(&source) {
        let src = PathBuf::from(&alt);
        let found = tauri::async_runtime::spawn_blocking(move || with_timeout(15, move || scan(&src)))
            .await
            .map_err(|e| e.to_string())?;
        match found {
            None => err = format!("La carpeta {alt} no responde (¿sin conexión a la red?)."),
            Some(Err(e)) => err = format!("No se puede abrir {alt}: {e}"),
            Some(Ok(l)) => {
                list = Some(l);
                break;
            }
        }
    }
    let Some(list) = list else { return Err(err) };
    // Intento reciente a la misma versión (instalación fallida): no se repite enseguida
    let recent = attempt_file(&app).and_then(|f| std::fs::read_to_string(f).ok()).and_then(|s| {
        let (v, t) = s.trim().split_once(' ')?;
        let t: i64 = t.parse().ok()?;
        (chrono::Utc::now().timestamp() - t < RETRY_SECS).then(|| v.to_string())
    });
    let mut info = decide(&current, list.first(), recent.as_deref());
    if info.update && !is_installed() {
        info.update = false;
        info.note = "Versión de desarrollo: no se actualiza automáticamente.".into();
    }
    Ok(info)
}

/// Copia el instalador al equipo, lo lanza en modo silencioso (vuelve a abrir la aplicación al
/// terminar) y cierra la aplicación para que pueda sustituir los archivos.
#[tauri::command]
pub async fn apply_update(app: AppHandle, file: String, version: String) -> Res<()> {
    let dir = std::env::temp_dir().join("globex-mailc").join("update");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let local = dir.join(format!("{PREFIX}{version}_setup.exe"));
    let (src, dst) = (PathBuf::from(&file), local.clone());
    let copied = tauri::async_runtime::spawn_blocking(move || with_timeout(180, move || std::fs::copy(&src, &dst)))
        .await
        .map_err(|e| e.to_string())?;
    match copied {
        None => return Err("La copia del instalador desde la red tarda demasiado.".into()),
        Some(Err(err)) => return Err(format!("No se pudo copiar el instalador: {err}")),
        Some(Ok(_)) => {}
    }
    if let Some(f) = attempt_file(&app) {
        let _ = std::fs::write(f, format!("{version} {}", chrono::Utc::now().timestamp()));
    }
    std::process::Command::new(&local)
        .args(["/S", "/R"])
        .spawn()
        .map_err(|e| format!("No se pudo iniciar el instalador: {e}"))?;
    // Se deja un momento para que la interfaz muestre el aviso y el instalador arranque
    let a = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(600)).await;
        a.exit(0);
    });
    Ok(())
}

// ====================================================================== GitHub
// Primero se busca en GitHub (Releases del repositorio, `latest.json`). Cada versión va firmada con
// la clave del proyecto y el programa solo instala lo que lleva esa firma. Si GitHub no responde (sin
// Internet), la interfaz prueba con la carpeta de red.

#[derive(serde::Serialize, Clone, Debug)]
pub struct GhInfo {
    pub current: String,
    /// Versión publicada en GitHub, si es más nueva que la instalada
    pub available: Option<String>,
    pub update: bool,
    pub note: String,
    /// Instalaciones que no se actualizan solas (Android, paquete de Arch): enlace de descarga de la nueva
    pub download: Option<String>,
}

/// Versiones publicadas en GitHub (el mismo `latest.json` del actualizador).
const GH_LATEST_JSON: &str = "https://github.com/globexticservices/globex-mailc/releases/latest/download/latest.json";
/// APK de la última versión (nombre fijo para que este enlace no cambie).
pub const GH_ANDROID_APK: &str = "https://github.com/globexticservices/globex-mailc/releases/latest/download/Globex.MailC_android.apk";
/// Paquete de Arch / CachyOS de la última versión (nombre fijo).
pub const GH_ARCH_PKG: &str = "https://github.com/globexticservices/globex-mailc/releases/latest/download/Globex.MailC_arch.pkg.tar.zst";

/// Si esta instalación se actualiza a mano, el enlace de la descarga. El paquete de Arch se compila con
/// `MAILC_PAQUETE=arch`: lo instala pacman en /usr y el actualizador de Tauri no puede reemplazarlo.
fn manual_download() -> Option<&'static str> {
    if cfg!(mobile) {
        Some(GH_ANDROID_APK)
    } else if option_env!("MAILC_PAQUETE") == Some("arch") {
        Some(GH_ARCH_PKG)
    } else {
        None
    }
}

/// Compara con `latest.json` sin el actualizador de Tauri (para las instalaciones que se actualizan a mano).
async fn gh_check_manual(app: &AppHandle, url: &str) -> Res<GhInfo> {
    let current = app.package_info().version.to_string();
    let client = reqwest::Client::builder().timeout(Duration::from_secs(20)).build().map_err(|e| e.to_string())?;
    let v: serde_json::Value = client
        .get(GH_LATEST_JSON)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("No se pudo consultar GitHub: {e}"))?
        .json()
        .await
        .map_err(|e| format!("Respuesta de GitHub no válida: {e}"))?;
    let latest = v["version"].as_str().unwrap_or("").trim_start_matches('v').to_string();
    let newer = match (parse_version(&latest), parse_version(&current)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    };
    Ok(if newer {
        GhInfo { current, available: Some(latest), update: true, note: String::new(), download: Some(url.into()) }
    } else {
        GhInfo { current, available: None, update: false, note: "Tiene la última versión publicada en GitHub.".into(), download: None }
    })
}

/// Abre en el navegador la descarga de la versión nueva (Android pregunta si se instala; en Arch se
/// instala con pacman).
async fn gh_open_download(app: &AppHandle, url: &str) -> Res<()> {
    use tauri_plugin_opener::OpenerExt;
    app.opener().open_url(url, None::<&str>).map_err(|e| format!("No se pudo abrir la descarga: {e}"))
}

#[cfg(desktop)]
/// Mira en GitHub si hay una versión más nueva.
#[tauri::command]
pub async fn gh_check_update(app: AppHandle) -> Res<GhInfo> {
    if let Some(url) = manual_download() {
        return gh_check_manual(&app, url).await;
    }
    use tauri_plugin_updater::UpdaterExt;
    let current = app.package_info().version.to_string();
    let updater = app.updater().map_err(|e| e.to_string())?;
    let found = tokio::time::timeout(Duration::from_secs(20), updater.check())
        .await
        .map_err(|_| "GitHub no responde.".to_string())?
        .map_err(|e| format!("No se pudo consultar GitHub: {e}"))?;
    Ok(match found {
        Some(u) if is_installed() => GhInfo { current, available: Some(u.version.clone()), update: true, note: String::new(), download: None },
        Some(u) => GhInfo {
            current,
            available: Some(u.version.clone()),
            update: false,
            note: "Versión de desarrollo: no se actualiza automáticamente.".into(),
            download: None,
        },
        None => GhInfo { current, available: None, update: false, note: "Tiene la última versión publicada en GitHub.".into(), download: None },
    })
}

#[cfg(desktop)]
/// Descarga de GitHub la versión nueva, comprueba su firma, la instala y vuelve a abrir la aplicación.
#[tauri::command]
pub async fn gh_apply_update(app: AppHandle) -> Res<()> {
    if let Some(url) = manual_download() {
        return gh_open_download(&app, url).await;
    }
    use tauri_plugin_updater::UpdaterExt;
    let updater = app.updater().map_err(|e| e.to_string())?;
    let Some(update) = updater.check().await.map_err(|e| format!("No se pudo consultar GitHub: {e}"))? else {
        return Err("Ya no hay ninguna versión nueva en GitHub.".into());
    };
    update
        .download_and_install(|_, _| {}, || {})
        .await
        .map_err(|e| format!("No se pudo descargar o instalar la versión {}: {e}", update.version))?;
    // En Windows el instalador ya ha cerrado la aplicación y la vuelve a abrir; en macOS y Linux se reinicia aquí
    app.restart();
}

// ---------------------------------------------------------------------- Android
// En el móvil no hay actualizador de Tauri: se lee la versión de `latest.json` y, si hay una nueva, se
// abre en el navegador el APK de la última versión. Android lo descarga y pide confirmar la
// instalación; va firmado con la misma clave, así que se instala encima conservando las cuentas.

#[cfg(mobile)]
#[tauri::command]
pub async fn gh_check_update(app: AppHandle) -> Res<GhInfo> {
    gh_check_manual(&app, GH_ANDROID_APK).await
}

#[cfg(mobile)]
#[tauri::command]
pub async fn gh_apply_update(app: AppHandle) -> Res<()> {
    gh_open_download(&app, GH_ANDROID_APK).await
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn network_alternates() {
        assert_eq!(alternates(r"Z:\TECNICO DPTO"), vec![r"\\globex.local\dfs\GLOBEX\TECNICO DPTO".to_string(), r"Z:\TECNICO DPTO".to_string()]);
        assert_eq!(alternates(r"z:\administracion")[0], r"\\globex.local\dfs\GLOBEX\administracion");
        assert_eq!(alternates(r"\\globex.local\dfs\globex\TECNICO DPTO"), vec![r"\\globex.local\dfs\globex\TECNICO DPTO".to_string(), r"Z:\TECNICO DPTO".to_string()]);
        assert_eq!(alternates(r"D:\instaladores"), vec![r"D:\instaladores".to_string()]);
    }

    #[test]
    fn versions() {
        assert_eq!(parse_version("2.0.13"), Some((2, 0, 13)));
        assert_eq!(parse_version("2.1"), Some((2, 1, 0)));
        assert_eq!(parse_version("2.0.0.0"), Some((2, 0, 0)));
        assert_eq!(parse_version("x"), None);
        assert_eq!(name_version("Globex MailC_2.0.3_x64-setup.exe"), Some((2, 0, 3)));
        assert_eq!(name_version("otro.exe"), None);
        // VS_FIXEDFILEINFO con versión de producto 2.0.7.0
        let mut b = vec![0u8; 10];
        b.extend(0xFEEF04BDu32.to_le_bytes());
        b.extend([0u8; 12]);
        b.extend(((2u32 << 16) | 0).to_le_bytes());
        b.extend((7u32 << 16).to_le_bytes());
        assert_eq!(pe_version(&b), Some((2, 0, 7)));
        let f = (PathBuf::from("Z:/x/Globex MailC_2.0.7_x64-setup.exe"), (2, 0, 7));
        assert!(decide("2.0.6", Some(&f), None).update);
        assert!(decide("2.0.8", Some(&f), None).update, "distinta (también anterior): se instala la publicada");
        assert!(!decide("2.0.7", Some(&f), None).update);
        assert!(!decide("2.0.6", Some(&f), Some("2.0.7")).update, "intento reciente fallido");
        assert!(!decide("2.0.6", None, None).update);
    }

    /// El instalador generado por la compilación lleva su versión en el recurso del ejecutable.
    #[test]
    fn reads_real_installer() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/release/bundle/nsis");
        let Ok(list) = scan(&dir) else { return };
        for (p, v) in list {
            let name = p.file_name().unwrap().to_string_lossy().to_string();
            assert_eq!(pe_version(&read_head(&p).unwrap()), Some(v), "recurso de versión de {name}");
            assert_eq!(Some(v), name_version(&name), "{name}");
        }
    }
}
