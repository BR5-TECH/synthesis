//! One A2A agent card, read into remote agents (RMA-FR-QSLH to RMA-FR-HPKU).
//! A card is untrusted data. An unknown field is ignored.

use serde_json::{json, Value};

use super::conversation::Unavailable;
use super::{AguiInterface, Binding, CardConversation, Draft, Interface, Reason};
use crate::agent_protocols::{auth_scheme_mismatch, check_url, Transport};

/// RMA-FR-POKN: the longest name and description that are kept.
pub const MAX_NAME_CHARS: usize = 120;
pub const MAX_DESCRIPTION_CHARS: usize = 1000;
const MAX_MODES: usize = 20;

/// Text of a card without control characters, cut to `limit` characters.
pub fn clean(text: &str, limit: usize) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(limit)
        .collect::<String>()
        .trim()
        .to_string()
}

fn text(value: &Value, key: &str, limit: usize) -> String {
    clean(value.get(key).and_then(Value::as_str).unwrap_or_default(), limit)
}

fn modes(value: &Value, key: &str) -> Vec<String> {
    value
        .get(key)
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(|m| clean(m, MAX_NAME_CHARS))
                .filter(|m| !m.is_empty())
                .take(MAX_MODES)
                .collect()
        })
        .unwrap_or_default()
}

fn binding_of(name: &str) -> Option<Binding> {
    match name {
        "HTTP+JSON" => Some(Binding::HttpJson),
        "JSONRPC" => Some(Binding::JsonRpc),
        _ => None,
    }
}

fn major_is_one(version: &str) -> bool {
    version.trim().split('.').next() == Some("1")
}

/// RMA-FR-OGBY: the first interface that this application speaks.
fn interface_of(card: &Value) -> Result<Interface, Reason> {
    let Some(items) = card.get("supportedInterfaces").and_then(Value::as_array) else {
        // A card of an earlier protocol version names one `url` and no list.
        return Err(match card.get("protocolVersion") {
            Some(_) => Reason::ProtocolVersionUnsupported,
            None => Reason::NoBinding,
        });
    };
    let mut spoken = items.iter().filter_map(|item| {
        let binding = binding_of(item.get("protocolBinding").and_then(Value::as_str)?)?;
        Some((binding, item))
    });
    let Some(first) = spoken.next() else { return Err(Reason::NoBinding) };
    let (binding, item) = std::iter::once(first)
        .chain(spoken)
        .find(|(_, item)| {
            item.get("protocolVersion").and_then(Value::as_str).is_some_and(major_is_one)
        })
        .ok_or(Reason::ProtocolVersionUnsupported)?;
    let url = check_url(item.get("url").and_then(Value::as_str), Transport::A2aJsonrpc)
        .map_err(|_| Reason::InvalidInterfaceUrl)?;
    Ok(Interface {
        url,
        binding,
        tenant: item
            .get("tenant")
            .and_then(Value::as_str)
            .filter(|t| !t.is_empty())
            .map(str::to_string),
        version: text(item, "protocolVersion", MAX_NAME_CHARS),
    })
}

/// RAC-FR-TCIA: the protocol binding of an AG-UI interface.
pub const AGUI_BINDING: &str = "AG-UI";

/// RAC-FR-TCIA, RAC-FR-XZIY: the first AG-UI interface of a version that this
/// application speaks.
fn agui_of(card: &Value) -> Result<AguiInterface, Unavailable> {
    let items = card.get("supportedInterfaces").and_then(Value::as_array);
    let mut offered = items
        .into_iter()
        .flatten()
        .filter(|i| i.get("protocolBinding").and_then(Value::as_str) == Some(AGUI_BINDING))
        .peekable();
    if offered.peek().is_none() {
        return Err(Unavailable::NoAgui);
    }
    let version = |item: &Value| text(item, "protocolVersion", MAX_NAME_CHARS);
    let item = offered
        .find(|item| matches!(version(item).as_str(), "1.0" | "1.1"))
        .ok_or(Unavailable::AguiVersionUnsupported)?;
    let url = check_url(item.get("url").and_then(Value::as_str), Transport::A2aJsonrpc)
        .map_err(|_| Unavailable::InvalidAguiUrl)?;
    Ok(AguiInterface { url, version: version(item) })
}

/// The conversation part of a card. One card is one agent (RAC-FR-QGJE).
fn conversation_of(card: &Value, card_name: &str) -> CardConversation {
    let agui = agui_of(card);
    let (auth, requires_token) = auth_of(card, None);
    let auth = auth.map(|_| Unavailable::AuthUnsupported);
    CardConversation {
        card_key: card_name.to_string(),
        reason: agui.as_ref().err().copied().or(auth),
        interface: agui.ok(),
        requires_token,
    }
}

/// RMA-FR-HPKU: whether the requirements can be met, and whether they need a
/// token. `requirements` of a skill replace those of the card.
fn auth_of(card: &Value, requirements: Option<&Value>) -> (Option<Reason>, bool) {
    let mut view = json!({});
    if let Some(schemes) = card.get("securitySchemes") {
        view["securitySchemes"] = schemes.clone();
    }
    let own = requirements.filter(|r| r.as_array().is_some_and(|a| !a.is_empty()));
    let listed = own.or_else(|| card.get("securityRequirements")).or_else(|| card.get("security"));
    if let Some(listed) = listed {
        view["securityRequirements"] = listed.clone();
    }
    if auth_scheme_mismatch(&view, true) {
        return (Some(Reason::AuthUnsupported), false);
    }
    (None, auth_scheme_mismatch(&view, false))
}

/// A card that this application can not use: one agent that carries the reason.
pub fn unusable(name: &str, description: &str, reason: Reason) -> Draft {
    let name = clean(name, MAX_NAME_CHARS);
    let name = if name.is_empty() { "Unnamed agent".to_string() } else { name };
    let conversation = CardConversation {
        card_key: name.clone(),
        reason: Some(Unavailable::CardUnreadable),
        ..CardConversation::default()
    };
    Draft {
        key: format!("{name}/"),
        card_name: name.clone(),
        name,
        description: clean(description, MAX_DESCRIPTION_CHARS),
        skill_id: None,
        input_modes: Vec::new(),
        output_modes: Vec::new(),
        interface: None,
        streaming: false,
        requires_token: false,
        reason: Some(reason),
        link_origin: None,
        conversation,
    }
}

/// RMA-FR-VDMT: the agents of one card: one for each skill, or one for a card
/// with no skill.
pub fn agents_of(card: &Value) -> Vec<Draft> {
    let card_name = match text(card, "name", MAX_NAME_CHARS) {
        name if name.is_empty() => "Unnamed agent".to_string(),
        name => name,
    };
    let interface = interface_of(card);
    let conversation = conversation_of(card, &card_name);
    let streaming = card
        .get("capabilities")
        .and_then(|c| c.get("streaming"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let build = |key: String,
                 name: String,
                 description: String,
                 skill_id: Option<String>,
                 input: Vec<String>,
                 output: Vec<String>,
                 requirements: Option<&Value>| {
        let (auth_reason, requires_token) = auth_of(card, requirements);
        let defaulted = |own: Vec<String>, key: &str| {
            let own = if own.is_empty() { modes(card, key) } else { own };
            if own.is_empty() {
                vec!["text/plain".to_string()]
            } else {
                own
            }
        };
        Draft {
            key,
            name,
            description,
            card_name: card_name.clone(),
            skill_id,
            input_modes: defaulted(input, "defaultInputModes"),
            output_modes: defaulted(output, "defaultOutputModes"),
            interface: interface.clone().ok(),
            streaming,
            requires_token,
            reason: interface.as_ref().err().copied().or(auth_reason),
            link_origin: None,
            conversation: conversation.clone(),
        }
    };
    let skills: Vec<Draft> = card
        .get("skills")
        .and_then(Value::as_array)
        .map(|skills| {
            skills
                .iter()
                .filter_map(|skill| {
                    let id = skill.get("id").and_then(Value::as_str).filter(|id| !id.is_empty())?;
                    let name = match text(skill, "name", MAX_NAME_CHARS) {
                        name if name.is_empty() => clean(id, MAX_NAME_CHARS),
                        name => name,
                    };
                    Some(build(
                        format!("{card_name}/{id}"),
                        name,
                        text(skill, "description", MAX_DESCRIPTION_CHARS),
                        Some(id.to_string()),
                        modes(skill, "inputModes"),
                        modes(skill, "outputModes"),
                        skill.get("securityRequirements").or_else(|| skill.get("security")),
                    ))
                })
                .collect()
        })
        .unwrap_or_default();
    if !skills.is_empty() {
        return skills;
    }
    vec![build(
        format!("{card_name}/"),
        card_name.clone(),
        text(card, "description", MAX_DESCRIPTION_CHARS),
        None,
        Vec::new(),
        Vec::new(),
        None,
    )]
}

#[cfg(test)]
mod tests {
    use super::*;

    // RMA-FR-QSLH, RMA-FR-OGBY, RMA-FR-HPKU, RMA-FR-ANXE, RMA-FR-POKN: a card
    // that can not be used stays in the list with the reason, and its texts are
    // cleaned and cut.
    #[test]
    fn a_card_that_cannot_be_used_names_the_reason() {
        let base = json!({
            "name": "A\u{7}",
            "description": "d".repeat(2000),
            "supportedInterfaces": [
                { "url": "https://a.example", "protocolBinding": "GRPC", "protocolVersion": "1.0" },
                { "url": "https://a.example/rpc", "protocolBinding": "JSONRPC", "protocolVersion": "1.0" },
            ],
        });
        let drafts = agents_of(&base);
        assert_eq!((drafts[0].name.as_str(), drafts[0].reason), ("A", None));
        assert_eq!(drafts[0].description.chars().count(), MAX_DESCRIPTION_CHARS);
        assert_eq!(drafts[0].interface.as_ref().map(|i| i.binding), Some(Binding::JsonRpc));
        assert_eq!(drafts[0].input_modes, ["text/plain"]);
        let interface = |url: &str, binding: &str, version: &str| json!([{ "url": url, "protocolBinding": binding, "protocolVersion": version }]);
        let secure = "https://a.example";
        for (field, value, expected) in [
            ("supportedInterfaces", interface(secure, "GRPC", "1.0"), Reason::NoBinding),
            (
                "supportedInterfaces",
                interface(secure, "JSONRPC", "0.3"),
                Reason::ProtocolVersionUnsupported,
            ),
            (
                "supportedInterfaces",
                interface("http://a.example", "JSONRPC", "1.0"),
                Reason::InvalidInterfaceUrl,
            ),
            (
                "securityRequirements",
                json!([{ "schemes": { "oauth": {} } }]),
                Reason::AuthUnsupported,
            ),
        ] {
            let mut card = base.clone();
            card[field] = value.clone();
            card["securitySchemes"] = json!({ "oauth": { "oauth2SecurityScheme": {} } });
            assert_eq!(agents_of(&card)[0].reason, Some(expected), "{value}");
        }
    }
}
