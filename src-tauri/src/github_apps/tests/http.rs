//! The requests as GitHub gets them, against a local server.

use super::super::api::{app_at, installation_at, installations_at, mint_at, unix_seconds};
use super::*;
use crate::http::tests::{header_of, json_reply, Loopback};

fn jwt() -> SecretString {
    SecretString::new("the.jwt".into())
}

// GAC-FR-IDRH: `GET /app` with the request token.
#[test]
fn the_app_read_sends_the_request_token() {
    let server = Loopback::serve(vec![json_reply(
        200,
        r#"{"id":42,"slug":"helper","name":"Helper","permissions":{"issues":"write"}}"#,
    )]);
    let facts = app_at(&server.url(""), &jwt()).unwrap();
    assert_eq!((facts.slug.as_str(), facts.name.as_str()), ("helper", "Helper"));
    assert_eq!(facts.permissions["issues"], "write");
    let seen = server.requests();
    assert!(seen[0].starts_with("GET /app "), "{}", seen[0]);
    assert_eq!(header_of(&seen[0], "authorization").as_deref(), Some("Bearer the.jwt"));
}

// GAC-FR-RXDK, GAC-FR-TIIW: each answer to the installation read.
#[test]
fn the_installation_read_knows_each_answer() {
    let read = |status: u16, body: &str| {
        let server = Loopback::serve(vec![json_reply(status, body)]);
        let found = installation_at(&server.url(""), &jwt(), "acme", "app");
        let seen = server.requests();
        assert!(seen[0].starts_with("GET /repos/acme/app/installation "), "{}", seen[0]);
        found
    };
    assert_eq!(read(404, "{}").unwrap(), None);
    assert_eq!(
        read(200, r#"{"id":7,"suspended_at":null}"#).unwrap(),
        Some(Installation { id: 7, suspended: false })
    );
    assert!(
        read(200, r#"{"id":7,"suspended_at":"2026-01-01T00:00:00Z"}"#).unwrap().unwrap().suspended
    );
    assert!(matches!(read(401, "{}"), Err(AppApiError::Rejected)));
    assert!(matches!(read(500, "oops"), Err(AppApiError::Unreachable)));
}

// GAC-FR-GPFS, GAC-FR-OVBP: the token is asked for one repository, and a long
// token of any form is taken as it is.
#[test]
fn a_token_is_asked_for_one_repository() {
    let long = format!("ghs_42_{}", "x".repeat(900));
    let body = serde_json::json!({ "token": long, "expires_at": "2026-12-22T13:00:00Z" });
    let server = Loopback::serve(vec![json_reply(201, &body.to_string()), json_reply(403, "{}")]);
    let minted = mint_at(&server.url(""), &jwt(), 7, "app").unwrap();
    assert_eq!(minted.secret.expose(), long);
    assert_eq!(Some(minted.expires_at), unix_seconds("2026-12-22T13:00:00Z"));
    assert!(matches!(mint_at(&server.url(""), &jwt(), 7, "app"), Err(AppApiError::Suspended)));
    let seen = server.requests();
    assert!(seen[0].starts_with("POST /app/installations/7/access_tokens "), "{}", seen[0]);
    assert!(seen[0].ends_with(r#"{"repositories":["app"]}"#), "{}", seen[0]);
}

// GAC-FR-LOMM: the expiry of GitHub reads as Unix time.
#[test]
fn the_expiry_reads_as_unix_time() {
    assert_eq!(unix_seconds("1970-01-01T00:00:00Z"), Some(0));
    assert_eq!(unix_seconds("2000-02-29T12:00:01Z"), Some(951_825_601));
    assert_eq!(unix_seconds("2026-12-31T23:59:59.123Z"), Some(1_798_761_599));
    for bad in ["", "soon", "2026-13-01T00:00:00Z", "2026-01-01T00:00:00+02:00", "2026-01-01"] {
        assert_eq!(unix_seconds(bad), None, "{bad}");
    }
}

// GAC-FR-RXDK: a repository that was renamed redirects on the same host, and
// the request keeps its credential.
#[test]
fn a_renamed_repository_is_followed_with_the_credential() {
    use crate::http::tests::reply;
    let server = Loopback::serve_with(|port| {
        let to = format!("http://127.0.0.1:{port}/repositories/5/installation");
        vec![reply(301, &[("location", &to)], b""), json_reply(200, r#"{"id":7}"#)]
    });
    let found = installation_at(&server.url(""), &jwt(), "acme", "old").unwrap();
    assert_eq!(found, Some(Installation { id: 7, suspended: false }));
    let seen = server.requests();
    assert_eq!(header_of(&seen[1], "authorization").as_deref(), Some("Bearer the.jwt"));
}

// GAC-FR-XIKQ: the accounts of the App, as GitHub names them.
#[test]
fn the_installations_are_read_with_their_permissions() {
    let body = r#"[{"account":{"login":"ann"},"html_url":"https://github.com/x","suspended_at":"2026-01-01T00:00:00Z","permissions":{"checks":"read"}}]"#;
    let server = Loopback::serve(vec![json_reply(200, body), json_reply(500, "[]")]);
    let found = installations_at(&server.url(""), &jwt()).unwrap();
    assert_eq!((found.len(), found[0].account.as_str(), found[0].suspended), (1, "ann", true));
    assert_eq!(found[0].permissions["checks"], "read");
    assert!(matches!(installations_at(&server.url(""), &jwt()), Err(AppApiError::Unreachable)));
    assert!(server.requests()[0].starts_with("GET /app/installations?per_page=100 "));
}
