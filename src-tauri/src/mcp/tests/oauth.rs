//! The OAuth sign-in parts that run without an authorization server.

use super::*;
use crate::mcp::oauth::*;
use crate::mcp::secrets::McpSecrets;
use rmcp::transport::CredentialStore;

const REDIRECT: &str = "http://127.0.0.1:5000/callback";

fn credentials(client: &str, token: &str) -> rmcp::transport::StoredCredentials {
    serde_json::from_value(serde_json::json!({
        "client_id": client,
        "token_response": { "access_token": token, "token_type": "bearer" }
    }))
    .unwrap()
}

// MCS-FR-MGCJ, MCS-FR-SBND, MCS-FR-SQWD: the credential store keeps the tokens
// in the `oauth` slot beside the registered client, and a clear or a refused
// refresh removes the tokens alone.
#[tokio::test]
async fn the_credential_store_keeps_the_registration() {
    let secrets = Arc::new(MemoryMcpSecrets::default());
    let store = VaultCredentialStore {
        secrets: secrets.clone(),
        owner: "/repo".into(),
        server: "t".into(),
    };
    assert!(store.load().await.unwrap().is_none());
    assert!(!read_slot(secrets.as_ref(), &"/repo".into(), "t").unwrap().signed_in());

    let slot = OAuthSlot {
        registration: Some(Registration { client_id: "c".into(), redirect_uri: REDIRECT.into() }),
        ..Default::default()
    };
    secrets.set(&"/repo".into(), "t", "oauth", &serde_json::to_string(&slot).unwrap()).unwrap();
    store.save(credentials("c", "secret-token")).await.unwrap();
    let read = read_slot(secrets.as_ref(), &"/repo".into(), "t").unwrap();
    assert!(read.signed_in());
    assert_eq!(read.registration.as_ref().unwrap().client_id, "c");
    assert_eq!(store.load().await.unwrap().unwrap().client_id, "c");

    store.on_refresh_token_rejected(&credentials("c", "secret-token")).await.unwrap();
    let read = read_slot(secrets.as_ref(), &"/repo".into(), "t").unwrap();
    assert!(!read.signed_in());
    assert!(read.registration.is_some(), "the registered client stays");

    store.save(credentials("c", "again")).await.unwrap();
    store.clear().await.unwrap();
    assert!(!read_slot(secrets.as_ref(), &"/repo".into(), "t").unwrap().signed_in());

    secrets.set(&"/repo".into(), "t", "oauth", "not json").unwrap();
    assert!(
        !read_slot(secrets.as_ref(), &"/repo".into(), "t").unwrap().signed_in(),
        "a damaged slot reads as empty"
    );
    secrets.unavailable.store(true, std::sync::atomic::Ordering::SeqCst);
    assert!(read_slot(secrets.as_ref(), &"/repo".into(), "t").is_err());
}

// MCS-FR-MGCJ, MCS-FR-PXRJ: the facts of an oauth2 record read the slot, and a
// vault that cannot be read is a fact of its own.
#[test]
fn the_facts_read_the_vault() {
    let secrets = MemoryMcpSecrets::default();
    let record = http_record("t", McpAuth::Oauth2);
    let McpTransport::Http(http) = &record.transport else { unreachable!() };
    let mut trust = std::collections::BTreeMap::new();
    let untrusted = crate::mcp::facts_for(&record, "/repo", &trust, &secrets);
    assert!(!untrusted.trusted, "MCS-FR-KXYO: an oauth2 record needs trust");
    // MCS-FR-HQJQ: an untrusted record reads nothing of the vault, so an
    // unavailable vault is not seen either.
    secrets.unavailable.store(true, std::sync::atomic::Ordering::SeqCst);
    assert!(!crate::mcp::facts_for(&record, "/repo", &trust, &secrets).vault_unavailable);
    secrets.unavailable.store(false, std::sync::atomic::Ordering::SeqCst);
    trust.insert("t".to_string(), crate::mcp::config::credential_fingerprint(http));
    let facts = crate::mcp::facts_for(&record, "/repo", &trust, &secrets);
    assert!(!facts.signed_in && facts.secrets_present && facts.trusted && !facts.vault_unavailable);
    let slot = OAuthSlot { credentials: Some(credentials("c", "t")), ..Default::default() };
    secrets.set(&"/repo".into(), "t", "oauth", &serde_json::to_string(&slot).unwrap()).unwrap();
    assert!(crate::mcp::facts_for(&record, "/repo", &trust, &secrets).signed_in);

    let bearer = http_record("b", McpAuth::Bearer);
    trust.insert("b".to_string(), crate::mcp::config::trust_fingerprint(&bearer).unwrap());
    assert!(!crate::mcp::facts_for(&bearer, "/repo", &trust, &secrets).secrets_present);
    secrets.unavailable.store(true, std::sync::atomic::Ordering::SeqCst);
    assert!(crate::mcp::facts_for(&bearer, "/repo", &trust, &secrets).vault_unavailable);

    let local = stdio_record("docs");
    let McpTransport::Stdio(stdio) = &local.transport else { unreachable!() };
    let mut trusted = std::collections::BTreeMap::new();
    trusted.insert("docs".to_string(), crate::mcp::config::command_fingerprint(stdio));
    let fresh = MemoryMcpSecrets::default();
    assert!(crate::mcp::facts_for(&local, "/repo", &trusted, &fresh).trusted);
    trusted.insert("docs".to_string(), "old".to_string());
    assert!(!crate::mcp::facts_for(&local, "/repo", &trusted, &fresh).trusted);
}
