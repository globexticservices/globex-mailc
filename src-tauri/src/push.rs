//! Correo en tiempo real (cuentas de Exchange por EWS).
//!
//! Cada cuenta abre una suscripción de avisos con Exchange y una conexión que el servidor mantiene
//! abierta 10 minutos y por la que avisa en el momento de cada cambio. Al llegar un aviso se
//! actualizan solo las carpetas afectadas. Mientras la conexión está abierta no se pregunta al
//! servidor cada minuto: en total, unas pocas peticiones cada 10 minutos en lugar de varias por
//! minuto, y el correo nuevo aparece en segundos.
//!
//! Si el servidor no admite los avisos o la conexión se cae, se vuelve a la revisión periódica
//! (sync::start_background) y se reintenta con esperas crecientes.
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use tauri::AppHandle;

use crate::backends::ews::{PushEvent, StreamEnd};
use crate::state::{AccountRuntime, AppState};

/// Minutos que Exchange mantiene abierta cada conexión de avisos (máximo 30)
const STREAM_MINUTES: u32 = 10;
/// Espera tras un aviso para juntar los que llegan seguidos (un correo genera varios)
const DEBOUNCE: Duration = Duration::from_millis(1200);

fn backoff(fails: u32) -> Duration {
    Duration::from_secs((30u64 << fails.saturating_sub(1).min(5)).min(15 * 60))
}

/// Conexiones de avisos abiertas a la vez. Exchange limita por usuario las conexiones que quedan
/// abiertas (10 por defecto): por encima de este número, los demás buzones siguen con la revisión
/// periódica, que ya no compite con nadie.
const MAX_STREAMS: usize = 8;
static STREAMS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Arranca la tarea de avisos de la cuenta si es de EWS y no hay ya una.
pub fn ensure(app: &AppHandle, state: &Arc<AppState>, rt: &Arc<AccountRuntime>) {
    let is_ews = rt.backend().is_ok_and(|b| b.ews().is_some());
    if !is_ews || rt.push_running.load(Ordering::SeqCst) {
        return;
    }
    if STREAMS.fetch_add(1, Ordering::SeqCst) >= MAX_STREAMS {
        STREAMS.fetch_sub(1, Ordering::SeqCst);
        return;
    }
    if rt.push_running.swap(true, Ordering::SeqCst) {
        STREAMS.fetch_sub(1, Ordering::SeqCst);
        return;
    }
    let (app, state, rt) = (app.clone(), state.clone(), rt.clone());
    tauri::async_runtime::spawn(async move {
        run(&app, &state, &rt).await;
        rt.push_live.store(false, Ordering::SeqCst);
        rt.push_running.store(false, Ordering::SeqCst);
        STREAMS.fetch_sub(1, Ordering::SeqCst);
    });
}

async fn run(app: &AppHandle, state: &Arc<AppState>, rt: &Arc<AccountRuntime>) {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<PushEvent>();

    // Quien atiende los avisos: junta los que llegan seguidos y actualiza las carpetas afectadas
    {
        let (app, rt) = (app.clone(), rt.clone());
        tauri::async_runtime::spawn(async move {
            while let Some(mut ev) = rx.recv().await {
                tokio::time::sleep(DEBOUNCE).await;
                while let Ok(more) = rx.try_recv() {
                    ev.merge(more);
                }
                let r = crate::backends::in_background(sync_push(&app, &rt, ev)).await;
                // Al descargar lo nuevo se muestra «Actualizando…» con el indicador girando: hay
                // que darlo siempre por terminado (si no, giraba hasta la siguiente revisión)
                match r {
                    Ok(true) => crate::sync::progress(&app, &rt, "Todas las carpetas están actualizadas.", false),
                    Ok(false) => {}
                    Err(e) => {
                        eprintln!("avisos {}: {e}", rt.id);
                        crate::sync::progress(&app, &rt, format!("Error al actualizar: {e}"), false);
                    }
                }
            }
        });
    }

    let mut fails = 0u32;
    loop {
        // La cuenta sigue abierta y conectada por EWS
        if !state.all().iter().any(|a| Arc::ptr_eq(a, rt)) {
            break;
        }
        let Ok(backend) = rt.backend() else { break };
        let Some(ews) = backend.ews() else { break };

        let folders: Vec<String> = rt.cache.folders().map(|l| l.into_iter().map(|f| f.id).collect()).unwrap_or_default();
        let sub = match ews.subscribe_push(&folders).await {
            Ok(s) => s,
            Err(e) => {
                fails += 1;
                rt.push_live.store(false, Ordering::SeqCst);
                eprintln!("avisos {}: no se pudo suscribir: {e}", rt.id);
                tokio::time::sleep(backoff(fails)).await;
                continue;
            }
        };
        // Tras un corte, lo que llegó mientras tanto (la revisión periódica cubre el resto)
        if fails > 0 {
            if let Some(inbox) = rt.cache.folders().ok().and_then(|l| l.into_iter().find(|f| f.kind == "inbox")) {
                let _ = tx.send(PushEvent { folders: [inbox.id].into(), ..Default::default() });
            }
        }
        rt.push_live.store(true, Ordering::SeqCst);
        loop {
            let tx2 = tx.clone();
            match ews.stream_push(&sub, STREAM_MINUTES, move |ev| {
                let _ = tx2.send(ev);
            })
            .await
            {
                Ok(StreamEnd::Closed) => {
                    fails = 0;
                    // Si la cuenta se ha vuelto a conectar (otro conector), suscribirse con el nuevo
                    if !rt.backend().is_ok_and(|b| Arc::ptr_eq(&b, &backend)) {
                        break;
                    }
                }
                Ok(StreamEnd::Expired) => break,
                Err(e) => {
                    eprintln!("avisos {}: conexión cortada: {e}", rt.id);
                    rt.push_live.store(false, Ordering::SeqCst);
                    fails += 1;
                    tokio::time::sleep(backoff(fails)).await;
                    break;
                }
            }
        }
    }
}

/// Actualiza lo que ha cambiado según el aviso: contadores y árbol de carpetas (una petición) y
/// lo reciente de cada carpeta afectada.
/// Devuelve si ha actualizado algo (para dar por terminado el indicador de progreso).
async fn sync_push(app: &AppHandle, rt: &Arc<AccountRuntime>, ev: PushEvent) -> Result<bool> {
    if ev.missed {
        // Exchange ha perdido avisos: revisión automática completa (ya da por terminado el progreso)
        crate::sync::sync_account(app, rt, true, true).await?;
        return Ok(false);
    }
    let backend = rt.backend()?;
    let known = rt.cache.folders()?;
    // Avisos de calendario, contactos u otras carpetas que no son de correo: nada que hacer
    if !ev.tree && !known.iter().any(|f| ev.folders.contains(&f.id)) {
        return Ok(false);
    }
    let _guard = rt.sync_lock.lock().await;
    let folders = crate::sync::refresh_folders(app, rt, &backend).await?;
    // Todas las carpetas afectadas, aunque falle una (la Bandeja de entrada primero)
    let mut list: Vec<_> = folders.iter().filter(|f| ev.folders.contains(&f.id)).collect();
    list.sort_by_key(|f| f.kind != "inbox");
    let mut first_err = None;
    for f in list {
        if let Err(e) = crate::sync::sync_folder_auto(app, rt, &backend, f, true).await {
            first_err.get_or_insert(anyhow::anyhow!("{}: {e}", f.name));
        }
    }
    if let Some(e) = first_err {
        return Err(e);
    }
    rt.set_status(app, "connected", "");
    Ok(true)
}
