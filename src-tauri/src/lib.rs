//! Globex MailC — cliente de correo para Exchange Server (EWS) y Exchange Online (Graph).
//! Biblioteca común al ordenador (Windows, macOS, Linux) y a Android.

mod accounts;
mod addressbook;
mod authcheck;
mod backends;
mod cache;
mod cache_pim;
mod commands;
mod harvest;
mod html;
mod index;
mod models;
mod pim_commands;
mod pim_sync;
mod publi;
mod rules;
mod rules_export;
mod gifs;
mod search;
mod spamclean;
mod spell;
mod push;
mod schedule;
mod habitual;
mod wishes;
mod state;
mod sync;
mod tz;
mod autoreply;
mod blocked;
mod updater;
mod webapps;
mod notify;
mod outbox;
mod content;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use tauri::Manager;

use crate::accounts::Store;
use crate::state::{AccountRuntime, AppState};

/// Arranque de la aplicación: en el ordenador lo llama `main.rs`; en Android, el propio sistema.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Linux (sobre todo Arch / CachyOS con NVIDIA o Wayland): WebKitGTK puede dejar la ventana en blanco
    // con su render DMA-BUF. Se desactiva salvo que el usuario haya puesto la variable a su gusto.
    #[cfg(target_os = "linux")]
    if std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
        std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
    }
    #[allow(unused_mut)]
    let mut builder = tauri::Builder::default();
    // Una sola copia de la aplicación: al abrirla otra vez (o al pinchar un aviso antiguo del Centro de
    // notificaciones, que Windows abre lanzando el programa) se trae al frente la que ya está abierta.
    // Los perfiles de prueba aislados (MAILC_DATA_DIR) pueden convivir con la normal.
    #[cfg(desktop)]
    if std::env::var_os("MAILC_DATA_DIR").is_none() {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| notify::focus_main(app)));
    }
    builder = builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init());
    #[cfg(desktop)]
    {
        builder = builder
            // Recuerda tamaño, posición y maximizado de las ventanas
            .plugin(tauri_plugin_window_state::Builder::default().build())
            // Actualizaciones desde GitHub (versiones firmadas; la carpeta de red queda de reserva).
            // En Android no hay actualizador de Tauri: ver updater::gh_check_update.
            .plugin(tauri_plugin_updater::Builder::new().build());
    }
    builder
        .setup(|app| {
            notify::init();
            // MAILC_DATA_DIR permite un modo portátil o un perfil de pruebas aislado
            let dir = match std::env::var_os("MAILC_DATA_DIR") {
                Some(d) => std::path::PathBuf::from(d),
                None => app.path().app_data_dir()?,
            };
            let store = Arc::new(Store::new(dir)?);
            let cfgs = store.load_accounts();
            let book = Arc::new(addressbook::AddressBook::open(&store.dir.join("addresses.sqlite"))?);

            // Limpia cachés de cuentas eliminadas
            if let Ok(rd) = std::fs::read_dir(store.dir.join("accounts")) {
                for en in rd.flatten() {
                    let name = en.file_name().to_string_lossy().to_string();
                    if !cfgs.iter().any(|c| c.id == name) {
                        let _ = std::fs::remove_dir_all(en.path());
                    }
                }
            }

            let mut map = HashMap::new();
            let mut order = vec![];
            for cfg in cfgs {
                match AccountRuntime::open(&store, cfg.clone(), book.clone()) {
                    Ok(rt) => {
                        order.push(cfg.id.clone());
                        map.insert(cfg.id.clone(), rt);
                    }
                    Err(e) => eprintln!("No se pudo abrir la caché de {}: {e}", cfg.email),
                }
            }
            let state = Arc::new(AppState { store, accounts: RwLock::new(map), order: RwLock::new(order), book });
            app.manage(state.clone());

            let handle = app.handle().clone();
            let st = state.clone();
            // Índice de búsqueda incompleto (versión anterior, cierre inesperado) y libreta de direcciones
            for rt in st.all() {
                let h = handle.clone();
                tauri::async_runtime::spawn_blocking(move || {
                    if let Err(e) = sync::reindex_if_needed(&h, &rt) {
                        eprintln!("No se pudo reconstruir el índice: {e}");
                    }
                    let _ = harvest::backfill_from_cache(&rt);
                });
            }
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                for rt in st.all() {
                    let h = handle.clone();
                    let s = st.clone();
                    tauri::async_runtime::spawn(async move {
                        let _ = commands::connect_runtime(&h, &s, &rt, None).await;
                    });
                }
            });
            commands::create_main_window(app.handle())?;
            sync::start_background(app.handle().clone(), state);
            outbox::spawn(app.handle().clone());
            // Android 13 o posterior: pedir permiso para los avisos de correo nuevo (una sola vez)
            #[cfg(mobile)]
            {
                let h = app.handle().clone();
                std::thread::spawn(move || {
                    use tauri_plugin_notification::NotificationExt;
                    std::thread::sleep(std::time::Duration::from_secs(3));
                    if !matches!(h.notification().permission_state(), Ok(tauri::plugin::PermissionState::Granted)) {
                        let _ = h.notification().request_permission();
                    }
                });
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_accounts,
            commands::add_account,
            commands::connect_account,
            commands::remove_account,
            commands::update_account,
            commands::rebuild_cache,
            commands::cache_info,
            commands::sync_now,
            commands::get_folders,
            commands::set_active_folder,
            commands::list_messages,
            commands::list_older,
            commands::search,
            commands::search_server,
            commands::suggest_addresses,
            commands::forget_address,
            commands::today_messages,
            commands::list_rules,
            commands::save_rule,
            commands::create_folder,
            gifs::gif_key_status,
            gifs::gif_set_key,
            gifs::gif_search,
            gifs::gif_fetch,
            spell::spell_language,
            spell::spell_check,
            spell::spell_suggest,
            spell::spell_add,
            rules_export::export_rules,
            rules_export::rules_export_info,
            rules_export::reveal_path,
            commands::update_rule_state,
            commands::delete_rule,
            commands::run_rule,
            commands::rule_apply_ids,
            commands::reauthorize,
            commands::publi_detect,
            commands::publi_apply,
            commands::spam_scan,
            commands::spam_learn,
            commands::spam_forget,
            commands::discover_mailboxes,
            commands::add_mailbox,
            autoreply::autoreply_key_status,
            autoreply::autoreply_set_key,
            autoreply::autoreply_test,
            autoreply::autoreply_scan,
            autoreply::autoreply_list,
            autoreply::autoreply_set_status,
            schedule::schedule_slots,
            habitual::habitual_list,
            habitual::habitual_summarize,
            wishes::wish_submit,
            wishes::wish_list,
            wishes::wish_flush,
            wishes::wish_delete,
            wishes::wish_connect,
            wishes::wish_needs_connect,
            updater::check_update,
            updater::apply_update,
            updater::gh_check_update,
            updater::gh_apply_update,
            webapps::webapp_show,
            webapps::webapp_hide,
            webapps::webapp_reload,
            webapps::webapp_close,
            notify::show_notification,
            notify::set_zoom,
            content::fetch_image,
            content::open_html_in_browser,
            commands::get_message,
            commands::open_attachment,
            commands::set_read,
            commands::set_flag,
            commands::delete_messages,
            commands::move_messages,
            commands::archive_messages,
            commands::send_message,
            commands::open_compose,
            commands::open_message_window,
            commands::pick_files,
            commands::pick_save_path,
            commands::pick_folder,
            commands::app_version,
            commands::graph_builtin_client,
            commands::google_builtin_client,
            commands::auth_check,
            commands::get_headers,
            commands::my_addresses,
            commands::resolve_addresses,
            blocked::blocked_list,
            blocked::blocked_add,
            blocked::blocked_remove,
            blocked::junk_messages,
            commands::open_url,
            commands::reorder_accounts,
            commands::list_scheduled,
            commands::cancel_scheduled,
            commands::quote_header,
            pim_commands::pim_folders,
            pim_commands::sync_pim,
            pim_commands::list_events,
            pim_commands::get_event,
            pim_commands::save_event,
            pim_commands::move_event,
            pim_commands::free_busy,
            pim_commands::delete_event,
            pim_commands::respond_event,
            pim_commands::search_events,
            pim_commands::due_reminders,
            pim_commands::list_contacts,
            pim_commands::save_contact,
            pim_commands::delete_contact,
            pim_commands::list_tasks,
            pim_commands::save_task,
            pim_commands::delete_task,
        ])
        .run(tauri::generate_context!())
        .expect("error al iniciar Globex MailC");
}
