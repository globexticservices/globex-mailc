//! Notificaciones de Windows: correo nuevo en la Bandeja de entrada y mensajes de WhatsApp.
//!
//! El motor detecta lo nuevo y avisa a la interfaz (evento `new-mail`), que decide si mostrarlo
//! según las preferencias del usuario y llama a `show_notification`.
use std::sync::OnceLock;

use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tauri_plugin_notification::NotificationExt;

use crate::models::FullMessage;

/// Arranque de la aplicación: solo se avisa del correo recibido después (no del que se descarga
/// al ponerse al día ni del de una cuenta recién agregada).
static START: OnceLock<i64> = OnceLock::new();

pub fn init() {
    START.get_or_init(|| chrono::Utc::now().timestamp());
}

#[derive(Serialize, Clone)]
pub struct NewMail {
    pub account: String,
    pub folder: String,
    pub id: String,
    pub from: String,
    pub subject: String,
    pub preview: String,
}

/// Mensajes que merecen aviso: sin leer y recibidos tras el arranque (con 5 min de margen).
pub fn worth_notifying(m: &FullMessage) -> bool {
    let start = *START.get().unwrap_or(&i64::MAX);
    !m.is_read && m.received >= start - 300
}

pub fn emit_new_mail(app: &AppHandle, account: &str, items: &[FullMessage]) {
    for m in items.iter().filter(|m| worth_notifying(m)) {
        let _ = app.emit(
            "new-mail",
            NewMail {
                account: account.into(),
                folder: m.folder_id.clone(),
                id: m.id.clone(),
                from: if m.sender.name.is_empty() { m.sender.email.clone() } else { m.sender.name.clone() },
                subject: m.subject.clone(),
                preview: crate::html::preview(&crate::html::to_text(&m.body_html)),
            },
        );
    }
}

/// Trae al frente la ventana principal (restaurada si estaba minimizada u oculta).
#[cfg(mobile)]
#[allow(dead_code)]
pub fn focus_main(_app: &AppHandle) {}

/// Trae al frente la ventana principal (restaurada si estaba minimizada u oculta).
#[cfg(desktop)]
pub fn focus_main(app: &AppHandle) {
    use tauri::Manager;
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

/// Muestra un aviso. `data`: qué abrir al pincharlo (se devuelve a la interfaz en el evento
/// `notification-open`, tras traer la ventana al frente).
pub fn show_with(app: &AppHandle, title: &str, body: &str, data: Option<serde_json::Value>) {
    let body: String = body.chars().take(240).collect();
    #[cfg(windows)]
    {
        if toast(app, title, &body, data.clone()).is_ok() {
            return;
        }
    }
    let _ = data;
    let _ = app.notification().builder().title(title).body(body).show();
}

/// Aviso nativo de Windows con respuesta al clic (el complemento de notificaciones no la ofrece).
#[cfg(windows)]
fn toast(app: &AppHandle, title: &str, body: &str, data: Option<serde_json::Value>) -> Result<(), String> {
    use tauri_winrt_notification::{Sound, Toast};
    // La aplicación instalada se registra con su identificador; en desarrollo no hay acceso directo
    // registrado y se usa el de PowerShell (igual que hace el complemento de notificaciones).
    let installed = std::env::current_exe()
        .map(|p| !p.components().any(|c| c.as_os_str().eq_ignore_ascii_case("target")))
        .unwrap_or(false);
    let id = if installed { app.config().identifier.clone() } else { Toast::POWERSHELL_APP_ID.to_string() };
    let (line1, line2) = match body.split_once('\n') {
        Some((a, b)) => (a.to_string(), b.trim().to_string()),
        None => (body.to_string(), String::new()),
    };
    let a = app.clone();
    let mut t = Toast::new(&id).title(title).text1(&line1).sound(Some(Sound::Default));
    if !line2.is_empty() {
        t = t.text2(&line2);
    }
    t.on_activated(move |_| {
        let (a2, d) = (a.clone(), data.clone());
        let _ = a.run_on_main_thread(move || {
            focus_main(&a2);
            if let Some(d) = d {
                let _ = a2.emit("notification-open", d);
            }
        });
        Ok(())
    })
    .show()
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn show_notification(app: AppHandle, title: String, body: String, data: Option<serde_json::Value>) {
    show_with(&app, &title, &body, data);
}

/// Tamaño de la interfaz (Configuración → Apariencia): zoom de la ventana que lo pide.
#[tauri::command]
pub fn set_zoom(webview: tauri::Webview, scale: f64) -> Result<(), String> {
    webview.set_zoom(scale.clamp(0.7, 1.6)).map_err(|e| e.to_string())
}
