//! What one address gives: a card, a list of cards, an OASF record, or a list
//! of records (RMA-FR-CJUG, RMA-FR-MCQF to RMA-FR-KEVO).

use std::collections::HashMap;

use base64::Engine as _;
use serde_json::Value;
use sha2::{Digest as _, Sha256, Sha384, Sha512};

use super::card::{agents_of, clean, unusable, MAX_NAME_CHARS};
use super::{Draft, Reason};

/// The most agents one address gives.
pub const MAX_AGENTS: usize = 200;

/// The document holds no card and no record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotACatalog;

/// Why a linked card was not read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkError {
    /// This computer does not trust the origin of the link.
    Untrusted(String),
    Failed,
}

/// Reads the document behind a link of a record.
pub type Linked<'a> = dyn FnMut(&str) -> Result<Vec<u8>, LinkError> + 'a;

enum Entry<'a> {
    Card(&'a Value),
    Record(&'a Value),
}

fn entry_of(value: &Value) -> Option<Entry<'_>> {
    let object = value.as_object()?;
    let has = |key: &str| object.contains_key(key);
    let record = has("schema_version")
        && !has("supportedInterfaces")
        && (has("modules") || has("locators") || has("authors"));
    if record {
        return Some(Entry::Record(value));
    }
    let card = has("name") && (has("supportedInterfaces") || has("skills") || has("capabilities"));
    card.then_some(Entry::Card(value))
}

/// The agents of one document. An empty list is a catalog with no agent.
pub fn read_catalog(body: &[u8], linked: &mut Linked<'_>) -> Result<Vec<Draft>, NotACatalog> {
    let document: Value = serde_json::from_slice(body).map_err(|_| NotACatalog)?;
    let items: Vec<&Value> = match &document {
        Value::Array(items) => items.iter().collect(),
        other => vec![other],
    };
    let entries: Vec<Entry<'_>> = items.iter().filter_map(|item| entry_of(item)).collect();
    if entries.is_empty() && !items.is_empty() {
        return Err(NotACatalog);
    }
    let mut drafts = Vec::new();
    // Where each card starts, so cards of one name are told apart.
    let mut starts = Vec::new();
    for entry in entries {
        starts.push(drafts.len());
        match entry {
            Entry::Card(card) => drafts.extend(agents_of(card)),
            Entry::Record(record) => drafts.extend(agents_of_record(record, linked)),
        }
        if drafts.len() >= MAX_AGENTS {
            break;
        }
    }
    drafts.truncate(MAX_AGENTS);
    tell_cards_apart(&mut drafts, &starts);
    tell_apart(&mut drafts);
    Ok(drafts)
}

/// RAC-FR-QGJE: two cards with one name are told apart by their AG-UI address.
fn tell_cards_apart(drafts: &mut [Draft], starts: &[usize]) {
    let name_of = |drafts: &[Draft], at: usize| drafts.get(at).map(|d| d.card_name.clone());
    let mut count: HashMap<String, usize> = HashMap::new();
    for start in starts {
        if let Some(name) = name_of(drafts, *start) {
            *count.entry(name).or_default() += 1;
        }
    }
    let mut taken: Vec<String> = Vec::new();
    for (index, start) in starts.iter().enumerate() {
        let end = starts.get(index + 1).copied().unwrap_or(drafts.len()).min(drafts.len());
        let Some(name) = name_of(drafts, *start) else { continue };
        if count.get(&name).copied().unwrap_or(0) < 2 {
            continue;
        }
        let first = &drafts[*start];
        let address = first
            .conversation
            .interface
            .as_ref()
            .map(|i| i.url.clone())
            .or_else(|| first.interface.as_ref().map(|i| i.url.clone()));
        let mut key = match address {
            Some(address) => format!("{name}@{address}"),
            None => name.clone(),
        };
        let mut times = 1;
        while taken.contains(&key) {
            times += 1;
            key = format!("{name}#{times}");
        }
        taken.push(key.clone());
        for draft in &mut drafts[*start..end] {
            draft.conversation.card_key = key.clone();
        }
    }
}

/// RMA-FR-SIPA: two agents with one key are told apart by their interface.
fn tell_apart(drafts: &mut [Draft]) {
    let mut count: HashMap<String, usize> = HashMap::new();
    for draft in drafts.iter() {
        *count.entry(draft.key.clone()).or_default() += 1;
    }
    let mut seen: HashMap<String, usize> = HashMap::new();
    for draft in drafts.iter_mut() {
        if count.get(&draft.key).copied().unwrap_or(0) < 2 {
            continue;
        }
        if let Some(interface) = &draft.interface {
            draft.key = format!("{}@{}", draft.key, interface.url);
        }
        let times = seen.entry(draft.key.clone()).or_default();
        *times += 1;
        if *times > 1 {
            draft.key = format!("{}#{times}", draft.key);
        }
    }
}

/// RMA-FR-MCQF: the A2A modules of a record.
fn a2a_modules(record: &Value) -> impl Iterator<Item = &Value> {
    record.get("modules").and_then(Value::as_array).into_iter().flatten().filter(|module| {
        module
            .get("name")
            .and_then(Value::as_str)
            .is_some_and(|name| name == "a2a" || name.ends_with("/a2a"))
    })
}

/// RMA-FR-RWEG: whether `bytes` agree with an OCI digest, `<algorithm>:<hex>`.
pub fn digest_matches(digest: &str, bytes: &[u8]) -> bool {
    let Some((algorithm, expected)) = digest.split_once(':') else { return false };
    let actual = match algorithm {
        "sha256" => hex(&Sha256::digest(bytes)),
        "sha384" => hex(&Sha384::digest(bytes)),
        "sha512" => hex(&Sha512::digest(bytes)),
        _ => return false,
    };
    actual.eq_ignore_ascii_case(expected)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

enum CardFailure {
    Reason(Reason),
    Untrusted(String),
}

fn card_json(bytes: &[u8]) -> Result<Value, CardFailure> {
    serde_json::from_slice::<Value>(bytes)
        .ok()
        .filter(Value::is_object)
        .ok_or(CardFailure::Reason(Reason::CardUnreadable))
}

/// RMA-FR-ZTHA: the card of one module, in each form the schema versions 1.0 to
/// 1.2 permit. `None` where the module holds none.
fn card_of_module(module: &Value, linked: &mut Linked<'_>) -> Option<Result<Value, CardFailure>> {
    if let Some(artifact) = module.get("artifact").filter(|a| a.is_object()) {
        if let Some(data) = artifact.get("data").and_then(Value::as_str) {
            let bytes = base64::engine::general_purpose::STANDARD.decode(data.trim());
            return Some(match bytes {
                Ok(bytes) => card_json(&bytes),
                Err(_) => Err(CardFailure::Reason(Reason::CardUnreadable)),
            });
        }
        if let Some(json) = artifact.get("json").filter(|j| j.is_object()) {
            return Some(Ok(json.clone()));
        }
        let urls: Vec<&str> = artifact
            .get("urls")
            .and_then(Value::as_array)
            .map(|urls| urls.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        if !urls.is_empty() {
            return Some(linked_card(artifact, &urls, linked));
        }
    }
    let data = module.get("data").and_then(|d| d.get("card_data")).filter(|c| c.is_object())?;
    Some(Ok(data.clone()))
}

fn linked_card(
    artifact: &Value,
    urls: &[&str],
    linked: &mut Linked<'_>,
) -> Result<Value, CardFailure> {
    let digest = artifact.get("digest").and_then(Value::as_str).unwrap_or_default();
    let mut failure = CardFailure::Reason(Reason::CardUnreadable);
    for url in urls.iter().take(3) {
        match linked(url) {
            Ok(bytes) if digest_matches(digest, &bytes) => return card_json(&bytes),
            Ok(_) => return Err(CardFailure::Reason(Reason::DigestMismatch)),
            Err(LinkError::Untrusted(origin)) => failure = CardFailure::Untrusted(origin),
            Err(LinkError::Failed) => {}
        }
    }
    Err(failure)
}

/// RMA-FR-NJBS: the agents of one record, or one entry with the reason.
fn agents_of_record(record: &Value, linked: &mut Linked<'_>) -> Vec<Draft> {
    let text = |key: &str| record.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
    let name = clean(&text("name"), MAX_NAME_CHARS);
    let refused = |reason| vec![unusable(&name, &text("description"), reason)];
    if text("schema_version").split('.').next() != Some("1") {
        return refused(Reason::NoA2aCard);
    }
    for module in a2a_modules(record) {
        match card_of_module(module, linked) {
            None => continue,
            Some(Ok(card)) => return agents_of(&card),
            Some(Err(CardFailure::Reason(reason))) => return refused(reason),
            Some(Err(CardFailure::Untrusted(origin))) => {
                let mut draft = unusable(&name, &text("description"), Reason::UntrustedHost);
                draft.link_origin = Some(origin);
                return vec![draft];
            }
        }
    }
    refused(Reason::NoA2aCard)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn card() -> Value {
        json!({
            "name": "Scribe",
            "supportedInterfaces": [
                { "url": "https://a.example/a2a", "protocolBinding": "JSONRPC", "protocolVersion": "1.0" },
            ],
            "skills": [{ "id": "write", "name": "Write" }, { "id": "edit", "name": "Edit" }],
        })
    }

    fn record(version: &str, module: Value) -> Value {
        json!({ "schema_version": version, "name": "scribe-record", "description": "d",
                "modules": [{ "name": "skills/other", "data": {} }, module] })
    }

    fn read(document: &Value, linked: &mut Linked<'_>) -> Vec<Draft> {
        read_catalog(document.to_string().as_bytes(), linked).expect("a catalog")
    }

    // RMA-FR-MCQF, RMA-FR-ZTHA, RMA-FR-RWEG, RMA-FR-NJBS, RMA-FR-KEVO: each form
    // of the A2A module of the schema versions 1.0 to 1.2 gives the agents of
    // its card. A record with no usable card stays with the reason.
    #[test]
    fn a_record_gives_the_agents_of_its_card() {
        let bytes = card().to_string().into_bytes();
        let digest = format!("sha256:{}", hex(&Sha256::digest(&bytes)));
        let encoded = base64::engine::general_purpose::STANDARD.encode(&bytes);
        let link = |url: &str, digest: &str| json!({ "name": "integration/a2a", "artifact": { "urls": [url], "digest": digest } });
        let mut linked = |url: &str| match url {
            "https://a.example/card.json" => Ok(bytes.clone()),
            "https://b.example/card.json" => Err(LinkError::Untrusted("https://b.example".into())),
            _ => Err(LinkError::Failed),
        };
        let direct = read(&card(), &mut linked);
        assert_eq!(direct.len(), 2);
        for (version, module) in [
            ("1.0.0", json!({ "name": "integration/a2a", "data": { "card_data": card() } })),
            ("1.1.0", json!({ "name": "a2a", "data": { "card_data": card() } })),
            ("1.1.0", json!({ "name": "integration/a2a", "artifact": { "data": encoded } })),
            ("1.2.0", json!({ "name": "integration/a2a", "artifact": { "json": card() } })),
            ("1.2.0", link("https://a.example/card.json", &digest)),
        ] {
            assert_eq!(read(&record(version, module.clone()), &mut linked), direct, "{module}");
        }
        for (module, expected) in [
            (json!({ "name": "skills/mcp", "data": {} }), Reason::NoA2aCard),
            (json!({ "name": "a2a", "data": {} }), Reason::NoA2aCard),
            (link("https://a.example/card.json", "sha256:00"), Reason::DigestMismatch),
            (link("https://c.example/card.json", &digest), Reason::CardUnreadable),
            (json!({ "name": "a2a", "artifact": { "data": "%%" } }), Reason::CardUnreadable),
            (link("https://b.example/card.json", &digest), Reason::UntrustedHost),
        ] {
            let drafts = read(&record("1.2.0", module.clone()), &mut linked);
            let got: Vec<_> = drafts.iter().map(|d| (d.name.as_str(), d.reason)).collect();
            assert_eq!(got, [("scribe-record", Some(expected))], "{module}");
        }
        // A list of records gives the agents of each.
        let list = json!([
            record("1.2.0", json!({ "name": "a2a", "artifact": { "json": card() } })),
            record("1.2.0", json!({ "name": "none" })),
        ]);
        assert_eq!(read(&list, &mut linked).len(), 3);
        for document in [json!({ "other": true }), json!("text"), json!([1])] {
            let result = read_catalog(document.to_string().as_bytes(), &mut linked);
            assert_eq!(result, Err(NotACatalog), "{document}");
        }
    }
}
