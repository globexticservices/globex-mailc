//! Caché local de correo en SQLite (equivalente al .ost de Outlook): un archivo por cuenta.
use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;

use anyhow::Result;
use rusqlite::{params, params_from_iter, Connection, OptionalExtension};

use crate::models::{Address, AttachmentInfo, Folder, FullMessage, ItemState, MessageSummary, SearchQuery};

const SCHEMA: &str = r#"
PRAGMA journal_mode = WAL;
PRAGMA synchronous = NORMAL;
PRAGMA foreign_keys = ON;
CREATE TABLE IF NOT EXISTS folders(
    id TEXT PRIMARY KEY,
    parent_id TEXT,
    name TEXT NOT NULL,
    kind TEXT NOT NULL,
    unread INTEGER NOT NULL DEFAULT 0,
    total INTEGER NOT NULL DEFAULT 0,
    last_sync INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS messages(
    id TEXT PRIMARY KEY,
    folder_id TEXT NOT NULL,
    changekey TEXT NOT NULL DEFAULT '',
    subject TEXT NOT NULL DEFAULT '',
    sender_name TEXT NOT NULL DEFAULT '',
    sender_email TEXT NOT NULL DEFAULT '',
    to_json TEXT NOT NULL DEFAULT '[]',
    cc_json TEXT NOT NULL DEFAULT '[]',
    received INTEGER NOT NULL,
    is_read INTEGER NOT NULL,
    flagged INTEGER NOT NULL,
    has_attachments INTEGER NOT NULL,
    importance TEXT NOT NULL DEFAULT 'normal',
    preview TEXT NOT NULL DEFAULT '',
    body_html TEXT,
    size INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS idx_messages_folder_date ON messages(folder_id, received DESC);
CREATE INDEX IF NOT EXISTS idx_messages_date ON messages(received);
CREATE INDEX IF NOT EXISTS idx_messages_sender ON messages(sender_email);
CREATE TABLE IF NOT EXISTS attachments(
    message_id TEXT NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
    id TEXT NOT NULL,
    name TEXT NOT NULL,
    content_type TEXT NOT NULL DEFAULT '',
    size INTEGER NOT NULL DEFAULT 0,
    is_inline INTEGER NOT NULL DEFAULT 0,
    content_id TEXT,
    PRIMARY KEY(message_id, id)
);
CREATE TABLE IF NOT EXISTS inline_parts(
    message_id TEXT NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
    content_id TEXT NOT NULL,
    content_type TEXT NOT NULL,
    data BLOB NOT NULL,
    PRIMARY KEY(message_id, content_id)
);
CREATE TABLE IF NOT EXISTS meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);

-- Calendario, contactos y tareas. El elemento completo se guarda como JSON.
CREATE TABLE IF NOT EXISTS pim_folders(
    id TEXT PRIMARY KEY,
    kind TEXT NOT NULL,
    name TEXT NOT NULL,
    is_default INTEGER NOT NULL DEFAULT 0,
    parent_id TEXT
);
CREATE TABLE IF NOT EXISTS events(
    id TEXT PRIMARY KEY,
    calendar_id TEXT NOT NULL,
    changekey TEXT NOT NULL DEFAULT '',
    start INTEGER NOT NULL,
    end INTEGER NOT NULL,
    subject TEXT NOT NULL DEFAULT '',
    has_details INTEGER NOT NULL DEFAULT 0,
    json TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_events_range ON events(calendar_id, start);
CREATE TABLE IF NOT EXISTS contacts(
    id TEXT PRIMARY KEY,
    folder_id TEXT NOT NULL,
    changekey TEXT NOT NULL DEFAULT '',
    display_name TEXT NOT NULL DEFAULT '',
    search TEXT NOT NULL DEFAULT '',
    json TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_contacts_folder ON contacts(folder_id, display_name);
CREATE TABLE IF NOT EXISTS tasks(
    id TEXT PRIMARY KEY,
    list_id TEXT NOT NULL,
    changekey TEXT NOT NULL DEFAULT '',
    json TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_tasks_list ON tasks(list_id);
"#;

/// Migraciones de cachés creadas por versiones anteriores (se ignoran si ya están aplicadas).
const MIGRATIONS: [&str; 3] = [
    "ALTER TABLE messages ADD COLUMN meeting INTEGER NOT NULL DEFAULT 0",
    // Respondido / reenviado (PR_LAST_VERB_EXECUTED y su hora)
    "ALTER TABLE messages ADD COLUMN verb INTEGER NOT NULL DEFAULT 0",
    "ALTER TABLE messages ADD COLUMN verb_time INTEGER NOT NULL DEFAULT 0",
];

pub struct Cache {
    conn: Mutex<Connection>,
}

pub struct LocalState {
    pub changekey: String,
    pub is_read: bool,
    pub flagged: bool,
    pub verb: i64,
}

fn summary_from_row(r: &rusqlite::Row) -> rusqlite::Result<MessageSummary> {
    Ok(MessageSummary {
        id: r.get(0)?,
        folder_id: r.get(1)?,
        subject: r.get(2)?,
        sender: Address { name: r.get(3)?, email: r.get(4)? },
        received: r.get(5)?,
        is_read: r.get::<_, i64>(6)? != 0,
        flagged: r.get::<_, i64>(7)? != 0,
        has_attachments: r.get::<_, i64>(8)? != 0,
        importance: r.get(9)?,
        preview: r.get(10)?,
        online: false,
        size: r.get(11)?,
        to: r.get(12)?,
        verb: r.get(13)?,
    })
}

const SUMMARY_COLS: &str = "id, folder_id, subject, sender_name, sender_email, received, is_read, flagged, has_attachments, importance, preview, \
     size, COALESCE(NULLIF(json_extract(to_json,'$[0].name'),''), json_extract(to_json,'$[0].email'), ''), verb";

/// Asunto sin «RE:», «RV:», «FW:»…, en minúsculas: para ordenar y agrupar por asunto.
pub fn subject_key(s: &str) -> String {
    let mut t = s.trim();
    loop {
        let lower = t.to_lowercase();
        let cut = ["re:", "rv:", "fw:", "fwd:", "reenv:", "aw:", "wg:", "tr:", "res:", "enc:"]
            .iter()
            .find(|p| lower.starts_with(*p))
            .map(|p| p.len());
        match cut {
            Some(n) => t = t[n..].trim_start(),
            None => return lower,
        }
    }
}

/// ORDER BY de la lista. dir desc: lo más reciente, lo más grande, lo importante, Z→A…
fn order_sql(sort: &str, dir: &str) -> String {
    let d = if dir.eq_ignore_ascii_case("asc") { "ASC" } else { "DESC" };
    let key = match sort {
        "from" => format!("COALESCE(NULLIF(sender_name,''), sender_email) COLLATE NOCASE {d}"),
        "to" => format!("COALESCE(NULLIF(json_extract(to_json,'$[0].name'),''), json_extract(to_json,'$[0].email'), '') COLLATE NOCASE {d}"),
        "subject" => format!("subject_key(subject) {d}"),
        "size" => format!("size {d}"),
        "importance" => format!("CASE importance WHEN 'high' THEN 2 WHEN 'low' THEN 0 ELSE 1 END {d}"),
        "flagged" => format!("flagged {d}"),
        "attachments" => format!("has_attachments {d}"),
        "unread" => format!("(is_read=0) {d}"),
        _ => return format!("received {d}"),
    };
    format!("{key}, received DESC")
}

impl Cache {
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)?;
        conn.create_scalar_function("subject_key", 1, rusqlite::functions::FunctionFlags::SQLITE_UTF8 | rusqlite::functions::FunctionFlags::SQLITE_DETERMINISTIC, |ctx| {
            Ok(subject_key(&ctx.get::<String>(0).unwrap_or_default()))
        })?;
        conn.execute_batch(SCHEMA)?;
        for m in MIGRATIONS {
            let _ = conn.execute_batch(m); // «duplicate column» si ya existe
        }
        Ok(Self { conn: Mutex::new(conn) })
    }

    pub(crate) fn c(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    // ------------------------------------------------------------------ carpetas
    /// Sustituye el árbol de carpetas. Devuelve los ids de mensajes eliminados por desaparecer su carpeta.
    pub fn replace_folders(&self, folders: &[Folder]) -> Result<Vec<String>> {
        let mut c = self.c();
        let tx = c.transaction()?;
        let ids: Vec<String> = folders.iter().map(|f| f.id.clone()).collect();
        let existing: Vec<String> = {
            let mut st = tx.prepare("SELECT id FROM folders")?;
            let v = st.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<Vec<String>>>()?;
            v
        };
        let mut removed_msgs = vec![];
        for old in existing.iter().filter(|e| !ids.contains(e)) {
            {
                let mut st = tx.prepare("SELECT id FROM messages WHERE folder_id=?1")?;
                let v = st.query_map([old], |r| r.get::<_, String>(0))?;
                for id in v {
                    removed_msgs.push(id?);
                }
            }
            tx.execute("DELETE FROM messages WHERE folder_id=?1", [old])?;
            tx.execute("DELETE FROM folders WHERE id=?1", [old])?;
        }
        for f in folders {
            tx.execute(
                "INSERT INTO folders(id,parent_id,name,kind,unread,total) VALUES(?1,?2,?3,?4,?5,?6)
                 ON CONFLICT(id) DO UPDATE SET parent_id=excluded.parent_id, name=excluded.name,
                 kind=excluded.kind, unread=excluded.unread, total=excluded.total",
                params![f.id, f.parent_id, f.name, f.kind, f.unread, f.total],
            )?;
        }
        tx.commit()?;
        Ok(removed_msgs)
    }

    pub fn folders(&self) -> Result<Vec<Folder>> {
        let c = self.c();
        let mut st = c.prepare("SELECT id,parent_id,name,kind,unread,total FROM folders")?;
        let v = st
            .query_map([], |r| {
                Ok(Folder {
                    id: r.get(0)?,
                    parent_id: r.get(1)?,
                    name: r.get(2)?,
                    kind: r.get(3)?,
                    unread: r.get(4)?,
                    total: r.get(5)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(v)
    }

    pub fn folder_kind(&self, id: &str) -> Option<String> {
        self.c().query_row("SELECT kind FROM folders WHERE id=?1", [id], |r| r.get(0)).optional().ok().flatten()
    }

    pub fn folder_last_sync(&self, id: &str) -> i64 {
        self.c()
            .query_row("SELECT last_sync FROM folders WHERE id=?1", [id], |r| r.get(0))
            .unwrap_or(0)
    }

    pub fn set_folder_synced(&self, id: &str, ts: i64) -> Result<()> {
        self.c().execute("UPDATE folders SET last_sync=?2 WHERE id=?1", params![id, ts])?;
        Ok(())
    }

    // ------------------------------------------------------------------ mensajes
    /// Estado de los mensajes de una carpeta (since: solo los recibidos desde entonces).
    pub fn local_states(&self, folder_id: &str, since: Option<i64>) -> Result<HashMap<String, LocalState>> {
        let c = self.c();
        let mut st = c.prepare("SELECT id, changekey, is_read, flagged, verb FROM messages WHERE folder_id=?1 AND received>=?2")?;
        let rows = st.query_map(params![folder_id, since.unwrap_or(i64::MIN)], |r| {
            Ok((
                r.get::<_, String>(0)?,
                LocalState {
                    changekey: r.get(1)?,
                    is_read: r.get::<_, i64>(2)? != 0,
                    flagged: r.get::<_, i64>(3)? != 0,
                    verb: r.get(4)?,
                },
            ))
        })?;
        let mut map = HashMap::new();
        for row in rows {
            let (k, v) = row?;
            map.insert(k, v);
        }
        Ok(map)
    }

    pub fn insert_messages(&self, msgs: &[(FullMessage, String)]) -> Result<()> {
        let mut c = self.c();
        let tx = c.transaction()?;
        for (m, preview) in msgs {
            tx.execute("DELETE FROM messages WHERE id=?1", [&m.id])?;
            tx.execute(
                "INSERT INTO messages(id,folder_id,changekey,subject,sender_name,sender_email,to_json,cc_json,
                 received,is_read,flagged,has_attachments,importance,preview,body_html,size,meeting,verb,verb_time)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19)",
                params![
                    m.id,
                    m.folder_id,
                    m.changekey,
                    m.subject,
                    m.sender.name,
                    m.sender.email,
                    serde_json::to_string(&m.to)?,
                    serde_json::to_string(&m.cc)?,
                    m.received,
                    m.is_read as i64,
                    m.flagged as i64,
                    m.has_attachments as i64,
                    m.importance,
                    preview,
                    m.body_html,
                    m.size,
                    m.meeting as i64,
                    m.verb,
                    m.verb_time
                ],
            )?;
            for a in &m.attachments {
                tx.execute(
                    "INSERT OR REPLACE INTO attachments(message_id,id,name,content_type,size,is_inline,content_id)
                     VALUES(?1,?2,?3,?4,?5,?6,?7)",
                    params![m.id, a.id, a.name, a.content_type, a.size, a.is_inline as i64, a.content_id],
                )?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn update_states(&self, changes: &[&ItemState]) -> Result<()> {
        let mut c = self.c();
        let tx = c.transaction()?;
        for s in changes {
            tx.execute(
                // Respondido / reenviado no se pierde: si el servidor no lo informa (0), se conserva el que había
                "UPDATE messages SET changekey=?2, is_read=?3, flagged=?4, verb=CASE WHEN ?5=0 THEN verb ELSE ?5 END, verb_time=CASE WHEN ?5=0 THEN verb_time ELSE ?6 END WHERE id=?1",
                params![s.id, s.changekey, s.is_read as i64, s.flagged as i64, s.verb, s.verb_time],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn delete_messages(&self, ids: &[String]) -> Result<()> {
        let mut c = self.c();
        let tx = c.transaction()?;
        for id in ids {
            tx.execute("DELETE FROM messages WHERE id=?1", [id])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Elimina de la caché los mensajes recibidos antes de `cutoff`. Devuelve sus ids.
    pub fn purge_older_than(&self, cutoff: i64) -> Result<Vec<String>> {
        let ids: Vec<String> = {
            let c = self.c();
            let mut st = c.prepare("SELECT id FROM messages WHERE received < ?1")?;
            let v = st.query_map([cutoff], |r| r.get(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
            v
        };
        self.delete_messages(&ids)?;
        Ok(ids)
    }

    pub fn clear_messages(&self) -> Result<()> {
        self.c().execute_batch("DELETE FROM messages; UPDATE folders SET last_sync=0;")?;
        Ok(())
    }

    fn filter_sql(filter: &str) -> &'static str {
        match filter {
            "unread" => " AND is_read=0",
            "flagged" => " AND flagged=1",
            "attachments" => " AND has_attachments=1",
            _ => "",
        }
    }

    pub fn list(&self, folder_id: &str, filter: &str, sort: &str, dir: &str, offset: i64, limit: i64) -> Result<Vec<MessageSummary>> {
        let c = self.c();
        let sql = format!(
            "SELECT {SUMMARY_COLS} FROM messages WHERE folder_id=?1{} ORDER BY {} LIMIT ?2 OFFSET ?3",
            Self::filter_sql(filter),
            order_sql(sort, dir)
        );
        let mut st = c.prepare(&sql)?;
        let v = st
            .query_map(params![folder_id, limit, offset], summary_from_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(v)
    }

    pub fn count(&self, folder_id: &str, filter: &str) -> Result<i64> {
        let c = self.c();
        let sql = format!("SELECT COUNT(*) FROM messages WHERE folder_id=?1{}", Self::filter_sql(filter));
        Ok(c.query_row(&sql, [folder_id], |r| r.get(0))?)
    }

    pub fn summaries(&self, ids: &[String]) -> Result<Vec<MessageSummary>> {
        if ids.is_empty() {
            return Ok(vec![]);
        }
        let c = self.c();
        let mut out = vec![];
        for chunk in ids.chunks(500) {
            let ph = vec!["?"; chunk.len()].join(",");
            let sql = format!("SELECT {SUMMARY_COLS} FROM messages WHERE id IN ({ph})");
            let mut st = c.prepare(&sql)?;
            let v = st
                .query_map(params_from_iter(chunk.iter()), summary_from_row)?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            out.extend(v);
        }
        Ok(out)
    }

    pub fn get(&self, id: &str) -> Result<Option<FullMessage>> {
        let c = self.c();
        let m = c
            .query_row(
                "SELECT id,folder_id,changekey,subject,sender_name,sender_email,to_json,cc_json,received,
                 is_read,flagged,has_attachments,importance,COALESCE(body_html,''),size,meeting,verb,verb_time FROM messages WHERE id=?1",
                [id],
                |r| {
                    Ok(FullMessage {
                        id: r.get(0)?,
                        folder_id: r.get(1)?,
                        changekey: r.get(2)?,
                        subject: r.get(3)?,
                        sender: Address { name: r.get(4)?, email: r.get(5)? },
                        to: serde_json::from_str(&r.get::<_, String>(6)?).unwrap_or_default(),
                        cc: serde_json::from_str(&r.get::<_, String>(7)?).unwrap_or_default(),
                        received: r.get(8)?,
                        is_read: r.get::<_, i64>(9)? != 0,
                        flagged: r.get::<_, i64>(10)? != 0,
                        has_attachments: r.get::<_, i64>(11)? != 0,
                        importance: r.get(12)?,
                        body_html: r.get(13)?,
                        size: r.get(14)?,
                        attachments: vec![],
                        meeting: r.get::<_, i64>(15)? != 0,
                        verb: r.get(16)?,
                        verb_time: r.get(17)?,
                    })
                },
            )
            .optional()?;
        let Some(mut m) = m else { return Ok(None) };
        let mut st = c.prepare(
            "SELECT id,name,content_type,size,is_inline,content_id FROM attachments WHERE message_id=?1",
        )?;
        m.attachments = st
            .query_map([id], |r| {
                Ok(AttachmentInfo {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    content_type: r.get(2)?,
                    size: r.get(3)?,
                    is_inline: r.get::<_, i64>(4)? != 0,
                    content_id: r.get(5)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(Some(m))
    }

    pub fn exists(&self, id: &str) -> bool {
        self.c()
            .query_row("SELECT 1 FROM messages WHERE id=?1", [id], |_| Ok(()))
            .optional()
            .ok()
            .flatten()
            .is_some()
    }

    /// Cambia el estado de lectura. Devuelve (carpeta, delta de no leídos) por carpeta afectada.
    pub fn set_read(&self, ids: &[String], read: bool) -> Result<HashMap<String, i64>> {
        let mut c = self.c();
        let tx = c.transaction()?;
        let mut deltas: HashMap<String, i64> = HashMap::new();
        for id in ids {
            let row: Option<(String, i64)> = tx
                .query_row("SELECT folder_id, is_read FROM messages WHERE id=?1", [id], |r| {
                    Ok((r.get(0)?, r.get(1)?))
                })
                .optional()?;
            if let Some((folder, was)) = row {
                if (was != 0) != read {
                    tx.execute("UPDATE messages SET is_read=?2 WHERE id=?1", params![id, read as i64])?;
                    *deltas.entry(folder).or_default() += if read { -1 } else { 1 };
                }
            }
        }
        for (f, d) in &deltas {
            tx.execute("UPDATE folders SET unread = MAX(0, unread + ?2) WHERE id=?1", params![f, d])?;
        }
        tx.commit()?;
        Ok(deltas)
    }

    /// Marca un mensaje como respondido o reenviado (102, 103, 104) sin esperar a la sincronización.
    pub fn meta_get(&self, key: &str) -> Option<String> {
        self.c().query_row("SELECT value FROM meta WHERE key=?1", [key], |r| r.get(0)).optional().ok().flatten()
    }

    pub fn meta_set(&self, key: &str, value: &str) -> Result<()> {
        self.c().execute("INSERT OR REPLACE INTO meta(key,value) VALUES(?1,?2)", params![key, value])?;
        Ok(())
    }

    /// Mensajes de una carpeta sin respondido / reenviado conocido (los más recientes primero).
    pub fn unverbed_ids(&self, folder_id: &str, limit: i64) -> Result<Vec<String>> {
        let c = self.c();
        let mut st = c.prepare("SELECT id FROM messages WHERE folder_id=?1 AND verb=0 ORDER BY received DESC LIMIT ?2")?;
        let v = st.query_map(params![folder_id, limit], |r| r.get(0))?.collect::<rusqlite::Result<Vec<String>>>()?;
        Ok(v)
    }

    /// Mensajes y no leídos de una carpeta en la caché.
    pub fn local_counts(&self, folder_id: &str) -> (i64, i64) {
        self.c()
            .query_row("SELECT COUNT(*), COALESCE(SUM(is_read=0),0) FROM messages WHERE folder_id=?1", [folder_id], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap_or((0, 0))
    }

    /// Por carpeta, mensajes (y no leídos) anteriores a esa fecha: los que la ventana de caché va a quitar.
    pub fn counts_older_than(&self, cutoff: i64) -> HashMap<String, (i64, i64)> {
        let c = self.c();
        let Ok(mut st) = c.prepare("SELECT folder_id, COUNT(*), COALESCE(SUM(is_read=0),0) FROM messages WHERE received<?1 GROUP BY folder_id") else { return HashMap::new() };
        st.query_map([cutoff], |r| Ok((r.get::<_, String>(0)?, (r.get(1)?, r.get(2)?))))
            .map(|rows| rows.filter_map(|r| r.ok()).collect())
            .unwrap_or_default()
    }

    pub fn set_verb(&self, id: &str, verb: i64, when: i64) -> Result<Option<String>> {
        let c = self.c();
        c.execute("UPDATE messages SET verb=?2, verb_time=?3 WHERE id=?1", params![id, verb, when])?;
        Ok(c.query_row("SELECT folder_id FROM messages WHERE id=?1", [id], |r| r.get(0)).optional()?)
    }

    pub fn set_flag(&self, ids: &[String], flagged: bool) -> Result<()> {
        let mut c = self.c();
        let tx = c.transaction()?;
        for id in ids {
            tx.execute("UPDATE messages SET flagged=?2 WHERE id=?1", params![id, flagged as i64])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Quita mensajes de la caché ajustando contadores (eliminar/mover).
    pub fn remove_with_counts(&self, ids: &[String]) -> Result<()> {
        let mut c = self.c();
        let tx = c.transaction()?;
        for id in ids {
            let row: Option<(String, i64)> = tx
                .query_row("SELECT folder_id, is_read FROM messages WHERE id=?1", [id], |r| {
                    Ok((r.get(0)?, r.get(1)?))
                })
                .optional()?;
            if let Some((folder, read)) = row {
                tx.execute(
                    "UPDATE folders SET total = MAX(0,total-1), unread = MAX(0, unread - ?2) WHERE id=?1",
                    params![folder, if read == 0 { 1 } else { 0 }],
                )?;
                tx.execute("DELETE FROM messages WHERE id=?1", [id])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    // ------------------------------------------------------------------ imágenes incrustadas
    pub fn inline_parts(&self, msg_id: &str) -> Result<Vec<(String, String, Vec<u8>)>> {
        let c = self.c();
        let mut st = c.prepare("SELECT content_id, content_type, data FROM inline_parts WHERE message_id=?1")?;
        let v = st
            .query_map([msg_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(v)
    }

    pub fn put_inline_parts(&self, msg_id: &str, parts: &[(String, String, Vec<u8>)]) -> Result<()> {
        let mut c = self.c();
        let tx = c.transaction()?;
        for (cid, ct, data) in parts {
            tx.execute(
                "INSERT OR REPLACE INTO inline_parts(message_id,content_id,content_type,data) VALUES(?1,?2,?3,?4)",
                params![msg_id, cid, ct, data],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    // ------------------------------------------------------------------ búsqueda y vistas
    /// Búsqueda solo con filtros (sin texto): fechas, estado, adjuntos, importancia y carpeta.
    pub fn filter_search(&self, q: &SearchQuery, limit: i64) -> Result<Vec<MessageSummary>> {
        let mut sql = format!("SELECT {SUMMARY_COLS} FROM messages WHERE 1=1");
        let mut args: Vec<rusqlite::types::Value> = vec![];
        if let Some(f) = &q.folder {
            sql.push_str(" AND folder_id=?");
            args.push(f.clone().into());
        }
        if let Some(d) = q.date_from {
            sql.push_str(" AND received>=?");
            args.push(d.into());
        }
        if let Some(d) = q.date_to {
            sql.push_str(" AND received<?");
            args.push(d.into());
        }
        if q.unread {
            sql.push_str(" AND is_read=0");
        }
        if q.flagged {
            sql.push_str(" AND flagged=1");
        }
        if q.has_attachments {
            sql.push_str(" AND has_attachments=1");
        }
        if q.important {
            sql.push_str(" AND importance='high'");
        }
        sql.push_str(" ORDER BY received DESC LIMIT ?");
        args.push(limit.into());
        let c = self.c();
        let mut st = c.prepare(&sql)?;
        let v = st.query_map(params_from_iter(args), summary_from_row)?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(v)
    }

    /// Mensajes recibidos en un intervalo, de las carpetas que no son de los tipos excluidos.
    pub fn between(&self, from: i64, to: i64, exclude_kinds: &[&str]) -> Result<Vec<MessageSummary>> {
        // Sin JOIN ni alias: SUMMARY_COLS contiene expresiones (no solo nombres de columna)
        let ex = exclude_kinds.iter().map(|k| format!("'{}'", k.replace('\'', ""))).collect::<Vec<_>>().join(",");
        let sql = format!(
            "SELECT {SUMMARY_COLS} FROM messages
             WHERE received>=?1 AND received<?2 AND folder_id IN (SELECT id FROM folders WHERE kind NOT IN ({ex}))
             ORDER BY received DESC"
        );
        let c = self.c();
        let mut st = c.prepare(&sql)?;
        let v = st.query_map(params![from, to], summary_from_row)?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(v)
    }

    /// Lote de mensajes completos (con cuerpo y nombres de adjuntos) para reconstruir el índice.
    pub fn for_index(&self, offset: i64, limit: i64) -> Result<Vec<FullMessage>> {
        let c = self.c();
        let mut st = c.prepare(
            "SELECT id,folder_id,subject,sender_name,sender_email,to_json,cc_json,received,COALESCE(body_html,'')
             FROM messages ORDER BY rowid LIMIT ?1 OFFSET ?2",
        )?;
        let mut v = st
            .query_map(params![limit, offset], |r| {
                Ok(FullMessage {
                    id: r.get(0)?,
                    folder_id: r.get(1)?,
                    subject: r.get(2)?,
                    sender: Address { name: r.get(3)?, email: r.get(4)? },
                    to: serde_json::from_str(&r.get::<_, String>(5)?).unwrap_or_default(),
                    cc: serde_json::from_str(&r.get::<_, String>(6)?).unwrap_or_default(),
                    received: r.get(7)?,
                    body_html: r.get(8)?,
                    ..Default::default()
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut st = c.prepare("SELECT id, name FROM attachments WHERE message_id=?1 AND is_inline=0")?;
        for m in v.iter_mut() {
            m.attachments = st
                .query_map([&m.id], |r| Ok(AttachmentInfo { id: r.get(0)?, name: r.get(1)?, ..Default::default() }))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
        }
        Ok(v)
    }

    /// Mensajes de una carpeta con lo necesario para comprobar las condiciones de una regla.
    /// Si el cuerpo aún no se ha descargado se usa la vista previa.
    pub fn rule_rows(&self, folder: &str, offset: i64, limit: i64) -> Result<Vec<FullMessage>> {
        let c = self.c();
        let mut st = c.prepare(
            "SELECT id,subject,sender_name,sender_email,to_json,cc_json,received,has_attachments,COALESCE(body_html,preview)
             FROM messages WHERE folder_id=?1 ORDER BY rowid LIMIT ?2 OFFSET ?3",
        )?;
        let v = st
            .query_map(params![folder, limit, offset], |r| {
                Ok(FullMessage {
                    id: r.get(0)?,
                    folder_id: folder.to_string(),
                    subject: r.get(1)?,
                    sender: Address { name: r.get(2)?, email: r.get(3)? },
                    to: serde_json::from_str(&r.get::<_, String>(4)?).unwrap_or_default(),
                    cc: serde_json::from_str(&r.get::<_, String>(5)?).unwrap_or_default(),
                    received: r.get(6)?,
                    has_attachments: r.get(7)?,
                    body_html: r.get(8)?,
                    ..Default::default()
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(v)
    }

    /// Encabezados (sin cuerpo) de los mensajes de una carpeta: remitente, Para, CC, asunto y fecha.
    pub fn header_rows(&self, folder: &str, offset: i64, limit: i64) -> Result<Vec<FullMessage>> {
        let c = self.c();
        let mut st = c.prepare(
            "SELECT id,subject,sender_name,sender_email,to_json,cc_json,received
             FROM messages WHERE folder_id=?1 ORDER BY rowid LIMIT ?2 OFFSET ?3",
        )?;
        let v = st
            .query_map(params![folder, limit, offset], |r| {
                Ok(FullMessage {
                    id: r.get(0)?,
                    folder_id: folder.to_string(),
                    subject: r.get(1)?,
                    sender: Address { name: r.get(2)?, email: r.get(3)? },
                    to: serde_json::from_str(&r.get::<_, String>(4)?).unwrap_or_default(),
                    cc: serde_json::from_str(&r.get::<_, String>(5)?).unwrap_or_default(),
                    received: r.get(6)?,
                    ..Default::default()
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(v)
    }

    /// Remitente, destinatarios y fecha de un lote de mensajes (para la libreta de direcciones).
    pub fn address_rows(&self, offset: i64, limit: i64) -> Result<Vec<(Address, Vec<Address>, i64)>> {
        let c = self.c();
        let mut st = c.prepare(
            "SELECT sender_name, sender_email, to_json, cc_json, received FROM messages ORDER BY rowid LIMIT ?1 OFFSET ?2",
        )?;
        let v = st
            .query_map(params![limit, offset], |r| {
                let mut to: Vec<Address> = serde_json::from_str(&r.get::<_, String>(2)?).unwrap_or_default();
                let cc: Vec<Address> = serde_json::from_str(&r.get::<_, String>(3)?).unwrap_or_default();
                to.extend(cc);
                Ok((Address { name: r.get(0)?, email: r.get(1)? }, to, r.get(4)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(v)
    }

    // ------------------------------------------------------------------ varios

    pub fn stats(&self) -> (i64, i64) {
        let c = self.c();
        let n = c.query_row("SELECT COUNT(*) FROM messages", [], |r| r.get(0)).unwrap_or(0);
        let oldest = c.query_row("SELECT COALESCE(MIN(received),0) FROM messages", [], |r| r.get(0)).unwrap_or(0);
        (n, oldest)
    }

    pub fn vacuum(&self) {
        let _ = self.c().execute_batch("PRAGMA wal_checkpoint(TRUNCATE); VACUUM;");
    }
}
