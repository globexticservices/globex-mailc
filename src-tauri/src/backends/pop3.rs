//! Cuentas POP3 (con envío por SMTP).
//!
//! POP3 solo tiene la Bandeja de entrada y no guarda si un mensaje está leído o marcado: eso se
//! lleva en el propio equipo (pop3.json en la carpeta de la cuenta). Los mensajes se quedan en el
//! servidor; solo se borran de él al eliminarlos en MailC.
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

use anyhow::{anyhow, bail, Result};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

use super::imap::{read_line, send_smtp};
use super::mailfmt;
use super::net::{self, Security, Stream};
use crate::accounts::AccountConfig;
use crate::html;
use crate::models::{Address, FileData, Folder, FullMessage, ItemState, MessageSummary, OutgoingMessage};

pub const INBOX: &str = "INBOX";
const STEP: Duration = Duration::from_secs(60);

#[derive(Clone, Default, Serialize, Deserialize)]
struct Entry {
    received: i64,
    #[serde(default)]
    read: bool,
    #[serde(default)]
    flagged: bool,
    #[serde(default)]
    size: i64,
}

pub struct Pop3Client {
    acc: AccountConfig,
    password: String,
    index_path: PathBuf,
    index: Mutex<HashMap<String, Entry>>,
    /// POP3 admite una sola sesión a la vez por buzón
    lock: tokio::sync::Mutex<()>,
}

struct Conn {
    io: BufReader<Stream>,
}

impl Conn {
    async fn line(&mut self) -> Result<String> {
        let mut l = String::new();
        let n = tokio::time::timeout(STEP, self.io.read_line(&mut l)).await.map_err(|_| anyhow!("El servidor POP3 no responde."))??;
        if n == 0 {
            bail!("El servidor POP3 cerró la conexión.");
        }
        Ok(l.trim_end_matches(['\r', '\n']).to_string())
    }

    async fn cmd(&mut self, c: &str) -> Result<String> {
        self.io.get_mut().write_all(format!("{c}\r\n").as_bytes()).await?;
        self.io.get_mut().flush().await?;
        let l = self.line().await?;
        if !l.starts_with("+OK") {
            let shown = if c.starts_with("PASS") { "PASS" } else { c };
            bail!("El servidor POP3 respondió a {shown}: {}", l.trim_start_matches("-ERR").trim());
        }
        Ok(l)
    }

    /// Respuesta de varias líneas, hasta «.», sin el relleno de puntos.
    async fn multi(&mut self, c: &str) -> Result<Vec<u8>> {
        self.cmd(c).await?;
        let mut out = vec![];
        loop {
            let mut buf = vec![];
            let n = tokio::time::timeout(STEP, self.io.read_until(b'\n', &mut buf)).await.map_err(|_| anyhow!("El servidor POP3 no responde."))??;
            if n == 0 {
                bail!("El servidor POP3 cerró la conexión.");
            }
            if buf == b".\r\n" || buf == b".\n" {
                break;
            }
            if buf.starts_with(b"..") {
                buf.remove(0);
            }
            out.extend_from_slice(&buf);
        }
        Ok(out)
    }

    async fn quit(mut self) {
        let _ = self.cmd("QUIT").await;
    }
}

fn id_of(uidl: &str) -> String {
    format!("pop.{uidl}")
}
fn uidl_of(id: &str) -> &str {
    id.strip_prefix("pop.").unwrap_or(id)
}

impl Pop3Client {
    pub fn new(acc: AccountConfig, password: String, dir: PathBuf) -> Result<Self> {
        if acc.in_host.trim().is_empty() {
            bail!("Falta el servidor de correo entrante (POP3).");
        }
        let _ = std::fs::create_dir_all(&dir);
        let index_path = dir.join("pop3.json");
        let index = std::fs::read_to_string(&index_path).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        Ok(Self { acc, password, index_path, index: Mutex::new(index), lock: tokio::sync::Mutex::new(()) })
    }

    fn save(&self) {
        let s = serde_json::to_string(&*self.index.lock().unwrap()).unwrap_or_default();
        let tmp = self.index_path.with_extension("tmp");
        if std::fs::write(&tmp, s).is_ok() {
            let _ = std::fs::rename(&tmp, &self.index_path);
        }
    }

    async fn open(&self) -> Result<Conn> {
        let sec = Security::parse(&self.acc.in_security);
        let host = self.acc.in_host.trim();
        let port = match (self.acc.in_port, sec) {
            (0, Security::Tls) => 995,
            (0, _) => 110,
            (p, _) => p,
        };
        let mut s = net::connect(host, port, sec, self.acc.verify_ssl).await?;
        let greet = read_line(&mut s).await?;
        if !greet.starts_with("+OK") {
            bail!("El servidor POP3 no acepta la conexión: {greet}");
        }
        if sec == Security::StartTls {
            s.write_all(b"STLS\r\n").await?;
            let l = read_line(&mut s).await?;
            if !l.starts_with("+OK") {
                bail!("El servidor POP3 no admite STLS: {l}");
            }
            s = net::upgrade(s, host, self.acc.verify_ssl).await?;
        }
        let mut c = Conn { io: BufReader::new(s) };
        let user = if self.acc.username.trim().is_empty() { self.acc.email.as_str() } else { self.acc.username.trim() };
        let auth = async {
            c.cmd(&format!("USER {user}")).await?;
            c.cmd(&format!("PASS {}", self.password)).await
        };
        auth.await.map_err(|_| anyhow!("El servidor POP3 no acepta el usuario o la contraseña."))?;
        Ok(c)
    }

    /// UIDL: número de mensaje en esta sesión por identificador único.
    async fn uidl(c: &mut Conn) -> Result<Vec<(u32, String)>> {
        let raw = c.multi("UIDL").await?;
        Ok(String::from_utf8_lossy(&raw)
            .lines()
            .filter_map(|l| {
                let mut it = l.split_whitespace();
                Some((it.next()?.parse().ok()?, it.next()?.to_string()))
            })
            .collect())
    }

    async fn sizes(c: &mut Conn) -> Result<HashMap<u32, i64>> {
        let raw = c.multi("LIST").await?;
        Ok(String::from_utf8_lossy(&raw)
            .lines()
            .filter_map(|l| {
                let mut it = l.split_whitespace();
                Some((it.next()?.parse().ok()?, it.next()?.parse().ok()?))
            })
            .collect())
    }

    pub async fn connect(&self) -> Result<String> {
        let _g = self.lock.lock().await;
        self.open().await?.quit().await;
        Ok(self.acc.label())
    }

    pub async fn list_folders(&self) -> Result<Vec<Folder>> {
        let idx = self.index.lock().unwrap();
        Ok(vec![Folder {
            id: INBOX.into(),
            parent_id: None,
            name: "Bandeja de entrada".into(),
            kind: "inbox".into(),
            unread: idx.values().filter(|e| !e.read).count() as i64,
            total: idx.len() as i64,
        }])
    }

    pub async fn list_states(&self, folder: &str, since: Option<i64>) -> Result<Vec<ItemState>> {
        if folder != INBOX {
            return Ok(vec![]);
        }
        let _g = self.lock.lock().await;
        let mut c = self.open().await?;
        let list = Self::uidl(&mut c).await?;
        let first_sync = self.index.lock().unwrap().is_empty();
        let missing: Vec<(u32, String)> = {
            let idx = self.index.lock().unwrap();
            list.iter().filter(|(_, u)| !idx.contains_key(u)).cloned().collect()
        };
        if !missing.is_empty() {
            let sizes = Self::sizes(&mut c).await.unwrap_or_default();
            let now = chrono::Utc::now().timestamp();
            for (n, u) in &missing {
                let hdr = c.multi(&format!("TOP {n} 0")).await.unwrap_or_default();
                let received = mailfmt::parse_summary(&hdr, "", "", 0, 0).received;
                let received = if received > 0 { received } else { now };
                // La primera vez, el correo de hace más de una semana entra como leído
                let read = first_sync && received < now - 7 * 86400;
                self.index.lock().unwrap().insert(u.clone(), Entry { received, read, flagged: false, size: sizes.get(n).copied().unwrap_or(0) });
            }
        }
        c.quit().await;
        {
            let on_server: std::collections::HashSet<&String> = list.iter().map(|(_, u)| u).collect();
            self.index.lock().unwrap().retain(|u, _| on_server.contains(u));
        }
        self.save();
        let idx = self.index.lock().unwrap();
        Ok(idx
            .iter()
            .filter(|(_, e)| since.map_or(true, |s| e.received >= s))
            .map(|(u, e)| ItemState {
                id: id_of(u),
                changekey: format!("{}{}", if e.read { "S" } else { "" }, if e.flagged { "F" } else { "" }),
                is_read: e.read,
                flagged: e.flagged,
                received: e.received,
                verb: 0,
                verb_time: 0,
            })
            .collect())
    }

    /// Mensajes completos (RETR) de los identificadores dados.
    async fn retr(&self, ids: &[String], top0: bool) -> Result<Vec<(String, Vec<u8>)>> {
        let _g = self.lock.lock().await;
        let mut c = self.open().await?;
        let list = Self::uidl(&mut c).await?;
        let by_uidl: HashMap<&str, u32> = list.iter().map(|(n, u)| (u.as_str(), *n)).collect();
        let mut out = vec![];
        for id in ids {
            if let Some(n) = by_uidl.get(uidl_of(id)) {
                let cmd = if top0 { format!("TOP {n} 0") } else { format!("RETR {n}") };
                out.push((id.clone(), c.multi(&cmd).await?));
            }
        }
        c.quit().await;
        Ok(out)
    }

    fn decorate(&self, mut m: FullMessage) -> FullMessage {
        if let Some(e) = self.index.lock().unwrap().get(uidl_of(&m.id)) {
            m.is_read = e.read;
            m.flagged = e.flagged;
            if e.received > 0 {
                m.received = e.received;
            }
            m.changekey = format!("{}{}", if e.read { "S" } else { "" }, if e.flagged { "F" } else { "" });
        }
        m
    }

    pub async fn get_items(&self, ids: &[String], _folder_id: &str) -> Result<Vec<FullMessage>> {
        Ok(self.retr(ids, false).await?.into_iter().map(|(id, raw)| self.decorate(mailfmt::parse_full(&raw, &id, INBOX, 0))).collect())
    }

    pub async fn get_message(&self, id: &str) -> Result<FullMessage> {
        self.get_items(&[id.to_string()], INBOX).await?.into_iter().next().ok_or_else(|| anyhow!("El mensaje ya no está en el servidor."))
    }

    pub async fn headers(&self, id: &str) -> Result<String> {
        let v = self.retr(&[id.to_string()], true).await?;
        Ok(v.first().map(|(_, h)| String::from_utf8_lossy(h).to_string()).unwrap_or_default())
    }

    pub async fn mime(&self, id: &str) -> Result<Vec<u8>> {
        self.retr(&[id.to_string()], false).await?.into_iter().next().map(|(_, r)| r).ok_or_else(|| anyhow!("El mensaje ya no está en el servidor."))
    }

    pub async fn get_attachment(&self, msg_id: &str, att_id: &str) -> Result<Vec<u8>> {
        let raw = self.mime(msg_id).await?;
        mailfmt::attachment(&raw, att_id.parse().unwrap_or(usize::MAX)).ok_or_else(|| anyhow!("No se encuentra el adjunto."))
    }

    pub async fn inline_parts(&self, _m: &FullMessage) -> Result<Vec<(String, String, Vec<u8>)>> {
        Ok(vec![])
    }

    pub async fn list_older(&self, folder: &str, before: Option<i64>, offset: usize, limit: usize) -> Result<Vec<MessageSummary>> {
        if folder != INBOX {
            return Ok(vec![]);
        }
        let mut ids: Vec<(String, Entry)> = self
            .index
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, e)| before.map_or(true, |b| e.received < b))
            .map(|(u, e)| (id_of(u), e.clone()))
            .collect();
        ids.sort_by(|a, b| b.1.received.cmp(&a.1.received));
        let ids: Vec<(String, Entry)> = ids.into_iter().skip(offset).take(limit).collect();
        let want: Vec<String> = ids.iter().map(|(i, _)| i.clone()).collect();
        let hdrs: HashMap<String, Vec<u8>> = self.retr(&want, true).await?.into_iter().collect();
        Ok(ids
            .into_iter()
            .filter_map(|(id, e)| {
                let h = hdrs.get(&id)?;
                let mut m = mailfmt::parse_summary(h, &id, INBOX, e.received, e.size);
                m.is_read = e.read;
                m.flagged = e.flagged;
                Some(m)
            })
            .collect())
    }

    pub async fn rule_candidates(&self, _folder: &str, _rule: &crate::models::MailRule, _before: Option<i64>) -> Result<Option<Vec<MessageSummary>>> {
        Ok(None)
    }
    pub async fn sent_recipients(&self, _folder: &str, _before: Option<i64>, _offset: usize, _limit: usize) -> Result<Vec<(Vec<Address>, i64)>> {
        Ok(vec![])
    }
    pub async fn search(&self, _query: &str, _folders: &[String]) -> Result<Vec<MessageSummary>> {
        // POP3 no busca en el servidor: la búsqueda se hace en la caché local
        Ok(vec![])
    }
    pub async fn verbs(&self, _ids: &[String]) -> Result<Vec<(String, i64, i64)>> {
        Ok(vec![])
    }
    pub async fn my_addresses(&self) -> Result<(String, Vec<String>)> {
        Ok((self.acc.label(), vec![self.acc.email.clone()]))
    }

    fn update(&self, ids: &[String], f: impl Fn(&mut Entry)) {
        {
            let mut idx = self.index.lock().unwrap();
            for id in ids {
                if let Some(e) = idx.get_mut(uidl_of(id)) {
                    f(e);
                }
            }
        }
        self.save();
    }

    pub async fn set_read(&self, ids: &[String], read: bool) -> Result<()> {
        self.update(ids, |e| e.read = read);
        Ok(())
    }
    pub async fn set_flag(&self, ids: &[String], flagged: bool) -> Result<()> {
        self.update(ids, |e| e.flagged = flagged);
        Ok(())
    }

    /// POP3 no tiene papelera: eliminar borra el mensaje del servidor.
    pub async fn delete(&self, ids: &[String], _hard: bool) -> Result<()> {
        let _g = self.lock.lock().await;
        let mut c = self.open().await?;
        let list = Self::uidl(&mut c).await?;
        for id in ids {
            if let Some((n, _)) = list.iter().find(|(_, u)| u == uidl_of(id)) {
                c.cmd(&format!("DELE {n}")).await?;
            }
        }
        c.cmd("QUIT").await?; // los borrados se confirman al salir
        {
            let mut idx = self.index.lock().unwrap();
            for id in ids {
                idx.remove(uidl_of(id));
            }
        }
        self.save();
        Ok(())
    }

    pub async fn create_folder(&self, _parent: Option<&str>, _name: &str) -> Result<String> {
        bail!("Las cuentas POP3 solo tienen la Bandeja de entrada: para usar carpetas, configure la cuenta como IMAP.")
    }
    pub async fn move_items(&self, _ids: &[String], _dest: &str) -> Result<()> {
        bail!("Las cuentas POP3 solo tienen la Bandeja de entrada: para usar carpetas, configure la cuenta como IMAP.")
    }

    pub async fn send(&self, m: &OutgoingMessage, files: &[FileData]) -> Result<()> {
        let mut body = m.body_html.clone();
        let mut files = files.to_vec();
        let mut thread = None;
        if let Some(rid) = m.reference_id.as_deref().filter(|_| matches!(m.mode.as_str(), "reply" | "reply_all" | "forward")) {
            if let Ok(raw) = self.mime(rid).await {
                let orig = mailfmt::parse_full(&raw, rid, INBOX, 0);
                body = format!("{}{}{}", body, html::quote_header(&orig), orig.body_html);
                if m.mode == "forward" {
                    files.extend(mailfmt::forward_files(&raw));
                } else {
                    thread = Some(mailfmt::threading(&raw));
                }
            }
        }
        let (body, images) = html::data_images_to_cid(&body);
        for (i, (cid, ct, data)) in images.into_iter().enumerate() {
            let ext = ct.rsplit('/').next().unwrap_or("png").replace("jpeg", "jpg");
            files.push(FileData { name: format!("imagen-cita{}.{ext}", i + 1), content_type: ct, data, content_id: Some(cid) });
        }
        let built = mailfmt::build(&self.acc.label(), &self.acc.email, m, &body, &files, thread.as_ref())?;
        send_smtp(&self.acc, &self.password, false, &built).await
    }

    pub fn well_known(&self, kind: &str) -> Option<String> {
        (kind == "inbox").then(|| INBOX.to_string())
    }
}
