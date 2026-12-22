//! Conectores de servidor: EWS (Exchange on-premise), Microsoft Graph (Exchange Online) y
//! cuentas de Internet IMAP o POP3 (con envío por SMTP).
pub mod ews;
pub mod google;
pub mod graph;
pub mod imap;
pub mod mailfmt;
pub mod net;
pub mod oauth;
pub mod pop3;
pub mod smtp;

tokio::task_local! {
    /// La tarea en curso es trabajo de fondo (sincronización, calendario, direcciones…).
    static BACKGROUND: bool;
}

/// Ejecuta  como trabajo de fondo: en EWS usa su propia conexión, para que lo que pide el
/// usuario (abrir un mensaje, enviar…) no espere detrás de una sincronización larga.
pub async fn in_background<F: std::future::Future>(f: F) -> F::Output {
    BACKGROUND.scope(true, f).await
}

/// ¿La tarea en curso es trabajo de fondo?
pub fn is_background() -> bool {
    BACKGROUND.try_with(|b| *b).unwrap_or(false)
}

use anyhow::{anyhow, Result};

/// Traduce errores de red a mensajes comprensibles.
pub fn net_err(e: reqwest::Error) -> anyhow::Error {
    let host = e.url().and_then(|u| u.host_str()).unwrap_or("el servidor").to_string();
    let detail = format!("{e:?}").to_lowercase();
    if e.is_timeout() {
        anyhow!("{host} no responde (tiempo de espera agotado). Trabajando sin conexión.")
    } else if detail.contains("certificate") || detail.contains("unknownissuer") || detail.contains("invalidcertificate") {
        anyhow!(
            "El certificado de {host} no es de confianza. Si el servidor usa un certificado autofirmado, \
             desactive «Verificar el certificado SSL» en la cuenta."
        )
    } else if e.is_connect() && (detail.contains("dns") || detail.contains("no such host") || detail.contains("11001") || detail.contains("failed to lookup")) {
        anyhow!("No se encuentra el servidor {host}. Compruebe el nombre, la VPN o la conexión de red. Trabajando sin conexión.")
    } else if e.is_connect() {
        anyhow!("No se puede conectar con {host}. Compruebe la VPN o la conexión de red. Trabajando sin conexión.")
    } else {
        anyhow!("Error de comunicación con {host}: {e}")
    }
}

use std::collections::HashMap;

use crate::models::{
    CalEvent, Contact, EventInput, FileData, Folder, FullMessage, ItemState, MailRule, MessageSummary, OutgoingMessage, PimFolder,
    TaskItem,
};

pub enum Backend {
    Ews(ews::EwsClient),
    Graph(graph::GraphClient),
    Imap(imap::ImapClient),
    Pop3(pop3::Pop3Client),
}

macro_rules! dispatch {
    ($self:ident, $c:ident => $e:expr) => {
        match $self {
            Backend::Ews($c) => $e,
            Backend::Graph($c) => $e,
            Backend::Imap($c) => $e,
            Backend::Pop3($c) => $e,
        }
    };
}

const NO_PIM: &str = "Las cuentas IMAP y POP3 no tienen calendario, contactos ni tareas en el servidor.";

/// IMAP y POP3 no tienen reglas, calendario, contactos ni tareas en el servidor.
macro_rules! internet_account {
    ($t:ty) => {
        impl $t {
            pub async fn get_rules(&self) -> Result<Vec<MailRule>> {
                Ok(vec![])
            }
            pub async fn pim_folders(&self) -> Result<Vec<PimFolder>> {
                Ok(vec![])
            }
            pub async fn calendar_view(&self, _c: &str, _from: i64, _to: i64) -> Result<Vec<CalEvent>> {
                Ok(vec![])
            }
            pub async fn get_event(&self, _id: &str) -> Result<CalEvent> {
                Err(anyhow!(NO_PIM))
            }
            pub async fn save_event(&self, _ev: &EventInput) -> Result<String> {
                Err(anyhow!(NO_PIM))
            }
            pub async fn free_busy(&self, _e: &[String], _from: i64, _to: i64) -> Result<Vec<crate::models::FreeBusy>> {
                Ok(vec![])
            }
            pub async fn list_contacts(&self, _f: &str, _k: &HashMap<String, String>) -> Result<(Vec<Contact>, Vec<String>)> {
                Ok((vec![], vec![]))
            }
            pub async fn save_contact(&self, _c: &Contact) -> Result<String> {
                Err(anyhow!(NO_PIM))
            }
            pub async fn list_tasks(&self, _l: &str, _k: &HashMap<String, String>) -> Result<(Vec<TaskItem>, Vec<String>)> {
                Ok((vec![], vec![]))
            }
            pub async fn save_task(&self, _t: &TaskItem) -> Result<String> {
                Err(anyhow!(NO_PIM))
            }
        }
    };
}
internet_account!(imap::ImapClient);
internet_account!(pop3::Pop3Client);

const NO_RULES: &str = "Las cuentas IMAP y POP3 no tienen reglas en el servidor.";

impl Backend {
    /// Conector EWS (las notificaciones en tiempo real solo existen en EWS).
    pub fn ews(&self) -> Option<&ews::EwsClient> {
        match self {
            Backend::Ews(c) => Some(c),
            _ => None,
        }
    }
    /// Cuenta de Internet (IMAP o POP3): sin reglas, calendario ni envío programado en el servidor.
    pub fn is_internet(&self) -> bool {
        matches!(self, Backend::Imap(_) | Backend::Pop3(_))
    }

    pub async fn connect(&self) -> Result<String> {
        dispatch!(self, c => c.connect().await)
    }
    pub async fn list_folders(&self) -> Result<Vec<Folder>> {
        dispatch!(self, c => c.list_folders().await)
    }
    pub async fn list_states(&self, folder: &str, since: Option<i64>) -> Result<Vec<ItemState>> {
        dispatch!(self, c => c.list_states(folder, since).await)
    }
    pub async fn get_items(&self, ids: &[String], folder: &str) -> Result<Vec<FullMessage>> {
        dispatch!(self, c => c.get_items(ids, folder).await)
    }
    pub async fn get_message(&self, id: &str) -> Result<FullMessage> {
        dispatch!(self, c => c.get_message(id).await)
    }
    pub async fn list_older(&self, folder: &str, before: Option<i64>, offset: usize, limit: usize) -> Result<Vec<MessageSummary>> {
        dispatch!(self, c => c.list_older(folder, before, offset, limit).await)
    }
    /// Candidatos de una regla filtrados en el servidor (None: la regla no se puede filtrar allí).
    pub async fn rule_candidates(&self, folder: &str, rule: &MailRule, before: Option<i64>) -> Result<Option<Vec<MessageSummary>>> {
        dispatch!(self, c => c.rule_candidates(folder, rule, before).await)
    }
    pub async fn sent_recipients(
        &self,
        folder: &str,
        before: Option<i64>,
        offset: usize,
        limit: usize,
    ) -> Result<Vec<(Vec<crate::models::Address>, i64)>> {
        dispatch!(self, c => c.sent_recipients(folder, before, offset, limit).await)
    }
    /// URL de EWS en uso (resuelta por Autodiscover si hacía falta).
    pub fn ews_url(&self) -> Option<String> {
        match self {
            Backend::Ews(c) => Some(c.current_url()),
            _ => None,
        }
    }

    pub fn is_graph(&self) -> bool {
        matches!(self, Backend::Graph(_))
    }
    pub async fn search(&self, query: &str, folder: Option<&str>, all_folders: &[String]) -> Result<Vec<MessageSummary>> {
        match self {
            Backend::Ews(c) => {
                let list: Vec<String> = match folder {
                    Some(f) => vec![f.to_string()],
                    None => all_folders.to_vec(),
                };
                c.search(query, &list).await
            }
            Backend::Graph(c) => c.search(query, folder).await,
            Backend::Imap(c) => {
                let list: Vec<String> = match folder {
                    Some(f) => vec![f.to_string()],
                    None => all_folders.to_vec(),
                };
                c.search(query, &list).await
            }
            Backend::Pop3(c) => c.search(query, &[]).await,
        }
    }
    pub async fn inline_parts(&self, m: &FullMessage) -> Result<Vec<(String, String, Vec<u8>)>> {
        dispatch!(self, c => c.inline_parts(m).await)
    }
    pub async fn verbs(&self, ids: &[String]) -> Result<Vec<(String, i64, i64)>> {
        dispatch!(self, c => c.verbs(ids).await)
    }
    pub async fn my_addresses(&self) -> Result<(String, Vec<String>)> {
        dispatch!(self, c => c.my_addresses().await)
    }
    /// Dirección SMTP de una dirección interna de Exchange («/O=…») o de un nombre del directorio.
    pub async fn resolve_smtp(&self, entry: &str) -> Result<Option<crate::models::Address>> {
        match self {
            Backend::Ews(c) => c.resolve_smtp(entry).await,
            _ => Ok(None),
        }
    }
    pub async fn headers(&self, id: &str) -> Result<String> {
        dispatch!(self, c => c.headers(id).await)
    }
    pub async fn mime(&self, id: &str) -> Result<Vec<u8>> {
        dispatch!(self, c => c.mime(id).await)
    }
    pub async fn get_attachment(&self, msg: &str, att: &str) -> Result<Vec<u8>> {
        dispatch!(self, c => c.get_attachment(msg, att).await)
    }
    pub async fn set_read(&self, ids: &[String], read: bool) -> Result<()> {
        dispatch!(self, c => c.set_read(ids, read).await)
    }
    pub async fn set_flag(&self, ids: &[String], flagged: bool) -> Result<()> {
        dispatch!(self, c => c.set_flag(ids, flagged).await)
    }
    pub async fn delete(&self, ids: &[String], hard: bool) -> Result<()> {
        dispatch!(self, c => c.delete(ids, hard).await)
    }
    pub async fn create_folder(&self, parent: Option<&str>, name: &str) -> Result<String> {
        dispatch!(self, c => c.create_folder(parent, name).await)
    }
    pub async fn move_items(&self, ids: &[String], dest: &str) -> Result<()> {
        dispatch!(self, c => c.move_items(ids, dest).await)
    }
    pub async fn send(&self, m: &OutgoingMessage, files: &[FileData]) -> Result<()> {
        dispatch!(self, c => c.send(m, files).await)
    }
    pub fn well_known(&self, kind: &str) -> Option<String> {
        dispatch!(self, c => c.well_known(kind))
    }
    // ------------------------------------------------------------------ reglas
    pub async fn get_rules(&self) -> Result<Vec<MailRule>> {
        dispatch!(self, c => c.get_rules().await)
    }
    /// orce (EWS): eliminar las reglas de Outlook solo de cliente si impiden guardar.
    pub async fn save_rule(&self, r: &MailRule, force: bool) -> Result<()> {
        match self {
            Backend::Ews(c) => c.save_rule(r, force).await,
            Backend::Graph(c) => c.save_rule(r).await,
            _ => Err(anyhow!(NO_RULES)),
        }
    }
    /// Activa, desactiva o cambia el orden de una regla.
    pub async fn update_rule_state(&self, r: &MailRule, force: bool) -> Result<()> {
        match self {
            Backend::Ews(c) if r.editable => c.save_rule(r, force).await,
            Backend::Ews(_) => Err(anyhow!(
                "Esta regla usa opciones que Globex MailC no puede editar ({}). Adminístrela desde Outlook o Outlook en la Web.",
                r.unsupported.join(", ")
            )),
            Backend::Graph(c) => c.patch_rule(&r.id, r.enabled, r.priority).await,
            _ => Err(anyhow!(NO_RULES)),
        }
    }
    pub async fn delete_rule(&self, id: &str, force: bool) -> Result<()> {
        match self {
            Backend::Ews(c) => c.delete_rule(id, force).await,
            Backend::Graph(c) => c.delete_rule(id).await,
            _ => Err(anyhow!(NO_RULES)),
        }
    }
    /// Buzones adicionales que el servidor asigna automáticamente al usuario (solo Exchange on-premise).
    pub async fn discover_mailboxes(&self) -> Result<Vec<crate::models::Address>> {
        match self {
            Backend::Ews(c) if c.extra_mailbox().is_none() => c.discover_mailboxes().await,
            _ => Ok(vec![]),
        }
    }

    pub async fn reauthorize(&self) -> Result<()> {
        match self {
            Backend::Graph(c) => c.reauthorize().await,
            _ => Ok(()),
        }
    }

    // ------------------------------------------------------------------ calendario, contactos y tareas
    pub async fn pim_folders(&self) -> Result<Vec<PimFolder>> {
        dispatch!(self, c => c.pim_folders().await)
    }
    pub async fn calendar_view(&self, calendar: &str, from: i64, to: i64) -> Result<Vec<CalEvent>> {
        dispatch!(self, c => c.calendar_view(calendar, from, to).await)
    }
    pub async fn get_event(&self, id: &str) -> Result<CalEvent> {
        dispatch!(self, c => c.get_event(id).await)
    }
    pub async fn save_event(&self, ev: &EventInput) -> Result<String> {
        dispatch!(self, c => c.save_event(ev).await)
    }
    /// Cambia solo la hora de un evento. Devuelve su Id (en EWS puede cambiar en una repetición).
    /// `notify`: enviar la actualización a los asistentes (en Graph la envía siempre el organizador).
    pub async fn move_event(&self, id: &str, ev: &EventInput, notify: bool) -> Result<String> {
        match self {
            Backend::Ews(c) => c.move_event(id, ev, notify).await,
            Backend::Graph(c) => c.move_event(id, &ev.start_local, &ev.end_local, ev.all_day, &ev.tz).await.map(|_| id.to_string()),
            _ => Err(anyhow!(NO_PIM)),
        }
    }
    /// Ocupación de varias personas (asistente para programación).
    pub async fn free_busy(&self, emails: &[String], from: i64, to: i64) -> Result<Vec<crate::models::FreeBusy>> {
        dispatch!(self, c => c.free_busy(emails, from, to).await)
    }
    /// `notify`: enviar cancelación a los asistentes (en Graph la envía siempre el organizador).
    pub async fn delete_event(&self, id: &str, notify: bool) -> Result<()> {
        match self {
            Backend::Ews(c) => c.delete_event(id, notify).await,
            Backend::Graph(c) => c.delete_event(id).await,
            _ => Err(anyhow!(NO_PIM)),
        }
    }
    /// Responde a una convocatoria; `from_message`: `id` es el del mensaje de convocatoria.
    pub async fn respond_event(&self, id: &str, from_message: bool, response: &str) -> Result<()> {
        match self {
            Backend::Ews(c) => c.respond_event(id, response).await,
            Backend::Graph(c) => c.respond_event(id, from_message, response).await,
            _ => Err(anyhow!(NO_PIM)),
        }
    }
    pub async fn list_contacts(&self, folder: &str, known: &HashMap<String, String>) -> Result<(Vec<Contact>, Vec<String>)> {
        dispatch!(self, c => c.list_contacts(folder, known).await)
    }
    pub async fn save_contact(&self, ct: &Contact) -> Result<String> {
        dispatch!(self, c => c.save_contact(ct).await)
    }
    /// `hard`: borrar del todo en lugar de mover a Elementos eliminados.
    pub async fn delete_contact(&self, id: &str, hard: bool) -> Result<()> {
        match self {
            Backend::Ews(c) => c.delete(&[id.to_string()], hard).await,
            Backend::Graph(c) => c.delete_contact(id, hard).await,
            _ => Err(anyhow!(NO_PIM)),
        }
    }
    pub async fn list_tasks(&self, list: &str, known: &HashMap<String, String>) -> Result<(Vec<TaskItem>, Vec<String>)> {
        dispatch!(self, c => c.list_tasks(list, known).await)
    }
    pub async fn save_task(&self, t: &TaskItem) -> Result<String> {
        dispatch!(self, c => c.save_task(t).await)
    }
    /// En Microsoft To Do las tareas eliminadas no pasan por Elementos eliminados.
    pub async fn delete_task(&self, list: &str, id: &str, hard: bool) -> Result<()> {
        match self {
            Backend::Ews(c) => c.delete(&[id.to_string()], hard).await,
            Backend::Graph(c) => c.delete_task(list, id).await,
            _ => Err(anyhow!(NO_PIM)),
        }
    }

    /// Número de mensajes que se piden por lote al descargar a la caché.
    pub fn fetch_batch(&self) -> usize {
        match self {
            Backend::Ews(_) => 25,
            Backend::Graph(_) => 20,
            Backend::Imap(_) => 20,
            Backend::Pop3(_) => 10,
        }
    }
}
