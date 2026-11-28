//! PSS-FR-GHXF / PSS-FR-ZYDN: the locked read-modify-write of `local.toml`.

use super::*;
use crate::project_settings::agent_environment::{write_agent_environment_to, AgentEnvironment};
use tempfile::TempDir;

/// A project root whose `local.toml` holds `text` as it is.
fn root_with_local(dir: &TempDir, text: &str) -> crate::fs::RootFs {
    let root = crate::fs::RootFs::for_root(dir.path());
    std::fs::create_dir_all(dir.path().join(".synthesis")).unwrap();
    std::fs::write(local_toml_path(&root), text).unwrap();
    root
}

/// Every save of a project-local section, the internal ones included.
fn every_local_save(root: &crate::fs::RootFs) -> Vec<(&'static str, Result<(), String>)> {
    vec![
        ("changes panel", save_changes_panel_state_to(root, branch_state("main"))),
        (
            "library panel",
            save_library_panel_state_to(
                root,
                library_state(&["a"], ArtifactTypeFilter::AllFiles, ""),
            ),
        ),
        ("notes panel", save_notes_panel_state_to(root, notes_state(NotesScopePosition::All, ""))),
        (
            "drafts panel",
            save_drafts_panel_state_to(root, drafts_state(DraftsStatusFilter::Active, "", &[])),
        ),
        ("publication remote", save_publication_remote_selection_to(root, None)),
        (
            "docker in docker",
            save_docker_in_docker_settings_to(root, DockerInDockerSettings::default()),
        ),
        ("agent environment", write_agent_environment_to(root, &AgentEnvironment::default())),
        ("github pending claims", save_github_pending_claims_to(root, &[])),
    ]
}

// PSS-FR-ZYDN: a `local.toml` that exists and does not parse refuses every
// save with `local_store_unreadable`, and the file stays byte for byte.
#[test]
fn a_malformed_local_file_refuses_every_save_and_is_not_written() {
    let dir = TempDir::new().unwrap();
    let damaged = "not = [valid\n[layout]\nwidth = 280\n";
    let root = root_with_local(&dir, damaged);

    for (save, outcome) in every_local_save(&root) {
        assert_eq!(outcome, Err(ERR_LOCAL_STORE_UNREADABLE.to_string()), "{save}");
    }
    assert_eq!(std::fs::read_to_string(local_toml_path(&root)).unwrap(), damaged);
}

// PSS-FR-ZYDN: a `local.toml` that cannot be read at all (here a directory in
// its place) refuses the save the same way, and nothing replaces it.
#[test]
fn an_unreadable_local_file_refuses_the_save() {
    let dir = TempDir::new().unwrap();
    let root = crate::fs::RootFs::for_root(dir.path());
    std::fs::create_dir_all(local_toml_path(&root)).unwrap();

    let outcome = save_notes_panel_state_to(&root, notes_state(NotesScopePosition::All, "x"));

    assert_eq!(outcome, Err(ERR_LOCAL_STORE_UNREADABLE.to_string()));
    assert!(local_toml_path(&root).is_dir());
}

// PSS-FR-ZYDN: only a missing file reads as an empty store, so every save of
// a fresh project succeeds.
#[test]
fn a_missing_local_file_reads_as_an_empty_store_for_every_save() {
    let dir = TempDir::new().unwrap();
    let root = crate::fs::RootFs::for_root(dir.path());

    for (save, outcome) in every_local_save(&root) {
        assert_eq!(outcome, Ok(()), "{save}");
    }
    assert_eq!(
        load_changes_panel_state_from(&root).target_branch.as_deref(),
        Some("main"),
        "the saves persist"
    );
}

// PSS-FR-GHXF: saves of different sections that run at the same time all
// persist. Each thread writes its own section, and no save loses the section
// of another.
#[test]
fn concurrent_saves_of_different_sections_all_persist() {
    let dir = TempDir::new().unwrap();
    let root = root_with_local(&dir, "keep = 1\n");
    for round in 0..20 {
        let text = format!("round {round}");
        let barrier = std::sync::Barrier::new(4);
        std::thread::scope(|scope| {
            scope.spawn(|| {
                barrier.wait();
                save_changes_panel_state_to(&root, branch_state(&text)).unwrap();
            });
            scope.spawn(|| {
                barrier.wait();
                save_library_panel_state_to(
                    &root,
                    library_state(&[], ArtifactTypeFilter::AllFiles, &text),
                )
                .unwrap();
            });
            scope.spawn(|| {
                barrier.wait();
                save_notes_panel_state_to(&root, notes_state(NotesScopePosition::All, &text))
                    .unwrap();
            });
            scope.spawn(|| {
                barrier.wait();
                save_drafts_panel_state_to(
                    &root,
                    drafts_state(DraftsStatusFilter::Active, &text, &[]),
                )
                .unwrap();
            });
        });
        assert_eq!(load_changes_panel_state_from(&root).target_branch.as_deref(), Some(&*text));
        assert_eq!(load_library_panel_state_from(&root).text_filter, text);
        assert_eq!(load_notes_panel_state_from(&root).text_filter, text);
        assert_eq!(load_drafts_panel_state_from(&root).text_filter, text);
        assert_eq!(load_local(&root).get("keep").and_then(|v| v.as_integer()), Some(1));
    }
}
