//! Contenido externo de los mensajes (imágenes, hojas de estilo) y vista en el navegador.
//!
//! El panel de lectura carga las imágenes remotas directamente. Cuando una no carga (servidores que
//! rechazan peticiones desde otra web, protección contra rastreo del visor…), la interfaz la pide
//! aquí: se descarga como lo haría un navegador y se devuelve como `data:` para incrustarla.
use std::sync::LazyLock;
use std::time::Duration;

use base64::Engine;
use tauri::AppHandle;
use tauri_plugin_opener::OpenerExt;

type Res<T> = Result<T, String>;

const MAX_IMAGE: usize = 15 * 1024 * 1024;

static HTTP: LazyLock<reqwest::Client> = LazyLock::new(|| {
    reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0 Safari/537.36")
        .timeout(Duration::from_secs(20))
        .redirect(reqwest::redirect::Policy::limited(8))
        .build()
        .expect("cliente HTTP")
});

/// Tipo de imagen por la extensión, si el servidor no lo indica bien.
fn guess_type(url: &str) -> Option<&'static str> {
    let path = url.split(['?', '#']).next().unwrap_or("").to_ascii_lowercase();
    [(".png", "image/png"), (".jpg", "image/jpeg"), (".jpeg", "image/jpeg"), (".gif", "image/gif"), (".webp", "image/webp"), (".svg", "image/svg+xml"), (".bmp", "image/bmp"), (".ico", "image/x-icon")]
        .iter()
        .find(|(ext, _)| path.ends_with(ext))
        .map(|(_, t)| *t)
}

/// Descarga una imagen remota y la devuelve como `data:` URI.
#[tauri::command]
pub async fn fetch_image(url: String) -> Res<String> {
    let url = if url.starts_with("//") { format!("https:{url}") } else { url };
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("Dirección no válida".into());
    }
    let resp = HTTP.get(&url).header("Accept", "image/avif,image/webp,image/apng,image/*,*/*;q=0.8").send().await.map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("El servidor respondió {}", resp.status()));
    }
    let ctype = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.split(';').next().unwrap_or("").trim().to_ascii_lowercase())
        .unwrap_or_default();
    let ctype = if ctype.starts_with("image/") { ctype } else { guess_type(&url).ok_or("No es una imagen")?.to_string() };
    if resp.content_length().is_some_and(|n| n as usize > MAX_IMAGE) {
        return Err("Imagen demasiado grande".into());
    }
    let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
    if bytes.len() > MAX_IMAGE {
        return Err("Imagen demasiado grande".into());
    }
    Ok(format!("data:{ctype};base64,{}", base64::engine::general_purpose::STANDARD.encode(&bytes)))
}

/// Abre el mensaje (ya con las imágenes incrustadas) en el navegador predeterminado: útil para
/// correos con un diseño que el panel de lectura no muestra bien.
#[tauri::command]
pub fn open_html_in_browser(app: AppHandle, html: String, subject: String) -> Res<()> {
    let dir = std::env::temp_dir().join("globex-mailc");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let name: String = subject.chars().filter(|c| c.is_alphanumeric() || *c == ' ' || *c == '-').take(60).collect();
    let name = if name.trim().is_empty() { "mensaje".to_string() } else { name.trim().replace(' ', "_") };
    let path = dir.join(format!("{name}-{}.html", &uuid::Uuid::new_v4().simple().to_string()[..8]));
    let doc = if html.to_ascii_lowercase().contains("<html") {
        html
    } else {
        format!("<!DOCTYPE html><html><head><meta charset=\"utf-8\"><title>{}</title></head><body>{html}</body></html>", crate::html::escape(&subject))
    };
    std::fs::write(&path, doc).map_err(|e| e.to_string())?;
    app.opener().open_path(path.to_string_lossy().to_string(), None::<&str>).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    #[test]
    fn image_types() {
        assert_eq!(super::guess_type("https://x.es/a/logo.PNG?v=2"), Some("image/png"));
        assert_eq!(super::guess_type("https://x.es/pixel"), None);
    }
}
