//! The Tasks panel state (PSS-FR-20, PSS-FR-16).
//!
//! One part of `../tests/mod.rs`, which holds the fixtures these run against.

use super::*;

// -----------------------------------------------------------------------
// Tasks panel state (PSS-FR-20, PSS-FR-16)
// -----------------------------------------------------------------------

#[test]
fn ts23_tasks_panel_state_defaults_round_trips_and_is_never_validated() {
    let dir = TempDir::new().unwrap();
    std::fs::create_dir_all(dir.path().join(".synthesis")).unwrap();
    let root = crate::fs::RootFs::for_root(dir.path());

    // Nothing persisted yet: the `active` position, empty filter, nothing
    // expanded (PSS-FR-20).
    assert_eq!(load_tasks_panel_state_from(&root), TasksPanelState::default());
    assert_eq!(load_tasks_panel_state_from(&root).status_filter, TasksStatusFilter::Active);

    for position in [TasksStatusFilter::Published, TasksStatusFilter::Archived] {
        let saved = tasks_state(position, "window", &["UI", "UI/Components"]);
        save_tasks_panel_state_to(&root, saved.clone()).unwrap();
        assert_eq!(load_tasks_panel_state_from(&root), saved);
    }

    // Project-local, not project-public.
    assert!(dir.path().join(".synthesis/local.toml").is_file());
    assert!(!dir.path().join(".synthesis/project.toml").exists());

    // A path naming a folder since deleted is returned unchanged rather than
    // pruned: this store performs no validation.
    assert!(load_tasks_panel_state_from(&root)
        .expanded_folders
        .contains(&"UI/Components".to_string()));
}

#[test]
fn one_damaged_tasks_field_does_not_cost_the_other() {
    // PSS-FR-10 / PSS-FR-20: a position written by a newer build must not
    // throw away the author's expanded folders.
    let dir = TempDir::new().unwrap();
    std::fs::create_dir_all(dir.path().join(".synthesis")).unwrap();
    std::fs::write(
        dir.path().join(".synthesis/local.toml"),
        "[drafts_panel]\nstatusFilter = \"constellation\"\ntextFilter = \"spec\"\nexpandedFolders = [\"UI\"]\n",
    )
    .unwrap();

    let state = load_tasks_panel_state_from(&crate::fs::RootFs::for_root(dir.path()));
    assert_eq!(state.text_filter, "spec");
    assert_eq!(state.expanded_folders, vec!["UI".to_string()]);
    assert_eq!(
        state.status_filter,
        TasksStatusFilter::Active,
        "only the unreadable field falls back"
    );
}

#[test]
fn tasks_state_serialises_the_wire_shape_the_frontend_types_against() {
    let json = serde_json::to_value(tasks_state(TasksStatusFilter::All, "spec", &["UI"])).unwrap();
    assert_eq!(json["statusFilter"], "all");
    assert_eq!(json["textFilter"], "spec");
    assert_eq!(json["expandedFolders"][0], "UI");
    for (variant, text) in [
        (TasksStatusFilter::Active, "active"),
        (TasksStatusFilter::Archived, "archived"),
        (TasksStatusFilter::Graduated, "graduated"),
        (TasksStatusFilter::All, "all"),
        (TasksStatusFilter::Published, "published"),
    ] {
        assert_eq!(serde_json::to_value(variant).unwrap(), text);
        let parsed: TasksStatusFilter = serde_json::from_str(&format!("\"{text}\"")).unwrap();
        assert_eq!(parsed, variant);
    }
}
