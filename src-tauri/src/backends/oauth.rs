//! OAuth 2.0 (código de autorización + PKCE) con redirección a un puerto local (http://localhost).
use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, bail, Result};
use base64::Engine;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

pub const SCOPES: &str = "offline_access https://graph.microsoft.com/Mail.ReadWrite https://graph.microsoft.com/Mail.Send \
https://graph.microsoft.com/User.Read https://graph.microsoft.com/Calendars.ReadWrite \
https://graph.microsoft.com/Contacts.ReadWrite https://graph.microsoft.com/Tasks.ReadWrite";
/// Permisos completos: los básicos más MailboxSettings.ReadWrite (reglas) y los «.Shared»
/// (buzones compartidos y delegados). Las cuentas conectadas con una versión anterior no los
/// tienen concedidos: al renovar el token se prueban de más a menos (ver `refresh`).
pub const SCOPES_FULL: &str = "offline_access https://graph.microsoft.com/Mail.ReadWrite https://graph.microsoft.com/Mail.Send \
https://graph.microsoft.com/User.Read https://graph.microsoft.com/Calendars.ReadWrite \
https://graph.microsoft.com/Contacts.ReadWrite https://graph.microsoft.com/Tasks.ReadWrite \
https://graph.microsoft.com/MailboxSettings.ReadWrite https://graph.microsoft.com/Mail.ReadWrite.Shared \
https://graph.microsoft.com/Mail.Send.Shared https://graph.microsoft.com/Calendars.ReadWrite.Shared \
https://graph.microsoft.com/Contacts.ReadWrite.Shared";
const SCOPES_RULES: &str = "offline_access https://graph.microsoft.com/Mail.ReadWrite https://graph.microsoft.com/Mail.Send \
https://graph.microsoft.com/User.Read https://graph.microsoft.com/Calendars.ReadWrite \
https://graph.microsoft.com/Contacts.ReadWrite https://graph.microsoft.com/Tasks.ReadWrite \
https://graph.microsoft.com/MailboxSettings.ReadWrite";
pub type Opener = Arc<dyn Fn(String) + Send + Sync>;

#[derive(Debug, Deserialize)]
pub struct Tokens {
    pub access_token: String,
    pub refresh_token: Option<String>,
    #[serde(default = "default_exp")]
    pub expires_in: i64,
}

fn default_exp() -> i64 {
    3600
}

#[derive(Deserialize)]
struct ErrResp {
    error: Option<String>,
    error_description: Option<String>,
}

fn b64url(data: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(data)
}

fn random(n: usize) -> Result<Vec<u8>> {
    let mut v = vec![0u8; n];
    getrandom::getrandom(&mut v).map_err(|e| anyhow!("{e}"))?;
    Ok(v)
}

fn token_url(tenant: &str) -> String {
    format!("https://login.microsoftonline.com/{tenant}/oauth2/v2.0/token")
}

async fn token_request(http: &reqwest::Client, tenant: &str, form: &[(&str, &str)]) -> Result<Tokens> {
    let r = http.post(token_url(tenant)).form(form).send().await.map_err(super::net_err)?;
    let status = r.status();
    let body = r.text().await?;
    if !status.is_success() {
        let e: ErrResp = serde_json::from_str(&body).unwrap_or(ErrResp { error: None, error_description: None });
        bail!(
            "{}",
            e.error_description
                .or(e.error)
                .unwrap_or_else(|| format!("error {status} al obtener el token"))
        );
    }
    Ok(serde_json::from_str(&body)?)
}

pub async fn refresh(http: &reqwest::Client, tenant: &str, client_id: &str, refresh_token: &str) -> Result<Tokens> {
    let mut last = None;
    for scope in [SCOPES_FULL, SCOPES_RULES, SCOPES] {
        let r = token_request(
            http,
            tenant,
            &[
                ("client_id", client_id),
                ("grant_type", "refresh_token"),
                ("refresh_token", refresh_token),
                ("scope", scope),
            ],
        )
        .await;
        match r {
            Ok(t) => return Ok(t),
            Err(e) => last = Some(e),
        }
    }
    Err(last.unwrap())
}
pub fn query_param(q: &str, key: &str) -> Option<String> {
    q.split('&').find_map(|kv| {
        let (k, v) = kv.split_once('=')?;
        (k == key).then(|| urlencoding::decode(&v.replace('+', " ")).map(|c| c.into_owned()).unwrap_or_default())
    })
}

const PAGE_OK: &str = "<!DOCTYPE html><html><head><meta charset='utf-8'><title>Globex MailC</title></head><body style='font-family:Segoe UI,Arial;text-align:center;padding-top:80px;color:#242424'><h2 style='color:#0F6CBD'>Sesión iniciada</h2><p>Ya puede cerrar esta ventana y volver a Globex MailC.</p></body></html>";
const PAGE_ERR: &str = "<!DOCTYPE html><html><head><meta charset='utf-8'><title>Globex MailC</title></head><body style='font-family:Segoe UI,Arial;text-align:center;padding-top:80px;color:#242424'><h2 style='color:#C50F1F'>No se pudo iniciar sesión</h2><p>Vuelva a Globex MailC para ver el detalle.</p></body></html>";

/// Inicio de sesión interactivo en el navegador del sistema.
pub async fn interactive(
    http: &reqwest::Client,
    tenant: &str,
    client_id: &str,
    login_hint: &str,
    open: &Opener,
) -> Result<Tokens> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let port = listener.local_addr()?.port();
    let redirect = format!("http://localhost:{port}");
    let (verifier, challenge, state) = pkce()?;
    let url = format!(
        "https://login.microsoftonline.com/{tenant}/oauth2/v2.0/authorize?client_id={}&response_type=code&redirect_uri={}&response_mode=query&scope={}&code_challenge={}&code_challenge_method=S256&state={}&prompt=select_account{}",
        urlencoding::encode(client_id),
        urlencoding::encode(&redirect),
        urlencoding::encode(SCOPES_FULL),
        challenge,
        state,
        if login_hint.is_empty() { String::new() } else { format!("&login_hint={}", urlencoding::encode(login_hint)) }
    );
    open(url);

    let code = wait_code(&listener, &state).await?;

    token_request(
        http,
        tenant,
        &[
            ("client_id", client_id),
            ("grant_type", "authorization_code"),
            ("code", &code),
            ("redirect_uri", &redirect),
            ("code_verifier", &verifier),
            ("scope", SCOPES_FULL),
        ],
    )
    .await
}

/// Espera en `listener` la redirección del navegador y devuelve el código de autorización.
pub async fn wait_code(listener: &TcpListener, state: &str) -> Result<String> {
    tokio::time::timeout(Duration::from_secs(300), async {
        loop {
            let (mut sock, _) = listener.accept().await?;
            let mut buf = vec![0u8; 8192];
            let mut n = 0;
            while n < buf.len() {
                let r = sock.read(&mut buf[n..]).await?;
                if r == 0 {
                    break;
                }
                n += r;
                if buf[..n].windows(4).any(|w| w == b"\r\n\r\n") {
                    break;
                }
            }
            let req = String::from_utf8_lossy(&buf[..n]).to_string();
            let line = req.lines().next().unwrap_or("");
            let path = line.split_whitespace().nth(1).unwrap_or("/");
            let query = path.split_once('?').map(|(_, q)| q).unwrap_or("");
            if query.is_empty() {
                let _ = sock.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
                continue;
            }
            let respond = |page: &str| {
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}",
                    page.len()
                )
            };
            if let Some(err) = query_param(query, "error") {
                let _ = sock.write_all(respond(PAGE_ERR).as_bytes()).await;
                let desc = query_param(query, "error_description").unwrap_or(err);
                return Err(anyhow!(desc));
            }
            if query_param(query, "state").as_deref() != Some(state) {
                let _ = sock.write_all(respond(PAGE_ERR).as_bytes()).await;
                return Err(anyhow!("Respuesta de inicio de sesión no válida (state)"));
            }
            let code = query_param(query, "code").ok_or_else(|| anyhow!("Falta el código de autorización"))?;
            let _ = sock.write_all(respond(PAGE_OK).as_bytes()).await;
            return Ok::<String, anyhow::Error>(code);
        }
    })
    .await
    .map_err(|_| anyhow!("Tiempo de espera agotado para el inicio de sesión"))?
}

/// Verificador y desafío PKCE, y un «state» aleatorio.
pub fn pkce() -> Result<(String, String, String)> {
    let verifier = b64url(&random(48)?);
    let challenge = b64url(&Sha256::digest(verifier.as_bytes()));
    Ok((verifier, challenge, b64url(&random(16)?)))
}

/// Id. de la aplicación «Globex MailC» registrada en Microsoft Entra ID (multiinquilino, cliente público),
/// para que las cuentas de Microsoft 365 se conecten sin que nadie tenga que registrar nada. Lo escribe
/// una sola vez `registrar-microsoft365.ps1` en `src-tauri/microsoft365-client-id.txt`. Vacío: cada
/// cuenta tiene que indicar el suyo, como antes.
pub fn builtin_client_id() -> &'static str {
    include_str!("../../microsoft365-client-id.txt").trim()
}