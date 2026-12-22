//! Configuración de cuentas (accounts.json) y almacén de secretos cifrado.
//!
//! Los secretos (contraseña EWS, token de actualización OAuth) se cifran con AES-256-GCM.
//! La clave maestra se guarda en el almacén seguro del sistema (Administrador de credenciales
//! de Windows / Secret Service en Linux). Si no hay almacén disponible, la clave se guarda en
//! un archivo con permisos restringidos.
use std::fs;
use std::path::{Path, PathBuf};

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Key, Nonce};
use anyhow::{anyhow, Context, Result};
use base64::Engine;
use serde::{Deserialize, Serialize};

pub const TYPE_EWS: &str = "ews";
pub const TYPE_GRAPH: &str = "graph";
pub const TYPE_IMAP: &str = "imap";
pub const TYPE_POP3: &str = "pop3";

/// `auth_type` de las cuentas de Gmail que inician sesión con Google (sin contraseña).
pub const AUTH_GOOGLE: &str = "google";

/// La cuenta inicia sesión con usuario y contraseña (EWS, IMAP y POP3, salvo Gmail con Google).
pub fn uses_password(cfg: &AccountConfig) -> bool {
    matches!(cfg.kind.as_str(), TYPE_EWS | TYPE_IMAP | TYPE_POP3) && cfg.auth_type != AUTH_GOOGLE
}
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const KEYRING_SERVICE: &str = "GlobexMailC";
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const KEYRING_USER: &str = "master-key";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccountConfig {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub email: String,
    #[serde(default)]
    pub display_name: String,
    // EWS
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub server: String,
    #[serde(default)]
    pub ews_url: String,
    #[serde(default = "default_auth")]
    pub auth_type: String,
    #[serde(default = "default_true")]
    pub verify_ssl: bool,
    // Graph
    #[serde(default)]
    pub client_id: String,
    #[serde(default = "default_tenant")]
    pub tenant: String,
    /// Meses de correo que se mantienen en la caché local (0 = todo).
    #[serde(default = "default_months")]
    pub cache_months: u32,
    /// Buzón adicional (compartido o con permisos delegados): id de la cuenta principal cuyas
    /// credenciales se usan. Vacío en las cuentas principales.
    #[serde(default)]
    pub owner: String,
    /// Dirección de la cuenta principal (con la que se inicia sesión)
    #[serde(default)]
    pub owner_email: String,
    // IMAP / POP3: servidor de entrada y de salida (SMTP)
    #[serde(default)]
    pub in_host: String,
    #[serde(default)]
    pub in_port: u16,
    /// ssl, starttls o none
    #[serde(default)]
    pub in_security: String,
    #[serde(default)]
    pub smtp_host: String,
    #[serde(default)]
    pub smtp_port: u16,
    #[serde(default)]
    pub smtp_security: String,
}

fn default_auth() -> String {
    "NTLM".into()
}
fn default_true() -> bool {
    true
}
fn default_tenant() -> String {
    "organizations".into()
}
fn default_months() -> u32 {
    12
}

impl AccountConfig {
    /// Es un buzón adicional de otra cuenta.
    pub fn is_extra(&self) -> bool {
        !self.owner.is_empty()
    }
    /// Cuenta en la que se guardan la contraseña o el token (la principal, en los buzones adicionales).
    pub fn secret_id(&self) -> &str {
        if self.owner.is_empty() { &self.id } else { &self.owner }
    }
    /// Dirección con la que se inicia sesión.
    pub fn login_email(&self) -> &str {
        if self.owner_email.is_empty() { &self.email } else { &self.owner_email }
    }

    pub fn label(&self) -> String {
        if self.display_name.is_empty() { self.email.clone() } else { self.display_name.clone() }
    }
}

pub struct Store {
    pub dir: PathBuf,
}

impl Store {
    pub fn new(dir: PathBuf) -> Result<Self> {
        fs::create_dir_all(&dir)?;
        fs::create_dir_all(dir.join("secrets"))?;
        Ok(Self { dir })
    }

    fn accounts_file(&self) -> PathBuf {
        self.dir.join("accounts.json")
    }

    pub fn account_dir(&self, id: &str) -> PathBuf {
        self.dir.join("accounts").join(id)
    }

    pub fn load_accounts(&self) -> Vec<AccountConfig> {
        let path = self.accounts_file();
        if !path.exists() {
            if let Some(v) = import_legacy() {
                let _ = self.save_accounts(&v);
                return v;
            }
            return vec![];
        }
        fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save_accounts(&self, accounts: &[AccountConfig]) -> Result<()> {
        let tmp = self.accounts_file().with_extension("tmp");
        fs::write(&tmp, serde_json::to_vec_pretty(accounts)?)?;
        fs::rename(&tmp, self.accounts_file())?;
        Ok(())
    }

    // ------------------------------------------------------------------ secretos
    fn master_key(&self) -> Result<[u8; 32]> {
        // Android: no hay llavero; la clave va al archivo de la carpeta privada de la aplicación (abajo)
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        if let Ok(entry) = keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER) {
            let b64 = base64::engine::general_purpose::STANDARD;
            match entry.get_password() {
                Ok(s) => {
                    if let Ok(v) = b64.decode(s) {
                        if v.len() == 32 {
                            let mut k = [0u8; 32];
                            k.copy_from_slice(&v);
                            return Ok(k);
                        }
                    }
                }
                Err(keyring::Error::NoEntry) => {
                    let mut k = [0u8; 32];
                    getrandom::getrandom(&mut k).map_err(|e| anyhow!("{e}"))?;
                    if entry.set_password(&b64.encode(k)).is_ok() {
                        return Ok(k);
                    }
                }
                Err(_) => {}
            }
        }
        // Respaldo: archivo local protegido
        let path = self.dir.join("secrets").join(".key");
        if let Ok(v) = fs::read(&path) {
            if v.len() == 32 {
                let mut k = [0u8; 32];
                k.copy_from_slice(&v);
                return Ok(k);
            }
        }
        let mut k = [0u8; 32];
        getrandom::getrandom(&mut k).map_err(|e| anyhow!("{e}"))?;
        fs::write(&path, k)?;
        restrict(&path);
        Ok(k)
    }

    fn secret_path(&self, id: &str, name: &str) -> PathBuf {
        self.dir.join("secrets").join(format!("{id}.{name}"))
    }

    pub fn set_secret(&self, id: &str, name: &str, value: &str) -> Result<()> {
        let key = self.master_key()?;
        let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&key));
        let mut nonce = [0u8; 12];
        getrandom::getrandom(&mut nonce).map_err(|e| anyhow!("{e}"))?;
        let ct = cipher
            .encrypt(Nonce::from_slice(&nonce), value.as_bytes())
            .map_err(|_| anyhow!("error de cifrado"))?;
        let mut out = nonce.to_vec();
        out.extend(ct);
        let path = self.secret_path(id, name);
        fs::write(&path, out)?;
        restrict(&path);
        Ok(())
    }

    pub fn get_secret(&self, id: &str, name: &str) -> Option<String> {
        let data = fs::read(self.secret_path(id, name)).ok()?;
        if data.len() < 13 {
            return None;
        }
        let key = self.master_key().ok()?;
        let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&key));
        let pt = cipher.decrypt(Nonce::from_slice(&data[..12]), &data[12..]).ok()?;
        String::from_utf8(pt).ok()
    }

    pub fn delete_secrets(&self, id: &str) {
        for name in ["password", "refresh"] {
            let _ = fs::remove_file(self.secret_path(id, name));
        }
    }
}

#[cfg(unix)]
fn restrict(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
}
#[cfg(not(unix))]
fn restrict(_path: &Path) {}

/// Importa las cuentas configuradas en la versión anterior (Python) si existen.
fn import_legacy() -> Option<Vec<AccountConfig>> {
    let base = if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
    }?;
    let path = base.join("CorreoExchange").join("accounts.json");
    let text = fs::read_to_string(path).ok()?;
    let mut v: Vec<AccountConfig> = serde_json::from_str(&text).ok()?;
    for a in v.iter_mut() {
        if a.auth_type == "digest" {
            a.auth_type = "NTLM".into();
        }
    }
    if v.is_empty() { None } else { Some(v) }
}

pub fn ensure_dir(p: &Path) -> Result<()> {
    fs::create_dir_all(p).with_context(|| format!("no se pudo crear {}", p.display()))
}
