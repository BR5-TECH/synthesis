//! The single active choice, clearing, and the degraded states
//! (AIC-FR-12, AIC-FR-14, AIC-FR-15, AIC-FR-24).

use super::*;

// -- AIC-FR-12 / TS-14: the single active choice ----------------------

#[test]
fn aic_ts13_one_active_choice_across_vendors() {
    let h = all_clis_harness();
    verify_integration_impl(
        &h.store,
        &h.ai,
        "claude_code",
        &cli_config_for("claude_code", "/usr/bin/claude"),
    )
    .unwrap();

    // Not verified yet, so it cannot be activated.
    assert_eq!(set_active_impl(&h.store, &h.ai, "codex").unwrap_err(), ERR_NOT_VERIFIED);

    let list = set_active_impl(&h.store, &h.ai, "claude_code").unwrap();
    assert!(find(&list, "claude_code").active);

    // Verify Codex and activate it: Claude Code must give the role up.
    verify_integration_impl(&h.store, &h.ai, "codex", &cli_config_for("codex", "/usr/bin/codex"))
        .unwrap();
    let list = set_active_impl(&h.store, &h.ai, "codex").unwrap();
    assert_eq!(
        list.iter().filter(|i| i.active).count(),
        1,
        "the registry cannot hold two active integrations"
    );
    assert!(find(&list, "codex").active);
    assert!(!find(&list, "claude_code").active);
}

#[test]
fn aic_ts14_a_sole_verified_backend_is_active_without_being_activated() {
    let fs = FakeFs::with_executable(&["/usr/bin/claude", "/usr/bin/codex"]);
    let runner = Arc::new(FakeRunner::default());
    runner.responses.lock().unwrap().insert(
        "/usr/bin/claude".into(),
        CliOutput { stdout: "claude 2.1.4".into(), stderr: String::new(), success: true },
    );
    runner.responses.lock().unwrap().insert(
        "/usr/bin/codex".into(),
        CliOutput { stdout: "codex 0.4.0".into(), stderr: String::new(), success: true },
    );
    let h = harness(fs, runner, FakeKeychain::new());

    verify_integration_impl(
        &h.store,
        &h.ai,
        "claude_code",
        &cli_config_for("claude_code", "/usr/bin/claude"),
    )
    .unwrap();
    let resolved = get_project_impl(&h.store, &h.ai, "/dev/acme").unwrap();
    assert_eq!(resolved.resolution, ProjectResolution::Inherited);
    assert_eq!(resolved.vendor.as_deref(), Some("claude_code"));
    let list = list_integrations_impl(&h.store, &h.ai).unwrap();
    assert!(find(&list, "claude_code").active);

    // A second verified backend makes the set larger than one, so the
    // implicit resolution stops applying.
    verify_integration_impl(&h.store, &h.ai, "codex", &cli_config_for("codex", "/usr/bin/codex"))
        .unwrap();
    let resolved = get_project_impl(&h.store, &h.ai, "/dev/acme").unwrap();
    assert_eq!(resolved.resolution, ProjectResolution::NoneSelected);
    assert_eq!(resolved.vendor, None);
    let list = list_integrations_impl(&h.store, &h.ai).unwrap();
    assert_eq!(list.iter().filter(|i| i.active).count(), 0);

    // An explicit activation settles it.
    set_active_impl(&h.store, &h.ai, "codex").unwrap();
    let resolved = get_project_impl(&h.store, &h.ai, "/dev/acme").unwrap();
    assert_eq!(resolved.resolution, ProjectResolution::Inherited);
    assert_eq!(resolved.vendor.as_deref(), Some("codex"));
}

// -- AIC-FR-14: clearing ----------------------------------------------

#[test]
fn aic_ts15_clearing_a_vendor_removes_its_token_and_is_idempotent() {
    let h = claude_harness();
    verify_integration_impl(&h.store, &h.ai, "claude_code", &claude_config(Some(SAMPLE_TOKEN)))
        .unwrap();
    set_active_impl(&h.store, &h.ai, "claude_code").unwrap();
    assert!(h.keys.get_raw("claude_code").is_some());

    for _ in 0..2 {
        let list = clear_integration_impl(&h.store, &h.ai, "claude_code").unwrap();
        let rec = find(&list, "claude_code");
        assert_eq!(rec.state, IntegrationState::Unconfigured);
        assert_eq!(rec.binary_path, None);
        assert_eq!(rec.masked_hint, None);
        assert_eq!(rec.selected_model, None);
        assert_eq!(list.iter().filter(|i| i.active).count(), 0);
    }
    assert!(h.keys.get_raw("claude_code").is_none(), "the vault entry goes with the record");
}

// -- AIC-FR-15, AIC-FR-12, AIC-FR-24: degraded states ---------------------------------------

#[test]
fn aic_ts16_each_vendor_degrades_in_its_own_way_and_keeps_its_configuration() {
    let h = all_clis_harness();
    verify_integration_impl(&h.store, &h.ai, "claude_code", &claude_config(Some(SAMPLE_TOKEN)))
        .unwrap();
    verify_integration_impl(&h.store, &h.ai, "codex", &cli_config_for("codex", "/usr/bin/codex"))
        .unwrap();

    // The Codex binary is deleted; Claude Code's vault entry is wiped.
    h.fs.remove("/usr/bin/codex");
    h.keys.wipe("claude_code");

    let list = list_integrations_impl(&h.store, &h.ai).unwrap();
    let codex = find(&list, "codex");
    assert_eq!(codex.state, IntegrationState::Missing);
    assert_eq!(codex.binary_path.as_deref(), Some("/usr/bin/codex"));

    let claude = find(&list, "claude_code");
    assert_eq!(claude.state, IntegrationState::KeyUnavailable);
    assert_eq!(claude.key_state, KeyState::Unavailable);
    assert_eq!(
        claude.binary_path.as_deref(),
        Some("/usr/bin/claude"),
        "a degraded record keeps what it had"
    );

    // Neither can be activated while degraded.
    assert_eq!(set_active_impl(&h.store, &h.ai, "claude_code").unwrap_err(), ERR_NOT_VERIFIED);
    assert_eq!(set_active_impl(&h.store, &h.ai, "codex").unwrap_err(), ERR_NOT_VERIFIED);
}
