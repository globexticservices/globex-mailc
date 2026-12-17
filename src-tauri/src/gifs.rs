//! GIF animados para el correo nuevo: búsqueda en GIPHY (necesita una clave gratuita de
//! developers.giphy.com, guardada cifrada) y descarga del GIF elegido para incrustarlo en el
//! mensaje. Solo se envía a GIPHY el texto que se busca.
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use base64::Engine;
use serde::Serialize;
use serde_json::Value;

use crate::state::AppState;

type Res<T> = Result<T, String>;
type St<'a> = tauri::State<'a, Arc<AppState>>;

const SECRET_ID: &str = "app";
const SECRET_NAME: &str = "giphy";
/// Tamaño máximo del GIF que se incrusta (los correos grandes tardan y algunos servidores los rechazan)
const MAX_BYTES: usize = 8 * 1024 * 1024;

static HTTP: LazyLock<reqwest::Client> = LazyLock::new(|| {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(60))
        .build()
        .expect("cliente HTTP")
});

fn get_key(state: &AppState) -> Option<String> {
    state.store.get_secret(SECRET_ID, SECRET_NAME).filter(|k| !k.trim().is_empty())
}

#[tauri::command]
pub fn gif_key_status(state: St) -> bool {
    get_key(&state).is_some()
}

/// Guarda la clave de GIPHY (vacía = quitarla).
#[tauri::command]
pub fn gif_set_key(state: St, key: String) -> Res<()> {
    state.store.set_secret(SECRET_ID, SECRET_NAME, key.trim()).map_err(|e| e.to_string())
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Gif {
    pub id: String,
    pub title: String,
    /// Miniatura para la lista de resultados
    pub preview: String,
    /// GIF que se inserta en el correo
    pub url: String,
    pub width: u32,
    pub height: u32,
}

#[derive(Serialize)]
pub struct GifPage {
    pub items: Vec<Gif>,
    /// Hay más resultados después de estos
    pub more: bool,
}

fn num(v: &Value) -> u32 {
    v.as_str().and_then(|s| s.parse().ok()).or_else(|| v.as_u64().map(|n| n as u32)).unwrap_or(0)
}

/// Resultados de GIPHY → lista. Para el correo, la versión reducida (máx. ~2 MB) si existe.
fn parse(v: &Value) -> Vec<Gif> {
    v["data"]
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(|g| {
                    let im = &g["images"];
                    let pick = |k: &str| im[k]["url"].as_str().filter(|u| !u.is_empty()).map(|u| (u.to_string(), &im[k]));
                    let (url, size) = pick("downsized").or_else(|| pick("fixed_width")).or_else(|| pick("original"))?;
                    let preview = im["fixed_width"]["webp"]
                        .as_str()
                        .or(im["fixed_width"]["url"].as_str())
                        .or(im["fixed_width_small"]["url"].as_str())
                        .unwrap_or(&url)
                        .to_string();
                    Some(Gif {
                        id: g["id"].as_str().unwrap_or("").to_string(),
                        title: g["title"].as_str().unwrap_or("").trim().to_string(),
                        preview,
                        url,
                        width: num(&size["width"]),
                        height: num(&size["height"]),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Busca GIF (sin texto: los más populares del momento). `offset`: para «Ver más».
#[tauri::command]
pub async fn gif_search(state: St<'_>, query: String, offset: u32) -> Res<GifPage> {
    let key = get_key(&state).ok_or("Falta la clave de GIPHY. Póngala en Configuración → GIF animados.")?;
    let q = query.trim();
    const LIMIT: u32 = 24;
    let (url, params): (&str, Vec<(&str, String)>) = if q.is_empty() {
        ("https://api.giphy.com/v1/gifs/trending", vec![])
    } else {
        ("https://api.giphy.com/v1/gifs/search", vec![("q", q.to_string()), ("lang", "es".into())])
    };
    let mut params = params;
    params.extend([("api_key", key), ("limit", LIMIT.to_string()), ("offset", offset.to_string()), ("rating", "pg-13".into())]);
    let r = HTTP.get(url).query(&params).send().await.map_err(|e| format!("No se pudo conectar con GIPHY: {e}"))?;
    match r.status().as_u16() {
        200 => {}
        401 | 403 => return Err("GIPHY no acepta la clave. Revísela en Configuración → GIF animados.".into()),
        429 => return Err("Se ha alcanzado el límite de búsquedas de la clave de GIPHY (la clave de pruebas permite unas 100 por hora). Inténtelo más tarde.".into()),
        s => return Err(format!("GIPHY respondió con un error ({s}).")),
    }
    let v: Value = r.json().await.map_err(|e| e.to_string())?;
    let items = parse(&v);
    let total = v["pagination"]["total_count"].as_u64().unwrap_or(0);
    let more = !items.is_empty() && (offset as u64 + LIMIT as u64) < total;
    Ok(GifPage { items, more })
}

/// Solo se descargan GIF de los servidores de GIPHY.
fn allowed(url: &str) -> bool {
    reqwest::Url::parse(url)
        .ok()
        .filter(|u| u.scheme() == "https")
        .and_then(|u| u.host_str().map(|h| h == "giphy.com" || h.ends_with(".giphy.com")))
        .unwrap_or(false)
}

/// Descarga el GIF y lo devuelve como `data:` para incrustarlo en el editor (al enviar pasa a
/// ser una imagen incrustada del mensaje).
#[tauri::command]
pub async fn gif_fetch(url: String) -> Res<String> {
    if !allowed(&url) {
        return Err("Dirección de GIF no válida.".into());
    }
    let r = HTTP.get(&url).send().await.map_err(|e| format!("No se pudo descargar el GIF: {e}"))?;
    if !r.status().is_success() {
        return Err(format!("No se pudo descargar el GIF ({}).", r.status()));
    }
    let ct = r
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .filter(|v| v.starts_with("image/"))
        .unwrap_or("image/gif")
        .to_string();
    let data = r.bytes().await.map_err(|e| e.to_string())?;
    if data.len() > MAX_BYTES {
        return Err("Ese GIF es demasiado grande para un correo. Elija otro.".into());
    }
    Ok(format!("data:{ct};base64,{}", base64::engine::general_purpose::STANDARD.encode(&data)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_results_and_checks_hosts() {
        let v: Value = serde_json::from_str(
            r#"{"data":[{"id":"abc","title":"Gato ","images":{"downsized":{"url":"https://media2.giphy.com/a.gif","width":"480","height":"270"},"fixed_width":{"url":"https://media2.giphy.com/s.gif","webp":"https://media2.giphy.com/s.webp","width":"200"}}},{"id":"x","images":{}}],"pagination":{"total_count":50}}"#,
        )
        .unwrap();
        let g = parse(&v);
        assert_eq!(g.len(), 1, "sin imágenes no se ofrece");
        assert_eq!(g[0], Gif { id: "abc".into(), title: "Gato".into(), preview: "https://media2.giphy.com/s.webp".into(), url: "https://media2.giphy.com/a.gif".into(), width: 480, height: 270 });
        assert!(allowed("https://media4.giphy.com/media/x/giphy.gif"));
        assert!(!allowed("http://media4.giphy.com/x.gif"));
        assert!(!allowed("https://giphy.com.evil.example/x.gif"));
        assert!(!allowed("https://example.com/x.gif"));
    }

    #[test]
    fn data_images_become_cid() {
        let (html, parts) = crate::html::data_images_to_cid(r#"<p>Hola</p><img alt="g" src="data:image/gif;base64,R0lGOD lh"><img src='data:image/gif;base64,R0lGODlh'><img src="https://x/y.png">"#);
        assert_eq!(parts.len(), 1, "la misma imagen dos veces va una sola vez");
        assert_eq!(parts[0].1, "image/gif");
        assert_eq!(&parts[0].2[..4], b"GIF8");
        let cid = &parts[0].0;
        assert_eq!(html, format!(r#"<p>Hola</p><img alt="g" src="cid:{cid}"><img src='cid:{cid}'><img src="https://x/y.png">"#));
    }
}
