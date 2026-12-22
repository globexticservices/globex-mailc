//! Modelos de datos compartidos entre los conectores, la caché y la interfaz.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Address {
    pub name: String,
    pub email: String,
}

impl Address {
    pub fn full(&self) -> String {
        if !self.name.is_empty() && !self.email.is_empty() && self.name != self.email {
            format!("{} <{}>", self.name, self.email)
        } else if self.email.is_empty() {
            self.name.clone()
        } else {
            self.email.clone()
        }
    }
}

/// Búsqueda de correo: texto libre (admite operadores) más filtros del panel de búsqueda avanzada.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchQuery {
    pub text: String,
    pub from: String,
    pub to: String,
    pub subject: String,
    pub body: String,
    pub attachment: String,
    /// segundos UTC, inclusivo
    pub date_from: Option<i64>,
    /// segundos UTC, exclusivo
    pub date_to: Option<i64>,
    pub has_attachments: bool,
    pub unread: bool,
    pub flagged: bool,
    pub important: bool,
    /// None = todas las carpetas
    pub folder: Option<String>,
}

/// Sugerencia de autocompletado de destinatarios.
#[derive(Debug, Clone, Serialize)]
pub struct Suggestion {
    pub name: String,
    pub email: String,
    /// contact, recent
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Folder {
    pub id: String,
    pub parent_id: Option<String>,
    pub name: String,
    /// inbox, sent, drafts, deleted, junk, outbox, archive, folder
    pub kind: String,
    pub unread: i64,
    pub total: i64,
}

/// Estado mínimo de un elemento en el servidor, usado para conciliar con la caché.
#[derive(Debug, Clone)]
pub struct ItemState {
    pub id: String,
    pub changekey: String,
    pub is_read: bool,
    pub flagged: bool,
    pub received: i64,
    /// Última acción sobre el mensaje (PR_LAST_VERB_EXECUTED): 102 respondido, 103 responder a todos, 104 reenviado
    pub verb: i64,
    /// Cuándo se hizo esa acción (segundos UTC, 0 si no se sabe)
    pub verb_time: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AttachmentInfo {
    pub id: String,
    pub name: String,
    pub content_type: String,
    pub size: i64,
    pub is_inline: bool,
    pub content_id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MessageSummary {
    pub id: String,
    pub folder_id: String,
    pub subject: String,
    pub sender: Address,
    /// segundos desde época UNIX (UTC)
    pub received: i64,
    pub is_read: bool,
    pub flagged: bool,
    pub has_attachments: bool,
    pub importance: String,
    pub preview: String,
    /// true si el elemento procede del servidor y no está en la caché local
    #[serde(default)]
    pub online: bool,
    /// Tamaño en bytes (0 si no se conoce)
    #[serde(default)]
    pub size: i64,
    /// Primer destinatario (nombre o dirección), para ordenar por «Para»
    #[serde(default)]
    pub to: String,
    /// Última acción: 102 respondido, 103 responder a todos, 104 reenviado (0 ninguna)
    #[serde(default)]
    pub verb: i64,
}

/// Mensaje completo tal como se guarda en la caché.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FullMessage {
    pub id: String,
    pub changekey: String,
    pub folder_id: String,
    pub subject: String,
    pub sender: Address,
    pub to: Vec<Address>,
    pub cc: Vec<Address>,
    pub received: i64,
    pub is_read: bool,
    pub flagged: bool,
    pub has_attachments: bool,
    pub importance: String,
    pub body_html: String,
    pub size: i64,
    pub attachments: Vec<AttachmentInfo>,
    /// Convocatoria de reunión (se puede aceptar, aceptar provisionalmente o rechazar)
    #[serde(default)]
    pub meeting: bool,
    #[serde(default)]
    pub verb: i64,
    #[serde(default)]
    pub verb_time: i64,
}

/// Mensaje listo para mostrar en el panel de lectura.
#[derive(Debug, Clone, Serialize)]
pub struct MessageView {
    pub id: String,
    pub folder_id: String,
    pub subject: String,
    pub sender: Address,
    pub to: Vec<Address>,
    pub cc: Vec<Address>,
    pub received: i64,
    pub is_read: bool,
    pub flagged: bool,
    pub importance: String,
    pub body_html: String,
    pub attachments: Vec<AttachmentInfo>,
    pub from_cache: bool,
    pub meeting: bool,
    /// El remitente está en los contactos de la cuenta (para «remitentes seguros»)
    pub sender_in_contacts: bool,
    /// Dirección de la cuenta o buzón (para tratar como seguro el propio dominio)
    pub own_email: String,
    /// Última acción (respondido, reenviado…) y cuándo, para «Respondió a este mensaje el…»
    pub verb: i64,
    pub verb_time: i64,
}

// ====================================================================== calendario, contactos y tareas

/// Carpeta de calendario, contactos o lista de tareas.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PimFolder {
    pub id: String,
    /// calendar, contacts, tasks
    pub kind: String,
    pub name: String,
    pub is_default: bool,
    pub parent_id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Attendee {
    pub name: String,
    pub email: String,
    /// required, optional, resource
    pub kind: String,
    /// accepted, tentative, declined, none, organizer
    pub response: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CalEvent {
    pub id: String,
    pub changekey: String,
    pub calendar_id: String,
    pub subject: String,
    pub location: String,
    /// segundos UTC; en eventos de día completo, medianoche local
    pub start: i64,
    pub end: i64,
    pub all_day: bool,
    pub organizer: Address,
    pub attendees: Vec<Attendee>,
    pub body_html: String,
    /// free, tentative, busy, oof, elsewhere
    pub show_as: String,
    /// organizer, accepted, tentative, declined, none
    pub my_response: String,
    pub is_meeting: bool,
    pub is_recurring: bool,
    pub is_cancelled: bool,
    /// minutos antes del inicio; None = sin aviso
    pub reminder: Option<i64>,
    pub online_url: String,
    /// true si ya se han descargado el cuerpo y los asistentes
    pub has_details: bool,
    /// Privado (Sensitivity = Private): los demás no ven el asunto
    pub private: bool,
}

/// Repetición de un evento nuevo (como «Repetir» de Outlook).
#[derive(Debug, Clone, Deserialize)]
pub struct RecurrenceInput {
    /// daily | weekdays | weekly | monthly | yearly
    pub freq: String,
    #[serde(default = "one")]
    pub interval: u32,
    /// Primer día, "YYYY-MM-DD" (el del inicio del evento)
    pub start_date: String,
    /// "YYYY-MM-DD": hasta ese día; vacío y count = 0: sin fin
    #[serde(default)]
    pub until: String,
    /// Número de repeticiones (0 = no se usa)
    #[serde(default)]
    pub count: u32,
}

fn one() -> u32 {
    1
}

/// Ocupación de una persona (asistente para programación).
#[derive(Debug, Clone, Default, Serialize)]
pub struct FreeBusy {
    pub email: String,
    /// Intervalos ocupados: (inicio, fin, estado: busy | tentative | oof | elsewhere)
    pub busy: Vec<(i64, i64, String)>,
    /// Si no se pudo consultar (dirección externa, sin permiso…)
    pub error: String,
}

/// Evento creado o editado en la interfaz.
#[derive(Debug, Clone, Deserialize)]
pub struct EventInput {
    #[serde(default)]
    pub id: Option<String>,
    pub calendar_id: String,
    pub subject: String,
    #[serde(default)]
    pub location: String,
    /// hora local de pared "YYYY-MM-DDTHH:MM:SS" (para la zona horaria del evento)
    pub start_local: String,
    pub end_local: String,
    /// los mismos instantes en segundos UTC
    pub start: i64,
    pub end: i64,
    pub all_day: bool,
    /// zona horaria IANA del equipo, p. ej. Europe/Madrid
    pub tz: String,
    #[serde(default)]
    pub required: Vec<String>,
    #[serde(default)]
    pub optional: Vec<String>,
    #[serde(default)]
    pub body_html: String,
    #[serde(default = "busy")]
    pub show_as: String,
    pub reminder: Option<i64>,
    /// el usuario organiza la reunión (al editar: enviar actualizaciones)
    #[serde(default = "yes")]
    pub is_organizer: bool,
    /// Privado
    #[serde(default)]
    pub private: bool,
    /// Solo al crear: serie periódica
    #[serde(default)]
    pub recurrence: Option<RecurrenceInput>,
    /// Solo Microsoft 365: reunión de Teams con enlace para unirse
    #[serde(default)]
    pub teams: bool,
}

fn busy() -> String {
    "busy".into()
}
fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Contact {
    pub id: String,
    pub changekey: String,
    pub folder_id: String,
    pub display_name: String,
    pub given_name: String,
    pub surname: String,
    pub company: String,
    pub job_title: String,
    pub department: String,
    pub emails: Vec<String>,
    pub business_phone: String,
    pub mobile_phone: String,
    pub home_phone: String,
    pub street: String,
    pub city: String,
    pub state: String,
    pub postal_code: String,
    pub country: String,
    pub notes: String,
    /// "YYYY-MM-DD" o vacío
    pub birthday: String,
}

impl Contact {
    /// Nombre para mostrar: el indicado, o nombre + apellidos, o empresa, o correo.
    pub fn best_name(&self) -> String {
        let n = self.display_name.trim();
        if !n.is_empty() {
            return n.to_string();
        }
        let gs = format!("{} {}", self.given_name.trim(), self.surname.trim()).trim().to_string();
        if !gs.is_empty() {
            return gs;
        }
        if !self.company.trim().is_empty() {
            return self.company.trim().to_string();
        }
        self.emails.first().cloned().unwrap_or_default()
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TaskItem {
    pub id: String,
    pub changekey: String,
    pub list_id: String,
    pub subject: String,
    pub notes: String,
    /// "YYYY-MM-DD" o vacío
    pub due: String,
    /// not_started, in_progress, completed, waiting, deferred
    pub status: String,
    /// low, normal, high
    pub importance: String,
    /// segundos UTC; 0 si no está completada
    pub completed: i64,
    pub created: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OutgoingAttachment {
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OutgoingMessage {
    pub subject: String,
    pub body_html: String,
    pub to: Vec<String>,
    #[serde(default)]
    pub cc: Vec<String>,
    #[serde(default)]
    pub bcc: Vec<String>,
    #[serde(default)]
    pub attachments: Vec<OutgoingAttachment>,
    #[serde(default = "normal")]
    pub importance: String,
    /// new, reply, reply_all, forward
    #[serde(default = "new_mode")]
    pub mode: String,
    pub reference_id: Option<String>,
    /// Envío programado: segundos UTC (None = enviar ya). En Exchange lo retiene el servidor;
    /// en IMAP/POP3 lo envía MailC a su hora.
    #[serde(default)]
    pub send_at: Option<i64>,
}

fn normal() -> String {
    "normal".into()
}
fn new_mode() -> String {
    "new".into()
}

/// Adjunto ya leído del disco, listo para subir.
#[derive(Debug, Clone)]
pub struct FileData {
    pub name: String,
    pub content_type: String,
    pub data: Vec<u8>,
    /// Imagen incrustada en el cuerpo (`cid:`): su identificador
    pub content_id: Option<String>,
}

// ====================================================================== reglas

/// Regla de la bandeja de entrada, guardada en el servidor (Exchange la aplica aunque la
/// aplicación esté cerrada). Las condiciones de distinto tipo se combinan con Y; los valores de
/// una misma condición, con O.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MailRule {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    /// orden de aplicación (1 = primera)
    pub priority: i32,
    // condiciones
    pub from: Vec<Address>,
    pub sender_contains: Vec<String>,
    pub subject_contains: Vec<String>,
    pub body_contains: Vec<String>,
    pub sent_to: Vec<Address>,
    pub has_attachments: bool,
    // acciones
    /// id de la carpeta de destino; vacío = no mover
    pub move_to: String,
    pub mark_read: bool,
    pub delete: bool,
    pub stop: bool,
    /// false si la regla usa condiciones, excepciones o acciones que la aplicación no sabe editar
    pub editable: bool,
    /// descripción de lo que no se puede editar (p. ej. «excepciones», «reenviar»)
    pub unsupported: Vec<String>,
    pub in_error: bool,
}

impl MailRule {
    pub fn has_conditions(&self) -> bool {
        !self.from.is_empty()
            || !self.sender_contains.is_empty()
            || !self.subject_contains.is_empty()
            || !self.body_contains.is_empty()
            || !self.sent_to.is_empty()
            || self.has_attachments
    }
    pub fn has_actions(&self) -> bool {
        !self.move_to.is_empty() || self.mark_read || self.delete
    }
}

/// Resultado de aplicar una regla a una carpeta.
#[derive(Debug, Clone, Default, Serialize)]
pub struct RuleRun {
    pub matched: usize,
    pub examined: usize,
}
