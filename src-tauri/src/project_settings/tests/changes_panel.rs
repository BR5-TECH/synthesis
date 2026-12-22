//! The Changes panel state (PSS-FR-15) and its wire shape.
//!
//! One part of `../tests/mod.rs`, which holds the fixtures these run against.

use super::*;

// -----------------------------------------------------------------------
// PSS-FR-15
// -----------------------------------------------------------------------

// PSS-FR-15, PSS-FR-MXLU: with nothing saved the mode is Uncommitted with no
// target, and the view fields are `all_artifacts`, empty text and no collapsed
// folder.
#[test]
fn an_unconfigured_project_reads_every_field_as_its_default() {
    let dir = TempDir::new().unwrap();
    let state = load_changes_panel_state_from(&crate::fs::RootFs::for_root(dir.path()));
    assert_eq!(state.mode, ChangesMode::Uncommitted);
    assert_eq!(state.target_branch, None);
    assert_eq!(state.artifact_type_filter, ArtifactTypeFilter::AllArtifacts);
    assert_eq!(state.text_filter, "");
    assert!(state.collapsed_paths.is_empty());
}

// PSS-FR-15, PSS-FR-MXLU, CHG-FR-07: the comparison, the lens, the text search
// and the collapsed folders survive a relaunch, which is a fresh read of the
// same root. The project has no such branch: this store never checks that a
// branch exists, and the UI surfaces a stale one (CHG-FR-27).
#[test]
fn the_panel_state_round_trips_in_the_gitignored_local_toml() {
    let dir = TempDir::new().unwrap();
    let state = ChangesPanelState {
        mode: ChangesMode::Branch,
        target_branch: Some("feature/old".into()),
        artifact_type_filter: ArtifactTypeFilter::AllFiles,
        text_filter: "spec".into(),
        collapsed_paths: vec!["rev:src".into(), "unrev:docs".into()],
    };
    save_changes_panel_state_to(&crate::fs::RootFs::for_root(dir.path()), state.clone()).unwrap();
    let restored = load_changes_panel_state_from(&crate::fs::RootFs::for_root(dir.path()));
    assert_eq!(restored, state);

    // PSS-FR-15: project-local scope, so each machine keeps its own target
    // branch rather than committing it to the repository.
    let local = dir.path().join(".synthesis/local.toml");
    assert!(local.is_file(), "the state lands in .synthesis/local.toml");
    let text = std::fs::read_to_string(&local).unwrap();
    assert!(text.contains("feature/old"), "{text}");
    assert!(
        !dir.path().join(".synthesis/project.toml").exists(),
        "the committed project config must not be touched"
    );
    // PSS-FR-03: `local.toml` is per-machine and must not reach the repo.
    let ignore = dir.path().join(".synthesis/.gitignore");
    assert!(ignore.is_file(), "an ignore file is written alongside it");
}

#[test]
fn a_later_save_replaces_the_previous_state() {
    let dir = TempDir::new().unwrap();
    save_changes_panel_state_to(&crate::fs::RootFs::for_root(dir.path()), branch_state("develop"))
        .unwrap();
    save_changes_panel_state_to(
        &crate::fs::RootFs::for_root(dir.path()),
        ChangesPanelState {
            mode: ChangesMode::Uncommitted,
            target_branch: Some("main".into()),
            ..ChangesPanelState::default()
        },
    )
    .unwrap();
    let restored = load_changes_panel_state_from(&crate::fs::RootFs::for_root(dir.path()));
    assert_eq!(restored.mode, ChangesMode::Uncommitted);
    assert_eq!(restored.target_branch.as_deref(), Some("main"));
}

#[test]
fn a_local_file_whose_changes_panel_section_is_the_wrong_shape_falls_back() {
    // PSS-FR-10: project-local damage is repaired, not surfaced. A section
    // written by an older or newer build must not break the panel.
    let dir = TempDir::new().unwrap();
    std::fs::create_dir_all(dir.path().join(".synthesis")).unwrap();
    std::fs::write(dir.path().join(".synthesis/local.toml"), "changes_panel = \"not-a-table\"\n")
        .unwrap();
    assert_eq!(
        load_changes_panel_state_from(&crate::fs::RootFs::for_root(dir.path())),
        ChangesPanelState::default()
    );
    // And a save over it repairs the section rather than failing.
    save_changes_panel_state_to(&crate::fs::RootFs::for_root(dir.path()), branch_state("develop"))
        .unwrap();
    assert_eq!(
        load_changes_panel_state_from(&crate::fs::RootFs::for_root(dir.path())),
        branch_state("develop")
    );
}

// -----------------------------------------------------------------------
// Wire shape
// -----------------------------------------------------------------------

#[test]
fn state_serialises_camel_case_with_lowercase_modes() {
    let json = serde_json::to_value(branch_state("develop")).unwrap();
    // PSS-FR-MXLU: the view fields travel beside the comparison.
    assert_eq!(
        json,
        serde_json::json!({
            "mode": "branch",
            "targetBranch": "develop",
            "artifactTypeFilter": "all_artifacts",
            "textFilter": "",
            "collapsedPaths": []
        })
    );
    let default = serde_json::to_value(ChangesPanelState::default()).unwrap();
    assert!(default.get("targetBranch").is_none(), "an absent target branch is omitted, not null");
    assert_eq!(default["mode"], "uncommitted");
}

#[test]
fn state_deserialises_from_the_frontend_shape_and_from_a_partial_one() {
    let full: ChangesPanelState =
        serde_json::from_str(r#"{"mode":"branch","targetBranch":"develop"}"#).unwrap();
    assert_eq!(full, branch_state("develop"));
    // A payload with no target branch is legal (Uncommitted mode).
    let partial: ChangesPanelState = serde_json::from_str(r#"{"mode":"uncommitted"}"#).unwrap();
    assert_eq!(partial, ChangesPanelState::default());
    // So is an empty object.
    let empty: ChangesPanelState = serde_json::from_str("{}").unwrap();
    assert_eq!(empty, ChangesPanelState::default());
}

#[test]
fn mode_rejects_an_unknown_value() {
    assert!(serde_json::from_str::<ChangesMode>("\"everything\"").is_err());
}

// -----------------------------------------------------------------------
// PSS-FR-MXLU
// -----------------------------------------------------------------------

// PSS-FR-MXLU: one bad value resets only itself. A section written by an older
// build (mode and target only) also keeps its comparison.
#[test]
fn a_bad_field_resets_only_itself() {
    let dir = TempDir::new().unwrap();
    let synthesis = dir.path().join(".synthesis");
    std::fs::create_dir_all(&synthesis).unwrap();
    std::fs::write(
        synthesis.join("local.toml"),
        "[changes_panel]\nmode = \"branch\"\ntargetBranch = \"dev\"\nartifactTypeFilter = \"no_such_lens\"\ntextFilter = 7\ncollapsedPaths = [\"a\"]\n",
    )
    .unwrap();
    let state = load_changes_panel_state_from(&crate::fs::RootFs::for_root(dir.path()));
    assert_eq!(state.mode, ChangesMode::Branch);
    assert_eq!(state.target_branch.as_deref(), Some("dev"));
    assert_eq!(state.artifact_type_filter, ArtifactTypeFilter::AllArtifacts);
    assert_eq!(state.text_filter, "");
    assert_eq!(state.collapsed_paths, vec!["a".to_string()]);
}
