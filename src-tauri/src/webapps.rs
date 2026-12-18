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

  // Aviso breve dentro de la página
  window.__mailcNotice = (msg) => {
    try {
      const d = document.createElement('div');
      d.textContent = msg;
      d.style.cssText = 'position:fixed;left:50%;bottom:28px;transform:translateX(-50%);z-index:2147483647;background:#323130;color:#fff;padding:10px 16px;border-radius:6px;font:14px Segoe UI,system-ui,sans-serif;box-shadow:0 6px 20px rgba(0,0,0,.25);max-width:80vw';
      document.body.appendChild(d);
      setTimeout(() => d.remove(), 5000);
    } catch (e) {}
  };

  // Clic derecho sobre un mensaje: crear una cita o una tarea en Globex MailC con su texto
  const msgInfo = (t) => {
    if (!t || !t.closest) return null;
    if (t.closest('input, textarea, [contenteditable="true"], footer')) return null;
    let text = '', from = '', when = '';
    const bubble = t.closest('.message-in, .message-out');
    const wa = t.closest('[data-pre-plain-text]') || (bubble && bubble.querySelector('[data-pre-plain-text]'));
    if (wa) {
      // WhatsApp: «[10:23, 17/12/2026] Ana: »
      const m = (wa.getAttribute('data-pre-plain-text') || '').match(/^\[([^\]]*)\]\s*(.*?):\s*$/);
      if (m) { when = m[1]; from = m[2]; }
      text = (wa.querySelector('.selectable-text') || wa).innerText || '';
    } else {
      // Teams
      const item = t.closest('[data-tid="chat-pane-item"], [data-tid="chat-pane-message"], [data-tid="message-body"], [role="article"]');
      if (!item) return null;
      const root = item.closest('[data-tid="chat-pane-item"]') || item;
      const body = root.querySelector('[data-tid="chat-pane-message"], [data-tid="message-body-content"], [id^="content-"]') || item;
      text = body.innerText || '';
      const au = root.querySelector('[data-tid="message-author-name"]');
      if (au) from = au.innerText || '';
      const tm = root.querySelector('time[datetime]');
      if (tm) when = tm.getAttribute('datetime') || '';
    }
    // Si hay texto seleccionado, se usa ese
    const sel = String(window.getSelection ? window.getSelection() : '').trim();
    if (sel) text = sel;
    text = text.trim();
    return text ? { text: text.slice(0, 4000), from: from.trim(), when } : null;
  };
  let menu = null;
  const closeMenu = () => { if (menu) { menu.remove(); menu = null; } };
  document.addEventListener('contextmenu', (e) => {
    closeMenu();
    const info = msgInfo(e.target);
    if (!info) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    menu = document.createElement('div');
    menu.style.cssText = 'position:fixed;z-index:2147483647;background:#fff;color:#242424;border:1px solid #d1d1d1;border-radius:6px;box-shadow:0 8px 24px rgba(0,0,0,.18);padding:4px;font:14px Segoe UI,system-ui,sans-serif;min-width:240px';
    const item = (label, fn) => {
      const d = document.createElement('div');
      d.textContent = label;
      d.style.cssText = 'padding:7px 12px;border-radius:4px;cursor:pointer;white-space:nowrap';
      d.onmouseenter = () => { d.style.background = '#f0f0f0'; };
      d.onmouseleave = () => { d.style.background = ''; };
      d.onmousedown = (ev) => { ev.preventDefault(); ev.stopPropagation(); };
      d.onclick = (ev) => { ev.preventDefault(); ev.stopPropagation(); closeMenu(); fn(); };
      menu.appendChild(d);
    };
    item('📅  Crear cita en el calendario', () => send({ ag: 'event', x: info.text, f: info.from, d: info.when }));
    item('✅  Crear tarea', () => send({ ag: 'task', x: info.text, f: info.from, d: info.when }));
    item('📋  Copiar el texto', () => { try { navigator.clipboard.writeText(info.text); } catch (x) {} });
    document.body.appendChild(menu);
    const r = menu.getBoundingClientRect();
    menu.style.left = Math.max(4, Math.min(e.clientX, innerWidth - r.width - 6)) + 'px';
    menu.style.top = Math.max(4, Math.min(e.clientY, innerHeight - r.height - 6)) + 'px';
  }, true);
  document.addEventListener('mousedown', (e) => { if (menu && !menu.contains(e.target)) closeMenu(); }, true);
  document.addEventListener('keydown', (e) => { if (e.key === 'Escape') closeMenu(); }, true);
  window.addEventListener('blur', closeMenu);

  // Pegar archivos copiados en el Explorador o el Finder: el visor solo entrega a la página las
  // imágenes del portapapeles. Si el pegado no trae archivos, la aplicación mira si hay archivos
  // copiados y los entrega con __mailcPasteFiles, como si se hubieran pegado.
  let pasteTarget = null;
  document.addEventListener('paste', (e) => {
    if (!e.isTrusted) return;
    const dt = e.clipboardData;
    if (dt && dt.files && dt.files.length) return;
    pasteTarget = e.target;
    send({ paste: 1 });
  }, true);
  window.__mailcPasteFiles = (files) => {
    if (!files || !files.length) return;
    const dt = new DataTransfer();
    files.forEach((f) => dt.items.add(f));
    const t = pasteTarget && document.contains(pasteTarget) ? pasteTarget : (document.activeElement || document.body);
    let done = false;
    try { done = !t.dispatchEvent(new ClipboardEvent('paste', { clipboardData: dt, bubbles: true, cancelable: true })); } catch (x) {}
    if (!done) {
      // Si la página no atendió el pegado, se sueltan sobre la conversación
      const zone = document.querySelector('#main') || t;
      for (const type of ['dragenter', 'dragover', 'drop']) {
        try { zone.dispatchEvent(new DragEvent(type, { dataTransfer: dt, bubbles: true, cancelable: true })); } catch (x) {}
      }
    }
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
    /// Crear una cita («event») o una tarea («task») con el texto de un mensaje del chat
    Agenda { kind: String, text: String, from: String, when: String },
    /// El usuario ha pegado algo sin archivos: mirar si hay archivos copiados en el portapapeles
    Paste,
}

fn parse_title(title: &str) -> Option<TitleMsg> {
    let json = title.strip_prefix(MARK)?;
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    if let Some(u) = v["u"].as_str() {
        return Some(TitleMsg::Open(u.to_string()));
    }
    if v["paste"].as_i64().is_some() {
        return Some(TitleMsg::Paste);
    }
    if let Some(k) = v["ag"].as_str() {
        let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
        return Some(TitleMsg::Agenda { kind: if k == "task" { "task".into() } else { "event".into() }, text: s("x"), from: s("f"), when: s("d") });
    }
    Some(TitleMsg::Notify(v["t"].as_str().unwrap_or("").to_string(), v["b"].as_str().unwrap_or("").to_string()))
}

/// Archivos copiados (Ctrl+C) en el Explorador de Windows: formato CF_HDROP del portapapeles.
#[cfg(windows)]
fn clipboard_files() -> Vec<std::path::PathBuf> {
    use windows::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard};
    use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};
    const CF_HDROP: u32 = 15;
    let mut out = vec![];
    unsafe {
        if IsClipboardFormatAvailable(CF_HDROP).is_err() {
            return out;
        }
        // Otro programa puede tener el portapapeles abierto un instante
        let mut opened = false;
        for _ in 0..6 {
            if OpenClipboard(None).is_ok() {
                opened = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(40));
        }
        if !opened {
            return out;
        }
        if let Ok(h) = GetClipboardData(CF_HDROP) {
            let drop = HDROP(h.0);
            let n = DragQueryFileW(drop, u32::MAX, None);
            for i in 0..n {
                let len = DragQueryFileW(drop, i, None) as usize;
                let mut buf = vec![0u16; len + 1];
                let got = DragQueryFileW(drop, i, Some(&mut buf)) as usize;
                out.push(std::path::PathBuf::from(String::from_utf16_lossy(&buf[..got.min(len)])));
            }
        }
        let _ = CloseClipboard();
    }
    out
}

/// Archivos copiados en el Finder (URL de archivo en el portapapeles), con JavaScript for Automation.
#[cfg(target_os = "macos")]
fn clipboard_files() -> Vec<std::path::PathBuf> {
    const JXA: &str = "ObjC.import('AppKit'); const pb = $.NSPasteboard.generalPasteboard; \
        const urls = pb.readObjectsForClassesOptions($([$.NSURL]), $.NSDictionary.dictionary); const out = []; \
        for (let i = 0; i < urls.count; i++) { const u = urls.objectAtIndex(i); if (u.isFileURL) out.push(ObjC.unwrap(u.path)); } out.join('\\n');";
    std::process::Command::new("osascript")
        .args(["-l", "JavaScript", "-e", JXA])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).lines().map(str::trim).filter(|l| l.starts_with('/')).map(std::path::PathBuf::from).collect())
        .unwrap_or_default()
}

/// Archivos copiados en el gestor de archivos (text/uri-list), con wl-paste (Wayland) o xclip (X11).
#[cfg(target_os = "linux")]
fn clipboard_files() -> Vec<std::path::PathBuf> {
    let tries: [(&str, &[&str]); 2] =
        [("wl-paste", &["--no-newline", "--type", "text/uri-list"]), ("xclip", &["-selection", "clipboard", "-t", "text/uri-list", "-o"])];
    for (cmd, args) in tries {
        if let Ok(o) = std::process::Command::new(cmd).args(args).output() {
            let list: Vec<_> = String::from_utf8_lossy(&o.stdout)
                .lines()
                .filter_map(|l| l.trim().strip_prefix("file://"))
                .map(|p| std::path::PathBuf::from(percent_decode(p)))
                .collect();
            if !list.is_empty() {
                return list;
            }
        }
    }
    vec![]
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
fn clipboard_files() -> Vec<std::path::PathBuf> {
    vec![]
}

/// Tipo MIME por la extensión (WhatsApp y Teams deciden con él cómo mostrar el archivo).
fn mime_of(p: &std::path::Path) -> &'static str {
    match p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase().as_str() {
        "pdf" => "application/pdf",
        "doc" => "application/msword",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xls" => "application/vnd.ms-excel",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "ppt" => "application/vnd.ms-powerpoint",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "odt" => "application/vnd.oasis.opendocument.text",
        "ods" => "application/vnd.oasis.opendocument.spreadsheet",
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "heic" => "image/heic",
        "mp4" => "video/mp4",
        "mov" => "video/quicktime",
        "mp3" => "audio/mpeg",
        "ogg" | "opus" => "audio/ogg",
        "m4a" => "audio/mp4",
        "wav" => "audio/wav",
        "zip" => "application/zip",
        "rar" => "application/vnd.rar",
        "7z" => "application/x-7z-compressed",
        "txt" | "log" => "text/plain",
        "csv" => "text/csv",
        "xml" => "application/xml",
        "eml" => "message/rfc822",
        _ => "application/octet-stream",
    }
}

/// Máximo que se entrega pegando (el archivo pasa a la página codificado en base64).
const PASTE_MAX: u64 = 64 * 1024 * 1024;

/// Entrega a la página los archivos copiados en el portapapeles, como si se hubieran pegado.
fn paste_files(app: &AppHandle, id: &'static str) {
    use base64::Engine;
    let files = clipboard_files();
    if files.is_empty() {
        return;
    }
    let Some(w) = app.get_webview(id) else { return };
    let notice = |msg: &str| {
        let _ = w.eval(format!("window.__mailcNotice && window.__mailcNotice({})", serde_json::to_string(msg).unwrap_or_default()));
    };
    let mut total = 0u64;
    let mut list = vec![];
    let mut dirs = 0;
    for p in files.iter().take(30) {
        let Ok(meta) = std::fs::metadata(p) else { continue };
        if meta.is_dir() {
            dirs += 1;
            continue;
        }
        total += meta.len();
        if total > PASTE_MAX {
            return notice("Lo copiado ocupa más de 64 MB: para enviarlo, use el clip (📎) de la conversación.");
        }
        let Ok(bytes) = std::fs::read(p) else { continue };
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "archivo".into());
        list.push(serde_json::json!([name, mime_of(p), base64::engine::general_purpose::STANDARD.encode(bytes)]));
    }
    if list.is_empty() {
        if dirs > 0 {
            notice("Las carpetas no se pueden pegar: copie los archivos que hay dentro.");
        }
        return;
    }
    let js = format!(
        "(() => {{ try {{ const list = {}; const files = list.map(([n, m, b]) => {{ const s = atob(b); const u = new Uint8Array(s.length); \
         for (let i = 0; i < s.length; i++) u[i] = s.charCodeAt(i); return new File([u], n, {{ type: m }}); }}); \
         window.__mailcPasteFiles && window.__mailcPasteFiles(files); }} catch (e) {{}} }})()",
        serde_json::Value::Array(list)
    );
    let _ = w.eval(js);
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
            // Sin esto Tauri se queda con los archivos que se arrastran y la página no los recibe
            .disable_drag_drop_handler()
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
                Some(TitleMsg::Agenda { kind, text, from, when }) => {
                    let _ = title.emit("webapp-agenda", serde_json::json!({ "app": id, "kind": kind, "text": text, "from": from, "when": when }));
                }
                Some(TitleMsg::Paste) => {
                    let a = title.clone();
                    std::thread::spawn(move || paste_files(&a, id));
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
        assert_eq!(parse_title(&format!("{MARK}{}", r#"{"paste":1}"#)), Some(TitleMsg::Paste));
        assert_eq!(
            parse_title(&format!("{MARK}{}", r#"{"ag":"task","x":"Llamar a Luis","f":"Ana","d":"10:23, 17/12/2026"}"#)),
            Some(TitleMsg::Agenda { kind: "task".into(), text: "Llamar a Luis".into(), from: "Ana".into(), when: "10:23, 17/12/2026".into() })
        );
        assert_eq!(mime_of(std::path::Path::new("C:/x/Factura 12.PDF")), "application/pdf");
        assert_eq!(percent_decode("ana%40acme.com"), "ana@acme.com");
        assert_eq!(percent_decode("a%4"), "a%4");
        for a in APPS {
            assert!(shim_for(a).contains("new RegExp(\"(^|\\\\.)"), "{}", a.id);
            assert!(app_def(a.id).is_ok());
        }
    }
}
