//! The Agent Card of an A2A backend (PAB-FR-PEXH, PAB-FR-YIRK, PAB-FR-XUEH,
//! PAB-FR-WMQE).

use super::*;

/// The address of an encrypted backend.
const HTTPS: &str = "https://agent.example";

// PAB-FR-YIRK: the summary keeps the agent's facts, every skill, and the
// first JSON-RPC interface, and no credential.
#[test]
fn a_card_summary_keeps_the_facts_and_the_first_jsonrpc_interface() {
    let verified = summarize_card(&card().to_string(), HTTPS, true).unwrap();
    let summary = verified.summary;
    assert_eq!(summary.name, "Remote coder");
    assert_eq!(summary.description, "Writes code");
    assert_eq!(summary.version, "3.1.0");
    assert!(summary.streaming);
    assert_eq!(summary.default_input_modes, vec!["text/plain"]);
    assert_eq!(summary.security_scheme_types, vec!["http"]);
    assert_eq!(summary.interface.url, "https://agent.example/rpc");
    assert_eq!(summary.interface.protocol_version, "1.0");
    assert_eq!(summary.interface.tenant.as_deref(), Some("t1"));
    let ids: Vec<&str> = summary.skills.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, vec!["code", "review"]);
    assert_eq!(summary.skills[0].tags, vec!["code"]);
    assert!(verified.warnings.is_empty());
}

// PAB-FR-PEXH: a body that is no card, or a card with no JSON-RPC
// interface, is `not_an_a2a_agent`.
#[test]
fn a_body_without_a_jsonrpc_interface_is_not_an_a2a_agent() {
    assert_eq!(summarize_card("<html>", HTTPS, false), Err(ERR_NOT_AN_A2A_AGENT.into()));
    assert_eq!(summarize_card("[1]", HTTPS, false), Err(ERR_NOT_AN_A2A_AGENT.into()));
    let mut grpc_only = card();
    grpc_only["supportedInterfaces"] = json!([{ "url": "https://a.example", "protocolBinding": "GRPC", "protocolVersion": "1.0" }]);
    assert_eq!(
        summarize_card(&grpc_only.to_string(), HTTPS, false),
        Err(ERR_NOT_AN_A2A_AGENT.into())
    );
}

// PAB-FR-PEXH: a JSON-RPC interface of another major version is
// `protocol_version_unsupported`.
#[test]
fn another_protocol_version_is_unsupported() {
    let mut old = card();
    old["supportedInterfaces"] = json!([{ "url": "https://a.example", "protocolBinding": "JSONRPC", "protocolVersion": "0.3" }]);
    assert_eq!(
        summarize_card(&old.to_string(), HTTPS, false),
        Err(ERR_PROTOCOL_VERSION_UNSUPPORTED.into())
    );
}

// PAB-FR-XUEH: a card does not move an encrypted backend to an interface that
// is not encrypted. A backend that is not encrypted itself, and a loopback
// interface, keep working.
#[test]
fn a_card_does_not_take_the_encryption_from_its_backend() {
    let refused = Err(ERR_NOT_AN_A2A_AGENT.to_string());
    for (backend, interface, expected) in [
        (HTTPS, "http://agent.example/rpc", refused.clone()),
        ("http://127.0.0.1:9000", "http://agent.example/rpc", refused.clone()),
        ("http://agent.example", "http://agent.example/rpc", Ok(())),
        ("http://agent.example", "https://agent.example/rpc", Ok(())),
        (HTTPS, "http://127.0.0.1:9000/rpc", Ok(())),
        (HTTPS, "ftp://agent.example/rpc", refused),
    ] {
        let mut card = card();
        card["supportedInterfaces"] =
            json!([{ "url": interface, "protocolBinding": "JSONRPC", "protocolVersion": "1.0" }]);
        let read = summarize_card(&card.to_string(), backend, true).map(|_| ());
        assert_eq!(read, expected, "{backend} {interface}");
    }
}

// PAB-FR-WMQE: a card whose requirements the auth kind does not satisfy
// still verifies with the warning; a bearer satisfies an http bearer scheme,
// and `none` satisfies a card with no requirement.
#[test]
fn an_unsatisfied_security_requirement_is_a_warning() {
    let none_on_bearer_card = summarize_card(&card().to_string(), HTTPS, false).unwrap();
    assert_eq!(none_on_bearer_card.warnings, vec![WARNING_AUTH_SCHEME_MISMATCH]);

    let mut api_key = card();
    api_key["securitySchemes"] = json!({ "key": { "apiKeySecurityScheme": { "name": "X-Key" } } });
    api_key["security"] = json!([{ "key": [] }]);
    assert_eq!(
        summarize_card(&api_key.to_string(), HTTPS, true).unwrap().warnings,
        vec![WARNING_AUTH_SCHEME_MISMATCH]
    );

    let mut open = card();
    open.as_object_mut().unwrap().remove("security");
    assert!(summarize_card(&open.to_string(), HTTPS, false).unwrap().warnings.is_empty());

    let mut flat = card();
    flat["securitySchemes"] = json!({ "token": { "type": "http", "scheme": "bearer" } });
    flat["securityRequirements"] = json!([{ "schemes": { "token": [] } }]);
    flat.as_object_mut().unwrap().remove("security");
    assert!(summarize_card(&flat.to_string(), HTTPS, true).unwrap().warnings.is_empty());
}

// PAB-FR-RLOE: each failure of the card request has its own typed error,
// and none names the URL.
#[test]
fn each_card_request_failure_is_typed() {
    use crate::http::HttpError;
    assert_eq!(http_failure(&HttpError::Status(401)), ERR_REJECTED);
    assert_eq!(http_failure(&HttpError::Status(403)), ERR_REJECTED);
    assert_eq!(http_failure(&HttpError::Status(404)), ERR_NOT_AN_A2A_AGENT);
    assert_eq!(http_failure(&HttpError::Timeout), ERR_TIMED_OUT);
    assert_eq!(http_failure(&HttpError::Transport), ERR_UNREACHABLE);
    let tls = crate::tls::TlsFailure::new("agent.example", crate::tls::TlsCause::Expired);
    assert!(http_failure(&HttpError::Tls(tls)).starts_with("tls_untrusted:"));
}

// PAB-FR-PEXH: the card is read at the well-known path under the agent URL.
#[test]
fn the_card_is_read_at_the_well_known_path() {
    assert_eq!(
        card_url("https://agent.example/"),
        "https://agent.example/.well-known/agent-card.json"
    );
    assert_eq!(
        card_url("https://agent.example/a"),
        "https://agent.example/a/.well-known/agent-card.json"
    );
}
