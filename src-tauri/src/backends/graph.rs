//! Conector para Exchange Online / Microsoft 365 mediante Microsoft Graph.
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{anyhow, bail, Result};
use base64::Engine;
use chrono::{DateTime, TimeZone, Utc};
use reqwest::Method;
use serde_json::{json, Value};

use super::oauth::{self, Opener};
use crate::accounts::{AccountConfig, Store};
use crate::html;
use crate::models::{Address, AttachmentInfo, FileData, Folder, FullMessage, ItemState, MessageSummary, OutgoingMessage};

mod pim;
mod rules;

const GRAPH: &str = "https://graph.microsoft.com/v1.0";
/// Cuerpos en HTML, identificadores inmutables y horas de eventos en UTC.
const PREFER: &str = r#"outlook.body-content-type="html", IdType="ImmutableId", outlook.timezone="UTC""#;
const LIST_SELECT: &str = "id,changeKey,subject,from,sender,receivedDateTime,isRead,hasAttachments,importance,flag,bodyPreview,parentFolderId";
const FULL_SELECT: &str = "id,changeKey,subject,from,sender,toRecipients,ccRecipients,receivedDateTime,isRead,hasAttachments,importance,flag,body,parentFolderId";
const EXPAND_ATT: &str = "attachments($select=id,name,contentType,size,isInline)";
/// Respondido / reenviado: PR_LAST_VERB_EXECUTED y PR_LAST_VERB_EXECUTION_TIME (propiedades MAPI)
const EXPAND_VERB: &str = "singleValueExtendedProperties($filter=id%20eq%20'Integer%200x1081'%20or%20id%20eq%20'SystemTime%200x1082')";
const SMALL_ATTACHMENT: usize = 3 * 1024 * 1024;
const UPLOAD_CHUNK: usize = 320 * 1024 * 12;
const B64: base64::engine::GeneralPurpose = base64::engine::general_purpose::STANDARD;
const WELL_KNOWN: [(&str, &str); 7] = [
    ("inbox", "inbox"),
    ("sentitems", "sent"),
    ("drafts", "drafts"),
    ("deleteditems", "deleted"),
    ("junkemail", "junk"),
    ("outbox", "outbox"),
    ("archive", "archive"),
];

pub struct GraphClient {
    acc: AccountConfig,
    http: reqwest::Client,
    store: Arc<Store>,
    opener: Opener,
    token: tokio::sync::Mutex<Option<(String, i64)>>,
    kinds: Mutex<HashMap<String, String>>,
}

fn ts(s: Option<&str>) -> i64 {
    s.and_then(|s| DateTime::parse_from_rfc3339(s).ok()).map(|d| d.timestamp()).unwrap_or(0)
}

fn iso(t: i64) -> String {
    Utc.timestamp_opt(t, 0).single().unwrap_or_default().format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

fn addr(v: &Value) -> Address {
    let e = &v["emailAddress"];
    Address {
        name: e["name"].as_str().unwrap_or("").to_string(),
        email: e["address"].as_str().unwrap_or("").to_string(),
    }
}

fn addrs(v: &Value) -> Vec<Address> {
    v.as_array().map(|a| a.iter().map(addr).collect()).unwrap_or_default()
}

fn recips(list: &[String]) -> Value {
    Value::Array(list.iter().map(|a| json!({"emailAddress": {"address": a}})).collect())
}

fn sender_of(m: &Value) -> Address {
    if m["from"].is_object() { addr(&m["from"]) } else { addr(&m["sender"]) }
}

/// (última acción, cuándo) a partir de las propiedades extendidas pedidas con EXPAND_VERB.
fn last_verb(m: &Value) -> (i64, i64) {
    let (mut verb, mut when) = (0, 0);
    for p in m["singleValueExtendedProperties"].as_array().into_iter().flatten() {
        let id = p["id"].as_str().unwrap_or("").to_ascii_lowercase();
        let v = p["value"].as_str().unwrap_or("");
        if id.ends_with("0x1081") {
            verb = v.parse().unwrap_or(0);
        } else if id.ends_with("0x1082") {
            when = ts(Some(v));
        }
    }
    (verb, when)
}

fn summary(m: &Value) -> MessageSummary {
    MessageSummary {
        id: m["id"].as_str().unwrap_or("").to_string(),
        folder_id: m["parentFolderId"].as_str().unwrap_or("").to_string(),
        subject: m["subject"].as_str().unwrap_or("").to_string(),
        sender: sender_of(m),
        received: ts(m["receivedDateTime"].as_str()),
        is_read: m["isRead"].as_bool().unwrap_or(true),
        flagged: m["flag"]["flagStatus"].as_str() == Some("flagged"),
        has_attachments: m["hasAttachments"].as_bool().unwrap_or(false),
        importance: m["importance"].as_str().unwrap_or("normal").to_lowercase(),
        preview: m["bodyPreview"].as_str().unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" "),
        online: true,
        size: 0,
        to: String::new(),
        verb: last_verb(m).0,
    }
}

fn full(m: &Value) -> FullMessage {
    let body = m["body"]["content"].as_str().unwrap_or("");
    let is_html = m["body"]["contentType"].as_str().unwrap_or("html").eq_ignore_ascii_case("html");
    let attachments: Vec<AttachmentInfo> = m["attachments"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|x| {
                    let item = x["@odata.type"].as_str().unwrap_or("").ends_with("itemAttachment");
                    let mut name = x["name"].as_str().unwrap_or("adjunto").to_string();
                    if item {
                        name.push_str(".eml");
                    }
                    AttachmentInfo {
                        id: x["id"].as_str().unwrap_or("").to_string(),
                        name,
                        content_type: x["contentType"].as_str().unwrap_or("").to_string(),
                        size: x["size"].as_i64().unwrap_or(0),
                        is_inline: x["isInline"].as_bool().unwrap_or(false),
                        content_id: None,
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    FullMessage {
        id: m["id"].as_str().unwrap_or("").to_string(),
        changekey: m["changeKey"].as_str().unwrap_or("").to_string(),
        folder_id: m["parentFolderId"].as_str().unwrap_or("").to_string(),
        subject: m["subject"].as_str().unwrap_or("").to_string(),
        sender: sender_of(m),
        to: addrs(&m["toRecipients"]),
        cc: addrs(&m["ccRecipients"]),
        received: ts(m["receivedDateTime"].as_str()),
        is_read: m["isRead"].as_bool().unwrap_or(true),
        flagged: m["flag"]["flagStatus"].as_str() == Some("flagged"),
        has_attachments: m["hasAttachments"].as_bool().unwrap_or(false) || attachments.iter().any(|a| !a.is_inline),
        importance: m["importance"].as_str().unwrap_or("normal").to_lowercase(),
        body_html: if is_html { body.to_string() } else { html::text_to_html(body) },
        size: 0,
        attachments,
        meeting: m["@odata.type"].as_str().unwrap_or("").ends_with("eventMessageRequest")
            || m["meetingMessageType"].as_str() == Some("meetingRequest"),
        verb: last_verb(m).0,
        verb_time: last_verb(m).1,
    }
}

impl GraphClient {
    pub fn new(mut acc: AccountConfig, store: Arc<Store>, opener: Opener) -> Result<Self> {
        // Sin Id. propio en la cuenta, el de la aplicación «Globex MailC» de Entra ID
        if acc.client_id.trim().is_empty() {
            acc.client_id = oauth::builtin_client_id().to_string();
        }
        if acc.client_id.trim().is_empty() {
            bail!("Falta el Id. de aplicación (cliente) de Entra ID para esta cuenta");
        }
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(20))
            .timeout(Duration::from_secs(120))
            .user_agent("GlobexMailC/2.0")
            .build()?;
        Ok(Self {
            acc,
            http,
            store,
            opener,
            token: tokio::sync::Mutex::new(None),
            kinds: Mutex::new(HashMap::new()),
        })
    }

    fn tenant(&self) -> &str {
        if self.acc.tenant.is_empty() { "organizations" } else { &self.acc.tenant }
    }

    async fn access_token(&self, interactive: bool, force: bool) -> Result<String> {
        let mut guard = self.token.lock().await;
        let now = chrono::Utc::now().timestamp();
        if !force {
            if let Some((t, exp)) = guard.as_ref() {
                if *exp - 120 > now {
                    return Ok(t.clone());
                }
            }
        }
        let mut tokens = None;
        if let Some(rt) = self.store.get_secret(self.acc.secret_id(), "refresh") {
            match oauth::refresh(&self.http, self.tenant(), &self.acc.client_id, &rt).await {
                Ok(t) => tokens = Some(t),
                Err(e) if !interactive => bail!("La sesión de Microsoft 365 ha caducado ({e}). Vuelva a conectar la cuenta."),
                Err(_) => {}
            }
        }
        let t = match tokens {
            Some(t) => t,
            None if interactive => {
                oauth::interactive(&self.http, self.tenant(), &self.acc.client_id, self.acc.login_email(), &self.opener).await?
            }
            None => bail!("Es necesario iniciar sesión en Microsoft 365. Vuelva a conectar la cuenta."),
        };
        if let Some(rt) = &t.refresh_token {
            self.store.set_secret(self.acc.secret_id(), "refresh", rt)?;
        }
        *guard = Some((t.access_token.clone(), now + t.expires_in));
        Ok(t.access_token)
    }

    /// Vuelve a iniciar sesión en el navegador (p. ej. para conceder un permiso nuevo).
    pub async fn reauthorize(&self) -> Result<()> {
        let t = oauth::interactive(&self.http, self.tenant(), &self.acc.client_id, self.acc.login_email(), &self.opener).await?;
        if let Some(rt) = &t.refresh_token {
            self.store.set_secret(self.acc.secret_id(), "refresh", rt)?;
        }
        *self.token.lock().await = Some((t.access_token.clone(), chrono::Utc::now().timestamp() + t.expires_in));
        Ok(())
    }

    /// En un buzón adicional, «/me» se sustituye por «/users/{buzón}».
    fn target(&self, url: &str) -> String {
        if !self.acc.is_extra() {
            return url.to_string();
        }
        let u = format!("/users/{}", urlencoding::encode(&self.acc.email));
        if url == "/me" {
            u
        } else if let Some(rest) = url.strip_prefix("/me/").map(|r| format!("{u}/{r}")).or_else(|| url.strip_prefix("/me?").map(|r| format!("{u}?{r}"))) {
            rest
        } else {
            url.to_string()
        }
    }

    pub fn is_extra(&self) -> bool {
        self.acc.is_extra()
    }

    async fn req_raw(&self, method: Method, url: &str, body: Option<&Value>) -> Result<reqwest::Response> {
        let url = if url.starts_with("http") { url.to_string() } else { format!("{GRAPH}{}", self.target(url)) };
        let mut force = false;
        for attempt in 0..4 {
            let token = self.access_token(false, force).await?;
            let mut rb = self.http.request(method.clone(), &url).bearer_auth(token).header("Prefer", PREFER);
            if let Some(b) = body {
                rb = rb.json(b);
            } else if method == Method::POST {
                rb = rb.body(""); // Content-Length: 0 (Graph exige longitud en POST)
            }
            let r = rb.send().await.map_err(super::net_err)?;
            force = false;
            match r.status().as_u16() {
                429 | 503 | 504 if attempt < 3 => {
                    let wait = r
                        .headers()
                        .get("Retry-After")
                        .and_then(|v| v.to_str().ok())
                        .and_then(|v| v.parse::<u64>().ok())
                        .unwrap_or(2)
                        .min(30);
                    tokio::time::sleep(Duration::from_secs(wait)).await;
                }
                401 if attempt == 0 => force = true,
                s if s >= 400 => {
                    let text = r.text().await.unwrap_or_default();
                    let msg = serde_json::from_str::<Value>(&text)
                        .ok()
                        .and_then(|v| v["error"]["message"].as_str().map(|s| s.to_string()))
                        .unwrap_or(text);
                    bail!("Graph {s}: {msg}");
                }
                _ => return Ok(r),
            }
        }
        bail!("Microsoft Graph no responde (demasiados reintentos)")
    }

    async fn req(&self, method: Method, url: &str, body: Option<&Value>) -> Result<Value> {
        let r = self.req_raw(method, url, body).await?;
        let text = r.text().await?;
        if text.is_empty() {
            return Ok(Value::Null);
        }
        Ok(serde_json::from_str(&text)?)
    }

    async fn get(&self, url: &str) -> Result<Value> {
        self.req(Method::GET, url, None).await
    }

    async fn paged(&self, url: &str, limit: Option<usize>) -> Result<Vec<Value>> {
        let mut out = vec![];
        let mut next = Some(url.to_string());
        while let Some(u) = next {
            let v = self.get(&u).await?;
            if let Some(arr) = v["value"].as_array() {
                out.extend(arr.iter().cloned());
            }
            if limit.is_some_and(|l| out.len() >= l) {
                break;
            }
            next = v["@odata.nextLink"].as_str().map(|s| s.to_string());
        }
        if let Some(l) = limit {
            out.truncate(l);
        }
        Ok(out)
    }

    /// Ejecuta peticiones en lotes de 20 mediante $batch. Devuelve los cuerpos en orden.
    async fn batch(&self, reqs: Vec<Value>) -> Result<Vec<Option<Value>>> {
        let mut results = vec![None; reqs.len()];
        for (ci, chunk) in reqs.chunks(20).enumerate() {
            let requests: Vec<Value> = chunk
                .iter()
                .enumerate()
                .map(|(i, r)| {
                    let mut r = r.clone();
                    r["id"] = json!(i.to_string());
                    if let Some(u) = r["url"].as_str().map(|u| self.target(u)) {
                        r["url"] = json!(u);
                    }
                    r["headers"] = json!({"Content-Type": "application/json", "Prefer": PREFER});
                    r
                })
                .collect();
            let res = self.req(Method::POST, "/$batch", Some(&json!({ "requests": requests }))).await?;
            let mut first_err = None;
            for resp in res["responses"].as_array().cloned().unwrap_or_default() {
                let idx: usize = resp["id"].as_str().and_then(|s| s.parse().ok()).unwrap_or(0);
                let status = resp["status"].as_u64().unwrap_or(500);
                if status < 400 {
                    results[ci * 20 + idx] = Some(resp["body"].clone());
                } else if status != 404 && first_err.is_none() {
                    first_err = Some(format!(
                        "Graph {status}: {}",
                        resp["body"]["error"]["message"].as_str().unwrap_or("error")
                    ));
                }
            }
            if let Some(e) = first_err {
                if results.iter().all(|r| r.is_none()) {
                    bail!(e);
                }
            }
        }
        Ok(results)
    }

    // ------------------------------------------------------------------ API
    pub async fn connect(&self) -> Result<String> {
        self.access_token(true, false).await?;
        // El perfil de otro usuario requiere más permisos: en un buzón adicional no se pide
        let me = if self.acc.is_extra() { Value::Null } else { self.get("/me?$select=displayName,mail,userPrincipalName").await? };
        let reqs: Vec<Value> = WELL_KNOWN
            .iter()
            .map(|(wk, _)| json!({"method": "GET", "url": format!("/me/mailFolders/{wk}?$select=id")}))
            .collect();
        let res = self.batch(reqs).await?;
        let mut kinds = HashMap::new();
        for (i, r) in res.into_iter().enumerate() {
            if let Some(id) = r.as_ref().and_then(|v| v["id"].as_str()) {
                kinds.insert(id.to_string(), WELL_KNOWN[i].1.to_string());
            }
        }
        if self.acc.is_extra() && kinds.is_empty() {
            bail!("No tiene permiso para abrir el buzón {}. Pida al administrador acceso total al buzón.", self.acc.email);
        }
        *self.kinds.lock().unwrap() = kinds;
        let name = me["displayName"].as_str().unwrap_or("").to_string();
        Ok(if !self.acc.display_name.is_empty() {
            self.acc.display_name.clone()
        } else if !name.is_empty() {
            name
        } else {
            self.acc.email.clone()
        })
    }

    pub async fn list_folders(&self) -> Result<Vec<Folder>> {
        let sel = "$select=id,displayName,parentFolderId,unreadItemCount,totalItemCount,childFolderCount&$top=250";
        let kinds = self.kinds.lock().unwrap().clone();
        let mut out = vec![];
        let mut stack: Vec<(String, Option<String>)> = vec![(format!("/me/mailFolders?{sel}"), None)];
        while let Some((url, parent)) = stack.pop() {
            let page = match self.paged(&url, None).await {
                Ok(p) => p,
                // Buzón adicional sin permiso sobre la raíz: solo las carpetas conocidas accesibles
                Err(_) if self.acc.is_extra() && parent.is_none() && out.is_empty() => {
                    let reqs: Vec<Value> = kinds
                        .keys()
                        .map(|id| json!({"method": "GET", "url": format!("/me/mailFolders/{id}?{sel}")}))
                        .collect();
                    self.batch(reqs).await?.into_iter().flatten().collect()
                }
                Err(e) => return Err(e),
            };
            for f in page {
                let id = f["id"].as_str().unwrap_or("").to_string();
                if f["childFolderCount"].as_i64().unwrap_or(0) > 0 {
                    stack.push((format!("/me/mailFolders/{id}/childFolders?{sel}"), Some(id.clone())));
                }
                out.push(Folder {
                    kind: kinds.get(&id).cloned().unwrap_or_else(|| "folder".into()),
                    id,
                    parent_id: parent.clone(),
                    name: f["displayName"].as_str().unwrap_or("").to_string(),
                    unread: f["unreadItemCount"].as_i64().unwrap_or(0),
                    total: f["totalItemCount"].as_i64().unwrap_or(0),
                });
            }
        }
        Ok(out)
    }

    pub async fn list_states(&self, folder: &str, since: Option<i64>) -> Result<Vec<ItemState>> {
        let mut url = format!(
            "/me/mailFolders/{folder}/messages?$select=id,changeKey,isRead,flag,receivedDateTime&$expand={EXPAND_VERB}&$top=500&$orderby=receivedDateTime%20desc"
        );
        if let Some(s) = since {
            url.push_str(&format!("&$filter=receivedDateTime%20ge%20{}", iso(s)));
        }
        Ok(self
            .paged(&url, None)
            .await?
            .iter()
            .map(|m| ItemState {
                id: m["id"].as_str().unwrap_or("").to_string(),
                changekey: m["changeKey"].as_str().unwrap_or("").to_string(),
                is_read: m["isRead"].as_bool().unwrap_or(true),
                flagged: m["flag"]["flagStatus"].as_str() == Some("flagged"),
                received: ts(m["receivedDateTime"].as_str()),
                verb: last_verb(m).0,
                verb_time: last_verb(m).1,
            })
            .collect())
    }

    pub async fn get_items(&self, ids: &[String], folder_id: &str) -> Result<Vec<FullMessage>> {
        let reqs = ids
            .iter()
            .map(|id| json!({"method": "GET", "url": format!("/me/messages/{id}?$select={FULL_SELECT}&$expand={EXPAND_ATT},{EXPAND_VERB}")}))
            .collect();
        Ok(self
            .batch(reqs)
            .await?
            .into_iter()
            .flatten()
            .map(|v| {
                let mut m = full(&v);
                if m.folder_id.is_empty() {
                    m.folder_id = folder_id.to_string();
                }
                m
            })
            .collect())
    }

    /// Nombre para mostrar y todas las direcciones del buzón (principal y alias).
    pub async fn my_addresses(&self) -> Result<(String, Vec<String>)> {
        let mut out = vec![self.acc.email.clone()];
        let v = match self.get("/me?$select=displayName,mail,userPrincipalName,proxyAddresses").await {
            Ok(v) => v,
            Err(_) => return Ok((String::new(), out)),
        };
        for k in ["mail", "userPrincipalName"] {
            if let Some(s) = v[k].as_str() {
                out.push(s.to_string());
            }
        }
        for p in v["proxyAddresses"].as_array().into_iter().flatten().filter_map(|p| p.as_str()) {
            let lower = p.to_ascii_lowercase();
            if let Some(a) = lower.strip_prefix("smtp:").or_else(|| lower.strip_prefix("x500:")) {
                out.push(a.to_string());
            }
        }
        Ok((v["displayName"].as_str().unwrap_or("").to_string(), out))
    }

    /// Encabezados de Internet: el texto original (0x007D) o, si no está, los que da Graph.
    pub async fn headers(&self, id: &str) -> Result<String> {
        let v = self
            .get(&format!("/me/messages/{id}?$select=internetMessageHeaders&$expand=singleValueExtendedProperties($filter=id%20eq%20'String%200x007D')"))
            .await?;
        if let Some(raw) = v["singleValueExtendedProperties"].as_array().and_then(|a| a.first()).and_then(|p| p["value"].as_str()) {
            if !raw.trim().is_empty() {
                return Ok(raw.to_string());
            }
        }
        Ok(v["internetMessageHeaders"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|h| format!("{}: {}", h["name"].as_str().unwrap_or(""), h["value"].as_str().unwrap_or("")))
                    .collect::<Vec<_>>()
                    .join("\r\n")
            })
            .unwrap_or_default())
    }

    /// Mensaje completo en formato MIME (.eml), para verificar su firma DKIM.
    pub async fn mime(&self, id: &str) -> Result<Vec<u8>> {
        let r = self.req_raw(Method::GET, &format!("/me/messages/{id}/$value"), None).await?;
        Ok(r.bytes().await?.to_vec())
    }

    /// Respondido / reenviado de varios mensajes.
    pub async fn verbs(&self, ids: &[String]) -> Result<Vec<(String, i64, i64)>> {
        let mut out = vec![];
        for id in ids.iter().take(300) {
            if let Ok(v) = self.get(&format!("/me/messages/{id}?$select=id&$expand={EXPAND_VERB}")).await {
                let (verb, when) = last_verb(&v);
                out.push((id.clone(), verb, when));
            }
        }
        Ok(out)
    }

    pub async fn get_message(&self, id: &str) -> Result<FullMessage> {
        let v = self.get(&format!("/me/messages/{id}?$select={FULL_SELECT}&$expand={EXPAND_ATT},{EXPAND_VERB}")).await?;
        Ok(full(&v))
    }

    pub async fn list_older(&self, folder: &str, before: Option<i64>, offset: usize, limit: usize) -> Result<Vec<MessageSummary>> {
        let mut url = format!(
            "/me/mailFolders/{folder}/messages?$select={LIST_SELECT}&$expand={EXPAND_VERB}&$top={limit}&$skip={offset}&$orderby=receivedDateTime%20desc"
        );
        if let Some(b) = before {
            url.push_str(&format!("&$filter=receivedDateTime%20lt%20{}", iso(b)));
        }
        let v = self.get(&url).await?;
        Ok(v["value"].as_array().map(|a| a.iter().map(summary).collect()).unwrap_or_default())
    }

    /// Mensajes de `folder` anteriores a `before` de los remitentes de la regla, filtrados en el
    /// servidor. Solo con la condición «De» (direcciones SMTP), la que Graph filtra de forma fiable;
    /// en otro caso None (se recorre la carpeta como antes).
    pub async fn rule_candidates(&self, folder: &str, rule: &crate::models::MailRule, before: Option<i64>) -> Result<Option<Vec<MessageSummary>>> {
        let emails: Vec<String> = rule.from.iter().map(|a| a.email.trim().to_lowercase()).filter(|e| e.contains('@') && !e.starts_with('/')).collect();
        if emails.is_empty() || emails.len() != rule.from.len() || emails.len() > 20 {
            return Ok(None);
        }
        let mut f = format!(
            "({})",
            emails.iter().map(|e| format!("from/emailAddress/address eq '{}'", e.replace('\'', "''"))).collect::<Vec<_>>().join(" or ")
        );
        if rule.has_attachments {
            f.push_str(" and hasAttachments eq true");
        }
        if let Some(b) = before {
            f.push_str(&format!(" and receivedDateTime lt {}", iso(b)));
        }
        let url = format!("/me/mailFolders/{folder}/messages?$select={LIST_SELECT}&$top=250&$filter={}", urlencoding::encode(&f));
        Ok(Some(self.paged(&url, Some(50_000)).await?.iter().map(summary).collect()))
    }

    /// Destinatarios y fecha de los mensajes de una carpeta (Elementos enviados) anteriores a `before`.
    pub async fn sent_recipients(&self, folder: &str, before: Option<i64>, offset: usize, limit: usize) -> Result<Vec<(Vec<Address>, i64)>> {
        let mut url = format!(
            "/me/mailFolders/{folder}/messages?$select=toRecipients,ccRecipients,bccRecipients,receivedDateTime&$top={limit}&$skip={offset}&$orderby=receivedDateTime%20desc"
        );
        if let Some(b) = before {
            url.push_str(&format!("&$filter=receivedDateTime%20lt%20{}", iso(b)));
        }
        let v = self.get(&url).await?;
        Ok(v["value"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|m| {
                        let mut list = addrs(&m["toRecipients"]);
                        list.extend(addrs(&m["ccRecipients"]));
                        list.extend(addrs(&m["bccRecipients"]));
                        (list, ts(m["receivedDateTime"].as_str()))
                    })
                    .collect()
            })
            .unwrap_or_default())
    }

    pub async fn search(&self, query: &str, folder: Option<&str>) -> Result<Vec<MessageSummary>> {
        // KQL: la consulta completa va entre comillas y las comillas interiores se escapan
        let q = urlencoding::encode(&format!("\"{}\"", query.replace('\\', "").replace('"', "\\\""))).into_owned();
        let path = match folder {
            Some(f) => format!("/me/mailFolders/{f}/messages"),
            None => "/me/messages".into(),
        };
        let url = format!("{path}?$search={q}&$top=50&$select={LIST_SELECT}");
        let mut v: Vec<MessageSummary> = self.paged(&url, Some(200)).await?.iter().map(summary).collect();
        v.sort_by(|a, b| b.received.cmp(&a.received));
        Ok(v)
    }

    pub async fn inline_parts(&self, m: &FullMessage) -> Result<Vec<(String, String, Vec<u8>)>> {
        let ids: Vec<&AttachmentInfo> = m.attachments.iter().filter(|a| a.is_inline).collect();
        if ids.is_empty() {
            return Ok(vec![]);
        }
        let reqs = ids
            .iter()
            .map(|a| json!({"method": "GET", "url": format!("/me/messages/{}/attachments/{}", m.id, a.id)}))
            .collect();
        Ok(self
            .batch(reqs)
            .await?
            .into_iter()
            .flatten()
            .filter_map(|v| {
                let cid = v["contentId"].as_str()?.to_string();
                let data = B64.decode(v["contentBytes"].as_str()?).ok()?;
                Some((cid, v["contentType"].as_str().unwrap_or("").to_string(), data))
            })
            .collect())
    }

    pub async fn get_attachment(&self, msg_id: &str, att_id: &str) -> Result<Vec<u8>> {
        let r = self
            .req_raw(Method::GET, &format!("/me/messages/{msg_id}/attachments/{att_id}/$value"), None)
            .await?;
        Ok(r.bytes().await?.to_vec())
    }

    pub async fn set_read(&self, ids: &[String], read: bool) -> Result<()> {
        let reqs = ids
            .iter()
            .map(|i| json!({"method": "PATCH", "url": format!("/me/messages/{i}"), "body": {"isRead": read}}))
            .collect();
        self.batch(reqs).await?;
        Ok(())
    }

    pub async fn set_flag(&self, ids: &[String], flagged: bool) -> Result<()> {
        let st = if flagged { "flagged" } else { "notFlagged" };
        let reqs = ids
            .iter()
            .map(|i| json!({"method": "PATCH", "url": format!("/me/messages/{i}"), "body": {"flag": {"flagStatus": st}}}))
            .collect();
        self.batch(reqs).await?;
        Ok(())
    }

    pub async fn delete(&self, ids: &[String], hard: bool) -> Result<()> {
        if hard {
            // DELETE en Graph lleva el mensaje a Elementos eliminados; permanentDelete lo borra del todo
            let reqs = ids.iter().map(|i| json!({"method": "POST", "url": format!("/me/messages/{i}/permanentDelete")})).collect();
            self.batch(reqs).await?;
            Ok(())
        } else {
            self.move_items(ids, "deleteditems").await
        }
    }

    /// Crea una carpeta de correo dentro de `parent` (o en la raíz del buzón). Devuelve su id.
    pub async fn create_folder(&self, parent: Option<&str>, name: &str) -> Result<String> {
        let url = match parent.filter(|p| !p.is_empty()) {
            Some(p) => format!("/me/mailFolders/{p}/childFolders"),
            None => "/me/mailFolders".to_string(),
        };
        let v = self.req(Method::POST, &url, Some(&json!({ "displayName": name }))).await.map_err(|e| {
            if e.to_string().contains("ErrorFolderExists") {
                anyhow::anyhow!("Ya existe una carpeta llamada «{name}» en ese lugar.")
            } else {
                e
            }
        })?;
        Ok(v["id"].as_str().unwrap_or("").to_string())
    }

    pub async fn move_items(&self, ids: &[String], dest: &str) -> Result<()> {
        let reqs = ids
            .iter()
            .map(|i| json!({"method": "POST", "url": format!("/me/messages/{i}/move"), "body": {"destinationId": dest}}))
            .collect();
        self.batch(reqs).await?;
        Ok(())
    }

    async fn add_attachment(&self, draft: &str, f: &FileData) -> Result<()> {
        if f.data.len() < SMALL_ATTACHMENT {
            self.req(
                Method::POST,
                &format!("/me/messages/{draft}/attachments"),
                Some(&json!({
                    "@odata.type": "#microsoft.graph.fileAttachment",
                    "name": f.name,
                    "contentType": f.content_type,
                    "contentBytes": B64.encode(&f.data),
                    "isInline": f.content_id.is_some(),
                    "contentId": f.content_id,
                })),
            )
            .await?;
            return Ok(());
        }
        let sess = self
            .req(
                Method::POST,
                &format!("/me/messages/{draft}/attachments/createUploadSession"),
                Some(&json!({"AttachmentItem": {"attachmentType": "file", "name": f.name, "size": f.data.len(), "contentType": f.content_type, "isInline": f.content_id.is_some(), "contentId": f.content_id}})),
            )
            .await?;
        let url = sess["uploadUrl"].as_str().ok_or_else(|| anyhow!("Graph no devolvió uploadUrl"))?;
        let total = f.data.len();
        let mut pos = 0;
        while pos < total {
            let end = (pos + UPLOAD_CHUNK).min(total);
            let r = self
                .http
                .put(url)
                .header("Content-Range", format!("bytes {}-{}/{}", pos, end - 1, total))
                .body(f.data[pos..end].to_vec())
                .send()
                .await?;
            if r.status().as_u16() >= 400 {
                bail!("Error subiendo {}: {}", f.name, r.status());
            }
            pos = end;
        }
        Ok(())
    }

    pub async fn send(&self, m: &OutgoingMessage, files: &[FileData]) -> Result<()> {
        let (draft, content) = match (m.mode.as_str(), &m.reference_id) {
            (mode @ ("reply" | "reply_all" | "forward"), Some(rid)) => {
                let action = match mode {
                    "reply" => "createReply",
                    "reply_all" => "createReplyAll",
                    _ => "createForward",
                };
                let d = self.req(Method::POST, &format!("/me/messages/{rid}/{action}"), Some(&json!({}))).await?;
                let quoted = d["body"]["content"].as_str().unwrap_or("").to_string();
                let lower = quoted.to_ascii_lowercase();
                let content = match lower.find("<body").and_then(|i| lower[i..].find('>').map(|j| i + j + 1)) {
                    Some(pos) => format!("{}{}{}", &quoted[..pos], m.body_html, &quoted[pos..]),
                    None => format!("{}{}", m.body_html, quoted),
                };
                (d, content)
            }
            _ => (self.req(Method::POST, "/me/messages", Some(&json!({"subject": m.subject}))).await?, m.body_html.clone()),
        };
        let id = draft["id"].as_str().ok_or_else(|| anyhow!("No se pudo crear el borrador"))?.to_string();
        let mut patch = json!({
            "subject": m.subject,
            "toRecipients": recips(&m.to),
            "ccRecipients": recips(&m.cc),
            "bccRecipients": recips(&m.bcc),
            "importance": m.importance,
            "body": {"contentType": "html", "content": content},
        });
        // Envío programado: Exchange Online lo retiene en la Bandeja de salida hasta esa hora
        if let Some(d) = m.send_at.filter(|t| *t > chrono::Utc::now().timestamp() + 30).and_then(|t| chrono::DateTime::from_timestamp(t, 0)) {
            patch["singleValueExtendedProperties"] = json!([{ "id": "SystemTime 0x3FEF", "value": d.format("%Y-%m-%dT%H:%M:%SZ").to_string() }]);
        }
        self.req(Method::PATCH, &format!("/me/messages/{id}"), Some(&patch)).await?;
        for f in files {
            self.add_attachment(&id, f).await?;
        }
        self.req(Method::POST, &format!("/me/messages/{id}/send"), None).await?;
        Ok(())
    }

    pub fn well_known(&self, kind: &str) -> Option<String> {
        self.kinds.lock().unwrap().iter().find(|(_, k)| k.as_str() == kind).map(|(id, _)| id.clone())
    }
}
