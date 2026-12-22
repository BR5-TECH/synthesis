//! PSS-FR-GHXF / PSS-FR-ZYDN: the locked read-modify-write of `local.toml`.

use super::*;
use crate::project_settings::agent_environment::{
    write_agent_environment_to, write_devcontainer_probe_to, AgentEnvironment, DevcontainerProbe,
};
use crate::project_settings::ai_image_checks::{
    load_ai_image_checks, save_ai_image_check, ImageCheckResult, ModelImageCheck,
};
use tempfile::TempDir;

/// A project root whose `local.toml` holds `text` as it is.
fn root_with_local(dir: &TempDir, text: &str) -> crate::fs::RootFs {
    let root = crate::fs::RootFs::for_root(dir.path());
    std::fs::create_dir_all(dir.path().join(".synthesis")).unwrap();
    std::fs::write(local_toml_path(&root), text).unwrap();
    root
}

/// One save of a project-local section.
type LocalSave = fn(&crate::fs::RootFs) -> Result<(), String>;

/// Every save of a project-local section, the internal ones included. Each one
/// writes the same value at each call.
const LOCAL_SAVES: &[(&str, LocalSave)] = &[
    ("changes panel", |root| save_changes_panel_state_to(root, branch_state("main"))),
    ("library panel", |root| {
        save_library_panel_state_to(root, library_state(&["a"], ArtifactTypeFilter::AllFiles, ""))
    }),
    ("notes panel", |root| {
        save_notes_panel_state_to(root, notes_state(NotesScopePosition::All, ""))
    }),
    ("drafts panel", |root| {
        save_drafts_panel_state_to(root, drafts_state(DraftsStatusFilter::All, "d", &["UI"]))
    }),
    ("publication remote", |root| {
        save_publication_remote_selection_to(
            root,
            Some(PublicationRemoteSelection { name: "origin".into(), url: "https://h/r".into() }),
        )
    }),
    ("docker in docker", |root| {
        save_docker_in_docker_settings_to(
            root,
            DockerInDockerSettings { enabled: true, ..Default::default() },
        )
    }),
    ("agent environment", |root| write_agent_environment_to(root, &AgentEnvironment::default())),
    ("github pending claims", |root| {
        save_github_pending_claims_to(
            root,
            &[GithubPendingClaim {
                repository_host: "github.com".into(),
                repository_owner: "o".into(),
                repository_name: "r".into(),
                issue_number: 4,
                issue_url: "https://github.com/o/r/issues/4".into(),
                project_node_id: "P".into(),
                draft_id: None,
                claimed_at: "2026-07-01T00:00:00Z".into(),
            }],
        )
    }),
    ("devcontainer probe", |root| write_devcontainer_probe_to(root, &DevcontainerProbe::default())),
    ("ai image checks", |root| {
        save_ai_image_check(
            root,
            &ModelImageCheck {
                provider: "custom".into(),
                base_url: "https://a".into(),
                model_id: "m".into(),
                result: ImageCheckResult::Supported,
                checked_at: "x".into(),
                images_enabled: true,
            },
        )
    }),
];

/// Every panel record and the Docker-in-Docker record read as their defaults.
fn assert_reads_the_defaults(root: &crate::fs::RootFs) {
    assert_eq!(load_changes_panel_state_from(root), ChangesPanelState::default());
    assert_eq!(load_library_panel_state_from(root), LibraryPanelState::default());
    assert_eq!(load_notes_panel_state_from(root), NotesPanelState::default());
    assert_eq!(load_drafts_panel_state_from(root), DraftsPanelState::default());
    assert_eq!(load_docker_in_docker_settings_from(root), DockerInDockerSettings::default());
}

/// Every panel record and the Docker-in-Docker record hold what
/// [`LOCAL_SAVES`] wrote.
fn assert_reads_the_saved_values(root: &crate::fs::RootFs) {
    assert_eq!(load_changes_panel_state_from(root), branch_state("main"));
    assert_eq!(
        load_library_panel_state_from(root),
        library_state(&["a"], ArtifactTypeFilter::AllFiles, "")
    );
    assert_eq!(load_notes_panel_state_from(root), notes_state(NotesScopePosition::All, ""));
    assert_eq!(
        load_drafts_panel_state_from(root),
        drafts_state(DraftsStatusFilter::All, "d", &["UI"])
    );
    assert!(load_docker_in_docker_settings_from(root).enabled);
    assert_eq!(load_ai_image_checks(root).len(), 1);
}

const REFUSED: &str = "project-local store unreadable; save refused";

/// The `ERROR` records of a refused save that name the `local.toml` of `root`.
fn refusals(root: &crate::fs::RootFs) -> Vec<crate::logging::LogRecord> {
    let path = local_toml_path(root).display().to_string();
    let filter: crate::logging::LogFilter =
        serde_json::from_value(serde_json::json!({ "query": path })).unwrap();
    crate::logging::BUFFER
        .query(&filter, None, 5000)
        .expect("a page")
        .records
        .into_iter()
        .filter(|r| r.level == crate::logging::LogLevel::Error && r.message == REFUSED)
        .filter(|r| r.fields.get("path") == Some(&serde_json::json!(path)))
        .collect()
}

// PSS-FR-ZYDN: a `local.toml` that exists and does not parse refuses every
// save with `local_store_unreadable`, and the file stays byte for byte.
// PSS-FR-10: a read of it is silent and answers the defaults.
#[test]
fn a_malformed_local_file_refuses_every_save_and_is_not_written() {
    let dir = TempDir::new().unwrap();
    let damaged = "not = [valid\n[layout]\nwidth = 280\n";
    let root = root_with_local(&dir, damaged);

    for (save, run) in LOCAL_SAVES {
        assert_eq!(run(&root), Err(ERR_LOCAL_STORE_UNREADABLE.to_string()), "{save}");
    }
    assert_reads_the_defaults(&root);
    assert_eq!(std::fs::read_to_string(local_toml_path(&root)).unwrap(), damaged);
    // Each refusal is an ERROR record with the path and the kind of error, and
    // no content of the file.
    let logged = refusals(&root);
    assert_eq!(logged.len(), LOCAL_SAVES.len());
    for record in &logged {
        assert_eq!(record.fields.get("error_kind"), Some(&serde_json::json!("toml")));
        let line = serde_json::to_string(record).unwrap();
        assert!(!line.contains("valid"), "no content of the file: {line}");
    }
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
    let logged = refusals(&root);
    assert_eq!(logged.len(), 1, "the refusal is an ERROR record");
    let kind = logged[0].fields.get("error_kind").and_then(|v| v.as_str()).expect("a kind");
    assert_ne!(kind, "not_found");
}

// PSS-FR-ZYDN: only a missing file reads as an empty store, so every save of
// a fresh project succeeds. PSS-FR-16, PSS-FR-18, PSS-FR-19, PSS-FR-20,
// PSS-FR-DIND: the store belongs to one worktree. Nothing is copied into
// another one, and a save there changes nothing here.
#[test]
fn every_save_of_a_fresh_worktree_persists_in_that_worktree_only() {
    let (a_dir, b_dir) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    let a = crate::fs::RootFs::for_root(a_dir.path());
    let b = crate::fs::RootFs::for_root(b_dir.path());

    for (save, run) in LOCAL_SAVES {
        assert_eq!(run(&a), Ok(()), "{save}");
    }
    assert_reads_the_saved_values(&a);
    assert_reads_the_defaults(&b);
    assert!(!b_dir.path().join(".synthesis/local.toml").exists(), "nothing was copied");

    let of_a = std::fs::read(local_toml_path(&a)).unwrap();
    let of_b = library_state(&["src"], ArtifactTypeFilter::Skill, "hook");
    save_library_panel_state_to(&b, of_b.clone()).unwrap();
    assert_eq!(load_library_panel_state_from(&b), of_b);
    assert_eq!(load_local(&b).len(), 1, "the other worktree holds its own section only");
    assert_eq!(std::fs::read(local_toml_path(&a)).unwrap(), of_a);
}

// PSS-FR-GHXF, PSS-FR-06, PSS-FR-12, PSS-FR-15, PSS-FR-18, PSS-FR-19,
// PSS-FR-20, PSS-FR-QWTN, PSS-FR-KWIM: `local.toml` is shared, and a save
// rewrites the whole file. So each save keeps every other section, also one that
// this build does not know, and no save writes `project.toml`.
#[test]
fn every_save_keeps_every_other_section() {
    let dir = TempDir::new().unwrap();
    let root = root_with_local(
        &dir,
        "someScalar = 7\n\n[layout]\nverticalPanelWidth = 280\n\n\
         [recentlyEdited]\nids = [\"a.md\", \"b.md\"]\n",
    );
    let unknown = load_local(&root);
    assert_eq!(unknown.len(), 3);
    for (save, run) in LOCAL_SAVES {
        assert_eq!(run(&root), Ok(()), "{save}");
        let held = load_local(&root);
        for (key, value) in &unknown {
            assert_eq!(held.get(key), Some(value), "{save} keeps {key}");
        }
    }
    assert_reads_the_saved_values(&root);

    // Every section is there now, so a save that drops one shows here whatever
    // the order of the two.
    let complete = load_local(&root);
    for (save, run) in LOCAL_SAVES {
        assert_eq!(run(&root), Ok(()), "{save}");
        assert_eq!(load_local(&root), complete, "{save} changes no other section");
    }
    assert!(!dir.path().join(".synthesis/project.toml").exists(), "every save stays local");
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
