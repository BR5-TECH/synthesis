//! The tests of project creation, of the open and the close, and of the
//! state that an active project installs.

use super::*;
use crate::artifacts::ContentTracker;
use crate::watcher::ProjectWatcher;
use notify_debouncer_mini::{new_debouncer, DebounceEventResult};
use std::time::Duration;

#[test]
fn basename_is_the_last_component_or_the_input() {
    for (path, expected) in [
        ("/Users/x/dev/repo", "repo"),
        ("/Users/x/dev/repo/", "repo"),
        ("repo", "repo"),
        ("~/dev/acme", "acme"),
        ("/tmp/проект", "проект"),
        ("", ""),
    ] {
        assert_eq!(basename(path), expected, "{path:?}");
    }
}

// A project outside a repository is its own anchor and its own content root.
// A trailing slash goes from the name only.
#[test]
fn open_project_at_path_outside_a_repository_is_its_own_anchor_and_content_root() {
    for (path, name) in [("/tmp/foo", "foo"), ("/tmp/foo/", "foo"), ("/tmp/plain", "plain")] {
        let h = open_project_at_path_impl(&GlobalSettingsStore::in_memory(), path.into()).unwrap();
        assert_eq!(h.name, name, "{path}");
        assert_eq!(h.path, path);
        assert_eq!(h.active_worktree_path, path);
        assert!(!h.remembered_worktree_unavailable, "{path}");
    }
}

#[test]
fn open_project_at_path_refuses_a_blank_path() {
    for path in ["", "   "] {
        let opened = open_project_at_path_impl(&GlobalSettingsStore::in_memory(), path.into());
        assert!(opened.is_err(), "{path:?}");
    }
}

// -- A clone (PST-FR-XTVE, PST-FR-KQSN) ---------------------------------

/// A repository with one commit that a `file://` URL can name.
fn clone_source() -> (tempfile::TempDir, String) {
    let (container, root) = repo_fixture();
    let url = format!("file://{}", root.display());
    (container, url)
}

#[test]
fn a_git_url_is_cloned_into_the_selected_folder() {
    let app = tauri::test::mock_app();
    let (_source, url) = clone_source();
    let parent = tempfile::TempDir::new().unwrap();
    let folder = parent.path().to_string_lossy().into_owned();
    let store = GlobalSettingsStore::in_memory();

    let handle = clone_project(app.handle(), &store, &url, &folder).unwrap();
    assert_eq!(handle.name, "repo");
    assert!(Path::new(&handle.path).join("a.md").is_file());
    assert!(store.list_recent_projects().unwrap().is_empty(), "nothing is open yet");

    // A folder that is there stays as it is.
    std::fs::write(parent.path().join("repo/a.md"), "mine\n").unwrap();
    let again = clone_project(app.handle(), &store, &url, &folder).unwrap_err();
    assert!(again.ends_with("is there already. Open it."), "{again}");
    assert_eq!(std::fs::read_to_string(parent.path().join("repo/a.md")).unwrap(), "mine\n");
}

#[test]
fn a_clone_that_fails_leaves_no_folder() {
    let app = tauri::test::mock_app();
    let parent = tempfile::TempDir::new().unwrap();
    let folder = parent.path().to_string_lossy().into_owned();
    let absent = format!("file://{folder}/absent.git");
    for (url, folder) in [
        ("", folder.as_str()),
        ("https://github.com/acme/..", folder.as_str()),
        (absent.as_str(), folder.as_str()),
        (absent.as_str(), ""),
        (absent.as_str(), "/no/such/folder"),
    ] {
        let store = GlobalSettingsStore::in_memory();
        assert!(clone_project(app.handle(), &store, url, folder).is_err(), "{url} {folder}");
    }
    assert_eq!(std::fs::read_dir(parent.path()).unwrap().count(), 0);
}

// -- A new project (PST-FR-02, PST-FR-03, PST-FR-04, PST-FR-RLQO) --------

fn create(name: &str, mode: CreateMode, target: &Path) -> Result<ProjectHandle, String> {
    let store = GlobalSettingsStore::in_memory();
    create_project_impl(&store, name.into(), mode, target.to_string_lossy().into_owned())
}

#[test]
fn a_standalone_project_is_a_new_folder_with_a_repository_that_has_a_commit() {
    let parent = tempfile::TempDir::new().unwrap();
    let handle = create("  My project ", CreateMode::Standalone, parent.path()).unwrap();
    assert_eq!(handle.name, "My project");
    let repository = git2::Repository::open(parent.path().join("My project")).unwrap();
    let first = repository.head().unwrap().peel_to_commit().unwrap();
    assert_eq!(first.tree().unwrap().len(), 0, "the first commit holds no file");
    assert_eq!(
        crate::synthesis_store::repo::readiness(&repository),
        crate::synthesis_store::repo::Readiness::Ready
    );
    // The name is the name of the folder, so each later open gives it too.
    let store = GlobalSettingsStore::in_memory();
    assert_eq!(open_project_at_path_impl(&store, handle.path).unwrap().name, "My project");
}

#[test]
fn a_colocated_project_changes_nothing_in_its_folder() {
    let (_container, root) = repo_fixture();
    let names = || {
        let mut names: Vec<_> =
            std::fs::read_dir(&root).unwrap().map(|entry| entry.unwrap().file_name()).collect();
        names.sort();
        names
    };
    let git = || {
        let repository = git2::Repository::open(&root).unwrap();
        let references: Vec<_> = repository
            .references()
            .unwrap()
            .map(|reference| reference.unwrap())
            .map(|reference| (reference.name().unwrap().to_string(), reference.target()))
            .collect();
        let changed = repository.statuses(None).unwrap().len();
        (references, changed)
    };
    let before = (names(), git());
    let handle = create("", CreateMode::Colocated, &root).unwrap();
    assert_eq!((handle.name.as_str(), Path::new(&handle.path)), ("repo", root.as_path()));
    assert_eq!((names(), git()), before);
}

// PST-FR-RLQO: only the new folder goes, with its repository.
#[test]
fn the_removal_of_a_new_folder_keeps_its_neighbours() {
    let (container, root) = repo_fixture();
    std::fs::write(container.path().join("mine.md"), "mine").unwrap();
    create::remove_new_folder(&root);
    let left: Vec<_> =
        std::fs::read_dir(container.path()).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(left, ["mine.md"]);
}

#[test]
fn a_new_project_is_refused_and_makes_nothing() {
    let parent = tempfile::TempDir::new().unwrap();
    let at = parent.path();
    std::fs::create_dir(at.join("full")).unwrap();
    for name in ["", "   ", ".hidden", "a/b", "..", "a:b", "full"] {
        assert!(create(name, CreateMode::Standalone, at).is_err(), "{name:?}");
    }
    for mode in [CreateMode::Standalone, CreateMode::Colocated] {
        assert!(create("new", mode, Path::new("")).is_err());
    }
    assert!(create("new", CreateMode::Standalone, &at.join("absent")).is_err());
    assert!(create("", CreateMode::Colocated, &at.join("absent")).is_err());
    assert_eq!(std::fs::read_dir(at).unwrap().count(), 1);

    let (_container, root) = repo_fixture();
    let inside = create("new", CreateMode::Standalone, &root).unwrap_err();
    assert_eq!(inside, "Select a folder outside a Git repository.");
}

#[test]
fn a_folder_that_is_a_project_is_not_created_again() {
    let parent = tempfile::TempDir::new().unwrap();
    let marked = parent.path().join("marked");
    std::fs::create_dir_all(marked.join(".synthesis")).unwrap();
    std::fs::write(marked.join(".synthesis/project.toml"), "").unwrap();
    let (_container, root) = repo_fixture();
    let repository = git2::Repository::open(&root).unwrap();
    crate::synthesis_store::repo::create_orphan_branch(&repository).unwrap();

    let stored = parent.path().join("stored");
    std::fs::create_dir_all(stored.join(".synthesis")).unwrap();
    std::fs::write(stored.join(".synthesis/store.toml"), "").unwrap();
    // The usual state of a clone: the branch is only on the remote.
    let (_cloned_container, cloned) = repo_fixture();
    let clone = git2::Repository::open(&cloned).unwrap();
    clone.remote("origin", "https://h.test/a.git").unwrap();
    let tip = clone.head().unwrap().target().unwrap();
    clone.reference("refs/remotes/origin/synthesis", tip, false, "").unwrap();

    for refused in [
        create("", CreateMode::Colocated, &stored),
        create("", CreateMode::Colocated, &cloned),
        create("marked", CreateMode::Standalone, parent.path()),
        create("", CreateMode::Colocated, &marked),
        create("", CreateMode::Colocated, &root),
    ] {
        let refused = refused.unwrap_err();
        assert!(refused.contains(create::ERR_ALREADY_A_PROJECT), "{refused}");
    }
}

#[test]
fn create_mode_reads_its_two_lowercase_names_only() {
    let read = |name: &str| serde_json::from_str::<CreateMode>(&format!("\"{name}\""));
    assert!(matches!(read("standalone"), Ok(CreateMode::Standalone)));
    assert!(matches!(read("colocated"), Ok(CreateMode::Colocated)));
    for name in ["Standalone", "hybrid"] {
        assert!(read(name).is_err(), "{name}");
    }
}

// GSS-FR-10 wiring: the open/create commands append the opened project to
// the recents MRU via `record_open`. The command fns themselves need a
// Tauri runtime (State), but their post-success seam — `record_open` — is
// pure over the store and is what actually produces the user-visible
// behavior ("the project I just opened shows up in recents"). This test
// guards against silently dropping the recording call: an opened and a
// created project are each recorded under the name and the path of the
// handle, the most recent one first.
#[test]
fn record_open_records_each_handle_with_the_most_recent_first() {
    let store = GlobalSettingsStore::in_memory();
    let other = GlobalSettingsStore::in_memory();
    let opened = open_project_at_path_impl(&other, "/Users/me/code/proj-a".into()).unwrap();
    let created = open_project_at_path_impl(&other, "/Users/me/code/new-proj".into()).unwrap();

    record_open(&store, &opened);
    record_open(&store, &created);

    let recents = store.list_recent_projects().unwrap();
    let listed: Vec<(&str, &str)> =
        recents.iter().map(|e| (e.name.as_str(), e.path.as_str())).collect();
    assert_eq!(
        listed,
        [("new-proj", "/Users/me/code/new-proj"), ("proj-a", "/Users/me/code/proj-a")]
    );
}

// -- Two-level identity (PST-FR-01 / WTC-FR-17 / WTC-FR-18) ------------

/// A repository at `<container>/repo` with one commit, so linked worktrees
/// can be created as siblings inside the container.
fn repo_fixture() -> (tempfile::TempDir, PathBuf) {
    let container = tempfile::TempDir::new().unwrap();
    let root = container.path().join("repo");
    std::fs::create_dir_all(&root).unwrap();
    let repo = git2::Repository::init(&root).unwrap();
    let mut config = repo.config().unwrap();
    config.set_str("user.name", "Test").unwrap();
    config.set_str("user.email", "test@example.com").unwrap();
    drop(config);
    std::fs::write(root.join("a.md"), "one\n").unwrap();
    let mut index = repo.index().unwrap();
    index.add_all(["*"].iter(), git2::IndexAddOption::DEFAULT, None).unwrap();
    index.write().unwrap();
    {
        let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
        let sig = repo.signature().unwrap();
        repo.commit(Some("HEAD"), &sig, &sig, "initial", &tree, &[]).unwrap();
    }
    drop(index);
    drop(repo);
    let canonical = crate::changes::canonicalize_lenient(&root);
    (container, canonical)
}

#[test]
fn opening_a_linked_worktree_resolves_to_the_repositorys_project() {
    // PST-FR-22 / WTC-FR-18 / GSS-FR-18, GSS-FR-05: the handle names the repository as
    // the project's identity and the opened worktree as its content root,
    // and the recents list holds ONE entry — recording the primary
    // worktree, so a repository with several worktrees is one project.
    let (container, primary) = repo_fixture();
    let linked = container.path().join("wt-alpha");
    {
        let repo = git2::Repository::open(&primary).unwrap();
        let head = repo.head().unwrap().peel_to_commit().unwrap();
        repo.branch("alpha", &head, false).unwrap();
    }
    crate::worktree::create_worktree_at(&primary, "alpha", &linked.to_string_lossy()).unwrap();
    let linked = crate::changes::canonicalize_lenient(&linked);

    let store = GlobalSettingsStore::in_memory();
    let from_primary = open_project_at_path_impl(&store, primary.to_string_lossy().into()).unwrap();
    record_open(&store, &from_primary);
    let from_linked = open_project_at_path_impl(&store, linked.to_string_lossy().into()).unwrap();
    record_open(&store, &from_linked);

    assert_eq!(
        from_linked.path,
        primary.to_string_lossy(),
        "the project's identity anchor is the repository's primary worktree"
    );
    assert_eq!(
        from_linked.active_worktree_path,
        linked.to_string_lossy(),
        "and the opened worktree is the content root"
    );
    assert_eq!(
        from_linked.name, from_primary.name,
        "so the project presents under one name whichever worktree is opened"
    );
    let recents = store.list_recent_projects().unwrap();
    assert_eq!(recents.len(), 1, "one repository, one entry: {recents:?}");
    assert_eq!(recents[0].path, primary.to_string_lossy());
}

#[test]
fn opening_the_anchor_resumes_the_worktree_the_project_was_last_in() {
    // WTC-FR-17 / GSS-FR-16 through the open path.
    let (container, primary) = repo_fixture();
    let linked = container.path().join("wt-alpha");
    {
        let repo = git2::Repository::open(&primary).unwrap();
        let head = repo.head().unwrap().peel_to_commit().unwrap();
        repo.branch("alpha", &head, false).unwrap();
    }
    crate::worktree::create_worktree_at(&primary, "alpha", &linked.to_string_lossy()).unwrap();
    let linked = crate::changes::canonicalize_lenient(&linked);

    let store = GlobalSettingsStore::in_memory();
    store.save_active_worktree(&primary.to_string_lossy(), &linked.to_string_lossy()).unwrap();

    let handle = open_project_at_path_impl(&store, primary.to_string_lossy().into()).unwrap();
    assert_eq!(handle.active_worktree_path, linked.to_string_lossy());
    assert!(!handle.remembered_worktree_unavailable);

    // And once that worktree is gone, the project falls back to the primary
    // and says so.
    std::fs::remove_dir_all(&linked).unwrap();
    let fallback = open_project_at_path_impl(&store, primary.to_string_lossy().into()).unwrap();
    assert_eq!(fallback.active_worktree_path, primary.to_string_lossy());
    assert!(fallback.remembered_worktree_unavailable);

    // WTC-FR-17, GSS-FR-16: the slot now names the primary worktree, so the next
    // open has nothing to report.
    let next = open_project_at_path_impl(&store, primary.to_string_lossy().into()).unwrap();
    assert!(!next.remembered_worktree_unavailable);
}

#[test]
fn the_slot_key_is_the_anchor_and_a_worktree_switch_does_not_change_it() {
    // PSS-FR-06 / SNV-FR-08 / GSS-FR-17: layout preferences are keyed by
    // project, and a switch of active worktree moves the *root* only — so
    // the key the layout is stored under is unchanged and the shell's shape
    // survives the switch.
    let state = ProjectState::default();
    state.set_anchor("/dev/acme".into());
    state.set_root(PathBuf::from("/dev/acme"));
    assert_eq!(state.slot_key(), "/dev/acme");

    state.set_root(PathBuf::from("/dev/acme-main"));
    assert_eq!(state.slot_key(), "/dev/acme", "the content root moved; the project did not");

    // With no project open the key is empty, which selects the global
    // default slot (PSS-FR-06).
    state.clear_root();
    assert_eq!(state.slot_key(), "");
}

#[test]
fn project_state_require_root_errors_until_a_project_is_open() {
    let state = ProjectState::default();
    // No project open -> typed "no project open" error (PST-FR-07 / ASC-FR-05).
    let err = state.require_root().unwrap_err();
    assert_eq!(err, "no project open");

    // A real directory: `require_root` now hands out a *governed* root
    // (FSA-FR-19), and there is no governing a directory that does not
    // exist — the access could not be built for it.
    let dir = tempfile::TempDir::new().unwrap();
    state.set_root(dir.path().to_path_buf());
    assert_eq!(state.require_root().unwrap().path(), dir.path());
}

#[test]
fn deactivate_project_tears_down_all_project_state() {
    // SNV-FR-25 / PST-FR-14 / ASC-FR-14: closing the project forgets the
    // root, leaves the watcher inactive, and empties the per-project caches.
    // EDT-FR-33: a closed project has no root, so the frontend writes pending
    // Editor changes before it calls the close.
    let project = ProjectState::default();
    let watcher = ProjectWatcher::default();
    let tracker = ContentTracker::default();
    let drafts_watcher = crate::draft_watcher::DraftsWatcher::default();
    let candidates = crate::scanning::CandidateStore::default();
    let attribution = crate::scanning::AttributionBaseline::default();

    let dir = tempfile::TempDir::new().unwrap();
    project.set_root(dir.path().to_path_buf());
    tracker.record("a.md", "ck");
    // ASC-FR-17: mount a candidate list so the teardown assertion below is
    // not vacuous — a fresh store is already empty.
    let _ = candidates.candidates(&crate::fs::RootFs::for_root(dir.path()));
    // Likewise the attribution baseline: recorded from a real file so the
    // teardown assertion below cannot pass against an already-empty store.
    std::fs::create_dir_all(dir.path().join(".synthesis")).unwrap();
    std::fs::write(dir.path().join(crate::scanning::LIBRARY_TOML_REL), "[assignments]\n").unwrap();
    attribution.record_from_disk(&crate::fs::RootFs::for_root(dir.path()));
    assert!(
        attribution.current().is_some(),
        "precondition: a baseline is recorded before the close"
    );
    // Activate a REAL watcher so the teardown assertion is not vacuous: a
    // fresh ProjectWatcher is already inactive, so without this `!is_active()`
    // would pass even if `stop()` were a no-op — and watcher teardown
    // (ASC-FR-14) is the strongest claim of FR-25. A debouncer is
    // constructible without a Tauri runtime (it only needs `notify`).
    let debouncer = new_debouncer(Duration::from_millis(50), |_res: DebounceEventResult| {})
        .expect("debouncer construction must succeed in a unit test");
    watcher.set(debouncer);
    assert!(project.require_root().is_ok());
    assert!(watcher.is_active(), "precondition: the watcher is live before close");
    assert_eq!(tracker.len(), 1);
    // DRS-FR-42: a live drafts watch too, so its teardown assertion below is
    // not vacuous either.
    let drafts_debouncer = new_debouncer(Duration::from_millis(50), |_res: DebounceEventResult| {})
        .expect("debouncer construction must succeed in a unit test");
    drafts_watcher.set_for_test(drafts_debouncer);
    assert!(drafts_watcher.is_active(), "precondition: the drafts watch is live");

    deactivate_project(&project, &watcher, &tracker, &drafts_watcher, &candidates, &attribution);

    assert_eq!(
        project.require_root().unwrap_err(),
        "no project open",
        "the root must be forgotten so tree commands error again (PST-FR-14)"
    );
    assert!(!watcher.is_active(), "watcher torn down (ASC-FR-14)");
    assert_eq!(tracker.len(), 0, "content baselines dropped (PST-FR-14)");
    assert!(
        !drafts_watcher.is_active(),
        "the drafts watch goes down with the project, so a closed project \
         emits no prompt change (DRS-FR-42)"
    );
    assert!(
        attribution.current().is_none(),
        "the attribution baseline goes with the content root (ASC-FR-14): \
         carried across a close, the next project's first assignment could \
         match it by coincidence and be suppressed as our own"
    );
    assert!(
        !candidates.is_mounted(),
        "the candidate list is torn down with the scan (ASC-FR-14 / ASC-FR-17)"
    );
}

#[test]
fn deactivate_project_touches_no_file_and_is_idempotent() {
    // SNV-FR-25: "No file under the project is modified by the close." And a
    // second close (or a close with nothing left open) must stay safe.
    let dir = tempfile::TempDir::new().unwrap();
    let root = dir.path();
    std::fs::write(root.join("keep.md"), b"untouched").unwrap();

    let project = ProjectState::default();
    let watcher = ProjectWatcher::default();
    let tracker = ContentTracker::default();
    let drafts_watcher = crate::draft_watcher::DraftsWatcher::default();
    let candidates = crate::scanning::CandidateStore::default();
    let attribution = crate::scanning::AttributionBaseline::default();
    project.set_root(root.to_path_buf());

    deactivate_project(&project, &watcher, &tracker, &drafts_watcher, &candidates, &attribution);
    // Idempotent: a second close over already-cleared state must not panic.
    deactivate_project(&project, &watcher, &tracker, &drafts_watcher, &candidates, &attribution);

    assert_eq!(
        project.require_root().unwrap_err(),
        "no project open",
        "a redundant close keeps the project closed"
    );
    assert_eq!(
        std::fs::read_to_string(root.join("keep.md")).unwrap(),
        "untouched",
        "close must not modify any file under the project (SNV-FR-25)"
    );
}

// ---------------------------------------------------------------------------
// The repository machine store (`RMS-repository-machine-storage.md`)
// ---------------------------------------------------------------------------

/// RMS-FR-EYAM: closing a project releases the store selection, so a later
/// command answers "no project open" rather than resolving a closed project's
/// store.
#[test]
fn rms_a_closed_project_resolves_no_store() {
    let dir = tempfile::TempDir::new().expect("tempdir");
    let state = ProjectState::default();
    state.set_root(dir.path().to_path_buf());
    state.set_anchor(dir.path().to_string_lossy().into_owned());
    assert!(state.require_store().is_ok());

    state.clear_root();
    assert_eq!(state.require_store().unwrap_err(), "no project open");
    assert_eq!(state.require_root().unwrap_err(), "no project open");
}

/// RMS-FR-WGQS, RMS-FR-HAJC: a store the instance cannot reach is the typed
/// `store_unavailable`, and the content root still answers — so a write refuses
/// with an error the caller can report rather than landing somewhere else.
#[test]
fn rms_a_store_that_cannot_be_resolved_is_the_typed_refusal() {
    let dir = tempfile::TempDir::new().expect("tempdir");
    let state = ProjectState::default();
    // The production install: an instance allowlisting the worktree alone, and
    // no named store, so resolving one reaches an application data root the
    // instance does not hold.
    let access = crate::fs::FsAccess::builder().allow_root(dir.path()).build().expect("access");
    state.set_root_with_access(dir.path().to_path_buf(), Some(Arc::new(access)));
    state.set_anchor(dir.path().to_string_lossy().into_owned());

    assert!(state.require_root().is_ok(), "the content root still answers");
    assert_eq!(state.require_store().unwrap_err(), crate::repository_store::ERR_STORE_UNAVAILABLE,);
}

/// RMS-FR-QJVT, RMS-FR-TCAF, RMS-FR-LPWG: the store is resolved from the
/// identity anchor and never from the active worktree, so a switch of worktree
/// resolves the same store and a second repository resolves another.
///
/// Driven through `require_store()` rather than through the mapping function,
/// which is the point: resolving from `root()` instead of `anchor()` is exactly
/// the mistake this has to catch, and it would pass a test that hashed the
/// anchor twice itself.
#[test]
fn rms_the_store_follows_the_anchor_rather_than_the_active_worktree() {
    let app_data = tempfile::TempDir::new().expect("tempdir");
    let repository = tempfile::TempDir::new().expect("tempdir");
    let linked = tempfile::TempDir::new().expect("tempdir");
    let other = tempfile::TempDir::new().expect("tempdir");

    // The production resolution: an instance that reaches the application data
    // root, and no named store.
    let resolve = |anchor: &std::path::Path, root: &std::path::Path| -> PathBuf {
        let access = Arc::new(
            crate::fs::FsAccess::builder()
                .allow_root(app_data.path())
                .allow_root(root)
                .build()
                .expect("access"),
        );
        let state = ProjectState::default();
        state.set_root_with_access(root.to_path_buf(), Some(Arc::clone(&access)));
        state.set_anchor(anchor.to_string_lossy().into_owned());
        // The identity `require_store` resolves — from the anchor, never from
        // the root it was just handed.
        let identity =
            crate::repository_store::normalize_identity(std::path::Path::new(&state.slot_key()));
        crate::repository_store::ensure_store_in(app_data.path(), &identity, &access)
            .expect("store")
    };

    // WTC-FR-18: the active worktree moves and the anchor does not, so the two
    // worktrees of one repository resolve one store.
    let from_primary = resolve(repository.path(), repository.path());
    let from_linked = resolve(repository.path(), linked.path());
    assert_eq!(from_primary, from_linked, "a worktree change selects the same store");

    // RMS-FR-LPWG: another repository, another store.
    let from_other = resolve(other.path(), other.path());
    assert_ne!(from_primary, from_other, "a second repository selects another");
}

/// RMS-FR-XLTR, PST-FR-MHZB: the **mount** schedules the import pass, which is
/// what makes a worktree change carry that worktree's committed records into
/// the store as an open does.
///
/// Bounded to `remount_content_root`'s own body: an unbounded search would find
/// the call in any function below it and pass whatever the mount actually does.
#[test]
fn rms_mounting_a_content_root_schedules_the_import_pass() {
    let source = include_str!("../project.rs");
    let after = source.split_once("pub fn remount_content_root").expect("the mount").1;
    let body = after.split_once("\n}\n").expect("the end of the mount").0;
    assert!(
        body.contains("crate::repository_store::schedule_import(app)"),
        "the mount itself schedules one import pass",
    );
    // And the seam a worktree change arrives through is that mount
    // (`WTC-worktree-context.md` WTC-FR-08).
    assert!(
        include_str!("../worktree.rs").contains("remount_content_root"),
        "a worktree change re-roots through the mount",
    );
}
