//! Reglas de la bandeja de entrada: comprobación de condiciones y ejecución inmediata («Ejecutar
//! ahora») sobre una carpeta. Las reglas se guardan en el servidor, que las aplica al correo que
//! llega; aquí solo se aplican, a petición del usuario, al correo que ya está en una carpeta.
use std::collections::HashSet;
use std::sync::Arc;

use anyhow::{bail, Result};
use tauri::{AppHandle, Emitter};

use crate::models::{Address, FullMessage, MailRule, MessageSummary, RuleRun};
use crate::state::AccountRuntime;

/// Máximo de mensajes del servidor (fuera de la caché) que se examinan en una ejecución.
const MAX_SERVER: usize = 50_000;
const PAGE: usize = 500;
/// Mensajes por petición al mover, marcar o eliminar.
const ACT_BATCH: usize = 200;

fn low(s: &str) -> String {
    s.trim().to_lowercase()
}

/// Dirección de la regla frente a la del mensaje. Las direcciones X.500 (usuarios internos de
/// Exchange) se comparan por nombre.
fn addr_matches(rule: &Address, a: &Address) -> bool {
    let re = low(&rule.email);
    if !re.is_empty() && !re.starts_with('/') {
        return re == low(&a.email);
    }
    let rn = low(&rule.name);
    !rn.is_empty() && (rn == low(&a.name) || rn == low(&a.email))
}

fn contains_any(hay: &str, needles: &[String]) -> bool {
    let h = hay.to_lowercase();
    needles.iter().map(|n| low(n)).filter(|n| !n.is_empty()).any(|n| h.contains(&n))
}

/// Condiciones que se pueden comprobar con el resumen del mensaje (remitente, asunto, adjuntos).
fn matches_summary(r: &MailRule, sender: &Address, subject: &str, has_att: bool) -> bool {
    (r.from.is_empty() || r.from.iter().any(|x| addr_matches(x, sender)))
        && (r.sender_contains.is_empty() || contains_any(&format!("{} <{}>", sender.name, sender.email), &r.sender_contains))
        && (r.subject_contains.is_empty() || contains_any(subject, &r.subject_contains))
        && (!r.has_attachments || has_att)
}

/// La regla necesita el cuerpo o los destinatarios, que no vienen en el resumen.
pub fn needs_full(r: &MailRule) -> bool {
    !r.body_contains.is_empty() || !r.sent_to.is_empty()
}

/// ¿Cumple el mensaje todas las condiciones de la regla? `body` es el texto del cuerpo.
pub fn matches(r: &MailRule, m: &FullMessage, body: &str) -> bool {
    r.has_conditions()
        && matches_summary(r, &m.sender, &m.subject, m.has_attachments)
        && (r.body_contains.is_empty() || contains_any(body, &r.body_contains))
        && (r.sent_to.is_empty() || m.to.iter().chain(m.cc.iter()).any(|a| r.sent_to.iter().any(|x| addr_matches(x, a))))
}

fn progress(app: &AppHandle, rt: &AccountRuntime, text: String, busy: bool) {
    let _ = app.emit("sync-progress", serde_json::json!({ "account": rt.id, "text": text, "busy": busy }));
}

/// Aplica la regla a los mensajes de `folder`: primero al correo en caché y, si `include_server`,
/// también al correo más antiguo que solo está en el servidor.
pub async fn run(app: &AppHandle, rt: &Arc<AccountRuntime>, rule: &MailRule, folder: &str, include_server: bool) -> Result<RuleRun> {
    if !rule.has_conditions() {
        bail!("La regla no tiene condiciones: se aplicaría a todos los mensajes de la carpeta.");
    }
    if !rule.has_actions() {
        bail!("La regla no tiene ninguna acción.");
    }
    if !rule.delete && rule.move_to == folder && !rule.mark_read {
        bail!("La carpeta de destino es la misma carpeta en la que se ejecuta la regla.");
    }
    let name = if rule.name.is_empty() { "regla".to_string() } else { format!("«{}»", rule.name) };
    let res = run_inner(app, rt, rule, folder, include_server, &name).await;
    match &res {
        Ok(r) if r.matched == 0 => progress(app, rt, format!("Regla {name}: ningún mensaje cumple las condiciones."), false),
        Ok(r) => progress(app, rt, format!("Regla {name}: {} mensajes procesados.", r.matched), false),
        Err(e) => progress(app, rt, format!("Regla {name}: {e}"), false),
    }
    if res.as_ref().map(|r| r.matched > 0).unwrap_or(true) {
        // Con los avisos al instante no hace falta revisar nada; sin ellos, solo lo reciente
        let dest = if rule.delete { rt.backend().ok().and_then(|b| b.well_known("deleted")) } else if rule.move_to.is_empty() { None } else { Some(rule.move_to.clone()) };
        let folders: Vec<String> = dest.into_iter().chain(std::iter::once(folder.to_string())).collect();
        let _ = crate::sync::sync_after_action(app, rt, &folders).await;
    }
    res
}

/// Aplica las acciones de la regla a estos mensajes, por tandas. `cached`: los que están en la caché.
async fn act(app: &AppHandle, rt: &Arc<AccountRuntime>, rule: &MailRule, folder: &str, ids: &[String], cached: &[String]) -> Result<()> {
    if ids.is_empty() {
        return Ok(());
    }
    let backend = rt.backend()?;
    let moving = rule.delete || (!rule.move_to.is_empty() && rule.move_to != folder);
    // Primero se quitan de la lista, para que se vea al momento; el servidor va detrás
    if !cached.is_empty() {
        if rule.mark_read {
            rt.cache.set_read(cached, true)?;
        }
        if moving {
            rt.cache.remove_with_counts(cached)?;
            rt.index.delete(cached);
            rt.index.commit()?;
        }
        crate::sync::notify_folders(app, &rt.id);
        let _ = app.emit("messages-changed", serde_json::json!({ "account": rt.id, "folder": folder }));
    }
    let hard = rule.delete && rt.cache.folder_kind(folder).as_deref() == Some("deleted");
    for chunk in ids.chunks(ACT_BATCH) {
        // Marcar como leído antes de mover (al mover, EWS cambia el id del elemento)
        if rule.mark_read {
            backend.set_read(chunk, true).await?;
        }
        if rule.delete {
            backend.delete(chunk, hard).await?;
        } else if moving {
            backend.move_items(chunk, &rule.move_to).await?;
        }
    }
    Ok(())
}

async fn run_inner(app: &AppHandle, rt: &Arc<AccountRuntime>, rule: &MailRule, folder: &str, include_server: bool, name: &str) -> Result<RuleRun> {
    let backend = rt.backend()?;
    let moving = rule.delete || (!rule.move_to.is_empty() && rule.move_to != folder);
    let mut run = RuleRun::default();
    let mut seen: HashSet<String> = HashSet::new();

    // 1. Correo en caché: se comprueba aquí y se aplica en el momento
    let mut cached_ids: Vec<String> = vec![];
    let mut offset = 0;
    loop {
        let rows = rt.cache.rule_rows(folder, offset, 500)?;
        if rows.is_empty() {
            break;
        }
        offset += rows.len() as i64;
        for m in &rows {
            run.examined += 1;
            seen.insert(m.id.clone());
            let body = if r_needs_body(rule) { crate::html::to_text(&m.body_html) } else { String::new() };
            if matches(rule, m, &body) {
                cached_ids.push(m.id.clone());
            }
        }
    }
    if !cached_ids.is_empty() {
        progress(app, rt, format!("Regla {name}: {} mensajes de la caché…", cached_ids.len()), true);
        act(app, rt, rule, folder, &cached_ids, &cached_ids).await?;
        run.matched += cached_ids.len();
    }

    // 2. Correo antiguo, solo en el servidor
    let before = if rt.cache.folder_last_sync(folder) == 0 { Some(None) } else { rt.cutoff().map(Some) };
    let Some(before) = before.filter(|_| include_server) else { return Ok(run) };
    progress(app, rt, format!("Regla {name}: buscando en el servidor…"), true);

    // 2a. El servidor filtra por remitente, asunto o adjuntos: solo llegan los candidatos
    match backend.rule_candidates(folder, rule, before).await {
        Ok(Some(list)) => {
            let fresh: Vec<MessageSummary> = list.into_iter().filter(|m| seen.insert(m.id.clone())).collect();
            run.examined += fresh.len();
            let pre: Vec<String> = fresh.iter().filter(|m| matches_summary(rule, &m.sender, &m.subject, m.has_attachments)).map(|m| m.id.clone()).collect();
            let hits = verify_full(&backend, rule, folder, pre).await?;
            for chunk in hits.chunks(ACT_BATCH) {
                act(app, rt, rule, folder, chunk, &[]).await?;
                run.matched += chunk.len();
                progress(app, rt, format!("Regla {name}: {} mensajes procesados…", run.matched), true);
            }
            return Ok(run);
        }
        Ok(None) => {}
        // Servidor que no admite el filtro: se recorre la carpeta como antes
        Err(e) => eprintln!("regla {name}: sin filtro en el servidor ({e}); se recorre la carpeta"),
    }

    // 2b. Recorrer la carpeta por páginas, aplicando la regla a cada página según se encuentra
    let mut offset = 0;
    let mut examined = 0;
    while examined < MAX_SERVER {
        let page: Vec<MessageSummary> = backend.list_older(folder, before, offset, PAGE).await?;
        if page.is_empty() {
            break;
        }
        examined += page.len();
        let fresh: Vec<&MessageSummary> = page.iter().filter(|m| seen.insert(m.id.clone())).collect();
        run.examined += fresh.len();
        let pre: Vec<String> = fresh.iter().filter(|m| matches_summary(rule, &m.sender, &m.subject, m.has_attachments)).map(|m| m.id.clone()).collect();
        let hits = verify_full(&backend, rule, folder, pre).await?;
        act(app, rt, rule, folder, &hits, &[]).await?;
        run.matched += hits.len();
        // Lo movido sale de la carpeta: la página siguiente empieza antes
        offset += page.len() - if moving { hits.len() } else { 0 };
        progress(app, rt, format!("Regla {name}: {} mensajes examinados, {} procesados…", run.examined, run.matched), true);
        if page.len() < PAGE {
            break;
        }
    }
    Ok(run)
}

/// Con condiciones de cuerpo o destinatarios hay que descargar el mensaje para comprobarlas.
async fn verify_full(backend: &crate::backends::Backend, rule: &MailRule, folder: &str, ids: Vec<String>) -> Result<Vec<String>> {
    if !needs_full(rule) {
        return Ok(ids);
    }
    let mut out = vec![];
    for chunk in ids.chunks(backend.fetch_batch()) {
        for m in backend.get_items(chunk, folder).await? {
            let body = if r_needs_body(rule) { crate::html::to_text(&m.body_html) } else { String::new() };
            if matches(rule, &m, &body) {
                out.push(m.id.clone());
            }
        }
    }
    Ok(out)
}

fn r_needs_body(r: &MailRule) -> bool {
    !r.body_contains.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msg() -> FullMessage {
        FullMessage {
            subject: "Factura 2026/118 de diciembre".into(),
            sender: Address { name: "Facturación ACME".into(), email: "Facturas@Acme.com".into() },
            to: vec![Address { name: "Compras".into(), email: "compras@globex.es".into() }],
            has_attachments: true,
            ..Default::default()
        }
    }

    #[test]
    fn rule_conditions() {
        let m = msg();
        let mut r = MailRule { from: vec![Address { name: String::new(), email: "facturas@acme.com".into() }], ..Default::default() };
        assert!(matches(&r, &m, ""));
        r.subject_contains = vec!["albarán".into(), "FACTURA".into()];
        assert!(matches(&r, &m, ""));
        r.has_attachments = true;
        assert!(matches(&r, &m, ""));
        r.sent_to = vec![Address { name: String::new(), email: "otra@globex.es".into() }];
        assert!(!matches(&r, &m, ""), "destinatario distinto");
        r.sent_to.push(Address { name: String::new(), email: "COMPRAS@globex.es".into() });
        assert!(matches(&r, &m, ""));
        r.body_contains = vec!["importe".into()];
        assert!(!matches(&r, &m, "Adjuntamos la factura"));
        assert!(matches(&r, &m, "El IMPORTE total es…"));
        // El remitente contiene: dominio o parte del nombre
        let r = MailRule { sender_contains: vec!["@acme.com".into()], ..Default::default() };
        assert!(matches(&r, &m, ""));
        let r = MailRule { sender_contains: vec!["facturación".into()], ..Default::default() };
        assert!(matches(&r, &m, ""));
        // Dirección X.500 de un usuario interno: por nombre
        let r = MailRule { from: vec![Address { name: "Facturación ACME".into(), email: "/o=ExchangeLabs/ou=x/cn=Recipients/cn=abc".into() }], ..Default::default() };
        assert!(matches(&r, &m, ""));
        // Sin condiciones no se aplica nunca
        assert!(!matches(&MailRule::default(), &m, ""));
    }

    #[test]
    fn server_filter_for_rules() {
        use crate::backends::ews::rule_restriction;
        // Remitente: dirección del remitente y SMTP (internos), y «en nombre de»
        let r = MailRule { from: vec![Address { name: "Ana".into(), email: "ana@acme.test".into() }], has_attachments: true, ..Default::default() };
        let x = rule_restriction(&r, Some(1_700_000_000)).unwrap();
        assert!(x.starts_with("<m:Restriction><t:And><t:Or>"));
        assert_eq!(x.matches(r#"Value="ana@acme.test""#).count(), 4);
        assert!(x.contains("0x5D01") && x.contains("item:HasAttachments") && x.contains("IsLessThan"));
        // Asunto con caracteres XML
        let r = MailRule { subject_contains: vec!["P&G <factura>".into(), " ".into()], ..Default::default() };
        let x = rule_restriction(&r, None).unwrap();
        assert!(x.contains("P&amp;G &lt;factura&gt;") && x.contains("item:Subject") && !x.contains("<t:And>") && !x.contains("<t:Or>"));
        // Solo cuerpo o destinatarios: el servidor no filtra, se recorre la carpeta
        let r = MailRule { body_contains: vec!["importe".into()], ..Default::default() };
        assert!(rule_restriction(&r, None).is_none());
        // Interno sin SMTP: por nombre
        let r = MailRule { from: vec![Address { name: "Luis".into(), email: "/o=Org/cn=luis".into() }], ..Default::default() };
        assert!(rule_restriction(&r, None).unwrap().contains(r#"0x0C1A" PropertyType="String"/><t:Constant Value="Luis""#));
    }
}
