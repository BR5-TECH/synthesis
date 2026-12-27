//! The keychain (AIC-FR-24).

use super::*;

// -- AIC-FR-24: the keychain ------------------------------------------

#[test]
fn aic_ts26_a_locked_keychain_fails_the_write_but_never_the_listing() {
    let keys = FakeKeychain::new();
    let h = harness(
        FakeFs::with_executable(&["/usr/bin/claude"]),
        FakeRunner::saying("/usr/bin/claude", "claude 2.1.4"),
        keys.clone(),
    );
    keys.lock_it();

    assert_eq!(
        verify_integration_impl(&h.store, &h.ai, "claude_code", &claude_config(Some(SAMPLE_TOKEN)))
            .unwrap_err(),
        ERR_KEYCHAIN_UNAVAILABLE
    );
    assert!(
        h.store.load_agentic_registry().unwrap().0.is_empty(),
        "a keychain that refuses leaves the registry exactly as it was"
    );

    // Listing keeps working: it probes for presence and downgrades rather
    // than failing.
    let list = list_integrations_impl(&h.store, &h.ai).unwrap();
    assert_eq!(list.len(), VENDORS.len());
}

#[test]
fn verifying_a_credential_free_cli_never_touches_the_credential_store() {
    // AIC-FR-20 / AIC-FR-25: Codex and OpenCode authenticate themselves, so
    // their verification must not reach for the keychain even to clear it.
    // The guard matters because a locked keychain would otherwise fail a
    // verification that needs no credential at all — which is exactly what a
    // naive "delete whenever no credential arrived" would cause, and what
    // adding Claude Code's token could easily have generalised into.
    let keys = FakeKeychain::new();
    let fs = FakeFs::with_executable(&["/usr/bin/codex"]);
    let h = harness(fs, FakeRunner::saying("/usr/bin/codex", "codex-cli 0.4.0"), keys.clone());
    keys.lock_it();

    let rec = verify_integration_impl(
        &h.store,
        &h.ai,
        "codex",
        &cli_config_for("codex", "/usr/bin/codex"),
    )
    .unwrap();
    assert_eq!(
        rec.state,
        IntegrationState::Verified,
        "a locked keychain is irrelevant to a credential-free CLI verification"
    );
    assert_eq!(rec.key_state, KeyState::Unset);
}

#[test]
fn no_debug_output_of_a_key_bearing_shape_contains_the_key() {
    // AIC-FR-20: no log line, error payload, or panic message may carry a
    // key. `Debug` is the channel that would leak one by accident — a stray
    // `{:?}`, an `assert_eq!` failure, an `unwrap` panic — so the two shapes
    // that hold cleartext redact it rather than deriving the obvious impl.
    let config = VerifyConfig {
        path: Some("/usr/bin/claude".into()),
        oauth_token: Some("sk-ant-oat01-supersecret".into()),
        gateway_token: Some("gw-supersecret".into()),
        ..Default::default()
    };
    let rendered = format!("{config:?}");
    assert!(!rendered.contains("supersecret"), "leaked via Debug: {rendered}");
    assert!(rendered.contains("<redacted>"));

    // AIC-FR-19: a protocol invocation names its backend and carries no secret.
    let protocol = AgenticInvocation::Protocol {
        backend_id: "pab-1".into(),
        protocol: crate::agent_protocols::Protocol::Acp,
    };
    assert!(format!("{protocol:?}").contains("pab-1"));

    // A CLI invocation has no key to redact and says so plainly.
    let cli = AgenticInvocation::Cli {
        vendor: "claude_code".into(),
        binary_path: "/usr/bin/claude".into(),
        model_id: Some("opus".into()),
        effort_id: None,
    };
    assert!(format!("{cli:?}").contains("/usr/bin/claude"));
}
