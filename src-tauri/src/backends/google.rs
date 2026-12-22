//! Inicio de sesión con Google (OAuth 2.0 + PKCE) para las cuentas de Gmail, que luego entran por
//! IMAP y SMTP con XOAUTH2. Así no hace falta crear una contraseña de aplicación.
//!
//! El cliente OAuth («Globex MailC», tipo escritorio) se registra una vez en Google Cloud con
//! `registrar-google.ps1`, que guarda el id. y el secreto en `src-tauri/google-oauth.txt` (fuera del
//! repositorio) y como secreto de GitHub para las compilaciones de macOS, Linux y Android. Sin ese
//! archivo, Gmail sigue funcionando con contraseña de aplicación.
use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, bail, Result};
use base64::Engine;
use serde::Deserialize;
use tokio::net::TcpListener;

use super::oauth::{self, Opener, Tokens};
use crate::accounts::Store;

const SCOPE: &str = "https://mail.google.com/";
const AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";

/// Id. y secreto del cliente OAuth integrado, si se compiló con él.
pub fn client() -> Option<(&'static str, &'static str)> {
    let s = option_env!("MAILC_GOOGLE_OAUTH")?.trim();
    let (id, secret) = s.split_once(char::is_whitespace)?;
    let (id, secret) = (id.trim(), secret.trim());
    (!id.is_empty() && !secret.is_empty()).then_some((id, secret))
}

#[derive(Deserialize)]
struct ErrResp {
    error: Option<String>,
    error_description: Option<String>,
}

async fn token_request(http: &reqwest::Client, form: &[(&str, &str)]) -> Result<Tokens> {
    let r = http.post(TOKEN_URL).form(form).send().await.map_err(super::net_err)?;
    let status = r.status();
    let body = r.text().await?;
    if !status.is_success() {
        let e: ErrResp = serde_json::from_str(&body).unwrap_or(ErrResp { error: None, error_description: None });
        if e.error.as_deref() == Some("invalid_grant") {
            bail!("Google ha retirado el permiso de acceso al correo (sesión caducada o revocada).");
        }
        bail!("{}", e.error_description.or(e.error).unwrap_or_else(|| format!("error {status} al obtener el token de Google")));
    }
    Ok(serde_json::from_str(&body)?)
}

/// Inicio de sesión interactivo en el navegador del sistema.
async fn browser_login(http: &reqwest::Client, login_hint: &str, open: &Opener) -> Result<Tokens> {
    let (id, secret) = client().ok_or_else(|| anyhow!("Esta versión de Globex MailC no tiene activado el inicio de sesión con Google."))?;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let redirect = format!("http://127.0.0.1:{}", listener.local_addr()?.port());
    let (verifier, challenge, state) = oauth::pkce()?;
    let url = format!(
        "{AUTH_URL}?client_id={}&redirect_uri={}&response_type=code&scope={}&code_challenge={challenge}&code_challenge_method=S256&state={state}&access_type=offline&prompt=consent{}",
        urlencoding::encode(id),
        urlencoding::encode(&redirect),
        urlencoding::encode(SCOPE),
        if login_hint.is_empty() { String::new() } else { format!("&login_hint={}", urlencoding::encode(login_hint)) }
    );
    open(url);
    let code = oauth::wait_code(&listener, &state).await?;
    token_request(
        http,
        &[
            ("client_id", id),
            ("client_secret", secret),
            ("grant_type", "authorization_code"),
            ("code", &code),
            ("redirect_uri", &redirect),
            ("code_verifier", &verifier),
        ],
    )
    .await
}

/// Token de acceso de una cuenta de Gmail, renovado con el token de actualización guardado.
pub struct GoogleAuth {
    http: reqwest::Client,
    store: Arc<Store>,
    secret_id: String,
    email: String,
    opener: Opener,
    token: tokio::sync::Mutex<Option<(String, i64)>>,
}

impl GoogleAuth {
    pub fn new(store: Arc<Store>, secret_id: &str, email: &str, opener: Opener) -> Result<Self> {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(20))
            .timeout(Duration::from_secs(60))
            .user_agent("GlobexMailC/2.0")
            .build()?;
        Ok(Self { http, store, secret_id: secret_id.into(), email: email.into(), opener, token: tokio::sync::Mutex::new(None) })
    }

    /// Token válido. Con `interactive`, si no hay sesión o ha caducado, abre el navegador.
    pub async fn token(&self, interactive: bool) -> Result<String> {
        let mut guard = self.token.lock().await;
        let now = chrono::Utc::now().timestamp();
        if let Some((t, exp)) = guard.as_ref() {
            if *exp - 120 > now {
                return Ok(t.clone());
            }
        }
        let mut tokens = None;
        if let (Some(rt), Some((id, secret))) = (self.store.get_secret(&self.secret_id, "refresh"), client()) {
            match token_request(
                &self.http,
                &[("client_id", id), ("client_secret", secret), ("grant_type", "refresh_token"), ("refresh_token", &rt)],
            )
            .await
            {
                Ok(t) => tokens = Some(t),
                Err(e) if !interactive => bail!("{e} Vuelva a conectar la cuenta de Gmail."),
                Err(_) => {}
            }
        }
        let t = match tokens {
            Some(t) => t,
            None if interactive => browser_login(&self.http, &self.email, &self.opener).await?,
            None => bail!("Es necesario iniciar sesión en Google. Vuelva a conectar la cuenta de Gmail."),
        };
        if let Some(rt) = &t.refresh_token {
            self.store.set_secret(&self.secret_id, "refresh", rt)?;
        }
        *guard = Some((t.access_token.clone(), now + t.expires_in));
        Ok(t.access_token)
    }

    /// Olvida el token en memoria (el servidor lo ha rechazado).
    pub async fn invalidate(&self) {
        *self.token.lock().await = None;
    }
}

/// Respuesta inicial de SASL XOAUTH2 (sin codificar en base64).
pub fn xoauth2(user: &str, token: &str) -> String {
    format!("user={user}\x01auth=Bearer {token}\x01\x01")
}

/// La misma, en base64 (para SMTP).
pub fn xoauth2_b64(user: &str, token: &str) -> String {
    base64::engine::general_purpose::STANDARD.encode(xoauth2(user, token))
}

#[cfg(test)]
mod tests {
    #[test]
    fn xoauth2_format() {
        assert_eq!(super::xoauth2("a@gmail.com", "tok"), "user=a@gmail.com\x01auth=Bearer tok\x01\x01");
    }
}
