//! The stage overrides (AIC-FR-HOCA, AIC-FR-TYCZ, AIC-FR-STRK,
//! AIC-FR-ZTTQ).

use super::*;

/// Claude Code and Codex both verified, Claude Code active.
fn two_clis() -> Harness {
    let h = all_clis_harness();
    for (vendor, path) in CLI_BINARIES.iter().take(2) {
        verify_integration_impl(&h.store, &h.ai, vendor, &cli_config_for(vendor, path)).unwrap();
    }
    set_active_impl(&h.store, &h.ai, "claude_code").unwrap();
    h
}

fn cli(h: &Harness, kind: Option<&str>) -> (String, Option<String>, Option<String>) {
    match resolve_agentic_invocation(&h.store, &h.ai, "/dev/acme", kind).unwrap() {
        AgenticInvocation::Cli { vendor, model_id, effort_id, .. } => (vendor, model_id, effort_id),
        other => panic!("a CLI vendor resolved to {other:?}"),
    }
}

// AIC-FR-HOCA, AIC-FR-TYCZ: with no override each stage is unset and follows
// the project's own integration; `choosable` lists the verified CLIs in
// catalog order.
#[test]
fn unset_stages_follow_the_project() {
    let h = two_clis();
    let stages = get_project_stages_impl(&h.store, &h.ai, "/dev/acme").unwrap();
    for stage in [
        &stages.work,
        &stages.review,
        &stages.semantic_rebase,
        &stages.pr_maintenance,
        &stages.drift_check,
    ] {
        assert_eq!(stage.resolution, ProjectResolution::Inherited);
        assert_eq!(stage.vendor.as_deref(), Some("claude_code"));
        assert_eq!(stage.override_vendor, None);
    }
    assert_eq!(stages.choosable, vec!["claude_code".to_string(), "codex".to_string()]);

    set_project_impl(&h.store, &h.ai, "/dev/acme", Some("codex")).unwrap();
    let stages = get_project_stages_impl(&h.store, &h.ai, "/dev/acme").unwrap();
    assert_eq!(stages.work.vendor.as_deref(), Some("codex"), "the project override applies");
    assert_eq!(stages.work.resolution, ProjectResolution::Inherited);
}

// AIC-FR-STRK, AIC-FR-TYCZ: a set stage resolves `overridden` and changes
// no other stage and not the project override; a null vendor clears it.
#[test]
fn a_stage_override_is_set_and_cleared_alone() {
    let h = two_clis();
    let stages =
        set_project_stage_impl(&h.store, &h.ai, "/dev/acme", "review", Some("codex")).unwrap();
    assert_eq!(stages.review.resolution, ProjectResolution::Overridden);
    assert_eq!(stages.review.vendor.as_deref(), Some("codex"));
    assert_eq!(stages.review.override_vendor.as_deref(), Some("codex"));
    assert_eq!(stages.work.resolution, ProjectResolution::Inherited);
    assert_eq!(stages.work.vendor.as_deref(), Some("claude_code"));
    let project = get_project_impl(&h.store, &h.ai, "/dev/acme").unwrap();
    assert_eq!(project.resolution, ProjectResolution::Inherited);

    let other = get_project_stages_impl(&h.store, &h.ai, "/dev/other").unwrap();
    assert_eq!(other.review.resolution, ProjectResolution::Inherited, "one project only");

    let stages = set_project_stage_impl(&h.store, &h.ai, "/dev/acme", "review", None).unwrap();
    assert_eq!(stages.review.resolution, ProjectResolution::Inherited);
    assert_eq!(stages.review.override_vendor, None);
}

// AIC-FR-STRK: the refusals, each of which stores nothing.
#[test]
fn a_stage_override_refuses_what_it_cannot_store() {
    let h = all_clis_harness();
    verify_integration_impl(
        &h.store,
        &h.ai,
        "claude_code",
        &cli_config_for("claude_code", "/usr/bin/claude"),
    )
    .unwrap();
    let refuse = |stage: &str, vendor: Option<&str>| {
        set_project_stage_impl(&h.store, &h.ai, "/dev/acme", stage, vendor).unwrap_err()
    };
    assert_eq!(refuse("work", Some("codex")), ERR_NOT_VERIFIED, "configured nowhere");
    assert_eq!(refuse("work", Some("claude_agent_api")), ERR_UNKNOWN_VENDOR, "a retired vendor");
    assert_eq!(refuse("work", Some("nobody")), ERR_UNKNOWN_VENDOR);
    assert_eq!(refuse("merge_work", Some("claude_code")), ERR_UNKNOWN_STAGE);
    assert_eq!(refuse("merge_review", None), ERR_UNKNOWN_STAGE);
    assert_eq!(
        set_project_stage_impl(&h.store, &h.ai, "", "work", Some("claude_code")).unwrap_err(),
        ERR_NO_PROJECT
    );
    assert!(h.store.load_agentic_stage_overrides("/dev/acme").unwrap().is_empty());
}

// AIC-FR-TYCZ, AIC-FR-ZTTQ: a stage whose CLI stops verifying keeps its stored
// override, reports `override_unavailable` with the project's vendor in
// effect, and its turns run on the project's vendor. Re-verifying restores it.
#[test]
fn an_unavailable_stage_override_falls_back_to_the_project_and_stays_stored() {
    let h = two_clis();
    set_project_stage_impl(&h.store, &h.ai, "/dev/acme", "work", Some("codex")).unwrap();
    h.fs.remove("/usr/bin/codex");

    let stages = get_project_stages_impl(&h.store, &h.ai, "/dev/acme").unwrap();
    assert_eq!(stages.work.resolution, ProjectResolution::OverrideUnavailable);
    assert_eq!(stages.work.vendor.as_deref(), Some("claude_code"));
    assert_eq!(stages.work.override_vendor.as_deref(), Some("codex"));
    assert_eq!(stages.choosable, vec!["claude_code".to_string()]);
    assert_eq!(cli(&h, Some("work")).0, "claude_code");

    h.fs.add_executable("/usr/bin/codex");
    assert_eq!(cli(&h, Some("work")).0, "codex", "the author's choice comes back");
}

// AIC-FR-ZTTQ, AIC-FR-19, AIC-FR-10: each stage runs on its own vendor with
// that vendor's own selections for the kind; every kind with no override and a
// null kind take the project's vendor.
#[test]
fn each_stage_runs_on_its_own_vendor_with_that_vendors_selections() {
    let h = two_clis();
    set_model_impl(&h.store, &h.ai, "claude_code", None, Some("opus")).unwrap();
    set_effort_impl(&h.store, &h.ai, "claude_code", Some("review"), Some("max")).unwrap();
    set_model_impl(&h.store, &h.ai, "codex", None, Some("gpt-6-sol")).unwrap();
    set_model_impl(&h.store, &h.ai, "codex", Some("work"), Some("gpt-6.1-sol")).unwrap();
    set_effort_impl(&h.store, &h.ai, "codex", Some("work"), Some("high")).unwrap();

    set_project_stage_impl(&h.store, &h.ai, "/dev/acme", "work", Some("codex")).unwrap();
    assert_eq!(
        cli(&h, Some("work")),
        ("codex".to_string(), Some("gpt-6.1-sol".into()), Some("high".into()))
    );
    assert_eq!(
        cli(&h, Some("review")),
        ("claude_code".to_string(), Some("opus".into()), Some("max".into())),
        "the review stage has no override and follows the project",
    );
    for kind in [Some("semantic_rebase"), Some("pr_maintenance"), Some("drift_check"), None] {
        assert_eq!(cli(&h, kind).0, "claude_code", "{kind:?} has no override");
    }

    set_project_stage_impl(&h.store, &h.ai, "/dev/acme", "work", Some("claude_code")).unwrap();
    set_project_stage_impl(&h.store, &h.ai, "/dev/acme", "review", Some("codex")).unwrap();
    assert_eq!(cli(&h, Some("work")).0, "claude_code");
    assert_eq!(
        cli(&h, Some("review")),
        ("codex".to_string(), Some("gpt-6-sol".into()), None),
        "codex's default model, and no effort it was not given for review",
    );
}

// AIC-FR-ZTTQ: a verified stage override answers even when the project itself
// resolves nothing, and a stage that resolves nothing keeps the project's
// refusal.
#[test]
fn a_stage_override_answers_where_the_project_resolves_nothing() {
    let h = all_clis_harness();
    for (vendor, path) in CLI_BINARIES.iter().take(2) {
        verify_integration_impl(&h.store, &h.ai, vendor, &cli_config_for(vendor, path)).unwrap();
    }
    assert_eq!(
        resolve_agentic_invocation(&h.store, &h.ai, "/dev/acme", Some("work")).unwrap_err(),
        ERR_NONE_SELECTED
    );
    set_project_stage_impl(&h.store, &h.ai, "/dev/acme", "work", Some("codex")).unwrap();
    assert_eq!(cli(&h, Some("work")).0, "codex");
    assert_eq!(
        resolve_agentic_invocation(&h.store, &h.ai, "/dev/acme", Some("review")).unwrap_err(),
        ERR_NONE_SELECTED
    );
}

/// AIC-FR-TYCZ: the pure resolution of one stage.
#[test]
fn resolve_stage_reads_the_override_against_the_project() {
    let project = ProjectAgenticIntegration {
        vendor: Some("claude_code".into()),
        resolution: ProjectResolution::Inherited,
        override_vendor: None,
    };
    let verified = |vendor: &str| vendor == "codex";
    assert_eq!(
        resolve_stage(&project, Some("codex"), verified).resolution,
        ProjectResolution::Overridden
    );
    let gone = resolve_stage(&project, Some("opencode"), verified);
    assert_eq!(gone.resolution, ProjectResolution::OverrideUnavailable);
    assert_eq!(gone.vendor.as_deref(), Some("claude_code"));
    assert_eq!(resolve_stage(&project, None, verified).resolution, ProjectResolution::Inherited);
}

// AIC-FR-HOCA, AIC-FR-TYCZ, AIC-FR-ZTTQ, EAC-FR-IRRD: each stage override moves
// its own turn kinds and no other one. A merge turn runs on the work or the
// review agent, and never on the reconciliation agent.
#[test]
fn each_stage_override_moves_its_own_turns_alone() {
    use crate::implementation_agents::TurnKind::{self, *};
    const KINDS: [TurnKind; 8] =
        [Work, MergeWork, Proof, Review, MergeReview, SemanticRebase, PrMaintenance, DriftCheck];
    let h = two_clis();
    for (stage, moved) in [
        ("work", &[Work, MergeWork, Proof][..]),
        ("review", &[Review, MergeReview]),
        ("semantic_rebase", &[SemanticRebase]),
        ("pr_maintenance", &[PrMaintenance]),
        ("drift_check", &[DriftCheck]),
    ] {
        let set =
            set_project_stage_impl(&h.store, &h.ai, "/dev/acme", stage, Some("codex")).unwrap();
        for (name, resolved) in [
            ("work", &set.work),
            ("review", &set.review),
            ("semantic_rebase", &set.semantic_rebase),
            ("pr_maintenance", &set.pr_maintenance),
            ("drift_check", &set.drift_check),
        ] {
            let vendor = if name == stage { "codex" } else { "claude_code" };
            assert_eq!(resolved.vendor.as_deref(), Some(vendor), "{stage} is set: {name}");
        }
        for kind in KINDS {
            let vendor = if moved.contains(&kind) { "codex" } else { "claude_code" };
            assert_eq!(cli(&h, Some(kind.role().as_str())).0, vendor, "{stage} is set: {kind:?}");
        }
        set_project_stage_impl(&h.store, &h.ai, "/dev/acme", stage, None).unwrap();
    }
}

// AIC-FR-ZTTQ, AIC-FR-16: the project-only read path ignores the stage
// overrides, so a caller that is not a graduation turn (the interactive
// terminal) keeps the project's CLI and that CLI's `work` selections.
#[test]
fn the_project_read_path_ignores_the_stage_overrides() {
    let h = two_clis();
    set_model_impl(&h.store, &h.ai, "claude_code", Some("work"), Some("opus")).unwrap();
    set_project_stage_impl(&h.store, &h.ai, "/dev/acme", "work", Some("codex")).unwrap();
    match resolve_project_agentic_invocation(&h.store, &h.ai, "/dev/acme", Some("work")).unwrap() {
        AgenticInvocation::Cli { vendor, model_id, .. } => {
            assert_eq!(vendor, "claude_code");
            assert_eq!(model_id.as_deref(), Some("opus"));
        }
        other => panic!("a CLI vendor resolved to {other:?}"),
    }
    assert_eq!(cli(&h, Some("work")).0, "codex", "a graduation work turn follows the stage");
}

// FOR-FR-KNKB, FOR-FR-TFKN, GXD-FR-KOEX: the profiles of a Factory item take
// the place of the project stage override for the stage they name. A stage
// they do not name keeps the project stage override, and the proof turn reads
// the `work` stage.
#[test]
fn an_item_profile_takes_the_place_of_the_project_stage_override() {
    let h = two_clis();
    set_project_stage_impl(&h.store, &h.ai, "/dev/acme", "review", Some("codex")).unwrap();
    let item: std::collections::BTreeMap<String, String> =
        [("work".to_string(), "codex".to_string())].into_iter().collect();
    let vendor = |kind: &str, item: Option<&std::collections::BTreeMap<String, String>>| {
        match resolve_agentic_invocation_with(&h.store, &h.ai, "/dev/acme", Some(kind), item)
            .unwrap()
        {
            AgenticInvocation::Cli { vendor, .. } => vendor,
            other => panic!("a CLI vendor resolved to {other:?}"),
        }
    };
    assert_eq!(vendor("work", None), "claude_code", "no item: the project integration");
    assert_eq!(vendor("work", Some(&item)), "codex", "the item names the work stage");
    assert_eq!(vendor("review", Some(&item)), "codex", "the project stage override stays");
    let proof = crate::implementation_agents::TurnKind::Proof.role().as_str();
    assert_eq!(vendor(proof, Some(&item)), "codex", "the proof turn reads the work stage");
}
