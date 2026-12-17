//! WhatsApp y Teams: los clientes web oficiales en vistas incrustadas en la ventana principal.
//!
//! Cada vista es una página remota: no tiene acceso a los comandos de la aplicación (Tauri solo
//! concede permisos a las páginas locales). La sesión se guarda en el perfil del visor de la
//! aplicación, así que solo hay que iniciarla (QR de WhatsApp, cuenta de Microsoft 365) la primera vez.
//!
//! La página se comunica con la aplicación por su título: un script inicial sustituye las
//! notificaciones del navegador y la apertura de enlaces, y escribe `MARK{json}` en el título.
use tauri::webview::NewWindowResponse;
use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, Url, WebviewBuilder, WebviewUrl};
use tauri_plugin_opener::OpenerExt;

/// Una aplicación web integrada.
struct WebApp {
    /// Identificador: etiqueta de la vista y prefijo de los eventos (`<id>-unread`, `<id>-message`)
    id: &'static str,
    home: &'static str,
    /// Expresión regular (JavaScript) de los servidores propios: sus enlaces se abren dentro
    hosts_js: &'static str,
    /// Navegaciones permitidas en la vista (el resto, al navegador predeterminado)
    inside: fn(&Url) -> bool,
}

const APPS: &[WebApp] = &[
    WebApp {
        id: "whatsapp",
        home: "https://web.whatsapp.com/",
        hosts_js: r"(^|\.)whatsapp\.(com|net)$",
        inside: inside_whatsapp,
    },
    WebApp {
        id: "teams",
        home: "https://teams.microsoft.com/v2/",
        hosts_js: r"(^|\.)(teams\.microsoft\.com|teams\.cloud\.microsoft|teams\.live\.com|microsoftonline\.com|login\.live\.com|login\.microsoft\.com|office\.com|microsoft365\.com)$",
        inside: inside_teams,
    },
];

fn app_def(id: &str) -> Res<&'static WebApp> {
    APPS.iter().find(|a| a.id == id).ok_or_else(|| format!("Aplicación desconocida: {id}"))
}

/// Marca invisible con la que la página pasa avisos y enlaces por el título.
const MARK: &str = "\u{2063}WA:";

/// Script inicial (se ejecuta en la página antes que la propia aplicación web).
const SHIM: &str = r#"(() => {
  const MARK = '⁣WA:';
  // Mensaje a la aplicación a través del título
  // Los mensajes van en cola y espaciados: si el título cambia dos veces muy seguidas, el visor
  // puede notificar solo el último cambio y el aviso se perdería.
  const queue = [];
  let busy = false;
  let prev = '';
  const pump = () => {
    if (busy || !queue.length) return;
    busy = true;
    try {
      if (!document.title.startsWith(MARK)) prev = document.title;
      document.title = MARK + JSON.stringify(queue.shift());
    } catch (e) {}
    setTimeout(() => {
      try { if (document.title.startsWith(MARK)) document.title = prev; } catch (e) {}
      setTimeout(() => { busy = false; pump(); }, 120);
    }, 150);
  };
  const send = (obj) => { queue.push(obj); pump(); };
  window.__mailcSend = send;
  // Notificaciones: la página cree tener permiso y cada una se entrega a la aplicación,
  // que la muestra como notificación del sistema.
  function Fake(title, opts) {
    opts = opts || {};
    send({ t: String(title || ''), b: String(opts.body || '') });
    const n = new EventTarget();
    n.title = title; n.body = opts.body || ''; n.tag = opts.tag || ''; n.data = opts.data;
    n.close = () => {}; n.onclick = null; n.onclose = null; n.onerror = null; n.onshow = null;
    return n;
  }
  Fake.permission = 'granted';
  Fake.requestPermission = (cb) => { if (cb) cb('granted'); return Promise.resolve('granted'); };
  Object.defineProperty(window, 'Notification', { value: Fake, configurable: true, writable: true });
  if (window.ServiceWorkerRegistration) {
    ServiceWorkerRegistration.prototype.showNotification = function (title, opts) { Fake(title, opts); return Promise.resolve(); };
  }
  const q = navigator.permissions && navigator.permissions.query && navigator.permissions.query.bind(navigator.permissions);
  if (q) navigator.permissions.query = (d) => (d && d.name === 'notifications')
    ? Promise.resolve({ state: 'granted', status: 'granted', onchange: null, addEventListener() {}, removeEventListener() {} })
    : q(d);
  // Enlaces de los chats: se abren en una ventana nueva (target=_blank / window.open), y esa petición
  // no llega a la aplicación en una vista incrustada. Se pasan a la aplicación, que los abre en el
  // navegador predeterminado (o en «Correo nuevo» si son mailto:).
  const HOSTS = new RegExp(__HOSTS__);
  const inside = (u) => {
    try {
      const x = new URL(u, location.href);
      if (x.protocol === 'blob:' || x.protocol === 'data:' || x.protocol === 'about:') return true;
      return x.protocol === 'https:' && HOSTS.test(x.hostname);
    } catch (e) { return true; }
  };
  const out = (u) => { try { send({ u: new URL(u, location.href).href }); } catch (e) {} };
  document.addEventListener('click', (e) => {
    if (e.button !== 0) return;
    const a = e.target && e.target.closest ? e.target.closest('a[href]') : null;
    if (!a) return;
    const href = a.href || '';
    if (!href || /^javascript:/i.test(href) || a.hasAttribute('download') || inside(href)) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    out(href);
  }, true);
  const nativeOpen = window.open;
  window.open = function (u, ...rest) {
    if (u && !inside(String(u))) { out(String(u)); return null; }
    return nativeOpen.call(window, u, ...rest);
  };
})();"#;

/// WhatsApp: chat con mensajes sin leer más arriba de la lista (nombre y último mensaje), para el
/// aviso propio. Se ejecuta en la página; si no encuentra nada, el aviso sale sin nombre.
const SCRAPE_WA: &str = r#"(() => {
  let t = '', b = '';
  try {
    const side = document.querySelector('#pane-side') || document;
    const badge = [...side.querySelectorAll('span[aria-label]')].find((s) => {
      const l = s.getAttribute('aria-label') || '';
      return /^\d+\s/.test(l) && /unread|no le[ií]d|sin leer|mensaje/i.test(l);
    });
    const row = badge && badge.closest('[role="listitem"],[role="row"],[role="gridcell"]');
    if (row) {
      const titles = [...row.querySelectorAll('span[title]')].map((s) => s.getAttribute('title')).filter(Boolean);
      t = titles[0] || '';
      b = titles.find((x, i) => i > 0 && x !== t) || '';
    }
  } catch (e) {}
  (window.__mailcSend || (() => {}))({ t, b, f: 1 });
})();"#;

/// Contador de no leídos y hora del último aviso de cada aplicación.
#[derive(Default)]
struct Track {
    unread: Option<u32>,
    last_notify: i64,
}

static TRACK: std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<&'static str, Track>>> =
    std::sync::LazyLock::new(Default::default);

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// Nuevo valor del contador del título: true si ha subido (no en la primera lectura tras abrir la
/// página, que solo refleja lo que ya había sin leer).
fn unread_rose(id: &'static str, n: u32) -> bool {
    let mut m = TRACK.lock().unwrap();
    let tr = m.entry(id).or_default();
    matches!(tr.unread.replace(n), Some(p) if n > p)
}

fn mark_notified(id: &'static str) {
    TRACK.lock().unwrap().entry(id).or_default().last_notify = now_ms();
}

/// El contador ha subido: si la página no ha avisado por sí misma en un momento, se avisa aquí.
fn fallback_notify(app: AppHandle, id: &'static str, n: u32) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
        if now_ms() - TRACK.lock().unwrap().get(id).map(|t| t.last_notify).unwrap_or(0) < 4000 {
            return;
        }
        // WhatsApp: se pide a la página el chat (el aviso llega por el título, como los suyos)
        if id == "whatsapp" {
            if let Some(w) = app.get_webview(id) {
                if w.eval(SCRAPE_WA).is_ok() {
                    return;
                }
            }
        }
        mark_notified(id);
        let body = if n == 1 { "Tiene 1 mensaje sin leer".to_string() } else { format!("Tiene {n} mensajes sin leer") };
        let _ = app.emit(&format!("{id}-message"), WebMessage { title: String::new(), body });
    });
}

fn shim_for(app: &WebApp) -> String {
    SHIM.replace("__HOSTS__", &serde_json::to_string(app.hosts_js).unwrap_or_default())
}

#[derive(serde::Serialize, Clone)]
struct WebMessage {
    title: String,
    body: String,
}

/// Lo que la página manda por el título.
#[derive(Debug, PartialEq)]
enum TitleMsg {
    Notify(String, String),
    Open(String),
}

fn parse_title(title: &str) -> Option<TitleMsg> {
    let json = title.strip_prefix(MARK)?;
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    if let Some(u) = v["u"].as_str() {
        return Some(TitleMsg::Open(u.to_string()));
    }
    Some(TitleMsg::Notify(v["t"].as_str().unwrap_or("").to_string(), v["b"].as_str().unwrap_or("").to_string()))
}

type Res<T> = Result<T, String>;

fn e<E: std::fmt::Display>(err: E) -> String {
    err.to_string()
}

fn inside_whatsapp(u: &Url) -> bool {
    match u.scheme() {
        "https" => u.host_str().is_some_and(|h| h == "web.whatsapp.com" || h.ends_with(".whatsapp.com") || h.ends_with(".whatsapp.net")),
        "blob" | "data" | "about" => true,
        _ => false,
    }
}

/// Teams: el inicio de sesión de Microsoft 365 pasa por servidores que no se pueden prever (el de
/// inicio de sesión de la propia empresa, ADFS…), así que dentro de la vista se permite cualquier
/// página segura. Los enlaces de los chats no llegan aquí: el script los manda al navegador.
fn inside_teams(u: &Url) -> bool {
    matches!(u.scheme(), "https" | "blob" | "data" | "about")
}

/// Abre fuera de la vista una dirección que la página no debe abrir dentro.
fn open_outside(app: &AppHandle, u: &Url) {
    match u.scheme() {
        // Correo nuevo de Globex MailC con ese destinatario
        "mailto" => {
            let _ = app.emit("compose-to", percent_decode(u.path()));
        }
        "http" | "https" | "tel" | "callto" | "sip" => {
            let _ = app.opener().open_url(u.as_str(), None::<&str>);
        }
        // msteams:, whatsapp:… (intentos de abrir la aplicación de escritorio): se ignoran
        _ => {}
    }
}

/// «ana%40acme.com» → «ana@acme.com» (direcciones de enlaces mailto:).
fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Mensajes sin leer según el título de la página: «(3) WhatsApp» → 3, «(2) Chat | Microsoft Teams» → 2.
pub fn unread_from_title(title: &str) -> u32 {
    title
        .trim()
        .strip_prefix('(')
        .and_then(|r| r.split_once(')'))
        .and_then(|(n, _)| n.trim().trim_end_matches('+').parse().ok())
        .unwrap_or(0)
}

/// Muestra la aplicación en el rectángulo indicado (coordenadas lógicas de la ventana principal).
/// La primera vez crea la vista. Con `visible` = false solo la crea (oculta) para recibir avisos.
/// Debe ser async: en Windows, crear una vista desde un comando síncrono (hilo principal) se bloquea.
#[cfg(desktop)]
#[tauri::command]
pub async fn webapp_show(app: AppHandle, id: String, x: f64, y: f64, width: f64, height: f64, visible: bool) -> Res<()> {
    let def = app_def(&id)?;
    let pos = LogicalPosition::new(x, y);
    let size = LogicalSize::new(width.max(1.0), height.max(1.0));
    if let Some(w) = app.get_webview(def.id) {
        w.set_position(pos).map_err(e)?;
        w.set_size(size).map_err(e)?;
        if visible {
            w.show().map_err(e)?;
        } else {
            w.hide().map_err(e)?;
        }
        return Ok(());
    }
    {

        let window = app.get_window("main").ok_or("No se encuentra la ventana principal")?;
        let (nav, newwin, title) = (app.clone(), app.clone(), app.clone());
        let inside = def.inside;
        let id = def.id;
        // Página nueva: el primer contador que muestre es lo que ya había sin leer
        TRACK.lock().unwrap().entry(id).or_default().unread = None;
        let (ev_msg, ev_unread) = (format!("{}-message", def.id), format!("{}-unread", def.id));
        let builder = WebviewBuilder::new(def.id, WebviewUrl::External(def.home.parse().map_err(e)?))
            .on_navigation(move |u| {
                if inside(u) {
                    return true;
                }
                open_outside(&nav, u);
                false
            })
            .on_new_window(move |u, _| {
                open_outside(&newwin, &u);
                NewWindowResponse::Deny
            })
            .initialization_script(shim_for(def))
            .on_document_title_changed(move |_, t| match parse_title(&t) {
                Some(TitleMsg::Notify(t, b)) => {
                    mark_notified(id);
                    let _ = title.emit(&ev_msg, WebMessage { title: t, body: b });
                }
                Some(TitleMsg::Open(u)) => {
                    if let Ok(u) = u.parse::<Url>() {
                        open_outside(&title, &u);
                    }
                }
                None if !t.starts_with(MARK) => {
                    let n = unread_from_title(&t);
                    let _ = title.emit(&ev_unread, n);
                    if unread_rose(id, n) {
                        fallback_notify(title.clone(), id, n);
                    }
                }
                None => {}
            });
        // En macOS y Linux el visor es WebKit, cuyo identificador no menciona Safari: WhatsApp Web y
        // Teams lo tratarían como navegador no compatible. En Windows (WebView2 = Edge) se deja el suyo.
        #[cfg(not(windows))]
        let builder = builder.user_agent(
            "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15",
        );
        let w = window.add_child(builder, pos, size).map_err(e)?;
        if !visible {
            w.hide().map_err(e)?;
        }
        Ok(())
    }
}

#[cfg(desktop)]
#[tauri::command]
pub async fn webapp_hide(app: AppHandle, id: String) -> Res<()> {
    if let Some(w) = app.get_webview(app_def(&id)?.id) {
        w.hide().map_err(e)?;
    }
    Ok(())
}

#[cfg(desktop)]
#[tauri::command]
pub async fn webapp_reload(app: AppHandle, id: String) -> Res<()> {
    let def = app_def(&id)?;
    if let Some(w) = app.get_webview(def.id) {
        TRACK.lock().unwrap().entry(def.id).or_default().unread = None;
        w.navigate(def.home.parse().map_err(e)?).map_err(e)?;
    }
    Ok(())
}

/// Cierra la vista (libera memoria; la sesión se conserva).
#[cfg(desktop)]
#[tauri::command]
pub async fn webapp_close(app: AppHandle, id: String) -> Res<()> {
    let def = app_def(&id)?;
    if let Some(w) = app.get_webview(def.id) {
        w.close().map_err(e)?;
    }
    let _ = app.emit(&format!("{}-unread", def.id), 0u32);
    Ok(())
}

// En el móvil no hay vistas dentro de la ventana: WhatsApp y Teams tienen sus propias aplicaciones
#[cfg(mobile)]
const NO_MOBILE: &str = "WhatsApp y Teams no están disponibles en el móvil: use sus aplicaciones.";
#[cfg(mobile)]
#[tauri::command]
pub async fn webapp_show(id: String, x: f64, y: f64, width: f64, height: f64, visible: bool) -> Res<()> {
    let _ = (id, x, y, width, height, visible);
    Err(NO_MOBILE.into())
}
#[cfg(mobile)]
#[tauri::command]
pub async fn webapp_hide(id: String) -> Res<()> {
    let _ = id;
    Ok(())
}
#[cfg(mobile)]
#[tauri::command]
pub async fn webapp_reload(id: String) -> Res<()> {
    let _ = id;
    Err(NO_MOBILE.into())
}
#[cfg(mobile)]
#[tauri::command]
pub async fn webapp_close(id: String) -> Res<()> {
    let _ = id;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_and_hosts() {
        assert_eq!(unread_from_title("(12) WhatsApp"), 12);
        assert_eq!(unread_from_title("(3) Chat | Microsoft Teams"), 3);
        assert_eq!(unread_from_title("(99+) Chat | Microsoft Teams"), 99);
        assert_eq!(unread_from_title("WhatsApp"), 0);
        assert_eq!(unread_from_title("(x) WhatsApp"), 0);
        assert!(inside_whatsapp(&"https://web.whatsapp.com/".parse().unwrap()));
        assert!(inside_whatsapp(&"https://media-mad1-1.cdn.whatsapp.net/v/x".parse().unwrap()));
        assert!(!inside_whatsapp(&"https://www.ejemplo.es/".parse().unwrap()));
        assert!(!inside_whatsapp(&"http://web.whatsapp.com/".parse().unwrap()));
        assert!(inside_teams(&"https://sts.empresa.es/adfs/ls".parse().unwrap()));
        assert!(!inside_teams(&"msteams:/l/chat".parse().unwrap()));
        let t = format!("{MARK}{}", r#"{"t":"Ana","b":"Hola"}"#);
        assert_eq!(parse_title(&t), Some(TitleMsg::Notify("Ana".into(), "Hola".into())));
        let t = format!("{MARK}{}", r#"{"u":"https://ejemplo.es/a"}"#);
        assert_eq!(parse_title(&t), Some(TitleMsg::Open("https://ejemplo.es/a".into())));
        assert_eq!(parse_title("(2) WhatsApp"), None);
        assert_eq!(percent_decode("ana%40acme.com"), "ana@acme.com");
        assert_eq!(percent_decode("a%4"), "a%4");
        for a in APPS {
            assert!(shim_for(a).contains("new RegExp(\"(^|\\\\.)"), "{}", a.id);
            assert!(app_def(a.id).is_ok());
        }
    }
}
