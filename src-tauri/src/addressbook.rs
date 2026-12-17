//! Libreta de direcciones automática (como la caché de autocompletado de Outlook).
//!
//! Archivo SQLite propio (`addresses.sqlite`), común a todas las cuentas e independiente de la caché de correo:
//! no se vacía al reconstruir la caché ni al reducir el periodo sin conexión. Guarda todas las direcciones vistas
//! en el correo enviado (destinatarios) y recibido (remitentes y destinatarios), con cuántas veces se han usado y
//! cuándo, para ordenar las sugerencias.
use std::path::Path;
use std::sync::Mutex;

use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension};

use crate::cache_pim::fold;
use crate::models::{Address, Suggestion};

const SCHEMA: &str = r#"
PRAGMA journal_mode = WAL;
PRAGMA synchronous = NORMAL;
CREATE TABLE IF NOT EXISTS addresses(
    email TEXT PRIMARY KEY,
    name TEXT NOT NULL DEFAULT '',
    search TEXT NOT NULL DEFAULT '',
    sent INTEGER NOT NULL DEFAULT 0,
    received INTEGER NOT NULL DEFAULT 0,
    last INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS harvest(key TEXT PRIMARY KEY, done INTEGER NOT NULL);
"#;

pub struct AddressBook {
    conn: Mutex<Connection>,
}

/// Uso de una dirección: en un correo enviado por el usuario o recibido.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Usage {
    Sent,
    Received,
}

/// Texto de búsqueda: palabras del nombre y de la dirección, sin acentos, cada una precedida de un espacio
/// para buscar por el comienzo de cualquier palabra («per» encuentra «Juan Pérez» y «juan.perez@…»).
fn search_text(name: &str, email: &str) -> String {
    let e = email.to_lowercase();
    let words = e.replace(['.', '@', '_', '-', '+'], " ");
    format!(" {} {} {} ", fold(name), e, words)
}

/// Normaliza una dirección; None si no es una dirección SMTP válida (X.500, vacía…).
fn clean(a: &Address) -> Option<(String, String)> {
    let email = a.email.trim().trim_matches(['<', '>', '\'', '"']).to_lowercase();
    if email.starts_with('/') || !email.contains('@') || email.contains(' ') || email.len() > 254 {
        return None;
    }
    let mut name = a.name.trim().trim_matches(['\'', '"']).trim().to_string();
    if name.eq_ignore_ascii_case(&email) || name.contains('@') {
        name.clear();
    }
    Some((email, name))
}

impl AddressBook {
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)?;
        conn.execute_batch(SCHEMA)?;
        Ok(Self { conn: Mutex::new(conn) })
    }

    fn c(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Registra direcciones usadas en un mensaje de fecha `ts`.
    pub fn record(&self, items: &[(Address, Usage, i64)]) -> Result<()> {
        if items.is_empty() {
            return Ok(());
        }
        let mut c = self.c();
        let tx = c.transaction()?;
        {
            let mut st = tx.prepare(
                "INSERT INTO addresses(email,name,search,sent,received,last) VALUES(?1,?2,?3,?4,?5,?6)
                 ON CONFLICT(email) DO UPDATE SET
                   name = CASE WHEN excluded.name<>'' AND (addresses.name='' OR excluded.last>=addresses.last)
                               THEN excluded.name ELSE addresses.name END,
                   search = CASE WHEN excluded.name<>'' AND (addresses.name='' OR excluded.last>=addresses.last)
                                 THEN excluded.search ELSE addresses.search END,
                   sent = addresses.sent + excluded.sent,
                   received = addresses.received + excluded.received,
                   last = MAX(addresses.last, excluded.last)",
            )?;
            for (a, usage, ts) in items {
                let Some((email, name)) = clean(a) else { continue };
                let (s, r) = if *usage == Usage::Sent { (1, 0) } else { (0, 1) };
                st.execute(params![email, name, search_text(&name, &email), s, r, ts])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Sugerencias por el comienzo de cualquier palabra del nombre o de la dirección. Primero las direcciones a las
    /// que el usuario ha escrito, después las más frecuentes y recientes.
    pub fn suggest(&self, prefix: &str, limit: i64) -> Result<Vec<Suggestion>> {
        let p = fold(prefix.trim()).replace(['%', '_'], "");
        if p.is_empty() {
            return Ok(vec![]);
        }
        let now = chrono::Utc::now().timestamp();
        let c = self.c();
        let mut st = c.prepare(
            "SELECT name, email FROM addresses WHERE search LIKE ?1
             ORDER BY (sent * 5 + received + CASE WHEN last > ?2 THEN 25 ELSE 0 END) DESC, last DESC LIMIT ?3",
        )?;
        let v = st
            .query_map(params![format!("% {p}%"), now - 90 * 86_400, limit], |r| {
                Ok(Suggestion { name: r.get(0)?, email: r.get(1)?, source: "recent".into() })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(v)
    }

    /// Direcciones a las que se ha escrito alguna vez (destinatarios del correo enviado).
    pub fn sent_addresses(&self) -> Result<std::collections::HashSet<String>> {
        let c = self.c();
        let mut st = c.prepare("SELECT email FROM addresses WHERE sent > 0")?;
        let v = st.query_map([], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<_>>()?;
        Ok(v)
    }

    pub fn count(&self) -> i64 {
        self.c().query_row("SELECT COUNT(*) FROM addresses", [], |r| r.get(0)).unwrap_or(0)
    }

    pub fn is_done(&self, key: &str) -> bool {
        self.c()
            .query_row("SELECT done FROM harvest WHERE key=?1", [key], |r| r.get::<_, i64>(0))
            .optional()
            .ok()
            .flatten()
            .is_some()
    }

    pub fn set_done(&self, key: &str) {
        let _ = self.c().execute(
            "INSERT OR REPLACE INTO harvest(key, done) VALUES(?1, ?2)",
            params![key, chrono::Utc::now().timestamp()],
        );
    }

    /// Olvida una dirección (p. ej. una sugerencia errónea).
    pub fn forget(&self, email: &str) -> Result<()> {
        self.c().execute("DELETE FROM addresses WHERE email=?1", [email.trim().to_lowercase()])?;
        Ok(())
    }
}

/// Usos de las direcciones de un mensaje. Si lo envió el propio usuario (`own`), sus destinatarios cuentan como
/// «enviados»; si no, el remitente y los demás destinatarios cuentan como «recibidos».
pub fn usages(sender: &Address, recipients: &[Address], ts: i64, own: &str) -> Vec<(Address, Usage, i64)> {
    let mine = !own.is_empty() && sender.email.eq_ignore_ascii_case(own);
    let mut out = vec![];
    if mine {
        out.extend(recipients.iter().filter(|a| !a.email.eq_ignore_ascii_case(own)).map(|a| (a.clone(), Usage::Sent, ts)));
    } else {
        out.push((sender.clone(), Usage::Received, ts));
        out.extend(recipients.iter().filter(|a| !a.email.eq_ignore_ascii_case(own)).map(|a| (a.clone(), Usage::Received, ts)));
    }
    out
}

/// Interpreta «Nombre <correo>» o «correo».
pub fn parse_address(s: &str) -> Address {
    let s = s.trim();
    match (s.rfind('<'), s.rfind('>')) {
        (Some(i), Some(j)) if j > i => Address {
            name: s[..i].trim().trim_matches('"').trim().to_string(),
            email: s[i + 1..j].trim().to_string(),
        },
        _ => Address { name: String::new(), email: s.to_string() },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(name: &str, email: &str) -> Address {
        Address { name: name.into(), email: email.into() }
    }

    #[test]
    fn record_and_suggest() {
        let dir = std::env::temp_dir().join(format!("mailc-ab-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        let book = AddressBook::open(&dir.join("addresses.sqlite")).unwrap();
        let me = "pedro@globex.es";
        // Correo recibido de Marta con copia a Luis, y correo enviado a Ángela
        book.record(&usages(&a("Marta Ruiz", "Marta.Ruiz@globex.es"), &[a("Pedro", me), a("", "luis@acme.com")], 100, me)).unwrap();
        book.record(&usages(&a("Pedro", me), &[a("Ángela Pérez", "angela.perez@cliente.com")], 200, me)).unwrap();
        book.record(&[(a("", "/o=ExchangeLabs/cn=x"), Usage::Received, 1), (a("x", "sin-arroba"), Usage::Received, 1)]).unwrap();
        assert_eq!(book.count(), 3, "sin la dirección propia ni las no SMTP");

        let names = |p: &str| book.suggest(p, 10).unwrap().into_iter().map(|s| s.email).collect::<Vec<_>>();
        assert_eq!(names("mar"), ["marta.ruiz@globex.es"]);
        assert_eq!(names("ruiz"), ["marta.ruiz@globex.es"], "apellido");
        assert_eq!(names("angela"), ["angela.perez@cliente.com"], "sin acento");
        assert_eq!(names("perez"), ["angela.perez@cliente.com"], "parte de la dirección");
        assert_eq!(names("acme"), ["luis@acme.com"], "dominio");
        assert_eq!(names("marta.ruiz@glo"), ["marta.ruiz@globex.es"], "dirección escrita");
        assert!(names("z").is_empty());
        // Los enviados van primero; el nombre se completa cuando aparece
        book.record(&[(a("Luis Gómez", "LUIS@acme.com"), Usage::Received, 300)]).unwrap();
        let s = book.suggest("l", 10).unwrap();
        assert_eq!(s[0].name, "Luis Gómez");
        assert_eq!(names("a")[0], "angela.perez@cliente.com", "enviado antes que recibido");

        assert!(!book.is_done("acc"));
        book.set_done("acc");
        assert!(book.is_done("acc"));
        assert_eq!(parse_address("\"Ruiz, Marta\" <marta@x.es>"), a("Ruiz, Marta", "marta@x.es"));
        assert_eq!(parse_address("marta@x.es"), a("", "marta@x.es"));
        drop(book);
        let _ = std::fs::remove_dir_all(dir);
    }
}
