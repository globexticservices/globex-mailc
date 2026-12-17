//! Remitentes no deseados: una regla del servidor («Remitentes no deseados») manda a Correo no
//! deseado el correo de esas direcciones o dominios. Al ser del servidor, funciona aunque la
//! aplicación esté cerrada y también en Outlook o en el móvil.
//!
//! Cada entrada es una dirección (`ana@acme.com`) o un dominio (`@acme.com`). La regla usa la
//! condición «el remitente contiene», la única que admite a la vez direcciones y dominios (en
//! Exchange las condiciones distintas de una regla se combinan con «y»).
use std::sync::Arc;

use anyhow::{anyhow, Result};
use serde::Serialize;
use tauri::AppHandle;

use crate::models::MailRule;
use crate::state::{AccountRuntime, AppState};

type Res<T> = Result<T, String>;
type St<'a> = tauri::State<'a, Arc<AppState>>;

pub const RULE_NAME: &str = "Remitentes no deseados";

fn e<E: std::fmt::Display>(err: E) -> String {
    err.to_string()
}

/// «Ana <ANA@acme.com>» → «ana@acme.com»; «acme.com» o «*@acme.com» → «@acme.com». Vacío si no vale.
pub fn normalize(s: &str) -> String {
    let mut v = s.trim().to_lowercase();
    if let (Some(a), Some(b)) = (v.find('<'), v.rfind('>')) {
        if a < b {
            v = v[a + 1..b].trim().to_string();
        }
    }
    let v = v.trim_start_matches('*').to_string();
    let v = if v.contains('@') { v } else { format!("@{v}") };
    let (local, domain) = v.split_once('@').unwrap_or(("", ""));
    let ok = !domain.is_empty()
        && domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && !v.chars().any(char::is_whitespace)
        && !local.contains('@')
        && !domain.contains('@');
    if ok {
        v
    } else {
        String::new()
    }
}

fn junk_id(rt: &AccountRuntime) -> Result<String> {
    rt.cache
        .folders()?
        .into_iter()
        .find(|f| f.kind == "junk")
        .map(|f| f.id)
        .ok_or_else(|| anyhow!("Esta cuenta no tiene carpeta de Correo no deseado."))
}

fn inbox_id(rt: &AccountRuntime) -> Result<String> {
    rt.cache
        .folders()?
        .into_iter()
        .find(|f| f.kind == "inbox")
        .map(|f| f.id)
        .ok_or_else(|| anyhow!("No se encuentra la Bandeja de entrada."))
}

async fn find_rule(rt: &AccountRuntime) -> Result<(Vec<MailRule>, Option<MailRule>)> {
    let rules = rt.backend()?.get_rules().await?;
    let found = rules.iter().find(|r| r.name == RULE_NAME).cloned();
    Ok((rules, found))
}

#[derive(Serialize)]
pub struct BlockedList {
    pub entries: Vec<String>,
    /// La regla existe pero tiene condiciones o acciones que la aplicación no sabe editar
    pub not_editable: bool,
}

/// Lista de remitentes no deseados de la cuenta (la de la regla del servidor).
#[tauri::command]
pub async fn blocked_list(state: St<'_>, account: String) -> Res<BlockedList> {
    let rt = state.get(&account)?;
    let (_, rule) = find_rule(&rt).await.map_err(e)?;
    let mut entries: Vec<String> = rule.as_ref().map(|r| r.sender_contains.iter().map(|s| s.to_lowercase()).collect()).unwrap_or_default();
    entries.sort();
    entries.dedup();
    Ok(BlockedList { entries, not_editable: rule.map(|r| !r.editable).unwrap_or(false) })
}

/// Guarda la regla con esta lista (la crea si no existe; la borra si la lista queda vacía).
async fn save_list(rt: &AccountRuntime, entries: Vec<String>, force: bool) -> Result<MailRule> {
    let backend = rt.backend()?;
    let (rules, existing) = find_rule(rt).await?;
    if existing.as_ref().is_some_and(|r| !r.editable) {
        return Err(anyhow!("La regla «{RULE_NAME}» del servidor tiene opciones que esta aplicación no sabe modificar. Edítela en Outlook o en Outlook en la Web."));
    }
    let mut rule = existing.unwrap_or_else(|| MailRule {
        name: RULE_NAME.into(),
        priority: rules.iter().map(|r| r.priority).max().unwrap_or(0) + 1,
        editable: true,
        ..Default::default()
    });
    let mut list: Vec<String> = entries.into_iter().filter(|s| !s.is_empty()).collect();
    list.sort();
    list.dedup();
    if list.is_empty() {
        if !rule.id.is_empty() {
            backend.delete_rule(&rule.id, force).await?;
        }
        rule.sender_contains = vec![];
        return Ok(rule);
    }
    rule.sender_contains = list;
    rule.from = vec![];
    rule.move_to = junk_id(rt)?;
    rule.delete = false;
    rule.stop = true;
    rule.enabled = true;
    backend.save_rule(&rule, force).await?;
    Ok(rule)
}

#[derive(Serialize)]
pub struct BlockedAdded {
    pub added: Vec<String>,
    /// Mensajes de la Bandeja de entrada movidos a Correo no deseado
    pub moved: usize,
}

/// Agrega direcciones o dominios a la lista y mueve a Correo no deseado lo que ya hay de ellos en
/// la Bandeja de entrada (incluido el antiguo que solo está en el servidor). `ids`: otros mensajes
/// que mover también (p. ej. el que se está viendo, si está en otra carpeta).
#[tauri::command]
pub async fn blocked_add(app: AppHandle, state: St<'_>, account: String, entries: Vec<String>, ids: Option<Vec<String>>, force: bool) -> Res<BlockedAdded> {
    let rt = state.get(&account)?;
    let new: Vec<String> = entries.iter().map(|s| normalize(s)).filter(|s| !s.is_empty()).collect();
    if new.is_empty() {
        return Err("Escriba una dirección (ana@empresa.com) o un dominio (@empresa.com).".into());
    }
    let current = blocked_list(state.clone(), account.clone()).await?.entries;
    let added: Vec<String> = new.iter().filter(|s| !current.contains(s)).cloned().collect();
    let rule = save_list(&rt, current.into_iter().chain(new.iter().cloned()).collect(), force).await.map_err(e)?;
    crate::rules_export::schedule(&app);
    // Lo que ya hay en la Bandeja de entrada: solo de las entradas indicadas ahora
    let run = MailRule { sender_contains: new, ..rule };
    let inbox = inbox_id(&rt).map_err(e)?;
    let moved = crate::rules::run(&app, &rt, &run, &inbox, true).await.map_err(e)?.matched;
    // Otros mensajes (fuera de la Bandeja de entrada) que se pidió mover
    let junk = junk_id(&rt).map_err(e)?;
    let extra: Vec<String> = ids
        .unwrap_or_default()
        .into_iter()
        .filter(|id| rt.cache.get(id).ok().flatten().map(|m| m.folder_id != junk && m.folder_id != inbox).unwrap_or(true))
        .collect();
    if !extra.is_empty() {
        crate::commands::move_messages(app.clone(), state, account, extra, junk).map_err(e)?;
    }
    Ok(BlockedAdded { added, moved })
}

/// Mueve mensajes a Correo no deseado (sin agregar el remitente a la lista).
#[tauri::command]
pub fn junk_messages(app: AppHandle, state: St, account: String, ids: Vec<String>) -> Res<String> {
    let rt = state.get(&account)?;
    let junk = junk_id(&rt).map_err(e)?;
    crate::commands::move_messages(app, state, account, ids, junk.clone())?;
    Ok(junk)
}

/// Quita una entrada de la lista.
#[tauri::command]
pub async fn blocked_remove(app: AppHandle, state: St<'_>, account: String, entry: String, force: bool) -> Res<()> {
    let rt = state.get(&account)?;
    let v = entry.trim().to_lowercase();
    let current = blocked_list(state.clone(), account.clone()).await?.entries;
    save_list(&rt, current.into_iter().filter(|x| *x != v).collect(), force).await.map_err(e)?;
    crate::rules_export::schedule(&app);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_entries() {
        assert_eq!(normalize(" Ana <ANA@Acme.com> "), "ana@acme.com");
        assert_eq!(normalize("acme.com"), "@acme.com");
        assert_eq!(normalize("*@acme.com"), "@acme.com");
        assert_eq!(normalize("@acme.com"), "@acme.com");
        assert_eq!(normalize("ana@acme"), "");
        assert_eq!(normalize("ana pepe@acme.com"), "");
        assert_eq!(normalize(""), "");
    }
}
