//! A2A verification: read the Agent Card and keep its summary
//! (PAB-FR-PEXH, PAB-FR-YIRK, PAB-FR-XUEH, PAB-FR-WMQE).

use std::time::Duration;

use serde_json::Value;

use super::*;

/// The path of the Agent Card under the agent URL (PAB-FR-PEXH).
pub const AGENT_CARD_PATH: &str = "/.well-known/agent-card.json";

/// PAB-FR-PEXH: how the card is read. A seam, so the rules below are testable
/// without a network.
pub trait CardFetcher: Send + Sync {
    /// The card's body, or a typed error of PAB-FR-RLOE.
    fn fetch(&self, url: &str, bearer: Option<&str>, timeout: Duration) -> Result<String, String>;
}

/// The production fetcher: one `GET` through the shared TLS configuration
/// (AAP-FR-WMCX), with the bearer header for a `bearer` backend
/// (PAB-FR-NYOG).
pub struct HttpCardFetcher;

impl CardFetcher for HttpCardFetcher {
    fn fetch(&self, url: &str, bearer: Option<&str>, timeout: Duration) -> Result<String, String> {
        let mut request = crate::http::Request::get(url, timeout)
            .header("accept", "application/json")
            .header("a2a-version", "1.0");
        if let Some(secret) = bearer {
            request = request.bearer(secret);
        }
        let response = request.send().map_err(|e| http_failure(&e))?;
        response.text().map(str::to_string).map_err(|_| ERR_NOT_AN_A2A_AGENT.to_string())
    }
}

/// PAB-FR-RLOE: the typed error of a failed card request. It names a kind and
/// never the URL or the text of the client.
pub fn http_failure(error: &crate::http::HttpError) -> String {
    use crate::http::HttpError;
    match error {
        HttpError::Status(401 | 403) => ERR_REJECTED.into(),
        HttpError::Timeout => ERR_TIMED_OUT.into(),
        HttpError::Tls(failure) => failure.wire(),
        // Only the gate of GitHub gives a limit, and no agent goes through it.
        HttpError::Transport | HttpError::Client | HttpError::GithubLimited(_) => {
            ERR_UNREACHABLE.into()
        }
        HttpError::Status(_) | HttpError::Redirect | HttpError::TooLarge | HttpError::Body => {
            ERR_NOT_AN_A2A_AGENT.into()
        }
    }
}

/// The card URL of an agent URL.
pub fn card_url(agent_url: &str) -> String {
    format!("{}{AGENT_CARD_PATH}", agent_url.trim_end_matches('/'))
}

fn text(value: &Value, key: &str) -> String {
    value.get(key).and_then(Value::as_str).unwrap_or_default().to_string()
}

fn texts(value: &Value, key: &str) -> Vec<String> {
    value
        .get(key)
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(Value::as_str).map(str::to_string).collect())
        .unwrap_or_default()
}

/// EAA-FR-CKRV: whether a protocol version has the major version 1.
fn major_is_one(version: &str) -> bool {
    version.trim().split('.').next().is_some_and(|major| major.trim() == "1")
}

/// PAB-FR-WMQE: the type of one security scheme of an A2A 1.0 card, and,
/// for an HTTP scheme, its `scheme`. The older flat shape with a `type`
/// field is also read.
fn scheme_type(scheme: &Value) -> (String, Option<String>) {
    const KINDS: [(&str, &str); 5] = [
        ("apiKeySecurityScheme", "apiKey"),
        ("httpAuthSecurityScheme", "http"),
        ("oauth2SecurityScheme", "oauth2"),
        ("openIdConnectSecurityScheme", "openIdConnect"),
        ("mtlsSecurityScheme", "mutualTls"),
    ];
    for (key, kind) in KINDS {
        if let Some(inner) = scheme.get(key) {
            let http_scheme = inner.get("scheme").and_then(Value::as_str).map(str::to_lowercase);
            return (kind.to_string(), http_scheme);
        }
    }
    let kind = scheme.get("type").and_then(Value::as_str).unwrap_or("unknown").to_string();
    let http_scheme = scheme.get("scheme").and_then(Value::as_str).map(str::to_lowercase);
    (kind, http_scheme)
}

/// PAB-FR-WMQE: the scheme names of each security requirement. A 1.0
/// requirement is `{ "schemes": { <name>: … } }`; the older form names the
/// schemes as its own keys.
fn requirements(card: &Value) -> Vec<Vec<String>> {
    let list = card.get("securityRequirements").or_else(|| card.get("security"));
    let Some(items) = list.and_then(Value::as_array) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(Value::as_object)
        .map(|requirement| {
            let names = match requirement.get("schemes").and_then(Value::as_object) {
                Some(schemes) => schemes,
                None => requirement,
            };
            names.keys().cloned().collect()
        })
        .collect()
}

/// PAB-FR-WMQE: whether the card asks for a sign-in that `bearer` (or `none`)
/// does not satisfy.
pub fn auth_scheme_mismatch(card: &Value, bearer: bool) -> bool {
    let required = requirements(card);
    // An empty requirement object needs no sign-in at all.
    if required.is_empty() || required.iter().any(Vec::is_empty) {
        return false;
    }
    if !bearer {
        return true;
    }
    let schemes = card.get("securitySchemes").and_then(Value::as_object);
    let is_bearer = |name: &String| {
        schemes.and_then(|s| s.get(name)).is_some_and(|scheme| {
            let (kind, http_scheme) = scheme_type(scheme);
            kind == "http" && http_scheme.as_deref() == Some("bearer")
        })
    };
    !required.iter().any(|names| names.iter().all(is_bearer))
}

/// What a card verification gives: the summary and its warnings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifiedCard {
    pub summary: A2aCardSummary,
    pub warnings: Vec<String>,
}

/// PAB-FR-PEXH / PAB-FR-YIRK / PAB-FR-XUEH / PAB-FR-WMQE: read the card body of
/// the backend at `backend_url`.
pub fn summarize_card(body: &str, backend_url: &str, bearer: bool) -> Result<VerifiedCard, String> {
    let card: Value = serde_json::from_str(body).map_err(|_| ERR_NOT_AN_A2A_AGENT.to_string())?;
    if !card.is_object() {
        return Err(ERR_NOT_AN_A2A_AGENT.into());
    }
    let interfaces = card.get("supportedInterfaces").and_then(Value::as_array);
    let jsonrpc: Vec<&Value> = interfaces
        .map(|items| {
            items
                .iter()
                .filter(|i| i.get("protocolBinding").and_then(Value::as_str) == Some("JSONRPC"))
                .collect()
        })
        .unwrap_or_default();
    if jsonrpc.is_empty() {
        return Err(ERR_NOT_AN_A2A_AGENT.into());
    }
    let chosen = jsonrpc
        .into_iter()
        .find(|i| major_is_one(&text(i, "protocolVersion")))
        .ok_or(ERR_PROTOCOL_VERSION_UNSUPPORTED)?;
    let url = check_url(Some(&text(chosen, "url")), Transport::A2aJsonrpc)
        .map_err(|_| ERR_NOT_AN_A2A_AGENT.to_string())?;
    // PAB-FR-XUEH: a card does not move the secret of an encrypted backend to a
    // connection that is not encrypted.
    if is_plain_remote(&url) && !is_plain_remote(backend_url) {
        return Err(ERR_NOT_AN_A2A_AGENT.into());
    }
    let tenant = chosen.get("tenant").and_then(Value::as_str).filter(|t| !t.is_empty());

    let mut scheme_types: Vec<String> = card
        .get("securitySchemes")
        .and_then(Value::as_object)
        .map(|schemes| schemes.values().map(|s| scheme_type(s).0).collect())
        .unwrap_or_default();
    scheme_types.sort();
    scheme_types.dedup();

    let skills = card
        .get("skills")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter(|s| s.get("id").and_then(Value::as_str).is_some_and(|id| !id.is_empty()))
                .map(|s| CardSkill {
                    id: text(s, "id"),
                    name: text(s, "name"),
                    description: text(s, "description"),
                    tags: texts(s, "tags"),
                    input_modes: texts(s, "inputModes"),
                    output_modes: texts(s, "outputModes"),
                })
                .collect()
        })
        .unwrap_or_default();

    let summary = A2aCardSummary {
        name: text(&card, "name"),
        description: text(&card, "description"),
        version: text(&card, "version"),
        streaming: card
            .get("capabilities")
            .and_then(|c| c.get("streaming"))
            .and_then(Value::as_bool)
            .unwrap_or(false),
        default_input_modes: texts(&card, "defaultInputModes"),
        default_output_modes: texts(&card, "defaultOutputModes"),
        security_scheme_types: scheme_types,
        interface: CardInterface {
            url,
            protocol_version: text(chosen, "protocolVersion"),
            tenant: tenant.map(str::to_string),
        },
        skills,
    };
    let warnings = if auth_scheme_mismatch(&card, bearer) {
        vec![WARNING_AUTH_SCHEME_MISMATCH.to_string()]
    } else {
        Vec::new()
    };
    Ok(VerifiedCard { summary, warnings })
}

/// PAB-FR-PEXH: read and summarize the card of an `a2a_jsonrpc` backend.
pub fn verify_a2a(
    fetcher: &dyn CardFetcher,
    url: &str,
    bearer: Option<&str>,
    timeout: Duration,
) -> Result<VerifiedCard, String> {
    let body = fetcher.fetch(&card_url(url), bearer, timeout)?;
    summarize_card(&body, url, bearer.is_some())
}
