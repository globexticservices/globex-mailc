//! Reglas de la bandeja de entrada en Microsoft Graph (messageRules). Requieren el permiso
//! delegado MailboxSettings.ReadWrite.
use anyhow::{bail, Result};
use reqwest::Method;
use serde_json::{json, Map, Value};

use super::GraphClient;
use crate::models::{Address, MailRule};

const RULES: &str = "/me/mailFolders/inbox/messageRules";

/// Error que indica que falta el permiso MailboxSettings.ReadWrite: la interfaz ofrece volver a
/// iniciar sesión para concederlo.
pub const NEED_CONSENT: &str = "NEED_CONSENT";

fn label(key: &str) -> String {
    match key {
        "bodyOrSubjectContains" => "el asunto o el cuerpo contienen",
        "categories" => "categorías",
        "headerContains" => "el encabezado contiene",
        "importance" => "importancia",
        "isMeetingRequest" | "isMeetingResponse" => "convocatorias",
        "recipientContains" => "el destinatario contiene",
        "sentOnlyToMe" => "enviado solo a mí",
        "sentToMe" => "enviado a mí",
        "sentCcMe" => "con copia a mí",
        "sentToOrCcMe" => "enviado o con copia a mí",
        "notSentToMe" => "no enviado a mí",
        "sensitivity" => "confidencialidad",
        "withinSizeRange" => "tamaño",
        "messageActionFlag" => "marcado para",
        "assignCategories" => "asignar categorías",
        "copyToFolder" => "copiar a una carpeta",
        "forwardAsAttachmentTo" | "forwardTo" => "reenviar",
        "markImportance" => "marcar la importancia",
        "permanentDelete" => "eliminar permanentemente",
        "redirectTo" => "redirigir",
        other => return other.to_string(),
    }
    .to_string()
}

fn is_off(v: &Value) -> bool {
    match v {
        Value::Null => true,
        Value::Bool(b) => !b,
        Value::Array(a) => a.is_empty(),
        Value::String(s) => s.is_empty(),
        Value::Object(o) => o.values().all(is_off),
        _ => false,
    }
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array().map(|a| a.iter().filter_map(|s| s.as_str()).map(|s| s.to_string()).collect()).unwrap_or_default()
}

fn addresses(v: &Value) -> Vec<Address> {
    v.as_array()
        .map(|a| {
            a.iter()
                .map(|x| Address {
                    name: x["emailAddress"]["name"].as_str().unwrap_or("").to_string(),
                    email: x["emailAddress"]["address"].as_str().unwrap_or("").to_string(),
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn parse_rule(v: &Value) -> MailRule {
    let mut r = MailRule {
        id: v["id"].as_str().unwrap_or("").to_string(),
        name: v["displayName"].as_str().unwrap_or("").to_string(),
        priority: v["sequence"].as_i64().unwrap_or(1) as i32,
        enabled: v["isEnabled"].as_bool().unwrap_or(false),
        in_error: v["hasError"].as_bool().unwrap_or(false),
        ..Default::default()
    };
    if let Some(c) = v["conditions"].as_object() {
        for (k, x) in c {
            match k.as_str() {
                "fromAddresses" => r.from = addresses(x),
                "sentToAddresses" => r.sent_to = addresses(x),
                "senderContains" => r.sender_contains = strings(x),
                "subjectContains" => r.subject_contains = strings(x),
                "bodyContains" => r.body_contains = strings(x),
                "hasAttachments" => r.has_attachments = x.as_bool().unwrap_or(false),
                _ if is_off(x) => {}
                other => r.unsupported.push(label(other)),
            }
        }
    }
    if v["exceptions"].as_object().is_some_and(|x| x.values().any(|e| !is_off(e))) {
        r.unsupported.push("excepciones".into());
    }
    if let Some(a) = v["actions"].as_object() {
        for (k, x) in a {
            match k.as_str() {
                "moveToFolder" => r.move_to = x.as_str().unwrap_or("").to_string(),
                "markAsRead" => r.mark_read = x.as_bool().unwrap_or(false),
                "delete" => r.delete = x.as_bool().unwrap_or(false),
                "stopProcessingRules" => r.stop = x.as_bool().unwrap_or(false),
                _ if is_off(x) => {}
                other => r.unsupported.push(label(other)),
            }
        }
    }
    if v["isReadOnly"].as_bool() == Some(true) {
        r.unsupported.push("regla de solo lectura".into());
    }
    r.editable = r.unsupported.is_empty();
    r
}

fn addr_json(list: &[Address]) -> Value {
    Value::Array(
        list.iter()
            .filter(|a| !a.email.trim().is_empty())
            .map(|a| {
                let mut e = json!({ "address": a.email.trim() });
                if !a.name.is_empty() {
                    e["name"] = json!(a.name);
                }
                json!({ "emailAddress": e })
            })
            .collect(),
    )
}

fn clean(list: &[String]) -> Vec<String> {
    list.iter().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
}

pub fn rule_json(r: &MailRule) -> Value {
    let mut c = Map::new();
    let mut put = |k: &str, v: Value| {
        if !is_off(&v) {
            c.insert(k.into(), v);
        }
    };
    put("fromAddresses", addr_json(&r.from));
    put("sentToAddresses", addr_json(&r.sent_to));
    put("senderContains", json!(clean(&r.sender_contains)));
    put("subjectContains", json!(clean(&r.subject_contains)));
    put("bodyContains", json!(clean(&r.body_contains)));
    put("hasAttachments", json!(r.has_attachments));
    let mut a = Map::new();
    if r.delete {
        a.insert("delete".into(), json!(true));
    } else if !r.move_to.is_empty() {
        a.insert("moveToFolder".into(), json!(r.move_to));
    }
    if r.mark_read {
        a.insert("markAsRead".into(), json!(true));
    }
    if r.stop {
        a.insert("stopProcessingRules".into(), json!(true));
    }
    json!({
        "displayName": r.name,
        "sequence": r.priority.max(1),
        "isEnabled": r.enabled,
        "conditions": Value::Object(c),
        "actions": Value::Object(a),
    })
}

fn consent(e: anyhow::Error) -> anyhow::Error {
    let s = e.to_string();
    if s.starts_with("Graph 403") || s.contains("AccessDenied") || s.contains("Access is denied") {
        anyhow::anyhow!(NEED_CONSENT)
    } else {
        e
    }
}

impl GraphClient {
    pub async fn get_rules(&self) -> Result<Vec<MailRule>> {
        if self.is_extra() {
            bail!("Microsoft 365 no permite gestionar desde otra aplicación las reglas de un buzón compartido. Use Outlook en la Web, abriendo ese buzón.");
        }
        let v = self.get(RULES).await.map_err(consent)?;
        let mut rules: Vec<MailRule> = v["value"].as_array().map(|a| a.iter().map(parse_rule).collect()).unwrap_or_default();
        rules.sort_by_key(|r| r.priority);
        Ok(rules)
    }

    pub async fn save_rule(&self, r: &MailRule) -> Result<()> {
        let body = rule_json(r);
        if r.id.is_empty() {
            self.req(Method::POST, RULES, Some(&body)).await.map_err(consent)?;
        } else {
            self.req(Method::PATCH, &format!("{RULES}/{}", r.id), Some(&body)).await.map_err(consent)?;
        }
        Ok(())
    }

    /// Solo activa o desactiva, o cambia el orden (sirve también para reglas que no se pueden editar).
    pub async fn patch_rule(&self, id: &str, enabled: bool, priority: i32) -> Result<()> {
        if id.is_empty() {
            bail!("Regla sin identificador");
        }
        let body = json!({ "isEnabled": enabled, "sequence": priority.max(1) });
        self.req(Method::PATCH, &format!("{RULES}/{id}"), Some(&body)).await.map_err(consent)?;
        Ok(())
    }

    pub async fn delete_rule(&self, id: &str) -> Result<()> {
        self.req(Method::DELETE, &format!("{RULES}/{id}"), None).await.map_err(consent)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn graph_rules_roundtrip() {
        let v = json!({
            "id": "R1", "displayName": "Boletines", "sequence": 3, "isEnabled": true, "hasError": false, "isReadOnly": false,
            "conditions": { "senderContains": ["newsletter"], "fromAddresses": [{"emailAddress": {"name": "Ana", "address": "ana@acme.com"}}],
                            "hasAttachments": false, "importance": null, "sentToMe": false },
            "exceptions": null,
            "actions": { "moveToFolder": "AAMkF", "markAsRead": true, "stopProcessingRules": true, "forwardTo": [], "delete": false }
        });
        let r = parse_rule(&v);
        assert!(r.editable, "{:?}", r.unsupported);
        assert_eq!((r.priority, r.from[0].email.as_str(), r.move_to.as_str()), (3, "ana@acme.com", "AAMkF"));
        assert!(r.mark_read && r.stop && !r.delete && !r.has_attachments);
        let j = rule_json(&r);
        assert_eq!(j["conditions"]["senderContains"][0], "newsletter");
        assert!(j["conditions"].get("hasAttachments").is_none());
        assert_eq!(j["actions"]["moveToFolder"], "AAMkF");
        let mut f = v.clone();
        f["actions"]["forwardTo"] = json!([{"emailAddress": {"address": "x@y.z"}}]);
        f["exceptions"] = json!({"subjectContains": ["urgente"]});
        let r = parse_rule(&f);
        assert!(!r.editable);
        assert!(r.unsupported.contains(&"reenviar".to_string()) && r.unsupported.contains(&"excepciones".to_string()));
    }
}
