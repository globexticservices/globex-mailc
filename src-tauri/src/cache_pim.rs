//! Caché SQLite de calendario, contactos y tareas (mismo archivo cache.sqlite de la cuenta).
use std::collections::HashMap;

use anyhow::Result;
use rusqlite::{params, params_from_iter, OptionalExtension};

use crate::cache::Cache;
use crate::models::{CalEvent, Contact, PimFolder, TaskItem};

fn from_json<T: serde::de::DeserializeOwned + Default>(s: String) -> T {
    serde_json::from_str(&s).unwrap_or_default()
}

/// Texto en minúsculas y sin acentos para búsquedas con LIKE.
pub fn fold(s: &str) -> String {
    s.chars()
        .flat_map(|c| c.to_lowercase())
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            c => c,
        })
        .collect()
}

fn like(q: &str) -> String {
    format!("%{}%", fold(q.trim()).replace(['%', '_'], ""))
}

impl Cache {
    // ------------------------------------------------------------------ carpetas
    /// Sustituye las carpetas de calendario/contactos/tareas y elimina el contenido de las que ya no existen.
    pub fn replace_pim_folders(&self, folders: &[PimFolder]) -> Result<()> {
        let mut c = self.c();
        let tx = c.transaction()?;
        let existing: Vec<(String, String)> = {
            let mut st = tx.prepare("SELECT id, kind FROM pim_folders")?;
            let v = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
            v
        };
        for (id, kind) in existing.iter().filter(|(id, _)| !folders.iter().any(|f| &f.id == id)) {
            let sql = match kind.as_str() {
                "calendar" => "DELETE FROM events WHERE calendar_id=?1",
                "contacts" => "DELETE FROM contacts WHERE folder_id=?1",
                _ => "DELETE FROM tasks WHERE list_id=?1",
            };
            tx.execute(sql, [id])?;
            tx.execute("DELETE FROM pim_folders WHERE id=?1", [id])?;
        }
        for f in folders {
            tx.execute(
                "INSERT INTO pim_folders(id,kind,name,is_default,parent_id) VALUES(?1,?2,?3,?4,?5)
                 ON CONFLICT(id) DO UPDATE SET kind=excluded.kind, name=excluded.name,
                 is_default=excluded.is_default, parent_id=excluded.parent_id",
                params![f.id, f.kind, f.name, f.is_default as i64, f.parent_id],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn pim_folders(&self) -> Result<Vec<PimFolder>> {
        let c = self.c();
        let mut st = c.prepare("SELECT id,kind,name,is_default,parent_id FROM pim_folders ORDER BY is_default DESC, name")?;
        let v = st
            .query_map([], |r| {
                Ok(PimFolder {
                    id: r.get(0)?,
                    kind: r.get(1)?,
                    name: r.get(2)?,
                    is_default: r.get::<_, i64>(3)? != 0,
                    parent_id: r.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(v)
    }

    pub fn clear_pim(&self) -> Result<()> {
        self.c().execute_batch("DELETE FROM events; DELETE FROM contacts; DELETE FROM tasks; DELETE FROM pim_folders;")?;
        Ok(())
    }

    // ------------------------------------------------------------------ calendario
    /// Sustituye los eventos de un calendario que se solapan con [from, to).
    /// Conserva los detalles (cuerpo y asistentes) ya descargados si el evento no ha cambiado.
    pub fn replace_events(&self, calendar: &str, from: i64, to: i64, events: &[CalEvent]) -> Result<()> {
        let mut c = self.c();
        let tx = c.transaction()?;
        let old: HashMap<String, (String, String)> = {
            let mut st = tx.prepare(
                "SELECT id, changekey, json FROM events WHERE calendar_id=?1 AND has_details=1 AND start < ?3 AND end > ?2",
            )?;
            let v = st
                .query_map(params![calendar, from, to], |r| Ok((r.get::<_, String>(0)?, (r.get(1)?, r.get(2)?))))?
                .collect::<rusqlite::Result<HashMap<_, _>>>()?;
            v
        };
        tx.execute("DELETE FROM events WHERE calendar_id=?1 AND start < ?3 AND end > ?2", params![calendar, from, to])?;
        for ev in events {
            let mut ev = ev.clone();
            ev.calendar_id = calendar.to_string();
            if !ev.has_details {
                if let Some((ck, json)) = old.get(&ev.id) {
                    if *ck == ev.changekey {
                        let prev: CalEvent = from_json(json.clone());
                        ev.attendees = prev.attendees;
                        ev.body_html = prev.body_html;
                        ev.online_url = prev.online_url;
                        ev.has_details = true;
                    }
                }
            }
            Self::insert_event(&tx, &ev)?;
        }
        tx.commit()?;
        Ok(())
    }

    fn insert_event(c: &rusqlite::Connection, ev: &CalEvent) -> Result<()> {
        c.execute(
            "INSERT OR REPLACE INTO events(id,calendar_id,changekey,start,end,subject,has_details,json)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
            params![
                ev.id,
                ev.calendar_id,
                ev.changekey,
                ev.start,
                ev.end.max(ev.start),
                fold(&format!("{} {}", ev.subject, ev.location)),
                ev.has_details as i64,
                serde_json::to_string(ev)?
            ],
        )?;
        Ok(())
    }

    /// Elimina los eventos que quedan fuera del intervalo en caché.
    pub fn purge_events_outside(&self, from: i64, to: i64) -> Result<()> {
        self.c().execute("DELETE FROM events WHERE end <= ?1 OR start >= ?2", params![from, to])?;
        Ok(())
    }

    pub fn put_event(&self, ev: &CalEvent) -> Result<()> {
        Self::insert_event(&self.c(), ev)
    }

    /// Eventos de los calendarios indicados que se solapan con [from, to).
    pub fn events(&self, calendars: &[String], from: i64, to: i64) -> Result<Vec<CalEvent>> {
        if calendars.is_empty() {
            return Ok(vec![]);
        }
        let c = self.c();
        let ph = vec!["?"; calendars.len()].join(",");
        let sql = format!(
            "SELECT json FROM events WHERE calendar_id IN ({ph}) AND start < ? AND (end > ? OR (end = start AND start >= ?)) ORDER BY start"
        );
        let mut args: Vec<rusqlite::types::Value> = calendars.iter().map(|s| s.clone().into()).collect();
        args.push(to.into());
        args.push(from.into());
        args.push(from.into());
        let mut st = c.prepare(&sql)?;
        let v = st
            .query_map(params_from_iter(args), |r| r.get::<_, String>(0))?
            .map(|r| r.map(from_json))
            .collect::<rusqlite::Result<Vec<CalEvent>>>()?;
        Ok(v)
    }

    pub fn event(&self, id: &str) -> Result<Option<CalEvent>> {
        Ok(self
            .c()
            .query_row("SELECT json FROM events WHERE id=?1", [id], |r| r.get::<_, String>(0))
            .optional()?
            .map(from_json))
    }

    pub fn delete_event(&self, id: &str) -> Result<()> {
        self.c().execute("DELETE FROM events WHERE id=?1", [id])?;
        Ok(())
    }

    pub fn search_events(&self, q: &str, limit: i64) -> Result<Vec<CalEvent>> {
        let c = self.c();
        let mut st = c.prepare("SELECT json FROM events WHERE subject LIKE ?1 ORDER BY start DESC LIMIT ?2")?;
        let v = st
            .query_map(params![like(q), limit], |r| r.get::<_, String>(0))?
            .map(|r| r.map(from_json))
            .collect::<rusqlite::Result<Vec<CalEvent>>>()?;
        Ok(v)
    }

    // ------------------------------------------------------------------ contactos
    pub fn contact_states(&self, folder: &str) -> Result<HashMap<String, String>> {
        let c = self.c();
        let mut st = c.prepare("SELECT id, changekey FROM contacts WHERE folder_id=?1")?;
        let v = st.query_map([folder], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<HashMap<_, _>>>()?;
        Ok(v)
    }

    pub fn put_contacts(&self, list: &[Contact]) -> Result<()> {
        let mut c = self.c();
        let tx = c.transaction()?;
        for ct in list {
            let search = fold(&format!(
                "{} {} {} {} {} {} {}",
                ct.best_name(),
                ct.given_name,
                ct.surname,
                ct.company,
                ct.emails.join(" "),
                ct.mobile_phone,
                ct.business_phone
            ));
            tx.execute(
                "INSERT OR REPLACE INTO contacts(id,folder_id,changekey,display_name,search,json) VALUES(?1,?2,?3,?4,?5,?6)",
                params![ct.id, ct.folder_id, ct.changekey, ct.best_name(), search, serde_json::to_string(ct)?],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn delete_contacts(&self, ids: &[String]) -> Result<()> {
        let mut c = self.c();
        let tx = c.transaction()?;
        for id in ids {
            tx.execute("DELETE FROM contacts WHERE id=?1", [id])?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn contacts(&self, folder: &str, query: &str) -> Result<Vec<Contact>> {
        let c = self.c();
        let mut st = c.prepare(
            "SELECT json FROM contacts WHERE folder_id=?1 AND search LIKE ?2 ORDER BY display_name COLLATE NOCASE",
        )?;
        let v = st
            .query_map(params![folder, like(query)], |r| r.get::<_, String>(0))?
            .map(|r| r.map(from_json))
            .collect::<rusqlite::Result<Vec<Contact>>>()?;
        Ok(v)
    }

    /// Direcciones de contactos para autocompletar ("Nombre <correo>").
    pub fn contact_addresses(&self, prefix: &str, limit: i64) -> Result<Vec<String>> {
        let c = self.c();
        let mut st = c.prepare("SELECT json FROM contacts WHERE search LIKE ?1 ORDER BY display_name COLLATE NOCASE LIMIT ?2")?;
        let p = fold(prefix.trim());
        let mut out = vec![];
        for row in st.query_map(params![like(prefix), limit], |r| r.get::<_, String>(0))? {
            let ct: Contact = from_json(row?);
            let name = ct.best_name();
            for e in &ct.emails {
                if fold(&name).contains(&p) || fold(e).contains(&p) {
                    out.push(if name.is_empty() || name == *e { e.clone() } else { format!("{name} <{e}>") });
                }
            }
        }
        Ok(out)
    }

    /// Todas las direcciones de los contactos, en minúsculas.
    pub fn all_contact_emails(&self) -> Result<std::collections::HashSet<String>> {
        let c = self.c();
        let mut st = c.prepare("SELECT json FROM contacts")?;
        let mut out = std::collections::HashSet::new();
        for row in st.query_map([], |r| r.get::<_, String>(0))? {
            let ct: Contact = from_json(row?);
            out.extend(ct.emails.iter().map(|e| e.trim().to_lowercase()));
        }
        Ok(out)
    }

    // ------------------------------------------------------------------ tareas
    pub fn task_states(&self, list: &str) -> Result<HashMap<String, String>> {
        let c = self.c();
        let mut st = c.prepare("SELECT id, changekey FROM tasks WHERE list_id=?1")?;
        let v = st.query_map([list], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<HashMap<_, _>>>()?;
        Ok(v)
    }

    pub fn put_tasks(&self, list: &[TaskItem]) -> Result<()> {
        let mut c = self.c();
        let tx = c.transaction()?;
        for t in list {
            tx.execute(
                "INSERT OR REPLACE INTO tasks(id,list_id,changekey,json) VALUES(?1,?2,?3,?4)",
                params![t.id, t.list_id, t.changekey, serde_json::to_string(t)?],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn delete_tasks(&self, ids: &[String]) -> Result<()> {
        let mut c = self.c();
        let tx = c.transaction()?;
        for id in ids {
            tx.execute("DELETE FROM tasks WHERE id=?1", [id])?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn tasks(&self, list: &str) -> Result<Vec<TaskItem>> {
        let c = self.c();
        let mut st = c.prepare("SELECT json FROM tasks WHERE list_id=?1")?;
        let v = st
            .query_map([list], |r| r.get::<_, String>(0))?
            .map(|r| r.map(from_json))
            .collect::<rusqlite::Result<Vec<TaskItem>>>()?;
        Ok(v)
    }

    pub fn pim_stats(&self) -> (i64, i64, i64) {
        let c = self.c();
        let n = |t: &str| c.query_row(&format!("SELECT COUNT(*) FROM {t}"), [], |r| r.get(0)).unwrap_or(0);
        (n("events"), n("contacts"), n("tasks"))
    }
}
