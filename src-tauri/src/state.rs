//! Estado de la aplicación: cuentas en ejecución con su caché, índice y conector.
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex, RwLock};

use anyhow::{anyhow, Result};
use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::accounts::{AccountConfig, Store};
use crate::addressbook::AddressBook;
use crate::backends::Backend;
use crate::cache::Cache;
use crate::index::SearchIndex;

#[derive(Debug, Clone, Serialize)]
pub struct AccountView {
    pub id: String,
    pub kind: String,
    pub email: String,
    pub label: String,
    pub status: String,
    pub message: String,
    pub cache_months: u32,
    pub verify_ssl: bool,
    /// id de la cuenta principal si es un buzón adicional
    pub owner: String,
}

pub struct AccountRuntime {
    pub id: String,
    pub cfg: RwLock<AccountConfig>,
    pub cache: Cache,
    pub index: SearchIndex,
    /// Libreta de direcciones común a todas las cuentas
    pub book: Arc<AddressBook>,
    pub backend: RwLock<Option<Arc<Backend>>>,
    pub status: Mutex<(String, String)>,
    pub name: Mutex<String>,
    pub sync_lock: tokio::sync::Mutex<()>,
    pub active_folder: Mutex<Option<String>>,
    pub last_full_sync: AtomicI64,
    /// Sincronización de calendario/contactos/tareas, independiente de la del correo
    pub pim_lock: tokio::sync::Mutex<()>,
    pub last_pim_sync: AtomicI64,
    /// Hay una tarea de avisos en tiempo real para esta cuenta
    pub push_running: AtomicBool,
    /// La conexión de avisos está abierta: no hace falta preguntar al servidor cada minuto
    pub push_live: AtomicBool,
}

impl AccountRuntime {
    pub fn open(store: &Store, cfg: AccountConfig, book: Arc<AddressBook>) -> Result<Arc<Self>> {
        let dir = store.account_dir(&cfg.id);
        crate::accounts::ensure_dir(&dir)?;
        let cache = Cache::open(&dir.join("cache.sqlite"))?;
        let index = SearchIndex::open(&dir.join("index"))?;
        let name = cfg.label();
        Ok(Arc::new(Self {
            id: cfg.id.clone(),
            cfg: RwLock::new(cfg),
            cache,
            index,
            book,
            backend: RwLock::new(None),
            status: Mutex::new(("disconnected".into(), String::new())),
            name: Mutex::new(name),
            sync_lock: tokio::sync::Mutex::new(()),
            active_folder: Mutex::new(None),
            last_full_sync: AtomicI64::new(0),
            pim_lock: tokio::sync::Mutex::new(()),
            last_pim_sync: AtomicI64::new(0),
            push_running: AtomicBool::new(false),
            push_live: AtomicBool::new(false),
        }))
    }

    pub fn cfg(&self) -> AccountConfig {
        self.cfg.read().unwrap().clone()
    }

    pub fn backend(&self) -> Result<Arc<Backend>> {
        self.backend
            .read()
            .unwrap()
            .clone()
            .ok_or_else(|| anyhow!("La cuenta no está conectada"))
    }

    pub fn connected(&self) -> bool {
        self.backend.read().unwrap().is_some()
    }

    /// Fecha límite de la ventana de caché (None = todo el buzón).
    pub fn cutoff(&self) -> Option<i64> {
        let months = self.cfg.read().unwrap().cache_months;
        if months == 0 {
            return None;
        }
        let now = chrono::Local::now();
        let d = now.checked_sub_months(chrono::Months::new(months)).unwrap_or(now);
        Some(d.timestamp())
    }

    /// Intervalo del calendario que se guarda en caché: desde la fecha límite del correo
    /// (al menos un mes atrás; cinco años si se guarda todo) hasta 18 meses en adelante.
    pub fn pim_range(&self) -> (i64, i64) {
        let now = chrono::Utc::now().timestamp();
        let day = 86_400;
        let from = match self.cutoff() {
            Some(c) => c.min(now - 31 * day),
            None => now - 5 * 366 * day,
        };
        // Alineado al día para que el intervalo no cambie en cada sincronización
        ((from / day) * day, (now / day + 548) * day)
    }

    pub fn mark_pim_synced(&self) {
        self.last_pim_sync.store(chrono::Utc::now().timestamp(), Ordering::Relaxed);
    }

    pub fn pim_age(&self) -> i64 {
        chrono::Utc::now().timestamp() - self.last_pim_sync.load(Ordering::Relaxed)
    }

    pub fn email(&self) -> String {
        self.cfg.read().unwrap().email.clone()
    }

    pub fn view(&self) -> AccountView {
        let cfg = self.cfg.read().unwrap();
        let (status, message) = self.status.lock().unwrap().clone();
        AccountView {
            id: cfg.id.clone(),
            kind: cfg.kind.clone(),
            email: cfg.email.clone(),
            label: self.name.lock().unwrap().clone(),
            status,
            message,
            cache_months: cfg.cache_months,
            verify_ssl: cfg.verify_ssl,
            owner: cfg.owner.clone(),
        }
    }

    pub fn set_status(&self, app: &AppHandle, status: &str, message: &str) {
        *self.status.lock().unwrap() = (status.into(), message.into());
        let _ = app.emit("account-status", self.view());
    }

    pub fn mark_full_synced(&self) {
        self.last_full_sync.store(chrono::Utc::now().timestamp(), Ordering::Relaxed);
    }

    pub fn needs_full_sync(&self, every_secs: i64) -> bool {
        chrono::Utc::now().timestamp() - self.last_full_sync.load(Ordering::Relaxed) >= every_secs
    }
}

pub struct AppState {
    pub store: Arc<Store>,
    pub accounts: RwLock<HashMap<String, Arc<AccountRuntime>>>,
    pub order: RwLock<Vec<String>>,
    pub book: Arc<AddressBook>,
}

impl AppState {
    pub fn get(&self, id: &str) -> Result<Arc<AccountRuntime>, String> {
        self.accounts
            .read()
            .unwrap()
            .get(id)
            .cloned()
            .ok_or_else(|| "Cuenta no encontrada".to_string())
    }

    pub fn all(&self) -> Vec<Arc<AccountRuntime>> {
        let map = self.accounts.read().unwrap();
        self.order.read().unwrap().iter().filter_map(|id| map.get(id).cloned()).collect()
    }

    pub fn save(&self) -> Result<()> {
        let cfgs: Vec<AccountConfig> = self.all().iter().map(|a| a.cfg()).collect();
        self.store.save_accounts(&cfgs)
    }
}
