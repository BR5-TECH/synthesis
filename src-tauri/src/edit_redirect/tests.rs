//! Tests for the edit redirect (`ERS-edit-redirect-session.md`).

use std::path::{Path, PathBuf};

use tauri::Manager;
use tempfile::TempDir;

use super::*;

type MockApp = tauri::App<tauri::test::MockRuntime>;

pub(crate) struct Fixture {
    app: MockApp,
    project: TempDir,
    #[allow(dead_code)]
    store: TempDir,
}

fn canonical(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

impl Fixture {
    pub(crate) fn new() -> Self {
        Self::build("")
    }

    /// A project whose content root is the folder `offset` inside its repository.
    fn build(offset: &str) -> Self {
        let project = TempDir::new().expect("project dir");
        let store = TempDir::new().expect("store dir");
        let repo_root = canonical(project.path());
        init_repo(&repo_root, offset);
        let root = if offset.is_empty() { repo_root.clone() } else { repo_root.join(offset) };

        let app = tauri::test::mock_app();
        let handle = app.handle().clone();
        handle.manage(crate::fs::FsAccessState::default());
        handle.manage(crate::project::ProjectState::default());
        handle.manage(crate::streams::StreamState::rooted_at(canonical(store.path())));
        handle.manage(crate::graduation::GraduationState::rooted_at(canonical(store.path())));
        handle.manage(crate::progress::ProgressRegistry::default());
        handle.manage(std::sync::Arc::new(crate::agent_activity::ActivityStore::new()));
        handle.manage(crate::artifacts::ContentTracker::default());
        handle.manage(EditRedirectState::default());
        // The check of the main branch write asks for confirmation on the
        // default branch, and no request reaches GitHub.
        handle.manage(crate::git::write_guard::commands::WriteGuardState::offline());
        handle.manage(crate::global_settings::GlobalSettingsStore::in_memory());
        handle.manage(crate::github_tokens::GithubTokens::default());

        handle
            .state::<crate::fs::FsAccessState>()
            .install_for_worktree_and(&root, &canonical(store.path()))
            .expect("two real directories");
        let access = handle.state::<crate::fs::FsAccessState>().get().expect("an instance");
        let state = handle.state::<crate::project::ProjectState>();
        state.set_root_with_access(root.clone(), Some(access));
        state.set_anchor(root.to_string_lossy().into_owned());
        state.set_root_offset(PathBuf::from(offset));
        // The repository machine store is not a folder of the worktree.
        let machine = canonical(store.path()).join("repository");
        std::fs::create_dir_all(&machine).unwrap();
        state.set_store(machine);

        Fixture { app, project, store }
    }

    pub(crate) fn handle(&self) -> tauri::AppHandle<tauri::test::MockRuntime> {
        self.app.handle().clone()
    }

    pub(crate) fn root(&self) -> PathBuf {
        canonical(self.project.path())
    }

    pub(crate) fn repo(&self) -> git2::Repository {
        git2::Repository::open(self.root()).expect("repo")
    }

    pub(crate) fn branch(&self) -> String {
        crate::git::current_branch(&self.repo()).expect("a branch")
    }

    fn head(&self) -> git2::Oid {
        self.repo().head().unwrap().peel_to_commit().unwrap().id()
    }

    pub(crate) fn stream(&self, name: &str) -> WorkStream {
        let key = crate::project_scope::ProjectKey::default();
        streams::create_work_stream(self.handle(), name.to_string(), None, None, key)
            .expect("a stream")
    }

    fn choice_state(&self) -> Option<Recorded> {
        self.handle().state::<EditRedirectState>().current()
    }

    /// How many commits the stream branch holds that the base branch does not.
    pub(crate) fn commits_ahead(&self, stream: &WorkStream) -> usize {
        let repo = self.repo();
        let tip = |branch: &str| {
            repo.find_branch(branch, git2::BranchType::Local)
                .unwrap()
                .get()
                .peel_to_commit()
                .unwrap()
                .id()
        };
        repo.graph_ahead_behind(tip(&stream.branch), tip(&stream.base_branch)).unwrap().0
    }
}

fn init_repo(root: &Path, offset: &str) {
    let repo = git2::Repository::init(root).expect("init");
    {
        let mut config = repo.config().expect("config");
        config.set_str("user.name", "Test Author").unwrap();
        config.set_str("user.email", "test@example.com").unwrap();
        config.set_str("core.autocrlf", "false").unwrap();
    }
    std::fs::write(root.join("README.md"), "seed\n").unwrap();
    let content = root.join(offset);
    std::fs::create_dir_all(content.join("specs")).unwrap();
    std::fs::write(content.join("specs/a.md"), "# A\n").unwrap();
    let mut index = repo.index().expect("index");
    index.add_all(["*"].iter(), git2::IndexAddOption::DEFAULT, None).expect("add");
    index.write().expect("write");
    let tree = repo.find_tree(index.write_tree().expect("tree")).expect("tree");
    let signature = repo.signature().expect("signature");
    repo.commit(Some("HEAD"), &signature, &signature, "seed", &tree, &[]).expect("commit");
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).expect("a file")
}

fn new_stream_choice(name: &str) -> EditRedirectChoice {
    EditRedirectChoice::NewStream { name: name.to_string() }
}

// ERS-FR-IABE, ERS-FR-UTOZ, ERS-FR-QPLG, ERS-FR-NRVB: a project with no choice
// reads null, a direct choice is kept and read back, and a clear drops it. A
// clear with no choice answers without error.
#[test]
fn the_session_keeps_a_choice_until_it_is_cleared() {
    let fx = Fixture::new();
    assert_eq!(get_in(&fx.handle()), None);
    clear_in(&fx.handle());

    let set = set_in(&fx.handle(), EditRedirectChoice::Direct).expect("set");
    assert_eq!(set, EditRedirect::Direct);
    assert_eq!(get_in(&fx.handle()), Some(EditRedirect::Direct));
    assert_eq!(get_in(&fx.handle()), Some(EditRedirect::Direct), "a read changes nothing");

    clear_in(&fx.handle());
    assert_eq!(get_in(&fx.handle()), None);
}

// ERS-FR-QPLG, ERS-FR-QYPZ: a new choice replaces the earlier one, and a stream
// choice names a live stream with its name and branch.
#[test]
fn a_stream_choice_replaces_an_earlier_choice() {
    let fx = Fixture::new();
    let stream = fx.stream("docs pass");
    set_in(&fx.handle(), EditRedirectChoice::Direct).expect("direct");

    let set = set_in(&fx.handle(), EditRedirectChoice::Stream { stream_id: stream.id.clone() })
        .expect("stream");
    let expected = EditRedirect::Stream {
        stream_id: stream.id.clone(),
        stream_name: stream.name.clone(),
        stream_branch: stream.branch.clone(),
    };
    assert_eq!(set, expected);
    assert_eq!(get_in(&fx.handle()), Some(expected));
}

// ERS-FR-QYPZ: an unknown id returns `unknown_stream` and records nothing, and a
// stream whose working copy is gone returns `stream_missing`.
#[test]
fn a_stream_choice_refuses_an_unknown_and_a_missing_stream() {
    let fx = Fixture::new();
    let refused =
        set_in(&fx.handle(), EditRedirectChoice::Stream { stream_id: "nope".into() }).unwrap_err();
    assert_eq!(refused, streams::ERR_UNKNOWN_STREAM);
    assert_eq!(fx.choice_state(), None);

    let stream = fx.stream("gone");
    std::fs::remove_dir_all(stream.worktree()).unwrap();
    let refused =
        set_in(&fx.handle(), EditRedirectChoice::Stream { stream_id: stream.id }).unwrap_err();
    assert_eq!(refused, streams::ERR_STREAM_MISSING);
    assert_eq!(fx.choice_state(), None);
}

// ERS-FR-IWPO, ERS-FR-DKRJ: a new stream takes the branch of the active worktree
// as its base branch, becomes the recorded redirect, and leaves the active
// branch and its head as they were.
#[test]
fn a_new_stream_choice_creates_a_stream_on_the_active_branch() {
    let fx = Fixture::new();
    let branch = fx.branch();
    let head = fx.head();

    let set = set_in(&fx.handle(), new_stream_choice("docs pass")).expect("new stream");
    let EditRedirect::Stream { stream_id, stream_name, stream_branch } = set else {
        panic!("a stream redirect");
    };
    assert_eq!(stream_name, "docs pass");
    let stream = streams::stream_by_id(&fx.handle(), &stream_id).expect("a live stream");
    assert_eq!(stream.base_branch, branch);
    assert_eq!(stream.branch, stream_branch);
    assert_eq!(fx.choice_state(), Some(Recorded::Stream(stream_id)));
    assert_eq!(fx.branch(), branch, "the active branch is the same");
    assert_eq!(fx.head(), head);
}

// ERS-FR-IWPO: the refusals of the stream creation return unchanged and record no
// choice.
#[test]
fn a_new_stream_refusal_returns_unchanged_and_records_nothing() {
    let fx = Fixture::new();
    fx.stream("taken");
    let refused = set_in(&fx.handle(), new_stream_choice("taken")).unwrap_err();
    assert_eq!(refused, streams::ERR_STREAM_NAME_TAKEN);
    assert_eq!(fx.choice_state(), None);
}

// ERS-FR-IWPO: a detached head names no branch, so no stream is made.
#[test]
fn a_new_stream_choice_refuses_a_detached_head() {
    let fx = Fixture::new();
    let head = fx.head();
    fx.repo().set_head_detached(head).unwrap();

    let refused = set_in(&fx.handle(), new_stream_choice("docs")).unwrap_err();
    assert_eq!(refused, streams::ERR_BASE_BRANCH_REQUIRED);
    assert_eq!(fx.choice_state(), None);
    assert!(streams::live_streams(&fx.handle()).is_empty());
}

// ERS-FR-DOWW, ERS-FR-ZQIO, ERS-FR-DKRJ: a redirected save writes the working
// copy of the stream and never the active worktree. It returns the checksum of
// the bytes written.
#[test]
fn a_redirected_save_writes_the_stream_and_not_the_active_worktree() {
    let fx = Fixture::new();
    let stream = fx.stream("docs");

    let saved =
        save_in_stream(&fx.handle(), &stream.id, "specs/a.md", "# Changed\n").expect("saved");

    assert_eq!(read(&stream.worktree().join("specs/a.md")), "# Changed\n");
    assert_eq!(read(&fx.root().join("specs/a.md")), "# A\n");
    assert_eq!(saved.checksum, crate::fs::sha256_bytes(b"# Changed\n"));
    assert!(
        fx.handle().state::<crate::artifacts::ContentTracker>().is_empty(),
        "the tracker of the active worktree is not touched"
    );
}

// ERS-FR-FNXP, ERS-FR-RCTZ: a redirected save commits that path alone on the
// stream branch. Another path that is not committed stays out of the commit.
#[test]
fn a_redirected_save_makes_one_commit_of_one_path_on_the_stream_branch() {
    let fx = Fixture::new();
    let stream = fx.stream("docs");
    std::fs::write(stream.worktree().join("README.md"), "other edit\n").unwrap();

    save_in_stream(&fx.handle(), &stream.id, "specs/a.md", "# Changed\n").expect("saved");

    assert_eq!(fx.commits_ahead(&stream), 1);
    let repo = fx.repo();
    let tip = repo
        .find_branch(&stream.branch, git2::BranchType::Local)
        .unwrap()
        .get()
        .peel_to_commit()
        .unwrap();
    let parent = tip.parent(0).unwrap();
    let diff = repo
        .diff_tree_to_tree(Some(&parent.tree().unwrap()), Some(&tip.tree().unwrap()), None)
        .unwrap();
    let paths: Vec<String> = diff
        .deltas()
        .filter_map(|delta| delta.new_file().path().map(|p| p.to_string_lossy().into_owned()))
        .collect();
    assert_eq!(paths, vec!["specs/a.md".to_string()]);
    assert_eq!(read(&stream.worktree().join("README.md")), "other edit\n");
}

// ERS-FR-DOWW, ERS-FR-FNXP: an id is relative to the content root. In a
// co-located project the load, the write and the commit stay under the root
// offset of the working copy of the stream.
#[test]
fn a_redirected_edit_of_a_co_located_project_stays_under_the_root_offset() {
    let fx = Fixture::build("app");
    let stream = fx.stream("docs");

    let loaded = load_in_stream(&fx.handle(), &stream.id, "specs/a.md").expect("loaded");
    assert_eq!(loaded.body, "# A\n");
    save_in_stream(&fx.handle(), &stream.id, "specs/a.md", "# Changed\n").expect("saved");

    assert_eq!(read(&stream.worktree().join("app/specs/a.md")), "# Changed\n");
    assert!(!stream.worktree().join("specs/a.md").exists(), "nothing at the repository root");
    assert_eq!(
        read(&fx.root().join("app/specs/a.md")),
        "# A\n",
        "the active worktree is as it was"
    );
    assert_eq!(fx.commits_ahead(&stream), 1);
    let repo = fx.repo();
    let tip = repo
        .find_branch(&stream.branch, git2::BranchType::Local)
        .unwrap()
        .get()
        .peel_to_commit()
        .unwrap();
    let diff = repo
        .diff_tree_to_tree(
            Some(&tip.parent(0).unwrap().tree().unwrap()),
            Some(&tip.tree().unwrap()),
            None,
        )
        .unwrap();
    let paths: Vec<String> = diff
        .deltas()
        .filter_map(|delta| delta.new_file().path().map(|p| p.to_string_lossy().into_owned()))
        .collect();
    assert_eq!(paths, vec!["app/specs/a.md".to_string()]);
}

// ERS-FR-FNXP: a save that changes nothing succeeds and adds no commit, and a
// later save that changes the file commits it.
#[test]
fn a_redirected_save_that_changes_nothing_adds_no_commit() {
    let fx = Fixture::new();
    let stream = fx.stream("docs");

    save_in_stream(&fx.handle(), &stream.id, "specs/a.md", "# A\n").expect("unchanged");
    assert_eq!(fx.commits_ahead(&stream), 0);

    save_in_stream(&fx.handle(), &stream.id, "specs/a.md", "# B\n").expect("changed");
    save_in_stream(&fx.handle(), &stream.id, "specs/a.md", "# B\n").expect("again");
    assert_eq!(fx.commits_ahead(&stream), 1);
}

// ERS-FR-ZQIO, GTC-FR-JWOL: the redirected save does not consult the main branch
// write check, while a direct save on the unconfirmed default branch is refused.
#[test]
fn the_guard_is_not_consulted_for_a_redirected_save() {
    let fx = Fixture::new();
    let stream = fx.stream("docs");

    let refused =
        crate::artifacts::save_artifact_contents_blocking(&fx.handle(), "specs/a.md", "# Direct\n")
            .unwrap_err();
    assert!(
        refused.starts_with(crate::git::write_guard::ERR_MAIN_BRANCH_WRITE_UNCONFIRMED),
        "{refused}"
    );
    assert_eq!(read(&fx.root().join("specs/a.md")), "# A\n");

    save_in_stream(&fx.handle(), &stream.id, "specs/a.md", "# Redirected\n").expect("saved");
    assert_eq!(read(&stream.worktree().join("specs/a.md")), "# Redirected\n");
}

// ERS-FR-CUIP: a redirected load returns the content and the checksum of the
// working copy of the stream, an edit not yet committed included. A path that
// the working copy does not hold fails as a load of the active root fails.
#[test]
fn a_redirected_load_reads_the_working_copy_of_the_stream() {
    let fx = Fixture::new();
    let stream = fx.stream("docs");
    std::fs::write(stream.worktree().join("specs/a.md"), "# Uncommitted\n").unwrap();

    let loaded = load_in_stream(&fx.handle(), &stream.id, "specs/a.md").expect("loaded");
    assert_eq!(loaded.body, "# Uncommitted\n");
    assert_eq!(loaded.checksum, crate::fs::sha256_bytes(b"# Uncommitted\n"));

    let missing = load_in_stream(&fx.handle(), &stream.id, "specs/none.md").unwrap_err();
    let root = fx.handle().state::<crate::project::ProjectState>().require_root().unwrap();
    let active = crate::artifacts::read_contents(&root, "specs/none.md").unwrap_err();
    assert_eq!(
        missing.replace(&stream.worktree_path, ""),
        active.replace(&fx.root().to_string_lossy().to_string(), "")
    );
}

// ERS-FR-NEOA: a path inside `.synthesis/` returns the typed error for a load and
// for a save, and writes nothing.
#[test]
fn a_synthesis_path_is_never_redirected() {
    let fx = Fixture::new();
    let stream = fx.stream("docs");
    for id in [".synthesis/drafts/x.md", "./.synthesis/x.md", "specs/../.synthesis/x.md"] {
        let saved = save_in_stream(&fx.handle(), &stream.id, id, "text\n").unwrap_err();
        assert_eq!(saved, ERR_EDIT_REDIRECT_NOT_APPLICABLE, "{id}");
        let loaded = load_in_stream(&fx.handle(), &stream.id, id).unwrap_err();
        assert_eq!(loaded, ERR_EDIT_REDIRECT_NOT_APPLICABLE, "{id}");
    }
    assert!(!stream.worktree().join(".synthesis").exists());
    assert!(!is_synthesis_path("specs/synthesis/x.md"));
}

// ERS-FR-CAOS: a redirected save into a stream that is not live returns
// `unknown_stream`, and one into a stream with no working copy returns
// `stream_missing`. Each writes nothing.
#[test]
fn a_redirected_save_refuses_an_unknown_and_a_missing_stream() {
    let fx = Fixture::new();
    let refused = save_in_stream(&fx.handle(), "nope", "specs/a.md", "x\n").unwrap_err();
    assert_eq!(refused, streams::ERR_UNKNOWN_STREAM);
    assert_eq!(read(&fx.root().join("specs/a.md")), "# A\n");

    let stream = fx.stream("gone");
    std::fs::remove_dir_all(stream.worktree()).unwrap();
    let refused = save_in_stream(&fx.handle(), &stream.id, "specs/a.md", "x\n").unwrap_err();
    assert_eq!(refused, streams::ERR_STREAM_MISSING);
    assert!(!stream.worktree().exists(), "nothing was written");
    let refused = load_in_stream(&fx.handle(), &stream.id, "specs/a.md").unwrap_err();
    assert_eq!(refused, streams::ERR_STREAM_MISSING);
}

// ERS-FR-DOWW, PST-FR-26: the path resolves under the working copy of the stream
// with the containment rules of the active root.
#[test]
fn a_redirected_path_must_stay_inside_the_stream() {
    let fx = Fixture::new();
    let stream = fx.stream("docs");
    let outside = stream.worktree().parent().unwrap().join("escape.md");

    for id in ["../escape.md", "specs/../../escape.md", "/etc/escape.md"] {
        let saved = save_in_stream(&fx.handle(), &stream.id, id, "x\n").unwrap_err();
        assert_eq!(saved, crate::library::ERR_PATH_ESCAPES_ROOT, "{id}");
        let loaded = load_in_stream(&fx.handle(), &stream.id, id).unwrap_err();
        assert_eq!(loaded, crate::library::ERR_PATH_ESCAPES_ROOT, "{id}");
    }
    assert!(!outside.exists());
}

// ERS-FR-JKOZ: when the stream of the redirect is removed, the choice is cleared
// by the change of the work streams, and the removal is not refused.
#[test]
fn removing_the_stream_clears_the_choice() {
    let fx = Fixture::new();
    let stream = fx.stream("docs");
    set_in(&fx.handle(), EditRedirectChoice::Stream { stream_id: stream.id.clone() }).unwrap();
    let key = crate::project_scope::ProjectKey::default();

    streams::delete_work_stream(fx.handle(), stream.id.clone(), false, false, key)
        .expect("the removal is not refused");

    assert_eq!(fx.choice_state(), None, "the hook of the removal cleared it");
    assert_eq!(get_in(&fx.handle()), None);
}

// ERS-FR-JKOZ, ERS-FR-IABE: a read finds a stream that is gone and answers no
// choice, and a direct choice is not touched by a change of the streams.
#[test]
fn a_read_finds_a_removed_stream_and_a_direct_choice_stays() {
    let fx = Fixture::new();
    let stream = fx.stream("docs");
    set_in(&fx.handle(), EditRedirectChoice::Stream { stream_id: stream.id.clone() }).unwrap();
    let handle = fx.handle();
    let state = handle.state::<EditRedirectState>();

    let key = crate::project_scope::ProjectKey::default();
    streams::delete_work_stream(fx.handle(), stream.id.clone(), false, false, key).unwrap();
    state.replace(Some(Recorded::Stream(stream.id.clone())));
    assert_eq!(get_in(&fx.handle()), None);
    assert_eq!(state.current(), None);

    state.replace(Some(Recorded::Direct));
    on_work_streams_changed(&fx.handle());
    assert_eq!(get_in(&fx.handle()), Some(EditRedirect::Direct));
}

// ERS-FR-LDGX, ERS-FR-QYPZ: a stream that a run holds is accepted, and the save
// leaves the hold as it was.
#[test]
fn a_stream_that_a_run_holds_takes_redirected_edits() {
    let fx = Fixture::new();
    let stream = fx.stream("docs");
    let held = streams::claim_stream(&fx.handle(), &stream.id, "run-1");
    assert!(held.is_ok(), "{held:?}");

    set_in(&fx.handle(), EditRedirectChoice::Stream { stream_id: stream.id.clone() })
        .expect("accepted");
    save_in_stream(&fx.handle(), &stream.id, "specs/a.md", "# Held\n").expect("saved");

    let after = streams::stream_by_id(&fx.handle(), &stream.id).unwrap();
    assert_eq!(after.busy_run_id.as_deref(), Some("run-1"));
}

// ERS-FR-IABE, ERS-FR-QPLG: the wire shapes are camelCase, with a snake_case kind.
#[test]
fn the_wire_shapes_follow_the_contract() {
    let stream = serde_json::to_value(EditRedirect::Stream {
        stream_id: "w1".into(),
        stream_name: "Docs".into(),
        stream_branch: "synthesis-work/stream/docs".into(),
    })
    .unwrap();
    assert_eq!(
        stream,
        serde_json::json!({
            "kind": "stream",
            "streamId": "w1",
            "streamName": "Docs",
            "streamBranch": "synthesis-work/stream/docs"
        })
    );
    assert_eq!(
        serde_json::to_value(EditRedirect::Direct).unwrap(),
        serde_json::json!({ "kind": "direct" })
    );

    let parse = |value: serde_json::Value| serde_json::from_value::<EditRedirectChoice>(value);
    assert_eq!(
        parse(serde_json::json!({ "kind": "new_stream", "name": "n" })).unwrap(),
        EditRedirectChoice::NewStream { name: "n".into() }
    );
    assert_eq!(
        parse(serde_json::json!({ "kind": "stream", "streamId": "w1" })).unwrap(),
        EditRedirectChoice::Stream { stream_id: "w1".into() }
    );
    assert_eq!(parse(serde_json::json!({ "kind": "direct" })).unwrap(), EditRedirectChoice::Direct);
}

#[test]
fn the_commands_are_in_scope() {
    let _ = get_edit_redirect::<tauri::Wry>;
    let _ = set_edit_redirect::<tauri::Wry>;
    let _ = clear_edit_redirect::<tauri::Wry>;
}
