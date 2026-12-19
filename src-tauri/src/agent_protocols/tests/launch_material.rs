//! `resolve_protocol_backend_launch` (PAB-FR-OGPT, PAB-FR-MYFC).

use super::*;

// PAB-FR-OGPT: a verified bearer backend resolves to its record and its
// secret, and the material renders no secret, URL, or command.
#[test]
fn a_verified_backend_resolves_with_its_secret() {
    let h = harness();
    let created = h.create("Remote", &a2a_config(Some(SECRET)));
    let launch = resolve_protocol_backend_launch(&h.store, &*h.secrets, &created.id).unwrap();
    assert_eq!(launch.record.id, created.id);
    assert_eq!(launch.bearer.as_ref().map(|s| s.expose()), Some(SECRET));
    let rendered = format!("{launch:?}");
    assert!(!rendered.contains(SECRET));
    assert!(!rendered.contains("agent.example"));
    let open = h.create("Open", &ws_config());
    assert!(resolve_protocol_backend_launch(&h.store, &*h.secrets, &open.id)
        .unwrap()
        .bearer
        .is_none());
}

// PAB-FR-OGPT: each refusal of the launch.
#[test]
fn each_launch_refusal_is_typed() {
    let h = harness();
    assert_eq!(
        resolve_protocol_backend_launch(&h.store, &*h.secrets, "pab-missing").unwrap_err(),
        ERR_NOT_FOUND
    );
    let created = h.create("Remote", &a2a_config(Some(SECRET)));
    h.secrets.lock_it();
    assert_eq!(
        resolve_protocol_backend_launch(&h.store, &*h.secrets, &created.id).unwrap_err(),
        ERR_KEYCHAIN_UNAVAILABLE
    );
    h.secrets.unlock();
    h.secrets.entries.lock().unwrap().clear();
    assert_eq!(
        resolve_protocol_backend_launch(&h.store, &*h.secrets, &created.id).unwrap_err(),
        ERR_TOKEN_MISSING
    );
    let mut records = h.records();
    records.push(ProtocolBackendRecord {
        id: "pab-new".into(),
        name: "New".into(),
        ..ProtocolBackendRecord::default()
    });
    records.push(ProtocolBackendRecord {
        id: "pab-future".into(),
        name: "Future".into(),
        verified_at: Some("2026-12-18T10:00:00Z".into()),
        auth: StoredAuth::of_kind("oauth_device"),
        ..ProtocolBackendRecord::default()
    });
    h.store.save_protocol_registry(records).unwrap();
    assert_eq!(
        resolve_protocol_backend_launch(&h.store, &*h.secrets, "pab-new").unwrap_err(),
        ERR_NOT_VERIFIED
    );
    assert_eq!(
        resolve_protocol_backend_launch(&h.store, &*h.secrets, "pab-future").unwrap_err(),
        ERR_AUTH_UNSUPPORTED
    );
}
