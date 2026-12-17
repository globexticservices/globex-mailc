//! Reglas de la bandeja de entrada en EWS (GetInboxRules / UpdateInboxRules, Exchange 2010 SP1 o posterior).
use anyhow::{anyhow, bail, Result};
use roxmltree::Node;

use super::xml::*;
use super::{EwsClient, WELL_KNOWN};
use crate::models::{Address, MailRule};

/// Error que indica que el buzón tiene reglas de Outlook que solo funcionan en el cliente: al guardar
/// desde aquí, Exchange las eliminaría. La interfaz pide confirmación y repite con `force`.
pub const OUTLOOK_BLOB: &str = "OUTLOOK_BLOB";

fn label(tag: &str) -> String {
    match tag {
        "Categories" => "categorías",
        "ContainsHeaderStrings" => "el encabezado contiene",
        "ContainsRecipientStrings" => "el destinatario contiene",
        "ContainsSubjectOrBodyStrings" => "el asunto o el cuerpo contienen",
        "FlaggedForAction" => "marcado para",
        "FromConnectedAccounts" => "cuenta conectada",
        "Importance" => "importancia",
        "IsMeetingRequest" | "IsMeetingResponse" => "convocatorias",
        "NotSentToMe" => "no enviado a mí",
        "SentCcMe" => "con copia a mí",
        "SentOnlyToMe" => "enviado solo a mí",
        "SentToMe" => "enviado a mí",
        "SentToOrCcMe" => "enviado o con copia a mí",
        "Sensitivity" => "confidencialidad",
        "WithinDateRange" => "intervalo de fechas",
        "WithinSizeRange" => "tamaño",
        "AssignCategories" => "asignar categorías",
        "CopyToFolder" => "copiar a una carpeta",
        "ForwardAsAttachmentToRecipients" | "ForwardToRecipients" => "reenviar",
        "MarkImportance" => "marcar la importancia",
        "PermanentDelete" => "eliminar permanentemente",
        "RedirectToRecipients" => "redirigir",
        "SendSMSAlertToRecipients" => "aviso por SMS",
        "ServerReplyWithMessage" => "responder con un mensaje",
        other => return other.to_string(),
    }
    .to_string()
}

fn strings(n: Node) -> Vec<String> {
    children(n, "String").filter_map(|s| s.text()).map(|s| s.to_string()).collect()
}

fn addresses(n: Node) -> Vec<Address> {
    children(n, "Address").map(|a| Address { name: text(a, "Name"), email: text(a, "EmailAddress") }).collect()
}

/// Valor «vacío» de un predicado o acción: false o sin contenido.
fn is_off(n: Node) -> bool {
    let t = n.text().unwrap_or("").trim();
    (t.is_empty() || t == "false") && !n.children().any(|c| c.is_element()) && n.attributes().len() == 0
}

/// Interpreta un elemento t:Rule. La carpeta de destino distinguida (p. ej. «inbox») se devuelve como `dist:inbox`.
pub fn parse_rule(n: Node) -> MailRule {
    let mut r = MailRule {
        id: text(n, "RuleId"),
        name: text(n, "DisplayName"),
        priority: text(n, "Priority").parse().unwrap_or(1),
        enabled: text(n, "IsEnabled") == "true",
        in_error: text(n, "IsInError") == "true",
        editable: true,
        ..Default::default()
    };
    if text(n, "IsNotSupported") == "true" {
        r.unsupported.push("regla de Outlook no compatible con el servidor".into());
    }
    if let Some(c) = child(n, "Conditions") {
        for p in elements(c) {
            match p.tag_name().name() {
                "FromAddresses" => r.from = addresses(p),
                "SentToAddresses" => r.sent_to = addresses(p),
                "ContainsSenderStrings" => r.sender_contains = strings(p),
                "ContainsSubjectStrings" => r.subject_contains = strings(p),
                "ContainsBodyStrings" => r.body_contains = strings(p),
                "HasAttachments" => r.has_attachments = p.text() == Some("true"),
                _ if is_off(p) => {}
                other => r.unsupported.push(label(other)),
            }
        }
    }
    if let Some(x) = child(n, "Exceptions") {
        if elements(x).any(|p| !is_off(p)) {
            r.unsupported.push("excepciones".into());
        }
    }
    if let Some(a) = child(n, "Actions") {
        for p in elements(a) {
            match p.tag_name().name() {
                "MoveToFolder" => {
                    if let Some(f) = child(p, "FolderId") {
                        r.move_to = f.attribute("Id").unwrap_or("").to_string();
                    } else if let Some(f) = child(p, "DistinguishedFolderId") {
                        r.move_to = format!("dist:{}", f.attribute("Id").unwrap_or(""));
                    }
                }
                "MarkAsRead" => r.mark_read = p.text() == Some("true"),
                "Delete" => r.delete = p.text() == Some("true"),
                "StopProcessingRules" => r.stop = p.text() == Some("true"),
                _ if is_off(p) => {}
                other => r.unsupported.push(label(other)),
            }
        }
    }
    r.editable = r.unsupported.is_empty();
    r
}

fn strings_xml(tag: &str, list: &[String]) -> String {
    let items: String = list
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(|s| format!("<t:String>{}</t:String>", esc(s)))
        .collect();
    if items.is_empty() { String::new() } else { format!("<t:{tag}>{items}</t:{tag}>") }
}

fn addresses_xml(tag: &str, list: &[Address]) -> String {
    let items: String = list
        .iter()
        .filter(|a| !a.email.trim().is_empty())
        .map(|a| {
            let rt = if a.email.starts_with('/') { "EX" } else { "SMTP" };
            let name = if a.name.is_empty() { String::new() } else { format!("<t:Name>{}</t:Name>", esc(&a.name)) };
            format!("<t:Address>{name}<t:EmailAddress>{}</t:EmailAddress><t:RoutingType>{rt}</t:RoutingType></t:Address>", esc(a.email.trim()))
        })
        .collect();
    if items.is_empty() { String::new() } else { format!("<t:{tag}>{items}</t:{tag}>") }
}

/// t:Rule para crear (`with_id` = false) o modificar una regla. El orden de los elementos es el del esquema.
pub fn rule_xml(r: &MailRule, with_id: bool) -> String {
    let id = if with_id { format!("<t:RuleId>{}</t:RuleId>", esc(&r.id)) } else { String::new() };
    let mut cond = String::new();
    cond += &strings_xml("ContainsBodyStrings", &r.body_contains);
    cond += &strings_xml("ContainsSenderStrings", &r.sender_contains);
    cond += &strings_xml("ContainsSubjectStrings", &r.subject_contains);
    cond += &addresses_xml("FromAddresses", &r.from);
    if r.has_attachments {
        cond += "<t:HasAttachments>true</t:HasAttachments>";
    }
    cond += &addresses_xml("SentToAddresses", &r.sent_to);
    let mut act = String::new();
    if r.delete {
        act += "<t:Delete>true</t:Delete>";
    }
    if r.mark_read {
        act += "<t:MarkAsRead>true</t:MarkAsRead>";
    }
    if !r.move_to.is_empty() && !r.delete {
        act += &match r.move_to.strip_prefix("dist:") {
            Some(d) => format!(r#"<t:MoveToFolder><t:DistinguishedFolderId Id="{}"/></t:MoveToFolder>"#, esc(d)),
            None => format!(r#"<t:MoveToFolder><t:FolderId Id="{}"/></t:MoveToFolder>"#, esc(&r.move_to)),
        };
    }
    if r.stop {
        act += "<t:StopProcessingRules>true</t:StopProcessingRules>";
    }
    format!(
        "<t:Rule>{id}<t:DisplayName>{}</t:DisplayName><t:Priority>{}</t:Priority><t:IsEnabled>{}</t:IsEnabled><t:Conditions>{cond}</t:Conditions><t:Exceptions/><t:Actions>{act}</t:Actions></t:Rule>",
        esc(&r.name),
        r.priority.max(1),
        r.enabled
    )
}

/// Comprueba la respuesta de GetInboxRules/UpdateInboxRules (no usan *ResponseMessage).
fn check(doc: &roxmltree::Document, op: &str) -> Result<()> {
    if let Some(fault) = doc.descendants().find(|n| is(n, "Fault")) {
        let msg = find(fault, "faultstring").and_then(|n| n.text()).unwrap_or("error SOAP");
        bail!("Exchange: {msg}");
    }
    let resp = doc
        .descendants()
        .find(|n| is(n, &format!("{op}Response")))
        .ok_or_else(|| anyhow!("Respuesta de Exchange no reconocida ({op})"))?;
    if resp.attribute("ResponseClass") == Some("Error") {
        let code = text(resp, "ResponseCode");
        if code == "ErrorOutlookRuleBlobExists" {
            bail!(OUTLOOK_BLOB);
        }
        let detail: Vec<String> = resp
            .descendants()
            .filter(|n| is(n, "ErrorMessage"))
            .filter_map(|n| n.text())
            .map(|s| s.to_string())
            .collect();
        let msg = if detail.is_empty() { text(resp, "MessageText") } else { detail.join(" ") };
        bail!("Exchange: {msg} ({code})");
    }
    Ok(())
}

impl EwsClient {
    pub async fn get_rules(&self) -> Result<Vec<MailRule>> {
        let resp = self.call("<m:GetInboxRules/>").await?;
        let doc = roxmltree::Document::parse(&resp)?;
        check(&doc, "GetInboxRules")?;
        let mut rules: Vec<MailRule> = doc.descendants().filter(|n| is(n, "Rule")).map(parse_rule).collect();
        for r in rules.iter_mut() {
            if let Some(d) = r.move_to.strip_prefix("dist:") {
                if let Some((_, kind)) = WELL_KNOWN.iter().find(|(wk, _)| *wk == d) {
                    if let Some(id) = self.well_known(kind) {
                        r.move_to = id;
                    }
                }
            }
        }
        rules.sort_by_key(|r| r.priority);
        Ok(rules)
    }

    async fn update_rules(&self, op: &str, force: bool) -> Result<()> {
        let body = format!(
            "<m:UpdateInboxRules><m:RemoveOutlookRuleBlob>{force}</m:RemoveOutlookRuleBlob><m:Operations>{op}</m:Operations></m:UpdateInboxRules>"
        );
        let resp = self.call(&body).await?;
        let doc = roxmltree::Document::parse(&resp)?;
        check(&doc, "UpdateInboxRules")
    }

    /// Crea (id vacío) o modifica una regla.
    pub async fn save_rule(&self, r: &MailRule, force: bool) -> Result<()> {
        let op = if r.id.is_empty() {
            format!("<t:CreateRuleOperation>{}</t:CreateRuleOperation>", rule_xml(r, false))
        } else {
            format!("<t:SetRuleOperation>{}</t:SetRuleOperation>", rule_xml(r, true))
        };
        self.update_rules(&op, force).await
    }

    pub async fn delete_rule(&self, id: &str, force: bool) -> Result<()> {
        let op = format!("<t:DeleteRuleOperation><t:RuleId>{}</t:RuleId></t:DeleteRuleOperation>", esc(id));
        self.update_rules(&op, force).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_build_rules() {
        let xml = r#"<s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/"><s:Body>
        <GetInboxRulesResponse ResponseClass="Success" xmlns="http://schemas.microsoft.com/exchange/services/2006/messages"><ResponseCode>NoError</ResponseCode>
        <OutlookRuleBlobExists>false</OutlookRuleBlobExists><InboxRules>
          <Rule xmlns="http://schemas.microsoft.com/exchange/services/2006/types"><RuleId>AQAAAA1</RuleId><DisplayName>Facturas &amp; albaranes</DisplayName>
            <Priority>2</Priority><IsEnabled>true</IsEnabled>
            <Conditions><FromAddresses><Address><Name>ACME</Name><EmailAddress>facturas@acme.com</EmailAddress><RoutingType>SMTP</RoutingType></Address></FromAddresses>
              <ContainsSubjectStrings><String>Factura</String><String>Albarán</String></ContainsSubjectStrings></Conditions>
            <Exceptions/>
            <Actions><MarkAsRead>true</MarkAsRead><MoveToFolder><FolderId Id="AAMk=" ChangeKey="x"/></MoveToFolder><StopProcessingRules>true</StopProcessingRules></Actions></Rule>
          <Rule xmlns="http://schemas.microsoft.com/exchange/services/2006/types"><RuleId>AQAAAA2</RuleId><DisplayName>Reenviar</DisplayName><Priority>1</Priority><IsEnabled>false</IsEnabled>
            <Conditions><SentOnlyToMe>true</SentOnlyToMe></Conditions>
            <Exceptions><ContainsSubjectStrings><String>x</String></ContainsSubjectStrings></Exceptions>
            <Actions><ForwardToRecipients><Address><EmailAddress>a@b.c</EmailAddress></Address></ForwardToRecipients></Actions></Rule>
        </InboxRules></GetInboxRulesResponse></s:Body></s:Envelope>"#;
        let doc = roxmltree::Document::parse(xml).unwrap();
        check(&doc, "GetInboxRules").unwrap();
        let rules: Vec<MailRule> = doc.descendants().filter(|n| is(n, "Rule")).map(parse_rule).collect();
        let r = &rules[0];
        assert_eq!(r.name, "Facturas & albaranes");
        assert!(r.enabled && r.editable && r.mark_read && r.stop && !r.delete);
        assert_eq!(r.from[0].email, "facturas@acme.com");
        assert_eq!(r.subject_contains, vec!["Factura", "Albarán"]);
        assert_eq!(r.move_to, "AAMk=");
        let o = &rules[1];
        assert!(!o.editable && !o.enabled);
        assert_eq!(o.unsupported, vec!["enviado solo a mí", "excepciones", "reenviar"]);

        // Construcción: orden del esquema y escapado
        let x = rule_xml(r, true);
        assert!(x.starts_with("<t:Rule><t:RuleId>AQAAAA1</t:RuleId><t:DisplayName>Facturas &amp; albaranes</t:DisplayName><t:Priority>2</t:Priority>"));
        let c = x.find("ContainsSubjectStrings").unwrap();
        let f = x.find("FromAddresses").unwrap();
        assert!(c < f);
        let m = x.find("<t:MarkAsRead>").unwrap();
        let mv = x.find("<t:MoveToFolder>").unwrap();
        let st = x.find("<t:StopProcessingRules>").unwrap();
        assert!(m < mv && mv < st);
        assert!(x.contains(r#"<t:FolderId Id="AAMk="/>"#));
        assert!(!rule_xml(r, false).contains("RuleId"));
        // Eliminar excluye mover
        let d = MailRule { delete: true, move_to: "X".into(), sender_contains: vec!["@spam.com".into()], ..Default::default() };
        let x = rule_xml(&d, false);
        assert!(x.contains("<t:Delete>true</t:Delete>") && !x.contains("MoveToFolder") && x.contains("ContainsSenderStrings"));
    }

    #[test]
    fn outlook_blob_error() {
        let xml = r#"<s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/"><s:Body>
          <UpdateInboxRulesResponse ResponseClass="Error" xmlns="http://schemas.microsoft.com/exchange/services/2006/messages">
          <MessageText>blob</MessageText><ResponseCode>ErrorOutlookRuleBlobExists</ResponseCode></UpdateInboxRulesResponse></s:Body></s:Envelope>"#;
        let doc = roxmltree::Document::parse(xml).unwrap();
        assert_eq!(check(&doc, "UpdateInboxRules").unwrap_err().to_string(), OUTLOOK_BLOB);
    }
}
