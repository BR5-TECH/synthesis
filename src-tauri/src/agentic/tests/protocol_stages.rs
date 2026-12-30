//! Stage overrides that name a protocol agent backend (AIC-FR-HOCA,
//! AIC-FR-TYCZ, AIC-FR-STRK, AIC-FR-ZTTQ), and the entries of retired vendors
//! (AIC-FR-ZQPD).

use super::*;
use crate::agent_protocols::{
    A2aCardSummary, CardInterface, CardSkill, Protocol, ProtocolBackendRecord, StageBinding,
    Stages, StoredAuth, Transport, AUTH_BEARER,
};

const PROJECT: &str = "/dev/acme";

/// A verified `acp` backend that serves `work` alone.
fn acp_backend(id: &str) -> ProtocolBackendRecord {
    ProtocolBackendRecord {
        id: id.into(),
        name: format!("Backend {id}"),
        protocol: Protocol::Acp,
        transport: Transport::AcpWebsocket,
        url: Some("wss://agent.example/acp".into()),
        verified_at: Some("2026-12-18T10:00:00Z".into()),
        stages: Stages { work: Some(StageBinding { skill_id: None }), review: None },
        ..ProtocolBackendRecord::default()
    }
}

/// A verified `a2a` backend with a streaming card whose skill `code` is bound
/// to `review`.
fn a2a_backend(id: &str) -> ProtocolBackendRecord {
    ProtocolBackendRecord {
        id: id.into(),
        name: format!("Card {id}"),
        protocol: Protocol::A2a,
        transport: Transport::A2aJsonrpc,
        url: Some("https://agent.example".into()),
        verified_at: Some("2026-12-18T10:00:00Z".into()),
        stages: Stages { work: None, review: Some(StageBinding { skill_id: Some("code".into()) }) },
        card: Some(A2aCardSummary {
            name: "Coder".into(),
            streaming: true,
            interface: CardInterface {
                url: "https://agent.example/rpc".into(),
                protocol_version: "1.0".into(),
                tenant: None,
            },
            skills: vec![CardSkill { id: "code".into(), ..CardSkill::default() }],
            ..A2aCardSummary::default()
        }),
        ..ProtocolBackendRecord::default()
    }
}

/// A harness with Claude Code verified as the project's own vendor, the given
/// backends in the registry, and `keys` as the store of their bearer secrets.
fn protocol_harness(backends: Vec<ProtocolBackendRecord>, keys: Arc<FakeKeychain>) -> Harness {
    let mut h = all_clis_harness();
    h.ai = h.ai.with_protocol_secrets(Arc::new(keys));
    verify_integration_impl(
        &h.store,
        &h.ai,
        "claude_code",
        &cli_config_for("claude_code", "/usr/bin/claude"),
    )
    .unwrap();
    h.store.save_protocol_registry(backends).unwrap();
    h
}

// AIC-FR-HOCA, AIC-FR-STRK, AIC-FR-TYCZ: a backend reference that serves the
// stage is stored, resolves `overridden` with the reference as its vendor, and
// every backend is listed with its suitability under the key `ref`.
#[test]
fn a_stage_override_names_a_backend_that_serves_it() {
    let h =
        protocol_harness(vec![acp_backend("pab-acp"), a2a_backend("pab-a2a")], FakeKeychain::new());

    let stages =
        set_project_stage_impl(&h.store, &h.ai, PROJECT, "work", Some("protocol:pab-acp")).unwrap();
    assert_eq!(stages.work.resolution, ProjectResolution::Overridden);
    assert_eq!(stages.work.vendor.as_deref(), Some("protocol:pab-acp"));
    assert_eq!(stages.work.override_vendor.as_deref(), Some("protocol:pab-acp"));
    assert_eq!(stages.review.resolution, ProjectResolution::Inherited);
    assert_eq!(stages.review.vendor.as_deref(), Some("claude_code"));

    let stages =
        set_project_stage_impl(&h.store, &h.ai, PROJECT, "review", Some("protocol:pab-a2a"))
            .unwrap();
    assert_eq!(stages.review.resolution, ProjectResolution::Overridden);
    assert_eq!(stages.review.vendor.as_deref(), Some("protocol:pab-a2a"));

    assert_eq!(stages.backends.len(), 2);
    let acp = stages.backends.iter().find(|b| b.reference == "protocol:pab-acp").unwrap();
    assert_eq!(acp.protocol, Protocol::Acp);
    assert_eq!(acp.transport, Transport::AcpWebsocket);
    assert!(acp.work.serves);
    assert!(!acp.review.serves);
    let wire = serde_json::to_value(&stages).unwrap();
    let listed = &wire["backends"][0];
    assert!(listed.get("ref").is_some(), "the reference crosses the IPC boundary as `ref`: {wire}");
    assert!(listed.get("reference").is_none());
    // The frontend hides the row of a stage that the answer does not name.
    for stage in ["semanticRebase", "prMaintenance", "driftCheck"] {
        assert_eq!(wire[stage]["resolution"], "inherited", "{stage}: {wire}");
    }
}

// AIC-FR-STRK: a reference to no backend returns `unknown_backend`, one to a
// backend that does not serve the stage returns `stage_not_served`, and
// neither is stored. AIC-FR-PQKU: a backend with no `review` binding
// does not serve a drift check, and no backend serves the two between them.
#[test]
fn a_backend_override_that_cannot_serve_is_refused_and_stores_nothing() {
    let h = protocol_harness(vec![acp_backend("pab-acp")], FakeKeychain::new());
    let refuse = |stage: &str, reference: &str| {
        set_project_stage_impl(&h.store, &h.ai, PROJECT, stage, Some(reference)).unwrap_err()
    };
    assert_eq!(refuse("work", "protocol:nobody"), ERR_UNKNOWN_BACKEND);
    for stage in ["review", "semantic_rebase", "pr_maintenance", "drift_check"] {
        assert_eq!(refuse(stage, "protocol:pab-acp"), ERR_STAGE_NOT_SERVED, "{stage}");
    }
    assert!(h.store.load_agentic_stage_overrides(PROJECT).unwrap().is_empty());
}

// AIC-FR-STRK, AIC-FR-TYCZ, PAB-FR-ZOVN: a `bearer` backend whose secret the
// vault does not hold serves no stage, so it cannot be chosen.
#[test]
fn a_bearer_backend_without_its_secret_serves_no_stage() {
    let mut backend = acp_backend("pab-key");
    backend.auth = StoredAuth::of_kind(AUTH_BEARER);
    let keys = FakeKeychain::new();
    let h = protocol_harness(vec![backend], keys.clone());
    assert_eq!(
        set_project_stage_impl(&h.store, &h.ai, PROJECT, "work", Some("protocol:pab-key"))
            .unwrap_err(),
        ERR_STAGE_NOT_SERVED
    );

    keys.set("pab-key", "secret-value").unwrap();
    let stages =
        set_project_stage_impl(&h.store, &h.ai, PROJECT, "work", Some("protocol:pab-key")).unwrap();
    assert_eq!(stages.work.resolution, ProjectResolution::Overridden);
}

// AIC-FR-ZTTQ, AIC-FR-19: `work` and `merge_work` read the `work` override and
// resolve to the backend's id and protocol, with no model and no effort.
#[test]
fn the_turns_of_a_served_stage_resolve_to_the_backend() {
    let h =
        protocol_harness(vec![acp_backend("pab-acp"), a2a_backend("pab-a2a")], FakeKeychain::new());
    set_project_stage_impl(&h.store, &h.ai, PROJECT, "work", Some("protocol:pab-acp")).unwrap();
    set_project_stage_impl(&h.store, &h.ai, PROJECT, "review", Some("protocol:pab-a2a")).unwrap();

    for kind in ["work", "merge_work"] {
        assert_eq!(
            resolve_agentic_invocation(&h.store, &h.ai, PROJECT, Some(kind)).unwrap(),
            AgenticInvocation::Protocol { backend_id: "pab-acp".into(), protocol: Protocol::Acp },
            "{kind}"
        );
    }
    // AIC-FR-PQKU, PAB-FR-FUAV: a drift turn uses the `review` binding of the
    // backend that its own override names.
    set_project_stage_impl(&h.store, &h.ai, PROJECT, "drift_check", Some("protocol:pab-a2a"))
        .unwrap();
    for kind in ["review", "merge_review", "drift_check"] {
        assert_eq!(
            resolve_agentic_invocation(&h.store, &h.ai, PROJECT, Some(kind)).unwrap(),
            AgenticInvocation::Protocol { backend_id: "pab-a2a".into(), protocol: Protocol::A2a },
            "{kind}"
        );
    }
    // A kind with no override resolves the project's own vendor.
    match resolve_agentic_invocation(&h.store, &h.ai, PROJECT, Some("pr_maintenance")).unwrap() {
        AgenticInvocation::Cli { vendor, .. } => assert_eq!(vendor, "claude_code"),
        other => panic!("expected the project vendor, got {other:?}"),
    }
}

// AIC-FR-TYCZ, AIC-FR-ZTTQ, PAB-FR-LPSA: a backend override whose backend
// stops serving the stage stays stored, reads `override_unavailable` with the
// project's vendor in effect, and refuses a turn with
// `stage_backend_unavailable` rather than falling back.
#[test]
fn a_backend_override_that_stops_serving_refuses_the_turn() {
    let h = protocol_harness(vec![acp_backend("pab-acp")], FakeKeychain::new());
    set_project_stage_impl(&h.store, &h.ai, PROJECT, "work", Some("protocol:pab-acp")).unwrap();

    let mut unverified = acp_backend("pab-acp");
    unverified.verified_at = None;
    h.store.save_protocol_registry(vec![unverified]).unwrap();

    let stages = get_project_stages_impl(&h.store, &h.ai, PROJECT).unwrap();
    assert_eq!(stages.work.resolution, ProjectResolution::OverrideUnavailable);
    assert_eq!(stages.work.override_vendor.as_deref(), Some("protocol:pab-acp"));
    assert_eq!(stages.work.vendor.as_deref(), Some("claude_code"));
    for kind in ["work", "merge_work"] {
        assert_eq!(
            resolve_agentic_invocation(&h.store, &h.ai, PROJECT, Some(kind)).unwrap_err(),
            ERR_STAGE_BACKEND_UNAVAILABLE,
            "{kind}"
        );
    }

    // A removed backend reads the same way.
    h.store.save_protocol_registry(Vec::new()).unwrap();
    let stages = get_project_stages_impl(&h.store, &h.ai, PROJECT).unwrap();
    assert_eq!(stages.work.resolution, ProjectResolution::OverrideUnavailable);
    assert!(stages.backends.is_empty());
    assert_eq!(
        h.store.load_agentic_stage_overrides(PROJECT).unwrap().get("work").map(String::as_str),
        Some("protocol:pab-acp"),
        "the override stays stored"
    );
}

// AIC-FR-ZTTQ, AIC-FR-TYCZ: a vendor override that no longer verifies falls
// back to the project's vendor instead of refusing.
#[test]
fn a_vendor_override_that_stops_verifying_falls_back_to_the_project_vendor() {
    let h = protocol_harness(Vec::new(), FakeKeychain::new());
    verify_integration_impl(&h.store, &h.ai, "codex", &cli_config_for("codex", "/usr/bin/codex"))
        .unwrap();
    set_active_impl(&h.store, &h.ai, "claude_code").unwrap();
    set_project_stage_impl(&h.store, &h.ai, PROJECT, "work", Some("codex")).unwrap();
    h.fs.remove("/usr/bin/codex");

    match resolve_agentic_invocation(&h.store, &h.ai, PROJECT, Some("work")).unwrap() {
        AgenticInvocation::Cli { vendor, .. } => assert_eq!(vendor, "claude_code"),
        other => panic!("expected the project vendor, got {other:?}"),
    }
}

// AIC-FR-ZQPD: an entry of a vendor this build does not support is dropped on
// read, from the listing, the active choice, and every resolution; the next
// write of the registry removes its vault path and the entry.
#[test]
fn a_retired_vendor_entry_is_dropped_on_read_and_its_vault_path_on_write() {
    let h = all_clis_harness();
    h.store
        .save_agentic_registry(
            vec![AgenticRecord {
                vendor: "claude_agent_api".into(),
                masked_hint: Some("a71c".into()),
                verified_at: Some("2026-01-01T00:00:00Z".into()),
                ..AgenticRecord::empty("claude_agent_api")
            }],
            Some("claude_agent_api".into()),
        )
        .unwrap();
    h.keys.set("claude_agent_api", "sk-retired").unwrap();
    h.store.save_agentic_override(PROJECT, "claude_agent_api").unwrap();

    let list = list_integrations_impl(&h.store, &h.ai).unwrap();
    assert_eq!(list.len(), VENDORS.len());
    assert!(list.iter().all(|i| i.vendor != "claude_agent_api" && !i.active));
    let (records, active) = load_registry(&h.store).unwrap();
    assert!(records.is_empty());
    assert_eq!(active, None);
    let project = get_project_impl(&h.store, &h.ai, PROJECT).unwrap();
    assert_eq!(project.resolution, ProjectResolution::OverrideUnavailable);

    // The next write removes the vault path and the stored entry.
    verify_integration_impl(&h.store, &h.ai, "codex", &cli_config_for("codex", "/usr/bin/codex"))
        .unwrap();
    assert!(h.keys.get_raw("claude_agent_api").is_none());
    assert!(h.keys.calls_for("claude_agent_api").contains(&"delete"));
    let (stored, _) = h.store.load_agentic_registry().unwrap();
    assert!(stored.iter().all(|r| r.vendor != "claude_agent_api"));
    assert!(stored.iter().any(|r| r.vendor == "codex"));
}

// AIC-FR-ZQPD: where the vault cannot remove the path, the retired entry stays
// stored, so a later write tries again and no secret is left without a record.
#[test]
fn a_retired_vendor_entry_stays_stored_while_the_vault_refuses() {
    let h = all_clis_harness();
    h.store.save_agentic_registry(vec![AgenticRecord::empty("custom_agent_api")], None).unwrap();
    h.keys.lock_it();

    // Codex holds no credential, so its verification succeeds on a locked vault.
    verify_integration_impl(&h.store, &h.ai, "codex", &cli_config_for("codex", "/usr/bin/codex"))
        .unwrap();
    let (stored, _) = h.store.load_agentic_registry().unwrap();
    assert!(stored.iter().any(|r| r.vendor == "custom_agent_api"), "kept for a later write");
    assert!(stored.iter().any(|r| r.vendor == "codex"));
    let list = list_integrations_impl(&h.store, &h.ai).unwrap();
    assert!(list.iter().all(|i| i.vendor != "custom_agent_api"), "still dropped on read");
}
