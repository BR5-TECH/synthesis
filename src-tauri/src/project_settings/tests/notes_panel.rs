//! The Notes panel state (PSS-FR-19, PSS-FR-16).
//!
//! One part of `../tests/mod.rs`, which holds the fixtures these run against.

use super::*;

// -----------------------------------------------------------------------
// PSS-FR-19 / PSS-FR-16 — the Notes panel state
// -----------------------------------------------------------------------

#[test]
fn an_unconfigured_worktree_defaults_to_the_entity_position_and_no_filter() {
    // PSS-FR-19 first half.
    let dir = TempDir::new().unwrap();
    let state = load_notes_panel_state_from(&crate::fs::RootFs::for_root(dir.path()));
    assert_eq!(state.scope_position, NotesScopePosition::Entity);
    assert_eq!(state.text_filter, "");
    assert_eq!(state, NotesPanelState::default());
}

#[test]
fn the_notes_state_round_trips_across_a_relaunch_in_local_toml() {
    // PSS-FR-19 second half: both values survive a relaunch, and they land
    // in the gitignored per-machine store rather than the committed one —
    // the notes themselves are committed (NTC-FR-01), the *view* of them is
    // not. PSS-FR-16 second half: this store performs no validation. Whether
    // the entity position is renderable at all is NTS-FR-09's decision, so the
    // value comes back as it was written.
    let dir = TempDir::new().unwrap();
    for position in
        [NotesScopePosition::All, NotesScopePosition::Project, NotesScopePosition::Entity]
    {
        let saved = notes_state(position, "handoff");
        save_notes_panel_state_to(&crate::fs::RootFs::for_root(dir.path()), saved.clone()).unwrap();
        assert_eq!(load_notes_panel_state_from(&crate::fs::RootFs::for_root(dir.path())), saved);
    }

    let local = dir.path().join(".synthesis/local.toml");
    assert!(local.is_file());
    let text = std::fs::read_to_string(&local).unwrap();
    assert!(text.contains("handoff"), "{text}");
    assert!(
        !dir.path().join(".synthesis/project.toml").exists(),
        "the committed project config must not be touched"
    );
    assert!(dir.path().join(".synthesis/.gitignore").is_file());
}

#[test]
fn a_notes_whole_record_write_replaces_every_field() {
    // PSS-FR-19: the record is written whole, so a caller changing one
    // field supplies the other unchanged.
    let dir = TempDir::new().unwrap();
    save_notes_panel_state_to(
        &crate::fs::RootFs::for_root(dir.path()),
        notes_state(NotesScopePosition::All, "spec"),
    )
    .unwrap();
    save_notes_panel_state_to(
        &crate::fs::RootFs::for_root(dir.path()),
        notes_state(NotesScopePosition::Project, ""),
    )
    .unwrap();
    assert_eq!(
        load_notes_panel_state_from(&crate::fs::RootFs::for_root(dir.path())),
        notes_state(NotesScopePosition::Project, "")
    );
}

#[test]
fn one_damaged_notes_field_does_not_cost_the_other() {
    // PSS-FR-10 / PSS-FR-19: a position written by a newer build must not
    // throw away the filter text beside it.
    let dir = TempDir::new().unwrap();
    std::fs::create_dir_all(dir.path().join(".synthesis")).unwrap();
    std::fs::write(
        dir.path().join(".synthesis/local.toml"),
        "[notes_panel]\nscopePosition = \"constellation\"\ntextFilter = \"spec\"\n",
    )
    .unwrap();

    let state = load_notes_panel_state_from(&crate::fs::RootFs::for_root(dir.path()));
    assert_eq!(state.text_filter, "spec");
    assert_eq!(
        state.scope_position,
        NotesScopePosition::Entity,
        "only the unreadable field falls back"
    );
}

#[test]
fn notes_state_serialises_the_wire_shape_the_frontend_types_against() {
    let json = serde_json::to_value(notes_state(NotesScopePosition::All, "spec")).unwrap();
    assert_eq!(json["scopePosition"], "all");
    assert_eq!(json["textFilter"], "spec");
    for (variant, text) in [
        (NotesScopePosition::Entity, "entity"),
        (NotesScopePosition::Project, "project"),
        (NotesScopePosition::All, "all"),
    ] {
        assert_eq!(serde_json::to_value(variant).unwrap(), text);
        let parsed: NotesScopePosition = serde_json::from_str(&format!("\"{text}\"")).unwrap();
        assert_eq!(parsed, variant);
    }
}
