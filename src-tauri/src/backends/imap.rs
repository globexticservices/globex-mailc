//! Cuentas IMAP (con envío por SMTP).
//!
//! Identificadores: carpeta = nombre IMAP tal como lo da el servidor; mensaje =
//! «UIDVALIDITY.UID.carpeta». Si el servidor renumera una carpeta (cambia UIDVALIDITY), los
//! mensajes antiguos desaparecen de la caché y se vuelven a descargar.
use std::collections::{BTreeMap, HashMap};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Result};
use async_imap::types::{Fetch, Flag, NameAttribute};
use async_imap::Session;
use futures_util::TryStreamExt;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::google::{self, GoogleAuth};
use super::mailfmt;
use super::net::{self, Security, Stream};
use super::smtp;
use crate::accounts::AccountConfig;
use crate::html;
use crate::models::{Address, FileData, Folder, FullMessage, ItemState, MessageSummary, OutgoingMessage};

type Sess = Session<Stream>;
/// Una conexión se comprueba con NOOP si lleva este tiempo sin usarse.
const IDLE_CHECK: Duration = Duration::from_secs(60);
const FETCH_CHUNK: usize = 400;

struct Slot {
    sess: Option<Sess>,
    used: Instant,
}

pub struct ImapClient {
    acc: AccountConfig,
    password: String,
    /// cuentas de Gmail con inicio de sesión de Google (XOAUTH2) en lugar de contraseña
    google: Option<GoogleAuth>,
    /// conexión para lo que pide el usuario y otra para la sincronización de fondo
    fg: tokio::sync::Mutex<Slot>,
    bg: tokio::sync::Mutex<Slot>,
    kinds: Mutex<HashMap<String, String>>,
    delim: Mutex<String>,
    caps: Mutex<(bool, bool)>,
}

fn q(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

fn imap_err(e: async_imap::error::Error) -> anyhow::Error {
    match e {
        async_imap::error::Error::No(t) | async_imap::error::Error::Bad(t) => anyhow!("El servidor IMAP respondió: {t}"),
        async_imap::error::Error::ConnectionLost => anyhow!("Se perdió la conexión con el servidor IMAP."),
        e => anyhow!("Error IMAP: {e}"),
    }
}

/// SASL XOAUTH2: la primera respuesta lleva el token; si el servidor contesta con un error
/// (un desafío con JSON), se responde vacío para que termine con NO.
struct XOAuth2(Option<String>);

impl async_imap::Authenticator for XOAuth2 {
    type Response = String;
    fn process(&mut self, _: &[u8]) -> String {
        self.0.take().unwrap_or_default()
    }
}

/// id de mensaje → (uidvalidity, uid, carpeta)
fn split_id(id: &str) -> Option<(u32, u32, &str)> {
    let mut it = id.splitn(3, '.');
    Some((it.next()?.parse().ok()?, it.next()?.parse().ok()?, it.next()?))
}

/// Lista de UID compacta («1:5,8,10:12»).
fn uid_set(uids: &[u32]) -> String {
    let mut v = uids.to_vec();
    v.sort_unstable();
    v.dedup();
    let mut out: Vec<String> = vec![];
    let mut i = 0;
    while i < v.len() {
        let start = v[i];
        let mut end = start;
        while i + 1 < v.len() && v[i + 1] == end + 1 {
            i += 1;
            end = v[i];
        }
        out.push(if start == end { start.to_string() } else { format!("{start}:{end}") });
        i += 1;
    }
    out.join(",")
}

fn imap_date(ts: i64) -> String {
    chrono::DateTime::from_timestamp(ts, 0).unwrap_or_default().format("%d-%b-%Y").to_string()
}

fn received_of(f: &Fetch) -> i64 {
    f.internal_date().map(|d| d.timestamp()).unwrap_or(0)
}

fn flag_state(f: &Fetch) -> (bool, bool, i64, String) {
    let (mut seen, mut flagged, mut verb) = (false, false, 0);
    let mut key = String::new();
    for fl in f.flags() {
        match fl {
            Flag::Seen => {
                seen = true;
                key.push('S');
            }
            Flag::Flagged => {
                flagged = true;
                key.push('F');
            }
            Flag::Answered => {
                verb = 102;
                key.push('A');
            }
            Flag::Custom(c) if c.eq_ignore_ascii_case("$Forwarded") => {
                if verb == 0 {
                    verb = 104;
                }
                key.push('W');
            }
            _ => {}
        }
    }
    (seen, flagged, verb, key)
}

/// Tipo de carpeta por sus atributos especiales (RFC 6154) o por su nombre.
fn kind_of(name: &str, attrs: &[NameAttribute<'_>]) -> &'static str {
    if name.eq_ignore_ascii_case("INBOX") {
        return "inbox";
    }
    for a in attrs {
        match a {
            NameAttribute::Sent => return "sent",
            NameAttribute::Drafts => return "drafts",
            NameAttribute::Trash => return "deleted",
            NameAttribute::Junk => return "junk",
            NameAttribute::Archive => return "archive",
            _ => {}
        }
    }
    let leaf = mailfmt::utf7_decode(name).to_lowercase();
    let leaf = leaf.rsplit(['/', '.']).next().unwrap_or("").to_string();
    match leaf.as_str() {
        "sent" | "sent items" | "sent messages" | "sent mail" | "enviados" | "elementos enviados" | "mensajes enviados" => "sent",
        "drafts" | "draft" | "borradores" => "drafts",
        "trash" | "deleted" | "deleted items" | "deleted messages" | "papelera" | "elementos eliminados" | "eliminados" => "deleted",
        "junk" | "spam" | "junk e-mail" | "junk email" | "correo no deseado" | "no deseado" => "junk",
        "archive" | "archivo" | "archivados" => "archive",
        _ => "folder",
    }
}

impl ImapClient {
    pub fn new(acc: AccountConfig, password: String, google: Option<GoogleAuth>) -> Result<Self> {
        if acc.in_host.trim().is_empty() {
            bail!("Falta el servidor de correo entrante (IMAP).");
        }
        let slot = || tokio::sync::Mutex::new(Slot { sess: None, used: Instant::now() });
        Ok(Self {
            acc,
            password,
            google,
            fg: slot(),
            bg: slot(),
            kinds: Mutex::new(HashMap::new()),
            delim: Mutex::new("/".into()),
            caps: Mutex::new((false, false)),
        })
    }

    fn user(&self) -> &str {
        if self.acc.username.trim().is_empty() { &self.acc.email } else { self.acc.username.trim() }
    }

    fn port(&self) -> u16 {
        match (self.acc.in_port, Security::parse(&self.acc.in_security)) {
            (0, Security::Tls) => 993,
            (0, _) => 143,
            (p, _) => p,
        }
    }

    async fn open(&self) -> Result<Sess> {
        let sec = Security::parse(&self.acc.in_security);
        let host = self.acc.in_host.trim();
        let mut s = net::connect(host, self.port(), sec, self.acc.verify_ssl).await?;
        let starttls = sec == Security::StartTls;
        if starttls {
            read_line(&mut s).await?; // saludo
            s.write_all(b"a0 STARTTLS\r\n").await?;
            loop {
                let l = read_line(&mut s).await?;
                if l.starts_with("a0 ") {
                    if !l[3..].to_ascii_uppercase().starts_with("OK") {
                        bail!("El servidor IMAP no admite STARTTLS: {l}");
                    }
                    break;
                }
            }
            s = net::upgrade(s, host, self.acc.verify_ssl).await?;
        }
        let mut client = async_imap::Client::new(s);
        if !starttls {
            client.read_response().await.ok_or_else(|| anyhow!("El servidor IMAP {host} no saluda."))??;
        }
        let login = async {
            match &self.google {
                Some(g) => {
                    let token = g.token(false).await?;
                    let r = client.authenticate("XOAUTH2", XOAuth2(Some(google::xoauth2(self.user(), &token)))).await;
                    if r.is_err() {
                        g.invalidate().await;
                    }
                    r.map_err(|(e, _)| match e {
                        async_imap::error::Error::No(_) | async_imap::error::Error::Bad(_) => {
                            anyhow!("Google no acepta el inicio de sesión. Vuelva a conectar la cuenta de Gmail.")
                        }
                        e => imap_err(e),
                    })
                }
                None => client.login(self.user(), &self.password).await.map_err(|(e, _)| match e {
                    async_imap::error::Error::No(_) | async_imap::error::Error::Bad(_) => {
                        anyhow!("El servidor IMAP no acepta el usuario o la contraseña.")
                    }
                    e => imap_err(e),
                }),
            }
        };
        let mut sess = tokio::time::timeout(Duration::from_secs(30), login)
            .await
            .map_err(|_| anyhow!("El servidor IMAP no responde al iniciar sesión."))??;
        if let Ok(c) = sess.capabilities().await {
            *self.caps.lock().unwrap() = (c.has_str("MOVE"), c.has_str("UIDPLUS"));
        }
        Ok(sess)
    }

    /// Conexión lista para usar (la abre o la comprueba si hace falta).
    async fn slot(&self) -> Result<tokio::sync::MutexGuard<'_, Slot>> {
        let mut g = if super::is_background() { self.bg.lock().await } else { self.fg.lock().await };
        if g.sess.is_some() && g.used.elapsed() > IDLE_CHECK {
            let ok = matches!(tokio::time::timeout(Duration::from_secs(10), g.sess.as_mut().unwrap().noop()).await, Ok(Ok(())));
            if !ok {
                g.sess = None;
            }
        }
        if g.sess.is_none() {
            g.sess = Some(self.open().await?);
        }
        g.used = Instant::now();
        Ok(g)
    }

    /// Ejecuta `f` con la sesión; si la conexión se había caído, reconecta y lo intenta otra vez.
    async fn run<T, F>(&self, f: F) -> Result<T>
    where
        F: for<'a> Fn(&'a mut Sess) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<T>> + Send + 'a>>,
    {
        for attempt in 0..2 {
            let mut g = self.slot().await?;
            let r = tokio::time::timeout(Duration::from_secs(300), f(g.sess.as_mut().unwrap())).await;
            match r {
                Ok(Ok(v)) => return Ok(v),
                Ok(Err(e)) => {
                    let lost = format!("{e:?}").to_lowercase();
                    let conn = lost.contains("connection") || lost.contains("broken pipe") || lost.contains("io error") || lost.contains("reset");
                    g.sess = None;
                    if attempt == 1 || !conn {
                        return Err(e);
                    }
                }
                Err(_) => {
                    g.sess = None;
                    if attempt == 1 {
                        bail!("El servidor IMAP no responde.");
                    }
                }
            }
        }
        unreachable!()
    }

    pub async fn connect(&self) -> Result<String> {
        if let Some(g) = &self.google {
            g.token(true).await?; // abre el navegador si no hay sesión de Google
        }
        self.run(|_s| Box::pin(async { Ok(()) })).await?;
        let _ = self.list_folders().await;
        Ok(self.acc.label())
    }

    pub async fn list_folders(&self) -> Result<Vec<Folder>> {
        let names: Vec<(String, String, Vec<String>, &'static str)> = self
            .run(|s| {
                Box::pin(async move {
                    let list: Vec<_> = s.list(Some(""), Some("*")).await.map_err(imap_err)?.try_collect().await.map_err(imap_err)?;
                    Ok(list
                        .iter()
                        .filter(|n| !n.attributes().iter().any(|a| matches!(a, NameAttribute::NoSelect)))
                        .map(|n| {
                            let attrs: Vec<String> = n.attributes().iter().map(|a| format!("{a:?}")).collect();
                            (n.name().to_string(), n.delimiter().unwrap_or("/").to_string(), attrs, kind_of(n.name(), n.attributes()))
                        })
                        .collect())
                })
            })
            .await?;
        if let Some((_, d, _, _)) = names.first() {
            *self.delim.lock().unwrap() = d.clone();
        }
        let mut kinds = HashMap::new();
        let mut out = vec![];
        let all: Vec<String> = names.iter().map(|n| n.0.clone()).collect();
        for (name, delim, _, kind) in &names {
            // la primera de cada tipo especial
            let kind = if *kind != "folder" && kinds.values().any(|k: &String| k == kind) { "folder" } else { kind };
            if kind != "folder" {
                kinds.insert(name.clone(), kind.to_string());
            }
            let parent = name.rsplit_once(delim.as_str()).map(|(p, _)| p.to_string()).filter(|p| all.contains(p));
            let leaf = if parent.is_some() { name.rsplit_once(delim.as_str()).map(|(_, l)| l).unwrap_or(name) } else { name };
            let n = name.clone();
            let (total, unread) = self
                .run(move |s| {
                    let n = n.clone();
                    Box::pin(async move {
                        let mb = s.status(&n, "(MESSAGES UNSEEN)").await.map_err(imap_err)?;
                        Ok((mb.exists as i64, mb.unseen.unwrap_or(0) as i64))
                    })
                })
                .await
                .unwrap_or((0, 0));
            out.push(Folder {
                id: name.clone(),
                parent_id: parent,
                name: if name.eq_ignore_ascii_case("INBOX") { "Bandeja de entrada".into() } else { mailfmt::utf7_decode(leaf) },
                kind: kind.to_string(),
                unread,
                total,
            });
        }
        *self.kinds.lock().unwrap() = kinds;
        Ok(out)
    }

    /// Selecciona la carpeta y devuelve su UIDVALIDITY.
    async fn select(s: &mut Sess, folder: &str) -> Result<u32> {
        let mb = s.select(folder).await.map_err(imap_err)?;
        Ok(mb.uid_validity.unwrap_or(0))
    }

    async fn fetch(s: &mut Sess, uids: &[u32], query: &str) -> Result<Vec<Fetch>> {
        let mut out = vec![];
        for chunk in uids.chunks(FETCH_CHUNK) {
            let v: Vec<Fetch> = s.uid_fetch(uid_set(chunk), query).await.map_err(imap_err)?.try_collect().await.map_err(imap_err)?;
            out.extend(v);
        }
        Ok(out)
    }

    pub async fn list_states(&self, folder: &str, since: Option<i64>) -> Result<Vec<ItemState>> {
        let folder = folder.to_string();
        self.run(move |s| {
            let folder = folder.clone();
            Box::pin(async move {
                let uv = Self::select(s, &folder).await?;
                let crit = since.map(|t| format!("SINCE {}", imap_date(t))).unwrap_or_else(|| "ALL".into());
                let uids: Vec<u32> = s.uid_search(&crit).await.map_err(imap_err)?.into_iter().collect();
                if uids.is_empty() {
                    return Ok(vec![]);
                }
                let fetched = Self::fetch(s, &uids, "(UID FLAGS INTERNALDATE)").await?;
                Ok(fetched
                    .iter()
                    .filter_map(|f| {
                        let uid = f.uid?;
                        let (is_read, flagged, verb, key) = flag_state(f);
                        Some(ItemState { id: format!("{uv}.{uid}.{folder}"), changekey: key, is_read, flagged, received: received_of(f), verb, verb_time: 0 })
                    })
                    .filter(|st| since.map_or(true, |t| st.received >= t - 86400))
                    .collect())
            })
        })
        .await
    }

    /// Mensajes completos de una carpeta.
    async fn fetch_full(&self, folder: &str, uids: Vec<u32>) -> Result<Vec<(u32, u32, FullMessage, Vec<u8>)>> {
        let folder = folder.to_string();
        self.run(move |s| {
            let (folder, uids) = (folder.clone(), uids.clone());
            Box::pin(async move {
                let uv = Self::select(s, &folder).await?;
                let fetched = Self::fetch(s, &uids, "(UID FLAGS INTERNALDATE RFC822.SIZE BODY.PEEK[])").await?;
                Ok(fetched
                    .iter()
                    .filter_map(|f| {
                        let uid = f.uid?;
                        let raw = f.body()?.to_vec();
                        let id = format!("{uv}.{uid}.{folder}");
                        let mut m = mailfmt::parse_full(&raw, &id, &folder, received_of(f));
                        let (is_read, flagged, verb, key) = flag_state(f);
                        m.is_read = is_read;
                        m.flagged = flagged;
                        m.verb = verb;
                        m.changekey = key;
                        Some((uv, uid, m, raw))
                    })
                    .collect())
            })
        })
        .await
    }

    fn group(ids: &[String]) -> BTreeMap<String, Vec<u32>> {
        let mut g: BTreeMap<String, Vec<u32>> = BTreeMap::new();
        for id in ids {
            if let Some((_, uid, f)) = split_id(id) {
                g.entry(f.to_string()).or_default().push(uid);
            }
        }
        g
    }

    pub async fn get_items(&self, ids: &[String], folder_id: &str) -> Result<Vec<FullMessage>> {
        let mut out = vec![];
        for (folder, uids) in Self::group(ids) {
            out.extend(self.fetch_full(&folder, uids).await?.into_iter().map(|(_, _, mut m, _)| {
                if m.folder_id.is_empty() {
                    m.folder_id = folder_id.to_string();
                }
                m
            }));
        }
        Ok(out)
    }

    pub async fn get_message(&self, id: &str) -> Result<FullMessage> {
        self.get_items(&[id.to_string()], "").await?.into_iter().next().ok_or_else(|| anyhow!("El mensaje ya no está en el servidor."))
    }

    async fn raw(&self, id: &str, section: &'static str) -> Result<Vec<u8>> {
        let (_, uid, folder) = split_id(id).ok_or_else(|| anyhow!("Identificador de mensaje no válido"))?;
        let folder = folder.to_string();
        self.run(move |s| {
            let folder = folder.clone();
            Box::pin(async move {
                Self::select(s, &folder).await?;
                let f = Self::fetch(s, &[uid], &format!("(UID BODY.PEEK[{section}])")).await?;
                let f = f.into_iter().find(|f| f.uid == Some(uid)).ok_or_else(|| anyhow!("El mensaje ya no está en el servidor."))?;
                Ok(if section == "HEADER" { f.header().or(f.body()).unwrap_or_default().to_vec() } else { f.body().unwrap_or_default().to_vec() })
            })
        })
        .await
    }

    pub async fn headers(&self, id: &str) -> Result<String> {
        Ok(String::from_utf8_lossy(&self.raw(id, "HEADER").await?).to_string())
    }
    pub async fn mime(&self, id: &str) -> Result<Vec<u8>> {
        self.raw(id, "").await
    }
    pub async fn get_attachment(&self, msg_id: &str, att_id: &str) -> Result<Vec<u8>> {
        let raw = self.mime(msg_id).await?;
        mailfmt::attachment(&raw, att_id.parse().unwrap_or(usize::MAX)).ok_or_else(|| anyhow!("No se encuentra el adjunto."))
    }
    pub async fn inline_parts(&self, _m: &FullMessage) -> Result<Vec<(String, String, Vec<u8>)>> {
        // Las imágenes incrustadas ya van dentro del HTML (data:)
        Ok(vec![])
    }

    /// Resúmenes (con la cabecera) de los UID dados.
    async fn summaries(&self, folder: &str, uids: Vec<u32>) -> Result<Vec<(MessageSummary, Vec<u8>)>> {
        let folder = folder.to_string();
        self.run(move |s| {
            let (folder, uids) = (folder.clone(), uids.clone());
            Box::pin(async move {
                let uv = Self::select(s, &folder).await?;
                let f = Self::fetch(s, &uids, "(UID FLAGS INTERNALDATE RFC822.SIZE BODY.PEEK[HEADER])").await?;
                let mut v: Vec<(MessageSummary, Vec<u8>)> = f
                    .iter()
                    .filter_map(|f| {
                        let uid = f.uid?;
                        let hdr = f.header().or(f.body()).unwrap_or_default().to_vec();
                        let mut m = mailfmt::parse_summary(&hdr, &format!("{uv}.{uid}.{folder}"), &folder, received_of(f), f.size.unwrap_or(0) as i64);
                        let (is_read, flagged, verb, _) = flag_state(f);
                        m.is_read = is_read;
                        m.flagged = flagged;
                        m.verb = verb;
                        Some((m, hdr))
                    })
                    .collect();
                v.sort_by(|a, b| b.0.received.cmp(&a.0.received));
                Ok(v)
            })
        })
        .await
    }

    async fn search_uids(&self, folder: &str, crit: String) -> Result<Vec<u32>> {
        let folder = folder.to_string();
        let mut uids: Vec<u32> = self
            .run(move |s| {
                let (folder, crit) = (folder.clone(), crit.clone());
                Box::pin(async move {
                    Self::select(s, &folder).await?;
                    Ok(s.uid_search(&crit).await.map_err(imap_err)?.into_iter().collect())
                })
            })
            .await?;
        uids.sort_unstable_by(|a, b| b.cmp(a));
        Ok(uids)
    }

    pub async fn list_older(&self, folder: &str, before: Option<i64>, offset: usize, limit: usize) -> Result<Vec<MessageSummary>> {
        let crit = before.map(|t| format!("BEFORE {}", imap_date(t + 86400))).unwrap_or_else(|| "ALL".into());
        let uids: Vec<u32> = self.search_uids(folder, crit).await?.into_iter().skip(offset).take(limit).collect();
        if uids.is_empty() {
            return Ok(vec![]);
        }
        Ok(self
            .summaries(folder, uids)
            .await?
            .into_iter()
            .map(|(m, _)| m)
            .filter(|m| before.map_or(true, |b| m.received < b))
            .collect())
    }

    pub async fn rule_candidates(&self, _folder: &str, _rule: &crate::models::MailRule, _before: Option<i64>) -> Result<Option<Vec<MessageSummary>>> {
        Ok(None)
    }

    pub async fn sent_recipients(&self, folder: &str, before: Option<i64>, offset: usize, limit: usize) -> Result<Vec<(Vec<Address>, i64)>> {
        let crit = before.map(|t| format!("BEFORE {}", imap_date(t + 86400))).unwrap_or_else(|| "ALL".into());
        let uids: Vec<u32> = self.search_uids(folder, crit).await?.into_iter().skip(offset).take(limit).collect();
        if uids.is_empty() {
            return Ok(vec![]);
        }
        Ok(self.summaries(folder, uids).await?.into_iter().map(|(m, h)| (mailfmt::recipients(&h).0, m.received)).collect())
    }

    pub async fn search(&self, query: &str, folders: &[String]) -> Result<Vec<MessageSummary>> {
        let qs = query.replace(['"', '\\', '\r', '\n'], " ");
        let crit = if qs.is_ascii() { format!("TEXT {}", q(qs.trim())) } else { format!("CHARSET UTF-8 TEXT {}", q(qs.trim())) };
        let mut out = vec![];
        for f in folders {
            let Ok(uids) = self.search_uids(f, crit.clone()).await else { continue };
            let uids: Vec<u32> = uids.into_iter().take(100).collect();
            if !uids.is_empty() {
                out.extend(self.summaries(f, uids).await?.into_iter().map(|(m, _)| m));
            }
            if out.len() >= 300 {
                break;
            }
        }
        out.sort_by(|a, b| b.received.cmp(&a.received));
        Ok(out)
    }

    pub async fn verbs(&self, _ids: &[String]) -> Result<Vec<(String, i64, i64)>> {
        Ok(vec![])
    }

    pub async fn my_addresses(&self) -> Result<(String, Vec<String>)> {
        Ok((self.acc.label(), vec![self.acc.email.clone()]))
    }

    async fn store(&self, ids: &[String], what: &'static str) -> Result<()> {
        for (folder, uids) in Self::group(ids) {
            self.run(move |s| {
                let (folder, uids) = (folder.clone(), uids.clone());
                Box::pin(async move {
                    Self::select(s, &folder).await?;
                    let _: Vec<_> = s.uid_store(uid_set(&uids), what).await.map_err(imap_err)?.try_collect().await.map_err(imap_err)?;
                    Ok(())
                })
            })
            .await?;
        }
        Ok(())
    }

    pub async fn set_read(&self, ids: &[String], read: bool) -> Result<()> {
        self.store(ids, if read { "+FLAGS.SILENT (\\Seen)" } else { "-FLAGS.SILENT (\\Seen)" }).await
    }
    pub async fn set_flag(&self, ids: &[String], flagged: bool) -> Result<()> {
        self.store(ids, if flagged { "+FLAGS.SILENT (\\Flagged)" } else { "-FLAGS.SILENT (\\Flagged)" }).await
    }

    async fn expunge(&self, folder: String, uids: Vec<u32>) -> Result<()> {
        let uidplus = self.caps.lock().unwrap().1;
        self.run(move |s| {
            let (folder, uids) = (folder.clone(), uids.clone());
            Box::pin(async move {
                Self::select(s, &folder).await?;
                let set = uid_set(&uids);
                let _: Vec<_> = s.uid_store(&set, "+FLAGS.SILENT (\\Deleted)").await.map_err(imap_err)?.try_collect().await.map_err(imap_err)?;
                if uidplus {
                    let _: Vec<_> = s.uid_expunge(&set).await.map_err(imap_err)?.try_collect().await.map_err(imap_err)?;
                } else {
                    let _: Vec<_> = s.expunge().await.map_err(imap_err)?.try_collect().await.map_err(imap_err)?;
                }
                Ok(())
            })
        })
        .await
    }

    pub async fn delete(&self, ids: &[String], hard: bool) -> Result<()> {
        let trash = self.well_known("deleted");
        for (folder, uids) in Self::group(ids) {
            match &trash {
                Some(t) if !hard && *t != folder => self.move_uids(&folder, uids, t).await?,
                _ => self.expunge(folder, uids).await?,
            }
        }
        Ok(())
    }

    async fn move_uids(&self, folder: &str, uids: Vec<u32>, dest: &str) -> Result<()> {
        if folder == dest {
            return Ok(());
        }
        let has_move = self.caps.lock().unwrap().0;
        let (f, d) = (folder.to_string(), dest.to_string());
        let u = uids.clone();
        self.run(move |s| {
            let (f, d, u) = (f.clone(), d.clone(), u.clone());
            Box::pin(async move {
                Self::select(s, &f).await?;
                if has_move {
                    s.uid_mv(uid_set(&u), &d).await.map_err(imap_err)?;
                } else {
                    s.uid_copy(uid_set(&u), q(&d)).await.map_err(imap_err)?;
                }
                Ok(())
            })
        })
        .await?;
        if !has_move {
            self.expunge(folder.to_string(), uids).await?;
        }
        Ok(())
    }

    pub async fn move_items(&self, ids: &[String], dest: &str) -> Result<()> {
        for (folder, uids) in Self::group(ids) {
            self.move_uids(&folder, uids, dest).await?;
        }
        Ok(())
    }

    pub async fn create_folder(&self, parent: Option<&str>, name: &str) -> Result<String> {
        let delim = self.delim.lock().unwrap().clone();
        let full = match parent.filter(|p| !p.is_empty()) {
            Some(p) => format!("{p}{delim}{}", mailfmt::utf7_encode(name)),
            None => mailfmt::utf7_encode(name),
        };
        let f = full.clone();
        let name = name.to_string();
        self.run(move |s| {
            let (f, name) = (f.clone(), name.clone());
            Box::pin(async move {
                s.create(&f).await.map_err(|e| match e {
                    async_imap::error::Error::No(t) if t.to_lowercase().contains("exist") => anyhow!("Ya existe una carpeta llamada «{name}» en ese lugar."),
                    e => imap_err(e),
                })?;
                let _ = s.subscribe(&f).await;
                Ok(())
            })
        })
        .await?;
        Ok(full)
    }

    /// El servidor guarda solo la copia en Enviados (Gmail, Microsoft 365, Outlook.com).
    fn server_saves_sent(&self) -> bool {
        let h = format!("{} {}", self.acc.smtp_host, self.acc.in_host).to_lowercase();
        ["gmail.com", "googlemail.com", "office365.com", "outlook.com", "hotmail.com"].iter().any(|d| h.contains(d))
    }

    pub async fn send(&self, m: &OutgoingMessage, files: &[FileData]) -> Result<()> {
        let mut body = m.body_html.clone();
        let mut files = files.to_vec();
        let mut thread = None;
        let reference = m.reference_id.as_deref().filter(|_| matches!(m.mode.as_str(), "reply" | "reply_all" | "forward"));
        if let Some(rid) = reference {
            if let Ok(raw) = self.mime(rid).await {
                let orig = mailfmt::parse_full(&raw, rid, "", 0);
                body = format!("{}{}{}", body, html::quote_header(&orig), orig.body_html);
                if m.mode == "forward" {
                    files.extend(mailfmt::forward_files(&raw));
                } else {
                    thread = Some(mailfmt::threading(&raw));
                }
            }
        }
        // Las imágenes del original citado (data:) vuelven a ir como imágenes incrustadas
        let (body, images) = html::data_images_to_cid(&body);
        for (i, (cid, ct, data)) in images.into_iter().enumerate() {
            let ext = ct.rsplit('/').next().unwrap_or("png").replace("jpeg", "jpg");
            files.push(FileData { name: format!("imagen-cita{}.{ext}", i + 1), content_type: ct, data, content_id: Some(cid) });
        }
        let built = mailfmt::build(&self.acc.label(), &self.acc.email, m, &body, &files, thread.as_ref())?;
        match &self.google {
            Some(g) => send_smtp(&self.acc, &g.token(false).await?, true, &built).await?,
            None => send_smtp(&self.acc, &self.password, false, &built).await?,
        }
        if !self.server_saves_sent() {
            if let Some(sent) = self.well_known("sent") {
                let data = built.data.clone();
                let _ = self
                    .run(move |s| {
                        let (sent, data) = (sent.clone(), data.clone());
                        Box::pin(async move { s.append(&sent, Some("(\\Seen)"), None, &data).await.map_err(imap_err) })
                    })
                    .await;
            }
        }
        if let Some(rid) = reference {
            let flag = if m.mode == "forward" { "+FLAGS.SILENT ($Forwarded)" } else { "+FLAGS.SILENT (\\Answered)" };
            let _ = self.store(&[rid.to_string()], flag).await;
        }
        Ok(())
    }

    pub fn well_known(&self, kind: &str) -> Option<String> {
        self.kinds.lock().unwrap().iter().find(|(_, k)| k.as_str() == kind).map(|(id, _)| id.clone())
    }
}

/// Envía por el SMTP de la cuenta.
pub async fn send_smtp(acc: &AccountConfig, password: &str, xoauth2: bool, built: &mailfmt::Built) -> Result<()> {
    let sec = Security::parse(if acc.smtp_security.is_empty() { "starttls" } else { &acc.smtp_security });
    let port = match (acc.smtp_port, sec) {
        (0, Security::Tls) => 465,
        (0, _) => 587,
        (p, _) => p,
    };
    let host = if acc.smtp_host.trim().is_empty() { acc.in_host.trim() } else { acc.smtp_host.trim() };
    let user = if acc.username.trim().is_empty() { acc.email.as_str() } else { acc.username.trim() };
    let srv = smtp::SmtpServer { host, port, security: sec, verify: acc.verify_ssl, username: user, password, xoauth2 };
    smtp::send(&srv, &acc.email, &built.rcpts, &built.data).await
}

/// Lee una línea de la conexión (antes de STARTTLS, sin búfer para no quedarse datos cifrados).
pub async fn read_line(s: &mut Stream) -> Result<String> {
    let mut v = vec![];
    let mut b = [0u8; 1];
    loop {
        let n = tokio::time::timeout(Duration::from_secs(30), s.read(&mut b)).await.map_err(|_| anyhow!("El servidor no responde."))??;
        if n == 0 {
            bail!("El servidor cerró la conexión.");
        }
        if b[0] == b'\n' {
            break;
        }
        if b[0] != b'\r' {
            v.push(b[0]);
        }
        if v.len() > 8192 {
            break;
        }
    }
    Ok(String::from_utf8_lossy(&v).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_and_sets() {
        assert_eq!(split_id("12.345.INBOX.Sub.Carpeta"), Some((12, 345, "INBOX.Sub.Carpeta")));
        assert_eq!(uid_set(&[5, 1, 2, 3, 8, 10, 11]), "1:3,5,8,10:11");
        assert_eq!(kind_of("INBOX", &[]), "inbox");
        assert_eq!(kind_of("INBOX.Elementos enviados", &[]), "sent");
        assert_eq!(kind_of("Whatever", &[NameAttribute::Trash]), "deleted");
    }
}
