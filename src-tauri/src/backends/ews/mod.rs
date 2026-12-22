//! Conector para Exchange Server on-premise mediante Exchange Web Services (SOAP).
#[cfg(test)]
mod mock_test;
mod ntlm;
mod pim;
mod rules;
mod stream;
mod xml;

pub use stream::{PushEvent, StreamEnd};

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

use anyhow::{anyhow, bail, Result};
use base64::Engine;
use reqwest::header::{AUTHORIZATION, CONTENT_TYPE, LOCATION, WWW_AUTHENTICATE};
use reqwest::StatusCode;

use crate::accounts::AccountConfig;
use crate::models::{Address, FileData, Folder, FullMessage, ItemState, MessageSummary, OutgoingMessage};
use xml::*;

/// Peticiones EWS simultáneas en toda la aplicación. Con varios buzones abiertos con el mismo usuario,
/// Exchange limita las conexiones por usuario (throttling) y responde ErrorServerBusy.
/// Huecos para lo que pide el usuario y, aparte, para el trabajo de fondo: así una sincronización
/// larga nunca deja sin hueco a la apertura de un mensaje.
static EWS_SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(3);
static EWS_BG_SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(4);

/// Si Exchange responde ErrorServerBusy (throttling), el tiempo de espera que indica.
fn server_busy(text: &str) -> Option<Duration> {
    if !text.contains("ErrorServerBusy") {
        return None;
    }
    let ms = text
        .split("BackOffMilliseconds>")
        .nth(1)
        .and_then(|s| s.split('<').next())
        .and_then(|s| s.trim().parse::<u64>().ok())
        .unwrap_or(5000);
    Some(Duration::from_millis(ms.clamp(1000, 60_000)))
}

/// Errores de permisos al abrir carpetas de otro buzón (no de disponibilidad del servidor).
fn access_error(text: &str) -> bool {
    ["ErrorAccessDenied", "ErrorFolderNotFound", "ErrorItemNotFound", "ErrorNonExistentMailbox", "ErrorMailboxStoreUnavailable"]
        .iter()
        .any(|c| text.contains(c))
}

const B64: base64::engine::GeneralPurpose = base64::engine::general_purpose::STANDARD;
const WELL_KNOWN: [(&str, &str); 7] = [
    ("msgfolderroot", "root"),
    ("inbox", "inbox"),
    ("sentitems", "sent"),
    ("drafts", "drafts"),
    ("deleteditems", "deleted"),
    ("junkemail", "junk"),
    ("outbox", "outbox"),
];

pub struct EwsClient {
    acc: AccountConfig,
    password: String,
    http: reqwest::Client,
    url: Mutex<String>,
    /// NTLM autentica la conexión TCP: las peticiones se serializan sobre una única conexión.
    lock: tokio::sync::Mutex<()>,
    /// Segunda conexión, solo para el trabajo de fondo (sincronización, calendario…)
    bg_http: reqwest::Client,
    bg_lock: tokio::sync::Mutex<()>,
    /// Tercera conexión, solo para las notificaciones en tiempo real (queda abierta minutos)
    stream_http: reqwest::Client,
    kinds: Mutex<HashMap<String, String>>,
    root_id: Mutex<String>,
}

impl EwsClient {
    pub fn new(acc: AccountConfig, password: String) -> Result<Self> {
        let client = |total: u64| {
            reqwest::Client::builder()
                .pool_max_idle_per_host(1)
                .http1_only()
                .cookie_store(true)
                .danger_accept_invalid_certs(!acc.verify_ssl)
                .redirect(reqwest::redirect::Policy::none())
                .tls_info(true) // certificado del servidor para el enlace de canal NTLM (Extended Protection)
                // Un servidor que no responde no debe bloquear la sincronización durante minutos
                .connect_timeout(Duration::from_secs(20))
                .timeout(Duration::from_secs(total))
                .tcp_keepalive(Duration::from_secs(30))
                .user_agent("GlobexMailC/2.0")
                .build()
        };
        let http = client(120)?;
        let bg_http = client(120)?;
        // Las notificaciones mantienen la respuesta abierta hasta ~10 min (cada trozo tiene su propio límite)
        let stream_http = client(24 * 3600)?;
        let url = if !acc.ews_url.is_empty() {
            acc.ews_url.clone()
        } else if !acc.server.is_empty() {
            let s = acc.server.trim_end_matches('/');
            if s.starts_with("http") { format!("{s}/EWS/Exchange.asmx") } else { format!("https://{s}/EWS/Exchange.asmx") }
        } else {
            String::new()
        };
        Ok(Self {
            acc,
            password,
            http,
            url: Mutex::new(url),
            lock: tokio::sync::Mutex::new(()),
            bg_http,
            bg_lock: tokio::sync::Mutex::new(()),
            stream_http,
            kinds: Mutex::new(HashMap::new()),
            root_id: Mutex::new(String::new()),
        })
    }

    fn username(&self) -> &str {
        if self.acc.username.is_empty() { self.acc.login_email() } else { &self.acc.username }
    }

    fn url(&self) -> String {
        self.url.lock().unwrap().clone()
    }

    // ------------------------------------------------------------------ transporte
    async fn send_raw(&self, http: &reqwest::Client, url: &str, body: &str, auth: Option<String>) -> Result<reqwest::Response> {
        let mut rb = http.post(url).header(CONTENT_TYPE, "text/xml; charset=utf-8");
        if std::ptr::eq(http, &self.stream_http) {
            // Afinidad: la suscripción vive en un servidor concreto del grupo de Exchange
            rb = rb.header("X-AnchorMailbox", self.extra_mailbox().unwrap_or(self.acc.login_email()));
        }
        if let Some(a) = auth {
            rb = rb.header(AUTHORIZATION, a);
        } else if self.acc.auth_type.eq_ignore_ascii_case("basic") {
            rb = rb.basic_auth(self.username(), Some(&self.password));
        }
        rb.body(body.to_string()).send().await.map_err(super::net_err)
    }

    fn schemes(resp: &reqwest::Response) -> Vec<String> {
        resp.headers()
            .get_all(WWW_AUTHENTICATE)
            .iter()
            .filter_map(|v| v.to_str().ok().map(|s| s.to_string()))
            .collect()
    }

    /// POST autenticado (Basic o NTLM con negociación en la misma conexión).
    /// Devuelve también los esquemas que ofrece el servidor si la respuesta final es 401.
    async fn auth_post(&self, url: &str, body: &str) -> Result<(StatusCode, String, Vec<String>)> {
        let (http, lock) = if super::is_background() { (&self.bg_http, &self.bg_lock) } else { (&self.http, &self.lock) };
        let _guard = lock.lock().await;
        let resp = self.auth_response(http, url, body).await?;
        let status = resp.status();
        let schemes = if status == StatusCode::UNAUTHORIZED { Self::schemes(&resp) } else { vec![] };
        let text = resp.text().await?;
        Ok((status, text, schemes))
    }

    /// POST autenticado sobre la conexión de `http`; devuelve la respuesta sin leer el cuerpo
    /// (las notificaciones en tiempo real lo leen a trozos según llegan).
    async fn auth_response(&self, http: &reqwest::Client, url: &str, body: &str) -> Result<reqwest::Response> {
        let mut resp = self.send_raw(http, url, body, None).await?;
        if resp.status() == StatusCode::UNAUTHORIZED && !self.acc.auth_type.eq_ignore_ascii_case("basic") {
            let schemes = Self::schemes(&resp);
            let _ = resp.bytes().await;
            let scheme = if schemes.iter().any(|s| s.starts_with("NTLM")) {
                "NTLM"
            } else if schemes.iter().any(|s| s.starts_with("Negotiate")) {
                "Negotiate"
            } else {
                bail!(
                    "El servidor no admite NTLM (ofrece: {}). Pruebe con autenticación básica.",
                    if schemes.is_empty() { "ninguno".into() } else { schemes.join(", ") }
                );
            };
            // El mensaje de negociación lleva el cuerpo completo: IIS responde 411 a un POST sin Content-Length.
            let t1 = format!("{scheme} {}", B64.encode(ntlm::negotiate()));
            let r2 = self.send_raw(http, url, body, Some(t1)).await?;
            let st2 = r2.status();
            let challenge = r2
                .headers()
                .get_all(WWW_AUTHENTICATE)
                .iter()
                .filter_map(|v| v.to_str().ok())
                .find_map(|v| v.strip_prefix(scheme).map(|s| s.trim().to_string()))
                .filter(|s| !s.is_empty());
            // Certificado TLS de esta conexión, para Extended Protection
            let cbt = r2
                .extensions()
                .get::<reqwest::tls::TlsInfo>()
                .and_then(|t| t.peer_certificate())
                .map(ntlm::channel_bindings);
            let _ = r2.bytes().await;
            let challenge = challenge.ok_or_else(|| anyhow!("El servidor no devolvió el desafío NTLM ({st2})"))?;
            let ch = ntlm::parse_challenge(&B64.decode(challenge)?)?;
            let t3 = ntlm::authenticate(&ch, self.username(), &self.password, cbt)?;
            resp = self.send_raw(http, url, body, Some(format!("{scheme} {}", B64.encode(t3)))).await?;
        }
        Ok(resp)
    }

    /// Mensaje claro para un 401 según el método de autenticación y lo que ofrece el servidor.
    fn unauthorized(&self, schemes: &[String]) -> anyhow::Error {
        let basic = self.acc.auth_type.eq_ignore_ascii_case("basic");
        if basic && !schemes.iter().any(|s| s.to_ascii_lowercase().starts_with("basic")) {
            return anyhow!(
                "El servidor no acepta autenticación básica en EWS (es lo habitual en Exchange: viene desactivada). \
                 Use NTLM."
            );
        }
        let user = self.username();
        let hint = if basic || user.contains('\\') || user.contains('@') {
            String::new()
        } else {
            " Pruebe a indicar el usuario como DOMINIO\\usuario o usuario@dominio.".into()
        };
        anyhow!("Usuario o contraseña incorrectos (401) para «{user}».{hint}")
    }

    async fn call(&self, body: &str) -> Result<String> {
        self.call_env(&envelope(&self.target(body))).await
    }

    pub fn current_url(&self) -> String {
        self.url()
    }

    /// Buzón adicional (compartido o delegado) al que se dirigen las peticiones.
    pub fn extra_mailbox(&self) -> Option<&str> {
        self.acc.is_extra().then_some(self.acc.email.as_str())
    }

    /// En un buzón adicional, las carpetas con nombre (inbox, sentitems…) y las reglas se refieren a
    /// ese buzón y no al del usuario que inicia sesión. Los Id. de carpeta y elemento ya son absolutos.
    fn target(&self, body: &str) -> String {
        let Some(mb) = self.extra_mailbox() else { return body.to_string() };
        let mbx = format!("<t:Mailbox><t:EmailAddress>{}</t:EmailAddress></t:Mailbox>", esc(mb));
        let re = regex::Regex::new(r#"<t:DistinguishedFolderId Id="([^"]+)"\s*/>"#).unwrap();
        let out = re.replace_all(body, |c: &regex::Captures| format!(r#"<t:DistinguishedFolderId Id="{}">{mbx}</t:DistinguishedFolderId>"#, &c[1]));
        let smtp = format!("<m:MailboxSmtpAddress>{}</m:MailboxSmtpAddress>", esc(mb));
        out.replace("<m:GetInboxRules/>", &format!("<m:GetInboxRules>{smtp}</m:GetInboxRules>"))
            .replace("<m:UpdateInboxRules>", &format!("<m:UpdateInboxRules>{smtp}"))
    }

    /// Remitente «De» al enviar desde un buzón adicional (requiere permiso Enviar como o Enviar en nombre de).
    fn from_xml(&self) -> String {
        match self.extra_mailbox() {
            Some(mb) => format!("<t:From><t:Mailbox><t:EmailAddress>{}</t:EmailAddress></t:Mailbox></t:From>", esc(mb)),
            None => String::new(),
        }
    }

    /// Como `call`, con la zona horaria de Windows en TimeZoneContext.
    async fn call_tz(&self, body: &str, windows_tz: Option<&str>) -> Result<String> {
        self.call_env(&envelope_tz(&self.target(body), windows_tz)).await
    }

    async fn call_env(&self, env: &str) -> Result<String> {
        let url = self.url();
        if url.is_empty() {
            bail!("No se conoce la URL de EWS");
        }
        let mut attempt = 0;
        loop {
            let (status, text, schemes) = {
                let _slot = if super::is_background() { EWS_BG_SLOTS.acquire().await? } else { EWS_SLOTS.acquire().await? };
                self.auth_post(&url, env).await?
            };
            if status == StatusCode::UNAUTHORIZED {
                return Err(self.unauthorized(&schemes));
            }
            // Throttling: esperar lo que pide Exchange y reintentar (sin ocupar un hueco mientras)
            if let Some(wait) = server_busy(&text) {
                attempt += 1;
                if attempt <= 5 {
                    tokio::time::sleep(wait * attempt).await;
                    continue;
                }
                bail!("Exchange está limitando las peticiones (servidor ocupado). Se reintentará en la próxima sincronización.");
            }
            if !status.is_success() && !text.contains("Envelope") {
                bail!("Exchange respondió {status}");
            }
            return Ok(text);
        }
    }

    // ------------------------------------------------------------------ Autodiscover
    async fn autodiscover(&self) -> Result<String> {
        let body = self.autodiscover_doc().await?;
        let doc = roxmltree::Document::parse(&body)?;
        for p in doc.descendants().filter(|n| is(n, "Protocol")) {
            let t = text(p, "Type");
            let ews = text(p, "EwsUrl");
            if (t == "EXCH" || t == "EXPR") && !ews.is_empty() {
                return Ok(ews);
            }
        }
        bail!("Autodiscover no devolvió la dirección de EWS")
    }

    /// Buzones adicionales que Exchange asigna automáticamente a este usuario (acceso total con
    /// «automapping»): los mismos que Outlook abre solo. Se obtienen de Autodiscover.
    pub async fn discover_mailboxes(&self) -> Result<Vec<crate::models::Address>> {
        let body = self.autodiscover_doc().await?;
        let doc = roxmltree::Document::parse(&body)?;
        let mut out: Vec<crate::models::Address> = vec![];
        for a in doc.descendants().filter(|n| is(n, "AlternativeMailbox")) {
            let kind = text(a, "Type");
            let email = text(a, "SmtpAddress");
            if (kind == "Delegate" || kind == "TeamMailbox") && email.contains('@') && !out.iter().any(|x| x.email.eq_ignore_ascii_case(&email)) {
                out.push(crate::models::Address { name: text(a, "DisplayName"), email });
            }
        }
        Ok(out)
    }

    /// Respuesta XML de Autodiscover (POX) para la cuenta.
    async fn autodiscover_doc(&self) -> Result<String> {
        let domain = self.acc.login_email().split('@').nth(1).ok_or_else(|| anyhow!("Correo no válido"))?;
        let req = format!(
            r#"<?xml version="1.0" encoding="utf-8"?><Autodiscover xmlns="http://schemas.microsoft.com/exchange/autodiscover/outlook/requestschema/2006"><Request><EMailAddress>{}</EMailAddress><AcceptableResponseSchema>http://schemas.microsoft.com/exchange/autodiscover/outlook/responseschema/2006a</AcceptableResponseSchema></Request></Autodiscover>"#,
            esc(self.acc.login_email())
        );
        let mut candidates = vec![];
        // Con la URL de EWS ya conocida, primero el Autodiscover de ese mismo servidor
        if let Ok(u) = reqwest::Url::parse(&self.url()) {
            if let Some(h) = u.host_str() {
                candidates.push(format!("https://{h}/autodiscover/autodiscover.xml"));
            }
        }
        candidates.extend([
            format!("https://{domain}/autodiscover/autodiscover.xml"),
            format!("https://autodiscover.{domain}/autodiscover/autodiscover.xml"),
        ]);
        // Redirección HTTP (método 4 de Autodiscover)
        if let Ok(r) = self.http.get(format!("http://autodiscover.{domain}/autodiscover/autodiscover.xml")).send().await {
            if r.status().is_redirection() {
                if let Some(loc) = r.headers().get(LOCATION).and_then(|v| v.to_str().ok()) {
                    if loc.starts_with("https://") {
                        candidates.push(loc.to_string());
                    }
                }
            }
        }
        let mut last_err = anyhow!("No se encontró el servidor mediante Autodiscover");
        for url in candidates {
            match self.auth_post(&url, &req).await {
                Ok((st, body, _)) if st.is_success() => {
                    let ok = roxmltree::Document::parse(&body)
                        .map(|d| d.descendants().any(|n| is(&n, "Protocol") || is(&n, "AlternativeMailbox")))
                        .unwrap_or(false);
                    if ok {
                        return Ok(body);
                    }
                }
                Ok((st, _, schemes)) if st == StatusCode::UNAUTHORIZED => {
                    last_err = anyhow!("Autodiscover: {}", self.unauthorized(&schemes));
                }
                Ok(_) => {}
                Err(e) => last_err = e,
            }
        }
        Err(last_err)
    }

    // ------------------------------------------------------------------ API
    pub async fn connect(&self) -> Result<String> {
        if self.url().is_empty() {
            let u = self.autodiscover().await?;
            *self.url.lock().unwrap() = u;
        }
        let ids: String = WELL_KNOWN
            .iter()
            .map(|(d, _)| format!(r#"<t:DistinguishedFolderId Id="{d}"/>"#))
            .collect();
        let body = format!(
            r#"<m:GetFolder><m:FolderShape><t:BaseShape>IdOnly</t:BaseShape></m:FolderShape><m:FolderIds>{ids}</m:FolderIds></m:GetFolder>"#
        );
        let text_resp = self.call(&body).await?;
        let doc = roxmltree::Document::parse(&text_resp)?;
        if let Some(fault) = doc.descendants().find(|n| is(n, "Fault")) {
            bail!("Exchange: {}", find(fault, "faultstring").and_then(|n| n.text()).unwrap_or("error"));
        }
        let msgs: Vec<_> = doc
            .descendants()
            .filter(|n| n.is_element() && n.tag_name().name() == "GetFolderResponseMessage")
            .collect();
        let mut kinds = HashMap::new();
        for (i, m) in msgs.iter().enumerate() {
            if m.attribute("ResponseClass") != Some("Success") {
                // En un buzón adicional con permisos solo sobre algunas carpetas, la raíz puede no ser accesible
                if i == 0 && !self.acc.is_extra() {
                    bail!("Exchange: {}", text(*m, "MessageText"));
                }
                continue;
            }
            if let Some(fid) = find(*m, "FolderId").and_then(|n| n.attribute("Id")) {
                let kind = WELL_KNOWN.get(i).map(|w| w.1).unwrap_or("folder");
                if kind == "root" {
                    *self.root_id.lock().unwrap() = fid.to_string();
                } else {
                    kinds.insert(fid.to_string(), kind.to_string());
                }
            }
        }
        if self.acc.is_extra() && kinds.is_empty() {
            bail!("No tiene permiso para abrir el buzón {}. Pida al administrador acceso total o permisos de carpeta.", self.acc.email);
        }
        *self.kinds.lock().unwrap() = kinds;
        Ok(if self.acc.display_name.is_empty() { self.acc.email.clone() } else { self.acc.display_name.clone() })
    }

    pub async fn list_folders(&self) -> Result<Vec<Folder>> {
        let body = r#"<m:FindFolder Traversal="Deep"><m:FolderShape><t:BaseShape>Default</t:BaseShape><t:AdditionalProperties><t:FieldURI FieldURI="folder:ParentFolderId"/><t:FieldURI FieldURI="folder:FolderClass"/></t:AdditionalProperties></m:FolderShape><m:ParentFolderIds><t:DistinguishedFolderId Id="msgfolderroot"/></m:ParentFolderIds></m:FindFolder>"#;
        let resp = self.call(body).await?;
        let doc = roxmltree::Document::parse(&resp)?;
        if let Err(err) = response_messages(&doc, true) {
            // Solo sin permiso sobre la raíz se prueba con las carpetas sueltas; cualquier otro
            // error se devuelve, para no tomarlo por «el buzón no tiene carpetas».
            if self.acc.is_extra() && access_error(&resp) {
                return self.list_folders_limited().await;
            }
            return Err(err);
        }
        let root = self.root_id.lock().unwrap().clone();
        let kinds = self.kinds.lock().unwrap().clone();
        let mut out = vec![];
        for f in doc.descendants().filter(|n| is(n, "Folder")) {
            let class = text(f, "FolderClass");
            if !(class.is_empty() || class == "IPF.Note" || class.starts_with("IPF.Note.")) {
                continue;
            }
            let id = child(f, "FolderId").and_then(|n| n.attribute("Id")).unwrap_or("").to_string();
            let parent = child(f, "ParentFolderId").and_then(|n| n.attribute("Id")).map(|s| s.to_string());
            let name = text(f, "DisplayName");
            let top = parent.as_deref() == Some(root.as_str());
            let mut kind = kinds.get(&id).cloned().unwrap_or_else(|| "folder".into());
            if kind == "folder" && top && (name == "Archivo" || name == "Archive") {
                kind = "archive".into();
            }
            out.push(Folder {
                id,
                parent_id: if top { None } else { parent },
                name,
                kind,
                unread: text(f, "UnreadCount").parse().unwrap_or(0),
                total: text(f, "TotalCount").parse().unwrap_or(0),
            });
        }
        let ids: std::collections::HashSet<String> = out.iter().map(|f| f.id.clone()).collect();
        for f in out.iter_mut() {
            if f.parent_id.as_ref().is_some_and(|p| !ids.contains(p)) {
                f.parent_id = None;
            }
        }
        Ok(out)
    }

    /// Carpetas de un buzón adicional cuando no se puede leer su raíz (permisos solo sobre
    /// algunas carpetas): las carpetas conocidas accesibles y las subcarpetas de la Bandeja de entrada.
    async fn list_folders_limited(&self) -> Result<Vec<Folder>> {
        let kinds = self.kinds.lock().unwrap().clone();
        let ids: String = kinds.keys().map(|id| format!(r#"<t:FolderId Id="{}"/>"#, esc(id))).collect();
        let body = format!(
            r#"<m:GetFolder><m:FolderShape><t:BaseShape>Default</t:BaseShape></m:FolderShape><m:FolderIds>{ids}</m:FolderIds></m:GetFolder>"#
        );
        let resp = self.call(&body).await?;
        let doc = roxmltree::Document::parse(&resp)?;
        // Errores que no sean de permisos (servidor ocupado, caído…): error, no una lista incompleta
        response_messages(&doc, false)?;
        for m in doc.descendants().filter(|n| n.attribute("ResponseClass") == Some("Error")) {
            if !access_error(&text(m, "ResponseCode")) {
                bail!("Exchange: {}", text(m, "MessageText"));
            }
        }
        let mut out = vec![];
        for f in doc.descendants().filter(|n| is(n, "Folder")) {
            let id = child(f, "FolderId").and_then(|n| n.attribute("Id")).unwrap_or("").to_string();
            out.push(Folder {
                kind: kinds.get(&id).cloned().unwrap_or_else(|| "folder".into()),
                id,
                parent_id: None,
                name: text(f, "DisplayName"),
                unread: text(f, "UnreadCount").parse().unwrap_or(0),
                total: text(f, "TotalCount").parse().unwrap_or(0),
            });
        }
        if let Some(inbox) = kinds.iter().find(|(_, k)| k.as_str() == "inbox").map(|(id, _)| id.clone()) {
            let body = format!(
                r#"<m:FindFolder Traversal="Deep"><m:FolderShape><t:BaseShape>Default</t:BaseShape><t:AdditionalProperties><t:FieldURI FieldURI="folder:ParentFolderId"/><t:FieldURI FieldURI="folder:FolderClass"/></t:AdditionalProperties></m:FolderShape><m:ParentFolderIds><t:FolderId Id="{}"/></m:ParentFolderIds></m:FindFolder>"#,
                esc(&inbox)
            );
            {
                let resp = self.call(&body).await?;
                if server_busy(&resp).is_some() {
                    bail!("Exchange está ocupado");
                }
                if let Ok(doc) = roxmltree::Document::parse(&resp) {
                    for f in doc.descendants().filter(|n| is(n, "Folder")) {
                        let class = text(f, "FolderClass");
                        if !(class.is_empty() || class == "IPF.Note" || class.starts_with("IPF.Note.")) {
                            continue;
                        }
                        out.push(Folder {
                            id: child(f, "FolderId").and_then(|n| n.attribute("Id")).unwrap_or("").to_string(),
                            parent_id: child(f, "ParentFolderId").and_then(|n| n.attribute("Id")).map(|s| s.to_string()),
                            name: text(f, "DisplayName"),
                            kind: "folder".into(),
                            unread: text(f, "UnreadCount").parse().unwrap_or(0),
                            total: text(f, "TotalCount").parse().unwrap_or(0),
                        });
                    }
                }
            }
        }
        if out.is_empty() {
            bail!("No se pudo leer ninguna carpeta del buzón {}", self.acc.email);
        }
        Ok(out)
    }

    fn find_item(&self, folder: &str, props: &str, offset: usize, limit: usize, restriction: &str, query: Option<&str>) -> String {
        self.find_item_multi(&[folder.to_string()], props, offset, limit, restriction, query)
    }

    fn find_item_multi(&self, folders: &[String], props: &str, offset: usize, limit: usize, restriction: &str, query: Option<&str>) -> String {
        let parent: String = folders.iter().map(|f| format!(r#"<t:FolderId Id="{}"/>"#, esc(f))).collect();
        let traversal = "Shallow";
        let sort = if query.is_some() {
            String::new()
        } else {
            r#"<m:SortOrder><t:FieldOrder Order="Descending"><t:FieldURI FieldURI="item:DateTimeReceived"/></t:FieldOrder></m:SortOrder>"#.into()
        };
        let qs = query.map(|q| format!("<m:QueryString>{}</m:QueryString>", esc(q))).unwrap_or_default();
        format!(
            r#"<m:FindItem Traversal="{traversal}"><m:ItemShape><t:BaseShape>IdOnly</t:BaseShape><t:AdditionalProperties>{props}</t:AdditionalProperties></m:ItemShape><m:IndexedPageItemView MaxEntriesReturned="{limit}" Offset="{offset}" BasePoint="Beginning"/>{restriction}{sort}<m:ParentFolderIds>{parent}</m:ParentFolderIds>{qs}</m:FindItem>"#
        )
    }

    fn date_restriction(op: &str, ts: i64) -> String {
        format!(
            r#"<m:Restriction><t:{op}><t:FieldURI FieldURI="item:DateTimeReceived"/><t:FieldURIOrConstant><t:Constant Value="{}"/></t:FieldURIOrConstant></t:{op}></m:Restriction>"#,
            iso(ts)
        )
    }

    pub async fn list_states(&self, folder: &str, since: Option<i64>) -> Result<Vec<ItemState>> {
        let props = format!(r#"<t:FieldURI FieldURI="item:DateTimeReceived"/><t:FieldURI FieldURI="message:IsRead"/>{FLAG_URI}{VERB_URIS}"#);
        let restriction = since.map(|s| Self::date_restriction("IsGreaterThanOrEqualTo", s)).unwrap_or_default();
        let mut out = vec![];
        let mut offset = 0usize;
        loop {
            let body = self.find_item(folder, &props, offset, 1000, &restriction, None);
            let resp = self.call(&body).await?;
            let doc = roxmltree::Document::parse(&resp)?;
            response_messages(&doc, true)?;
            let Some(rootf) = find(doc.root(), "RootFolder") else { break };
            let mut n = 0;
            if let Some(items) = child(rootf, "Items") {
                for it in elements(items) {
                    out.push(item_state(it));
                    n += 1;
                }
            }
            offset += n;
            if n == 0 || rootf.attribute("IncludesLastItemInRange") == Some("true") {
                break;
            }
        }
        Ok(out)
    }

    pub async fn list_older(&self, folder: &str, before: Option<i64>, offset: usize, limit: usize) -> Result<Vec<MessageSummary>> {
        let restriction = before.map(|b| Self::date_restriction("IsLessThan", b)).unwrap_or_default();
        let body = self.find_item(folder, SUMMARY_PROPS, offset, limit, &restriction, None);
        let resp = self.call(&body).await?;
        let doc = roxmltree::Document::parse(&resp)?;
        response_messages(&doc, true)?;
        Ok(match find(doc.root(), "Items") {
            Some(items) => elements(items).map(|it| item_summary(it, folder)).collect(),
            None => vec![],
        })
    }

    /// Mensajes de `folder` anteriores a `before` que pueden cumplir la regla, filtrados en el
    /// propio servidor (remitente, «el remitente contiene», asunto y adjuntos). Mucho más rápido que
    /// listar la carpeta entera. Devuelve None si la regla no tiene ninguna de esas condiciones.
    /// El resultado se comprueba después con la regla completa.
    pub async fn rule_candidates(&self, folder: &str, rule: &crate::models::MailRule, before: Option<i64>) -> Result<Option<Vec<MessageSummary>>> {
        let Some(restriction) = rule_restriction(rule, before) else { return Ok(None) };
        let mut out = vec![];
        let mut offset = 0usize;
        loop {
            let body = self.find_item(folder, SUMMARY_PROPS, offset, 1000, &restriction, None);
            let resp = self.call(&body).await?;
            let doc = roxmltree::Document::parse(&resp)?;
            response_messages(&doc, true)?;
            let Some(rootf) = find(doc.root(), "RootFolder") else { break };
            let mut n = 0;
            if let Some(items) = child(rootf, "Items") {
                for it in elements(items) {
                    out.push(item_summary(it, folder));
                    n += 1;
                }
            }
            offset += n;
            if n == 0 || rootf.attribute("IncludesLastItemInRange") == Some("true") || out.len() >= 50_000 {
                break;
            }
        }
        Ok(Some(out))
    }

    /// Destinatarios y fecha de los mensajes de una carpeta (Elementos enviados) anteriores a `before`.
    pub async fn sent_recipients(&self, folder: &str, before: Option<i64>, offset: usize, limit: usize) -> Result<Vec<(Vec<crate::models::Address>, i64)>> {
        let restriction = before.map(|b| Self::date_restriction("IsLessThan", b)).unwrap_or_default();
        let body = self.find_item(folder, r#"<t:FieldURI FieldURI="item:DateTimeReceived"/>"#, offset, limit, &restriction, None);
        let resp = self.call(&body).await?;
        let ids: Vec<String> = {
            let doc = roxmltree::Document::parse(&resp)?;
            response_messages(&doc, true)?;
            match find(doc.root(), "Items") {
                Some(items) => elements(items).map(|it| item_id(it).0).filter(|i| !i.is_empty()).collect(),
                None => vec![],
            }
        };
        let mut out = vec![];
        for chunk in ids.chunks(100) {
            let body = format!(
                r#"<m:GetItem><m:ItemShape><t:BaseShape>IdOnly</t:BaseShape><t:AdditionalProperties><t:FieldURI FieldURI="message:ToRecipients"/><t:FieldURI FieldURI="message:CcRecipients"/><t:FieldURI FieldURI="message:BccRecipients"/><t:FieldURI FieldURI="item:DateTimeSent"/></t:AdditionalProperties></m:ItemShape><m:ItemIds>{}</m:ItemIds></m:GetItem>"#,
                item_ids(chunk)
            );
            let resp = self.call(&body).await?;
            let doc = roxmltree::Document::parse(&resp)?;
            for rm in response_messages(&doc, false)? {
                if let Some(items) = child(rm, "Items") {
                    for it in elements(items) {
                        let mut list = mailboxes(child(it, "ToRecipients"));
                        list.extend(mailboxes(child(it, "CcRecipients")));
                        list.extend(mailboxes(child(it, "BccRecipients")));
                        out.push((list, parse_ts(&text(it, "DateTimeSent"))));
                    }
                }
            }
        }
        Ok(out)
    }

    pub async fn search(&self, query: &str, folders: &[String]) -> Result<Vec<MessageSummary>> {
        let body = self.find_item_multi(folders, SUMMARY_PROPS, 0, 200, "", Some(query));
        let resp = self.call(&body).await?;
        let doc = roxmltree::Document::parse(&resp)?;
        response_messages(&doc, true)?;
        let mut v: Vec<MessageSummary> = vec![];
        for items in doc.descendants().filter(|n| is(n, "Items")) {
            v.extend(elements(items).map(|it| item_summary(it, "")));
        }
        v.sort_by(|a, b| b.received.cmp(&a.received));
        Ok(v)
    }

    pub async fn get_items(&self, ids: &[String], folder_id: &str) -> Result<Vec<FullMessage>> {
        let body = format!(
            r#"<m:GetItem><m:ItemShape><t:BaseShape>IdOnly</t:BaseShape><t:BodyType>HTML</t:BodyType><t:AdditionalProperties>{FULL_PROPS}</t:AdditionalProperties></m:ItemShape><m:ItemIds>{}</m:ItemIds></m:GetItem>"#,
            item_ids(ids)
        );
        let resp = self.call(&body).await?;
        let doc = roxmltree::Document::parse(&resp)?;
        let mut out = vec![];
        for rm in response_messages(&doc, false)? {
            if let Some(items) = child(rm, "Items") {
                for it in elements(items) {
                    out.push(full_item(it, folder_id));
                }
            }
        }
        Ok(out)
    }

    /// Nombre para mostrar y todas las direcciones del buzón (principal, alias y la interna de Exchange,
    /// «/O=…»), para no incluirse a uno mismo al responder a todos.
    pub async fn my_addresses(&self) -> Result<(String, Vec<String>)> {
        let me = self.acc.email.clone();
        let body = format!(
            r#"<m:ResolveNames ReturnFullContactData="true" SearchScope="ActiveDirectory"><m:UnresolvedEntry>{}</m:UnresolvedEntry></m:ResolveNames>"#,
            esc(&me)
        );
        let resp = self.call(&body).await?;
        let doc = roxmltree::Document::parse(&resp)?;
        let mut name = String::new();
        let mut out = vec![me.clone()];
        for res in doc.descendants().filter(|n| is(n, "Resolution")) {
            let mb = child(res, "Mailbox");
            let email = mb.map(|m| text(m, "EmailAddress")).unwrap_or_default();
            let addrs: Vec<String> = res
                .descendants()
                .filter(|n| is(n, "Entry") && n.parent().map(|p| is(&p, "EmailAddresses")).unwrap_or(false))
                .filter_map(|n| n.text())
                .map(|s| s.trim().to_string())
                .collect();
            let mine = email.eq_ignore_ascii_case(&me) || addrs.iter().any(|a| a.rsplit(':').next().unwrap_or("").eq_ignore_ascii_case(&me));
            if !mine {
                continue;
            }
            if name.is_empty() {
                name = mb.map(|m| text(m, "Name")).unwrap_or_default();
            }
            out.push(email);
            for a in addrs {
                // «SMTP:x», «smtp:x» (alias), «X500:/o=…»; se ignoran SIP y similares
                let lower = a.to_ascii_lowercase();
                if let Some(v) = lower.strip_prefix("smtp:").or_else(|| lower.strip_prefix("x500:")) {
                    out.push(v.to_string());
                } else if !lower.contains(':') && lower.contains('@') {
                    out.push(lower);
                }
            }
        }
        Ok((name, out))
    }

    /// Dirección SMTP de una entrada del directorio: la interna de Exchange («/O=…/CN=…») o un nombre.
    /// None si no se encuentra o hay varias posibilidades.
    pub async fn resolve_smtp(&self, entry: &str) -> Result<Option<Address>> {
        let body = format!(
            r#"<m:ResolveNames ReturnFullContactData="false" SearchScope="ActiveDirectoryContacts"><m:UnresolvedEntry>{}</m:UnresolvedEntry></m:ResolveNames>"#,
            esc(entry)
        );
        let resp = self.call(&body).await?;
        let doc = roxmltree::Document::parse(&resp)?;
        let found: Vec<Address> = doc
            .descendants()
            .filter(|n| is(n, "Resolution"))
            .filter_map(|r| child(r, "Mailbox"))
            .map(|m| Address { name: text(m, "Name"), email: text(m, "EmailAddress") })
            .filter(|a| a.email.contains('@'))
            .collect();
        Ok(if found.len() == 1 { found.into_iter().next() } else { None })
    }

    /// Encabezados de Internet tal como llegaron (PR_TRANSPORT_MESSAGE_HEADERS, 0x007D).
    pub async fn headers(&self, id: &str) -> Result<String> {
        let body = format!(
            r#"<m:GetItem><m:ItemShape><t:BaseShape>IdOnly</t:BaseShape><t:AdditionalProperties><t:ExtendedFieldURI PropertyTag="0x007D" PropertyType="String"/></t:AdditionalProperties></m:ItemShape><m:ItemIds>{}</m:ItemIds></m:GetItem>"#,
            item_ids(&[id.to_string()])
        );
        let resp = self.call(&body).await?;
        let doc = roxmltree::Document::parse(&resp)?;
        let rm = response_messages(&doc, true)?;
        let item = rm.first().and_then(|n| child(*n, "Items")).and_then(|i| elements(i).next()).ok_or_else(|| anyhow!("El mensaje ya no existe"))?;
        Ok(xml::ext_prop(item, 0x7D).unwrap_or_default())
    }

    /// Mensaje completo en formato MIME (.eml), para verificar su firma DKIM. Exchange lo regenera a
    /// partir de lo que guarda, así que puede no ser idéntico byte a byte al que llegó.
    pub async fn mime(&self, id: &str) -> Result<Vec<u8>> {
        let body = format!(
            r#"<m:GetItem><m:ItemShape><t:BaseShape>IdOnly</t:BaseShape><t:IncludeMimeContent>true</t:IncludeMimeContent></m:ItemShape><m:ItemIds>{}</m:ItemIds></m:GetItem>"#,
            item_ids(&[id.to_string()])
        );
        let resp = self.call(&body).await?;
        let doc = roxmltree::Document::parse(&resp)?;
        let rm = response_messages(&doc, true)?;
        let item = rm.first().and_then(|n| child(*n, "Items")).and_then(|i| elements(i).next()).ok_or_else(|| anyhow!("El mensaje ya no existe"))?;
        let mime = find(item, "MimeContent").and_then(|n| n.text()).unwrap_or("");
        Ok(B64.decode(mime.replace(['\r', '\n'], "")).unwrap_or_default())
    }

    /// Respondido / reenviado de varios mensajes (solo esas propiedades: petición ligera).
    pub async fn verbs(&self, ids: &[String]) -> Result<Vec<(String, i64, i64)>> {
        let mut out = vec![];
        for chunk in ids.chunks(100) {
            let body = format!(
                r#"<m:GetItem><m:ItemShape><t:BaseShape>IdOnly</t:BaseShape><t:AdditionalProperties>{VERB_URIS}</t:AdditionalProperties></m:ItemShape><m:ItemIds>{}</m:ItemIds></m:GetItem>"#,
                item_ids(chunk)
            );
            let resp = self.call(&body).await?;
            let doc = roxmltree::Document::parse(&resp)?;
            for rm in response_messages(&doc, false)? {
                if let Some(items) = child(rm, "Items") {
                    for it in elements(items) {
                        let (id, _) = item_id(it);
                        let (v, t) = last_verb(it);
                        out.push((id, v, t));
                    }
                }
            }
        }
        Ok(out)
    }

    pub async fn get_message(&self, id: &str) -> Result<FullMessage> {
        self.get_items(&[id.to_string()], "").await?.into_iter().next().ok_or_else(|| anyhow!("El mensaje ya no existe"))
    }

    async fn attachments_raw(&self, ids: &[String]) -> Result<Vec<(String, String, String, Vec<u8>)>> {
        let att_ids: String = ids.iter().map(|i| format!(r#"<t:AttachmentId Id="{}"/>"#, esc(i))).collect();
        let body = format!(
            r#"<m:GetAttachment><m:AttachmentShape><t:IncludeMimeContent>true</t:IncludeMimeContent></m:AttachmentShape><m:AttachmentIds>{att_ids}</m:AttachmentIds></m:GetAttachment>"#
        );
        let resp = self.call(&body).await?;
        let doc = roxmltree::Document::parse(&resp)?;
        let mut out = vec![];
        for rm in response_messages(&doc, false)? {
            let Some(atts) = child(rm, "Attachments") else { continue };
            for a in elements(atts) {
                let aid = child(a, "AttachmentId").and_then(|n| n.attribute("Id")).unwrap_or("").to_string();
                let data = if is(&a, "FileAttachment") {
                    B64.decode(text(a, "Content").replace(['\r', '\n'], "")).unwrap_or_default()
                } else {
                    let mime = find(a, "MimeContent").and_then(|n| n.text()).unwrap_or("");
                    B64.decode(mime.replace(['\r', '\n'], "")).unwrap_or_default()
                };
                out.push((aid, text(a, "ContentId"), text(a, "ContentType"), data));
            }
        }
        Ok(out)
    }

    pub async fn get_attachment(&self, _msg_id: &str, att_id: &str) -> Result<Vec<u8>> {
        self.attachments_raw(&[att_id.to_string()])
            .await?
            .into_iter()
            .next()
            .map(|a| a.3)
            .ok_or_else(|| anyhow!("No se encontró el adjunto"))
    }

    pub async fn inline_parts(&self, m: &FullMessage) -> Result<Vec<(String, String, Vec<u8>)>> {
        let ids: Vec<String> = m.attachments.iter().filter(|a| a.content_id.is_some()).map(|a| a.id.clone()).collect();
        if ids.is_empty() {
            return Ok(vec![]);
        }
        Ok(self.attachments_raw(&ids).await?.into_iter().map(|(_, cid, ct, d)| (cid, ct, d)).collect())
    }

    pub async fn set_read(&self, ids: &[String], read: bool) -> Result<()> {
        for chunk in ids.chunks(50) {
            let changes: String = chunk.iter().map(|i| format!(
                r#"<t:ItemChange><t:ItemId Id="{}"/><t:Updates><t:SetItemField><t:FieldURI FieldURI="message:IsRead"/><t:Message><t:IsRead>{read}</t:IsRead></t:Message></t:SetItemField></t:Updates></t:ItemChange>"#,
                esc(i)
            )).collect();
            self.update(&changes).await?;
        }
        Ok(())
    }

    pub async fn set_flag(&self, ids: &[String], flagged: bool) -> Result<()> {
        for chunk in ids.chunks(50) {
            let changes: String = chunk.iter().map(|i| {
                let upd = if flagged {
                    format!(r#"<t:SetItemField>{FLAG_URI}<t:Message><t:ExtendedProperty>{FLAG_URI}<t:Value>2</t:Value></t:ExtendedProperty></t:Message></t:SetItemField>"#)
                } else {
                    format!("<t:DeleteItemField>{FLAG_URI}</t:DeleteItemField>")
                };
                format!(r#"<t:ItemChange><t:ItemId Id="{}"/><t:Updates>{upd}</t:Updates></t:ItemChange>"#, esc(i))
            }).collect();
            self.update(&changes).await?;
        }
        Ok(())
    }

    async fn update(&self, changes: &str) -> Result<()> {
        let body = format!(
            r#"<m:UpdateItem MessageDisposition="SaveOnly" ConflictResolution="AlwaysOverwrite"><m:ItemChanges>{changes}</m:ItemChanges></m:UpdateItem>"#
        );
        let resp = self.call(&body).await?;
        let doc = roxmltree::Document::parse(&resp)?;
        response_messages(&doc, true)?;
        Ok(())
    }

    pub async fn delete(&self, ids: &[String], hard: bool) -> Result<()> {
        let dtype = if hard { "SoftDelete" } else { "MoveToDeletedItems" };
        for chunk in ids.chunks(100) {
            let body = format!(
                r#"<m:DeleteItem DeleteType="{dtype}" AffectedTaskOccurrences="AllOccurrences" SendMeetingCancellations="SendToNone"><m:ItemIds>{}</m:ItemIds></m:DeleteItem>"#,
                item_ids(chunk)
            );
            let resp = self.call(&body).await?;
            let doc = roxmltree::Document::parse(&resp)?;
            response_messages(&doc, false)?;
        }
        Ok(())
    }

    /// Crea una carpeta de correo dentro de `parent` (o en la raíz del buzón). Devuelve su id.
    pub async fn create_folder(&self, parent: Option<&str>, name: &str) -> Result<String> {
        let parent_xml = match parent.filter(|p| !p.is_empty()) {
            Some(p) => format!(r#"<t:FolderId Id="{}"/>"#, esc(p)),
            None => {
                let root = self.root_id.lock().unwrap().clone();
                if root.is_empty() {
                    r#"<t:DistinguishedFolderId Id="msgfolderroot"/>"#.to_string()
                } else {
                    format!(r#"<t:FolderId Id="{}"/>"#, esc(&root))
                }
            }
        };
        let body = format!(
            r#"<m:CreateFolder><m:ParentFolderId>{parent_xml}</m:ParentFolderId><m:Folders><t:Folder><t:FolderClass>IPF.Note</t:FolderClass><t:DisplayName>{}</t:DisplayName></t:Folder></m:Folders></m:CreateFolder>"#,
            esc(name)
        );
        let resp = self.call(&body).await?;
        if resp.contains("ErrorFolderExists") {
            anyhow::bail!("Ya existe una carpeta llamada «{name}» en ese lugar.");
        }
        let doc = roxmltree::Document::parse(&resp)?;
        response_messages(&doc, true)?;
        Ok(doc.descendants().find(|n| is(n, "FolderId")).and_then(|n| n.attribute("Id")).unwrap_or("").to_string())
    }

    pub async fn move_items(&self, ids: &[String], dest: &str) -> Result<()> {
        for chunk in ids.chunks(100) {
            let body = format!(
                r#"<m:MoveItem><m:ToFolderId><t:FolderId Id="{}"/></m:ToFolderId><m:ItemIds>{}</m:ItemIds></m:MoveItem>"#,
                esc(dest),
                item_ids(chunk)
            );
            let resp = self.call(&body).await?;
            let doc = roxmltree::Document::parse(&resp)?;
            response_messages(&doc, true)?;
        }
        Ok(())
    }

    async fn fresh_changekey(&self, id: &str) -> Result<String> {
        let body = format!(
            r#"<m:GetItem><m:ItemShape><t:BaseShape>IdOnly</t:BaseShape></m:ItemShape><m:ItemIds>{}</m:ItemIds></m:GetItem>"#,
            item_ids(&[id.to_string()])
        );
        let resp = self.call(&body).await?;
        let doc = roxmltree::Document::parse(&resp)?;
        let rm = response_messages(&doc, true)?;
        rm.first()
            .and_then(|n| find(*n, "ItemId"))
            .and_then(|n| n.attribute("ChangeKey"))
            .map(|s| s.to_string())
            .ok_or_else(|| anyhow!("No se encontró el mensaje original"))
    }

    pub async fn send(&self, m: &OutgoingMessage, files: &[FileData]) -> Result<()> {
        let importance = match m.importance.as_str() {
            "high" => "High",
            "low" => "Low",
            _ => "Normal",
        };
        let recips = format!(
            "{}{}{}{}",
            recipients("ToRecipients", &m.to),
            recipients("CcRecipients", &m.cc),
            recipients("BccRecipients", &m.bcc),
            self.from_xml()
        );
        // Envío programado: Exchange lo retiene en la Bandeja de salida hasta esa hora
        let deferred = m
            .send_at
            .filter(|t| *t > chrono::Utc::now().timestamp() + 30)
            .and_then(|t| chrono::DateTime::from_timestamp(t, 0))
            .map(|d| {
                format!(
                    r#"<t:ExtendedProperty><t:ExtendedFieldURI PropertyTag="0x3FEF" PropertyType="SystemTime"/><t:Value>{}</t:Value></t:ExtendedProperty>"#,
                    d.format("%Y-%m-%dT%H:%M:%SZ")
                )
            })
            .unwrap_or_default();
        let item = match (m.mode.as_str(), &m.reference_id) {
            (mode @ ("reply" | "reply_all" | "forward"), Some(rid)) => {
                let tag = match mode {
                    "reply" => "ReplyToItem",
                    "reply_all" => "ReplyAllToItem",
                    _ => "ForwardItem",
                };
                let ck = self.fresh_changekey(rid).await?;
                format!(
                    r#"<t:{tag}><t:Subject>{}</t:Subject>{recips}<t:ReferenceItemId Id="{}" ChangeKey="{}"/><t:NewBodyContent BodyType="HTML">{}</t:NewBodyContent></t:{tag}>"#,
                    esc(&m.subject),
                    esc(rid),
                    esc(&ck),
                    esc(&m.body_html)
                )
            }
            _ => format!(
                r#"<t:Message><t:Subject>{}</t:Subject><t:Body BodyType="HTML">{}</t:Body><t:Importance>{importance}</t:Importance>{deferred}{recips}</t:Message>"#,
                esc(&m.subject),
                esc(&m.body_html)
            ),
        };
        // ReplyToItem y ForwardItem no admiten propiedades extendidas: con envío programado se
        // guarda el borrador, se le pone la hora y se envía
        let deferred_reply = !deferred.is_empty() && matches!(m.mode.as_str(), "reply" | "reply_all" | "forward") && m.reference_id.is_some();
        if files.is_empty() && !deferred_reply {
            let body = format!(
                r#"<m:CreateItem MessageDisposition="SendAndSaveCopy"><m:SavedItemFolderId><t:DistinguishedFolderId Id="sentitems"/></m:SavedItemFolderId><m:Items>{item}</m:Items></m:CreateItem>"#
            );
            let resp = self.call(&body).await?;
            let doc = roxmltree::Document::parse(&resp)?;
            response_messages(&doc, true)?;
            return Ok(());
        }
        // Con adjuntos: borrador -> adjuntar -> enviar (compatible con Exchange 2010+)
        let body = format!(
            r#"<m:CreateItem MessageDisposition="SaveOnly"><m:SavedItemFolderId><t:DistinguishedFolderId Id="drafts"/></m:SavedItemFolderId><m:Items>{item}</m:Items></m:CreateItem>"#
        );
        let resp = self.call(&body).await?;
        let doc = roxmltree::Document::parse(&resp)?;
        let rm = response_messages(&doc, true)?;
        let idn = rm.first().and_then(|n| find(*n, "ItemId")).ok_or_else(|| anyhow!("No se creó el borrador"))?;
        let mut draft_id = idn.attribute("Id").unwrap_or("").to_string();
        let mut ck = idn.attribute("ChangeKey").unwrap_or("").to_string();
        for f in files {
            let body = format!(
                r#"<m:CreateAttachment><m:ParentItemId Id="{}" ChangeKey="{}"/><m:Attachments><t:FileAttachment><t:Name>{}</t:Name><t:ContentType>{}</t:ContentType>{}<t:Content>{}</t:Content></t:FileAttachment></m:Attachments></m:CreateAttachment>"#,
                esc(&draft_id),
                esc(&ck),
                esc(&f.name),
                esc(&f.content_type),
                f.content_id.as_ref().map(|c| format!("<t:ContentId>{}</t:ContentId><t:IsInline>true</t:IsInline>", esc(c))).unwrap_or_default(),
                B64.encode(&f.data)
            );
            let resp = self.call(&body).await?;
            let doc = roxmltree::Document::parse(&resp)?;
            let rm = response_messages(&doc, true)?;
            if let Some(a) = rm.first().and_then(|n| find(*n, "AttachmentId")) {
                draft_id = a.attribute("RootItemId").unwrap_or(&draft_id).to_string();
                ck = a.attribute("RootItemChangeKey").unwrap_or(&ck).to_string();
            }
        }
        if deferred_reply {
            let prop = deferred.replace("<t:ExtendedProperty>", "").replace("</t:ExtendedProperty>", "");
            let uri = r#"<t:ExtendedFieldURI PropertyTag="0x3FEF" PropertyType="SystemTime"/>"#;
            let body = format!(
                r#"<m:UpdateItem MessageDisposition="SaveOnly" ConflictResolution="AlwaysOverwrite"><m:ItemChanges><t:ItemChange><t:ItemId Id="{}" ChangeKey="{}"/><t:Updates><t:SetItemField>{uri}<t:Message><t:ExtendedProperty>{prop}</t:ExtendedProperty></t:Message></t:SetItemField></t:Updates></t:ItemChange></m:ItemChanges></m:UpdateItem>"#,
                esc(&draft_id),
                esc(&ck)
            );
            let resp = self.call(&body).await?;
            let doc = roxmltree::Document::parse(&resp)?;
            let rm = response_messages(&doc, true)?;
            if let Some(n) = rm.first().and_then(|n| find(*n, "ItemId")) {
                draft_id = n.attribute("Id").unwrap_or(&draft_id).to_string();
                ck = n.attribute("ChangeKey").unwrap_or(&ck).to_string();
            }
        }
        let body = format!(
            r#"<m:SendItem SaveItemToFolder="true"><m:ItemIds><t:ItemId Id="{}" ChangeKey="{}"/></m:ItemIds><m:SavedItemFolderId><t:DistinguishedFolderId Id="sentitems"/></m:SavedItemFolderId></m:SendItem>"#,
            esc(&draft_id),
            esc(&ck)
        );
        let resp = self.call(&body).await?;
        let doc = roxmltree::Document::parse(&resp)?;
        response_messages(&doc, true)?;
        Ok(())
    }

    pub fn well_known(&self, kind: &str) -> Option<String> {
        self.kinds.lock().unwrap().iter().find(|(_, k)| k.as_str() == kind).map(|(id, _)| id.clone())
    }
}

/// Restricción de FindItem con las condiciones de la regla que el servidor sabe filtrar
/// (remitente, «el remitente contiene», asunto, adjuntos). None si no tiene ninguna.
pub(crate) fn rule_restriction(rule: &crate::models::MailRule, before: Option<i64>) -> Option<String> {
        // Propiedades MAPI: dirección y nombre del remitente, y de «en nombre de»
        const SENDER_EMAIL: &str = r#"<t:ExtendedFieldURI PropertyTag="0x0C1F" PropertyType="String"/>"#;
        const SENDER_NAME: &str = r#"<t:ExtendedFieldURI PropertyTag="0x0C1A" PropertyType="String"/>"#;
        const REPR_EMAIL: &str = r#"<t:ExtendedFieldURI PropertyTag="0x0065" PropertyType="String"/>"#;
        const REPR_NAME: &str = r#"<t:ExtendedFieldURI PropertyTag="0x0042" PropertyType="String"/>"#;
        // Dirección SMTP (los remitentes internos tienen en 0x0C1F su dirección X.500 «/O=…»)
        const SENDER_SMTP: &str = r#"<t:ExtendedFieldURI PropertyTag="0x5D01" PropertyType="String"/>"#;
        const REPR_SMTP: &str = r#"<t:ExtendedFieldURI PropertyTag="0x5D02" PropertyType="String"/>"#;
        let contains = |field: &str, value: &str| {
            format!(r#"<t:Contains ContainmentMode="Substring" ContainmentComparison="IgnoreCase">{field}<t:Constant Value="{}"/></t:Contains>"#, esc(value))
        };
        let any = |parts: Vec<String>| match parts.len() {
            0 => String::new(),
            1 => parts.into_iter().next().unwrap(),
            _ => format!("<t:Or>{}</t:Or>", parts.concat()),
        };
        let mut and: Vec<String> = vec![];
        if !rule.from.is_empty() {
            let mut p = vec![];
            for a in &rule.from {
                let em = a.email.trim();
                if !em.is_empty() && !em.starts_with('/') {
                    for f in [SENDER_EMAIL, SENDER_SMTP, REPR_EMAIL, REPR_SMTP] {
                        p.push(contains(f, em));
                    }
                } else if !a.name.trim().is_empty() {
                    p.push(contains(SENDER_NAME, a.name.trim()));
                    p.push(contains(REPR_NAME, a.name.trim()));
                }
            }
            if p.is_empty() {
                return None;
            }
            and.push(any(p));
        }
        let words = |v: &Vec<String>| v.iter().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect::<Vec<_>>();
        let sc = words(&rule.sender_contains);
        if !sc.is_empty() {
            and.push(any(sc.iter().flat_map(|w| [contains(SENDER_EMAIL, w), contains(SENDER_SMTP, w), contains(SENDER_NAME, w), contains(REPR_EMAIL, w), contains(REPR_SMTP, w)]).collect()));
        }
        let subj = words(&rule.subject_contains);
        if !subj.is_empty() {
            and.push(any(subj.iter().map(|w| contains(r#"<t:FieldURI FieldURI="item:Subject"/>"#, w)).collect()));
        }
        if and.is_empty() {
            return None;
        }
        if rule.has_attachments {
            and.push(r#"<t:IsEqualTo><t:FieldURI FieldURI="item:HasAttachments"/><t:FieldURIOrConstant><t:Constant Value="true"/></t:FieldURIOrConstant></t:IsEqualTo>"#.into());
        }
        if let Some(b) = before {
            and.push(format!(
                r#"<t:IsLessThan><t:FieldURI FieldURI="item:DateTimeReceived"/><t:FieldURIOrConstant><t:Constant Value="{}"/></t:FieldURIOrConstant></t:IsLessThan>"#,
                iso(b)
            ));
        }
        Some(if and.len() == 1 { format!("<m:Restriction>{}</m:Restriction>", and[0]) } else { format!("<m:Restriction><t:And>{}</t:And></m:Restriction>", and.concat()) })
}
