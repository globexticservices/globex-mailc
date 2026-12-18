//! Lista de deseos: sugerencias de los usuarios para próximas versiones. Cada deseo se guarda como
//! un archivo de texto en una carpeta de red (`\\globex.local\dfs\GLOBEX\TECNICO DPTO\deseosmailc`, que es la misma que `Z:\TECNICO DPTO\deseosmailc`) para recopilarlos
//! después. Si la carpeta no está accesible (fuera de la oficina, sin red), el deseo queda en el
//! equipo y se envía solo en cuanto vuelva a estarlo.
//!
//! Copia local de todos (enviados y pendientes) en `deseos.json`, en la carpeta de datos de la
//! aplicación, para «Mis deseos».
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

type Res<T> = Result<T, String>;

/// Carpeta de red (ruta completa: funciona aunque el equipo no tenga la unidad Z: conectada) y, de reserva, la unidad Z:.
pub const FOLDERS: [&str; 2] = [r"\\globex.local\dfs\GLOBEX\TECNICO DPTO\deseosmailc", r"Z:\TECNICO DPTO\deseosmailc"];

/// Recurso de red para conectarse desde el Mac o Linux (Finder → Ir → Conectarse al servidor).
pub const SMB_URL: &str = "smb://globex.local/dfs/GLOBEX";

/// Carpetas donde probar a escribir. En Windows, las rutas de red. En el Mac y en Linux no existen
/// las rutas \\servidor ni Z:: se busca el recurso entre los volúmenes conectados (/Volumes en el Mac;
/// gvfs, /mnt y /media en Linux), sea cual sea el punto por el que se montó (dfs, GLOBEX o TECNICO DPTO).
fn folders() -> Vec<PathBuf> {
    if cfg!(windows) {
        return FOLDERS.iter().map(PathBuf::from).collect();
    }
    let mut roots: Vec<PathBuf> = vec![PathBuf::from("/Volumes"), PathBuf::from("/mnt"), PathBuf::from("/media")];
    if let Ok(user) = std::env::var("USER") {
        roots.push(PathBuf::from("/media").join(&user));
        roots.push(PathBuf::from("/run/media").join(&user));
    }
    if let Ok(dir) = std::env::var("XDG_RUNTIME_DIR") {
        roots.push(PathBuf::from(dir).join("gvfs"));
    }
    find_share(&roots)
}

/// Dentro de cada volumen montado, la carpeta «TECNICO DPTO» (directa o bajo GLOBEX o dfs/GLOBEX).
fn find_share(roots: &[PathBuf]) -> Vec<PathBuf> {
    let mut out = vec![];
    for root in roots {
        let Ok(rd) = std::fs::read_dir(root) else { continue };
        for vol in rd.flatten().map(|e| e.path()) {
            let tries = [vol.clone(), vol.join("TECNICO DPTO"), vol.join("GLOBEX").join("TECNICO DPTO"), vol.join("dfs").join("GLOBEX").join("TECNICO DPTO")];
            for t in tries {
                if t.file_name().is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case("TECNICO DPTO")) && t.is_dir() {
                    let d = t.join("deseosmailc");
                    if !out.contains(&d) {
                        out.push(d);
                    }
                }
            }
        }
    }
    out
}

/// Usuario y nombre del equipo (en Windows, USERNAME y COMPUTERNAME; en el Mac y Linux, USER y el
/// nombre del equipo).
fn who() -> (String, String) {
    let user = std::env::var("USERNAME").or_else(|_| std::env::var("USER")).unwrap_or_default();
    let mut computer = std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).unwrap_or_default();
    if computer.is_empty() {
        #[cfg(target_os = "macos")]
        let cmd = std::process::Command::new("scutil").args(["--get", "ComputerName"]).output();
        #[cfg(not(target_os = "macos"))]
        let cmd = std::process::Command::new("hostname").output();
        computer = cmd.ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
    }
    (user, computer)
}

/// Evita que dos envíos a la vez se pisen el archivo local.
static LOCK: Mutex<()> = Mutex::new(());

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Wish {
    pub id: String,
    pub created: i64,
    /// mejora | fallo | idea
    pub kind: String,
    pub text: String,
    pub user: String,
    pub computer: String,
    pub version: String,
    /// Copiado a la carpeta de red
    pub sent: bool,
    #[serde(default)]
    pub file: String,
}

fn local_file(app: &AppHandle) -> Res<PathBuf> {
    let d = app.path().app_data_dir().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    Ok(d.join("deseos.json"))
}

fn load(app: &AppHandle) -> Vec<Wish> {
    local_file(app).ok().and_then(|p| std::fs::read_to_string(p).ok()).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

fn save(app: &AppHandle, list: &[Wish]) -> Res<()> {
    let p = local_file(app)?;
    let tmp = p.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(list).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &p).map_err(|e| e.to_string())
}

/// Solo letras, números, guion y guion bajo (nombre de archivo válido en cualquier sitio).
fn clean(s: &str) -> String {
    let v: String = s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' }).collect();
    let v = v.trim_matches('-').to_string();
    if v.is_empty() {
        "desconocido".into()
    } else {
        v.chars().take(40).collect()
    }
}

pub fn kind_label(k: &str) -> &'static str {
    match k {
        "fallo" => "Fallo",
        "idea" => "Idea",
        _ => "Mejora",
    }
}

/// «2026-12-16_1032_PC-01_pedro_a1b2c3.txt»
pub fn file_name(w: &Wish) -> String {
    let dt = chrono::DateTime::from_timestamp(w.created, 0).map(|d| d.with_timezone(&chrono::Local)).unwrap_or_else(chrono::Local::now);
    format!("{}_{}_{}_{}.txt", dt.format("%Y-%m-%d_%H%M%S"), clean(&w.computer), clean(&w.user), &w.id[..w.id.len().min(6)])
}

pub fn file_text(w: &Wish) -> String {
    let dt = chrono::DateTime::from_timestamp(w.created, 0).map(|d| d.with_timezone(&chrono::Local)).unwrap_or_else(chrono::Local::now);
    // CRLF: se lee bien con el Bloc de notas
    format!(
        "Deseo para Globex MailC\r\nFecha: {}\r\nUsuario: {}\r\nEquipo: {}\r\nVersión: {}\r\nTipo: {}\r\n\r\n{}\r\n",
        dt.format("%d/%m/%Y %H:%M"),
        w.user,
        w.computer,
        w.version,
        kind_label(&w.kind),
        w.text.trim().replace("\r\n", "\n").replace('\n', "\r\n")
    )
}

/// Escribe el archivo en la carpeta de red (con tiempo límite: una unidad caída puede tardar
/// minutos en fallar). Devuelve el nombre del archivo.
fn write_remote(folder: &Path, w: &Wish) -> Res<String> {
    let folder = folder.to_path_buf();
    let name = file_name(w);
    let text = file_text(w);
    let n2 = name.clone();
    let r = crate::updater::with_timeout(12, move || -> std::io::Result<()> {
        std::fs::create_dir_all(&folder)?;
        let path = folder.join(&n2);
        if path.exists() {
            return Ok(()); // ya enviado antes (reintento)
        }
        let tmp = folder.join(format!("{n2}.tmp"));
        std::fs::write(&tmp, text.as_bytes())?;
        std::fs::rename(&tmp, &path)
    });
    match r {
        None => Err(format!("La carpeta {} no responde.", folder_display())),
        Some(Err(e)) => Err(format!("No se puede escribir en {}: {e}", folder_display())),
        Some(Ok(())) => Ok(name),
    }
}

fn folder_display() -> &'static str {
    FOLDERS[0]
}

/// Prueba cada ruta de la carpeta de red hasta que una funcione.
fn write_any(w: &Wish) -> Res<String> {
    let list = folders();
    if list.is_empty() {
        return Err(format!(
            "No se encuentra la carpeta de red. Conéctese a {SMB_URL} (en el Finder: Ir → Conectarse al servidor) y el deseo se enviará solo."
        ));
    }
    let mut last = String::new();
    for f in list {
        match write_remote(&f, w) {
            Ok(n) => return Ok(n),
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// Abre la conexión a la carpeta de red (Mac y Linux): el sistema pide usuario y contraseña la
/// primera vez y la monta; después los deseos pendientes se envían solos.
#[tauri::command]
pub fn wish_connect(app: AppHandle) -> Res<()> {
    use tauri_plugin_opener::OpenerExt;
    app.opener().open_url(SMB_URL, None::<&str>).map_err(|e| e.to_string())
}

/// ¿Hace falta conectarse a mano a la carpeta de red? (Mac y Linux, si no está montada)
#[tauri::command]
pub fn wish_needs_connect() -> bool {
    !cfg!(windows) && folders().is_empty()
}

#[derive(Serialize)]
pub struct WishResult {
    pub wish: Wish,
    /// Motivo si no se pudo copiar a la carpeta de red (queda pendiente)
    pub error: Option<String>,
}

/// Guarda un deseo y lo copia a la carpeta de red (o lo deja pendiente).
#[tauri::command]
pub async fn wish_submit(app: AppHandle, kind: String, text: String) -> Res<WishResult> {
    let text = text.trim().to_string();
    if text.chars().count() < 3 {
        return Err("Escriba su deseo.".into());
    }
    if text.chars().count() > 10_000 {
        return Err("El texto es demasiado largo (máximo 10 000 caracteres).".into());
    }
    let (user, computer) = who();
    let mut w = Wish {
        id: uuid::Uuid::new_v4().simple().to_string(),
        created: chrono::Utc::now().timestamp(),
        kind: match kind.as_str() {
            "fallo" | "idea" => kind,
            _ => "mejora".into(),
        },
        text,
        user,
        computer,
        version: app.package_info().version.to_string(),
        sent: false,
        file: String::new(),
    };
    {
        let _g = LOCK.lock().unwrap();
        let mut list = load(&app);
        list.push(w.clone());
        save(&app, &list)?;
    }
    let w2 = w.clone();
    let res = tauri::async_runtime::spawn_blocking(move || write_any(&w2)).await.map_err(|e| e.to_string())?;
    let error = match res {
        Ok(name) => {
            w.sent = true;
            w.file = name;
            mark_sent(&app, &w.id, &w.file)?;
            None
        }
        Err(e) => Some(e),
    };
    Ok(WishResult { wish: w, error })
}

fn mark_sent(app: &AppHandle, id: &str, file: &str) -> Res<()> {
    let _g = LOCK.lock().unwrap();
    let mut list = load(app);
    if let Some(x) = list.iter_mut().find(|x| x.id == id) {
        x.sent = true;
        x.file = file.to_string();
    }
    save(app, &list)
}

/// Mis deseos (los más recientes primero).
#[tauri::command]
pub fn wish_list(app: AppHandle) -> Vec<Wish> {
    let mut v = load(&app);
    v.sort_by(|a, b| b.created.cmp(&a.created));
    v
}

/// Envía los pendientes. Devuelve cuántos se han enviado ahora.
#[tauri::command]
pub async fn wish_flush(app: AppHandle) -> Res<usize> {
    let pending: Vec<Wish> = load(&app).into_iter().filter(|w| !w.sent).collect();
    let mut n = 0;
    for w in pending {
        let w2 = w.clone();
        match tauri::async_runtime::spawn_blocking(move || write_any(&w2)).await.map_err(|e| e.to_string())? {
            Ok(name) => {
                mark_sent(&app, &w.id, &name)?;
                n += 1;
            }
            Err(_) => break, // la carpeta sigue sin estar accesible
        }
    }
    Ok(n)
}

/// Quita un deseo pendiente (aún no enviado) de la lista.
#[tauri::command]
pub fn wish_delete(app: AppHandle, id: String) -> Res<()> {
    let _g = LOCK.lock().unwrap();
    let list: Vec<Wish> = load(&app).into_iter().filter(|w| !(w.id == id && !w.sent)).collect();
    save(&app, &list)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wish_file_name_and_text() {
        let w = Wish {
            id: "abcdef123456".into(),
            created: 1_797_400_000,
            kind: "fallo".into(),
            text: "Línea 1\nLínea 2".into(),
            user: "usuario.prueba".into(),
            computer: "PC/01 oficina".into(),
            version: "2.0.21".into(),
            ..Default::default()
        };
        let n = file_name(&w);
        assert!(n.ends_with("_PC-01-oficina_usuario-prueba_abcdef.txt"), "{n}");
        assert!(!n.contains(' ') && !n.contains('/'));
        let t = file_text(&w);
        assert!(t.contains("Tipo: Fallo\r\n") && t.contains("Línea 1\r\nLínea 2") && t.contains("Versión: 2.0.21"));
        // Escribe en una carpeta y no duplica al reintentar
        let dir = std::env::temp_dir().join(format!("deseos-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(write_remote(&dir, &w).unwrap(), n);
        assert_eq!(write_remote(&dir, &w).unwrap(), n);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn busca_la_carpeta_en_los_volumenes_montados() {
        // Como /Volumes del Mac: montado por dfs, por GLOBEX o directamente TECNICO DPTO
        let root = std::env::temp_dir().join(format!("volumes-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("dfs").join("GLOBEX").join("TECNICO DPTO")).unwrap();
        std::fs::create_dir_all(root.join("GLOBEX").join("TECNICO DPTO")).unwrap();
        std::fs::create_dir_all(root.join("TECNICO DPTO")).unwrap();
        std::fs::create_dir_all(root.join("Macintosh HD").join("Users")).unwrap();
        let found = find_share(&[root.clone(), root.join("no-existe")]);
        assert_eq!(found.len(), 3, "{found:?}");
        assert!(found.iter().all(|p| p.ends_with("TECNICO DPTO/deseosmailc") || p.ends_with(r"TECNICO DPTO\deseosmailc")));
        let _ = std::fs::remove_dir_all(&root);
    }
}
