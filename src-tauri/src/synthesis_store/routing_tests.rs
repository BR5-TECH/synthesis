//! The modules that keep drafts, notes and the project configuration read and
//! write the synthesis root, and the content root stays free of them.

use std::sync::Arc;

use crate::fs::{discover_project_root, FsAccess, RootFs};
use crate::notes::NoteScope;
use crate::project::ProjectState;

struct Fixture {
    content: tempfile::TempDir,
    store: tempfile::TempDir,
    project: ProjectState,
}

impl Fixture {
    fn new() -> Fixture {
        let content = tempfile::tempdir().unwrap();
        let store = tempfile::tempdir().unwrap();
        let access = FsAccess::builder()
            .allow_root(content.path())
            .allow_root(store.path())
            .build()
            .map(Arc::new)
            .unwrap();
        let project = ProjectState::default();
        project.set_root_with_access(content.path().to_path_buf(), Some(access));
        project.set_store_root(Some(store.path().to_path_buf()));
        Fixture { content, store, project }
    }

    fn content_has(&self, rel: &str) -> bool {
        self.project.require_root().unwrap().file_info(self.content.path().join(rel)).is_ok()
    }

    fn store_has(&self, rel: &str) -> bool {
        self.project.require_root().unwrap().file_info(self.store.path().join(rel)).is_ok()
    }
}

// SBS-FR-HQEU: the synthesis root is the store root while a store is mounted,
// and the content root again when it is not.
#[test]
fn the_synthesis_root_follows_the_store_root() {
    let fx = Fixture::new();
    let with_store = fx.project.require_synthesis_root().unwrap();
    assert_eq!(with_store.path(), fx.store.path());
    assert_eq!(fx.project.require_root().unwrap().path(), fx.content.path());

    fx.project.set_store_root(None);
    let without = fx.project.require_synthesis_root().unwrap();
    assert_eq!(without.path(), fx.content.path());
}

// SBS-FR-HQEU, SBS-FR-LGYN, SBS-FR-NDTZ: a draft is created and listed in the
// store root, and the content root holds none.
#[test]
fn a_draft_is_created_and_listed_in_the_store_root_alone() {
    let fx = Fixture::new();
    let root = fx.project.require_synthesis_root().unwrap();
    let created = crate::drafts::create_draft_impl(&root, None, None).unwrap();

    assert!(fx.store_has(".synthesis/drafts"), "the drafts are in the store root");
    assert!(!fx.content_has(".synthesis/drafts"), "the content root holds no draft");
    let listed = crate::drafts::list_drafts_impl(&root).drafts;
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, created.draft.id);

    // A module that is handed the content root reaches the same draft.
    let content = fx.project.require_root().unwrap();
    assert_eq!(crate::drafts::list_drafts_impl(&content).drafts.len(), 1);
    assert!(!fx.content_has(".synthesis/drafts"));
}

// SBS-FR-NDTZ, SBS-FR-LGYN: a note is written to and listed from the store
// root, and a note about a file of the content root still resolves.
#[test]
fn a_note_is_stored_in_the_store_root_and_still_resolves_its_file() {
    let fx = Fixture::new();
    let content = fx.project.require_root().unwrap();
    content.write_text_atomic("a.md", "# A").unwrap();
    let scope = NoteScope::Entity { entity_id: "a.md".into(), entity_path: "a.md".into() };
    let note = crate::notes::create_note_in(
        &content,
        scope,
        "body".into(),
        None,
        None,
        "2026-01-01T00:00:00Z",
    )
    .unwrap();

    assert!(fx.store_has(&format!(".synthesis/notes/{}.toml", note.id)));
    assert!(!fx.content_has(".synthesis/notes"), "the content root holds no note");
    let items = crate::notes::list_all_notes_in(&content, &content);
    assert_eq!(items.len(), 1);
    assert!(!items[0].unresolved, "the file of the content root resolves");
}

// SBS-FR-NDTZ, SBS-FR-HQEU: project.toml is read from and written to the store
// root.
#[test]
fn project_toml_is_read_and_written_in_the_store_root() {
    let fx = Fixture::new();
    let synthesis = fx.project.require_synthesis_root().unwrap();
    let config = crate::project_settings::ProjectConfig {
        draft_template: Some("template text".to_string()),
        ..Default::default()
    };
    crate::project_settings::save_project_config_to(&synthesis, config).unwrap();

    assert!(fx.store_has(".synthesis/project.toml"));
    assert!(!fx.content_has(".synthesis/project.toml"), "the content root holds no project.toml");
    let content = fx.project.require_root().unwrap();
    let read = crate::project_settings::load_project_config_from(&content).unwrap();
    assert_eq!(read.draft_template.as_deref(), Some("template text"));
}

// SBS-FR-NDTZ: the assignments of library.toml are in the store root.
#[test]
fn library_toml_is_read_and_written_in_the_store_root() {
    let fx = Fixture::new();
    let content = fx.project.require_root().unwrap();
    crate::scanning::assign(
        &content,
        "docs/a.md",
        crate::scanning::ArtifactType::Spec,
        crate::scanning::Scope::File,
    )
    .unwrap();
    assert!(fx.store_has(".synthesis/library.toml"));
    assert!(!fx.content_has(".synthesis/library.toml"));
    assert_eq!(crate::scanning::load_assignments(&content).assignments.len(), 1);
}

// SBS-FR-NDTZ, DSR-FR-KKTH, PST-FR-BTJK: the plan is in the store root, and each
// other Flow file is in the content root.
#[test]
fn the_plan_is_in_the_store_root_alone() {
    use crate::delivery::plan_file::{exists, put, read, root_of, PLAN_FLOW_ID};
    let fx = Fixture::new();
    let content = fx.project.require_root().unwrap();
    assert!(!exists(&content));
    put(&content, "{}\n").unwrap();
    assert!(fx.store_has(PLAN_FLOW_ID) && !fx.content_has(PLAN_FLOW_ID));
    assert_eq!(read(&content).as_deref(), Some("{}\n"));
    assert_eq!(root_of(&content, PLAN_FLOW_ID).path(), fx.store.path());
    assert_eq!(root_of(&content, "plans/a.flow").path(), fx.content.path());
}

// PST-FR-BTJK, CMS-FR-57, DSR-FR-WTTJ: a discussion of the plan finds its file and its
// text in the store root, and so does one that began on the plan of an older version.
#[test]
fn a_discussion_of_the_plan_reads_the_store_root() {
    use crate::comments::{self, DiscussionTarget, Stamp};
    use crate::delivery::plan_file::{put, PLAN_FLOW_ID};
    let fx = Fixture::new();
    let content = fx.project.require_root().unwrap();
    let store = tempfile::tempdir().unwrap();
    let logs = RootFs::for_root(store.path());
    let target = |id: &str| DiscussionTarget::Artifact { artifact_id: id.into() };
    let by = comments::Participant::local_human();
    let begin = |id: &str, at: &str| {
        let stamp = Stamp { by: &by, at };
        comments::open_discussion_in(
            &logs,
            &content,
            &target(id),
            None,
            "Why?".into(),
            Vec::new(),
            stamp,
        )
    };
    let plan = r#"{ "version": 3, "items": [], "edges": [] }"#;
    content.write_text_atomic(content.join("plans/a.flow"), plan).unwrap();
    begin("plans/a.flow", "2026-01-01T00:00:00Z").unwrap();
    assert!(begin(PLAN_FLOW_ID, "2026-01-02T00:00:00Z").is_err(), "there is no plan");

    put(&content, plan).unwrap();
    let plan_root = content.synthesis_root();
    comments::follow_rename(&logs, &plan_root, "plans/a.flow", PLAN_FLOW_ID);
    begin(PLAN_FLOW_ID, "2026-01-03T00:00:00Z").unwrap();
    let listed = comments::list_all_artifact_discussions_in(&logs, &content);
    let of_plan =
        listed.iter().filter(|d| d.discussion.artifact_id() == Some(PLAN_FLOW_ID)).count();
    assert_eq!((listed.len(), of_plan), (2, 2));
    assert!(listed.iter().all(|d| !d.owner_unavailable));
    let roots = crate::agent_conversations::Roots {
        worktree: &content,
        synthesis: &plan_root,
        store: &logs,
    };
    let text = crate::agent_conversations::artifact_text_for_test(roots, &target(PLAN_FLOW_ID));
    assert!(text.contains(r#""version": 3"#), "{text}");
}

// SBS-FR-HQEU: with no store, the content root keeps everything, as before.
#[test]
fn without_a_store_the_content_root_holds_the_moved_set() {
    let fx = Fixture::new();
    fx.project.set_store_root(None);
    let root = fx.project.require_synthesis_root().unwrap();
    crate::drafts::create_draft_impl(&root, None, None).unwrap();
    assert!(fx.content_has(".synthesis/drafts"));
    assert!(!fx.store_has(".synthesis/drafts"));
}

// SBS-FR-HQEU: a folder that holds the store marker is a project root.
#[test]
fn discover_project_root_accepts_the_store_marker() {
    let dir = tempfile::tempdir().unwrap();
    let root = RootFs::for_root(dir.path());
    let nested = dir.path().join("src/deep");
    root.write_text_atomic("src/deep/x.md", "x").unwrap();
    assert!(discover_project_root(&nested).is_err());

    root.write_text_atomic(super::repo::MARKER_FILE, "branch = \"synthesis\"\n").unwrap();
    assert_eq!(discover_project_root(&nested).unwrap(), dir.path());
}

// SBS-FR-RMVH: the open-time ignore step leaves the local ignore file alone
// where the store marker exists, and writes the usual one where it does not.
#[test]
fn the_ignore_step_leaves_the_store_ignore_file_alone() {
    let dir = tempfile::tempdir().unwrap();
    let root = RootFs::for_root(dir.path());
    let synthesis = dir.path().join(".synthesis");
    root.write_text_atomic(super::repo::MARKER_FILE, "branch = \"synthesis\"\n").unwrap();
    root.write_text_atomic(".synthesis/.gitignore", super::repo::LOCAL_IGNORE).unwrap();

    root.ensure_gitignored(&synthesis).unwrap();
    let text = root.read_text(synthesis.join(".gitignore")).unwrap();
    assert_eq!(text, super::repo::LOCAL_IGNORE);

    let plain = tempfile::tempdir().unwrap();
    let plain_root = RootFs::for_root(plain.path());
    plain_root.ensure_gitignored(plain.path().join(".synthesis")).unwrap();
    let written = plain_root.read_text(plain.path().join(".synthesis/.gitignore")).unwrap();
    assert_ne!(written, super::repo::LOCAL_IGNORE);
}
