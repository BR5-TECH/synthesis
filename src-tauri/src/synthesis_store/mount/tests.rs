//! The open-time decision, run through [`mount_with_base`] against a temporary
//! repository and a mock application.

use std::path::PathBuf;
use std::sync::Arc;

use tauri::{Listener, Manager};

use super::*;
use crate::project::ProjectState;
use crate::synthesis_store::journal_path_in;
use crate::synthesis_store::migration::tests::{
    commit_the_removal, legacy_world, remove_identity, tracked,
};
use crate::synthesis_store::repo::{create_orphan_branch, ensure_worktree, local_tip};
use crate::synthesis_store::tests::{add_bare_remote, init_repo, World};

const DRAFT: &str = ".synthesis/drafts/Core/1a0773af064-0000-5406e765/draft.toml";

/// A mock application with the project of `world` open.
pub(crate) struct Opened {
    pub app: tauri::App<tauri::test::MockRuntime>,
}

/// Wait for a state of the background thread. The limit only ends a broken test.
pub(crate) fn wait_until(is_so: impl Fn() -> bool) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while !is_so() {
        assert!(std::time::Instant::now() < deadline, "the state did not come");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

pub(crate) fn open(world: &World) -> Opened {
    let app = tauri::test::mock_app();
    let access = crate::fs::FsAccess::builder()
        .allow_root(&world.repo_path)
        .allow_root(&world.base)
        .build()
        .map(Arc::new)
        .expect("file instance");
    let project = ProjectState::default();
    project.set_root_with_access(world.repo_path.clone(), Some(access));
    app.manage(project);
    app.manage(SynthesisState::default());
    Opened { app }
}

impl Opened {
    pub fn project(&self) -> tauri::State<'_, ProjectState> {
        self.app.state::<ProjectState>()
    }

    pub fn mount(&self, world: &World) {
        mount_with_base(self.app.handle(), Some(world.base.clone()));
    }

    pub fn status(&self) -> super::super::status::SynthesisStatus {
        self.app.state::<SynthesisState>().status()
    }

    pub fn stop(&self) {
        self.app.state::<SynthesisState>().install_worker(None);
    }
}

/// The state after migration steps 1 and 2: the stream branches renamed and the
/// orphan branch made.
fn stop_after_the_branch(world: &World) {
    let repo = world.repo();
    migration::rename_legacy_refs(&repo, &|_| {}).unwrap();
    create_orphan_branch(&repo).unwrap();
    write_journal(world, "create_branch");
}

fn write_journal(world: &World, step: &str) {
    let journal = journal_path_in(&world.base, &world.repo_path);
    std::fs::create_dir_all(journal.parent().unwrap()).unwrap();
    std::fs::write(journal, format!("step = \"{step}\"\n")).unwrap();
}

fn journal_exists(world: &World) -> bool {
    journal_path_in(&world.base, &world.repo_path).exists()
}

// SBM-FR-XHIC, SBM-FR-UJEC: the branch exists and the copy did not start. The
// open resumes the migration and does not mount the empty worktree.
#[test]
fn a_journal_after_the_branch_resumes_and_moves_the_drafts() {
    let world = legacy_world();
    stop_after_the_branch(&world);
    let opened = open(&world);

    opened.mount(&world);
    opened.stop();

    assert!(
        tracked(&world.repo(), ".synthesis/").contains(&DRAFT.to_string()),
        "the author's branch is not changed"
    );
    let store_root = opened.project().store_root().expect("the storage root is the worktree");
    assert!(store_root.join(DRAFT).exists(), "the drafts are readable in the storage root");
    assert!(!journal_exists(&world));
    assert_eq!(opened.status().migration.state, MigrationPhase::Done);
}

// SBM-FR-XHIC, SBM-FR-UJEC: a resume that cannot run leaves the content root
// as the storage root, and every draft stays where it can be read.
#[test]
fn a_blocked_resume_keeps_the_content_root_as_the_storage_root() {
    let world = legacy_world();
    stop_after_the_branch(&world);
    let head = world.repo().head().unwrap().peel_to_commit().unwrap().id();
    world.repo().set_head_detached(head).unwrap();
    let opened = open(&world);

    opened.mount(&world);

    assert_eq!(opened.project().store_root(), None);
    let synthesis = opened.project().require_synthesis_root().unwrap();
    assert_eq!(synthesis.path(), world.repo_path.as_path());
    assert!(world.repo_path.join(DRAFT).exists(), "the draft is still in the content root");
    assert_eq!(opened.status().migration.state, MigrationPhase::Blocked);
    assert!(journal_exists(&world), "the journal stays for the next open");
}

/// The state that another version of the application leaves after its removal
/// commit: the copy is stored and the moved files are untracked.
fn stop_after_the_removal_commit(world: &World) {
    stop_after_the_branch(world);
    let primary = world.repo();
    let store_dir = world.store_dir();
    ensure_worktree(world.content.access(), &primary, &store_dir).unwrap();
    let store = world.content.rerooted(store_dir.clone());
    migration::copy_moved_set(&world.content, &store).unwrap();
    crate::drafts::git_storage::ensure_git_files(&store).unwrap();
    crate::synthesis_store::sync::commit_all(&repo::open_store(&store_dir).unwrap()).unwrap();
    commit_the_removal(world);
    write_journal(world, "remove_from_author_branch");
}

// SBM-FR-XHIC, SBM-FR-DUKG: the journal names the removal commit.
// The moved files are untracked copies, and the resume removes them.
#[test]
fn a_journal_after_the_removal_commit_resumes_and_cleans_up() {
    let world = legacy_world();
    stop_after_the_removal_commit(&world);
    assert!(world.repo_path.join(DRAFT).exists(), "the copy is still in the checkout");
    let opened = open(&world);

    opened.mount(&world);
    opened.stop();

    assert!(!world.repo_path.join(DRAFT).exists(), "the cleanup ran");
    assert!(opened.project().store_root().is_some());
    assert!(!journal_exists(&world));
    assert_eq!(opened.status().migration.state, MigrationPhase::Done);
}

// SBM-FR-DUKG: a resume that stops keeps its place, so the next one is not
// blocked by the untracked copies.
#[test]
fn a_resume_after_the_removal_commit_can_stop_and_resume_again() {
    let world = legacy_world();
    stop_after_the_removal_commit(&world);
    // A copy that the store does not hold yet needs a commit, and so an author.
    world.write(".synthesis/notes/late.md", "late\n");
    remove_identity(&world);
    let opened = open(&world);
    opened.mount(&world);
    let blocker = opened.status().migration.blocker.expect("blocked");
    assert_eq!(blocker.code, migration::NO_IDENTITY);
    let mut config = world.repo().config().unwrap();
    config.set_str("user.name", "Test Author").unwrap();
    config.set_str("user.email", "test@example.com").unwrap();

    opened.mount(&world);
    opened.stop();

    let migration = opened.status().migration;
    assert_eq!((migration.state, migration.blocker), (MigrationPhase::Done, None));
    let store_root = opened.project().store_root().expect("the store root is set");
    assert!(store_root.join(".synthesis/notes/late.md").exists());
}

// SBM-FR-XHIC: a journal that names `done` is a leftover. It is removed and the
// branch is mounted as it is.
#[test]
fn a_finished_journal_is_removed_and_the_branch_is_mounted() {
    let world = legacy_world();
    let opened = open(&world);
    opened.mount(&world);
    opened.stop();
    write_journal(&world, "done");

    opened.mount(&world);
    opened.stop();

    assert!(!journal_exists(&world));
    assert!(opened.project().store_root().is_some());
}

/// A project with a stream branch of the old prefix, whose remote holds the
/// `synthesis` branch of a colleague.
pub(super) fn world_to_adopt() -> World {
    let world = World::new();
    let repo = world.repo();
    let bare = add_bare_remote(&repo, world.dir.path());
    let colleague_dir: PathBuf = world.dir.path().join("colleague-repo");
    std::fs::create_dir_all(&colleague_dir).unwrap();
    let colleague = init_repo(&colleague_dir);
    create_orphan_branch(&colleague).unwrap();
    colleague.remote("origin", bare.to_str().unwrap()).unwrap();
    colleague
        .find_remote("origin")
        .unwrap()
        .push(&["refs/heads/synthesis:refs/heads/synthesis"], None)
        .unwrap();
    let head = repo.head().unwrap().peel_to_commit().unwrap();
    repo.branch("synthesis/stream/x", &head, false).unwrap();
    repo.reference("refs/remotes/origin/synthesis/stream/x", head.id(), false, "test").unwrap();
    drop(head);
    world
}

// SBM-FR-RPHN: adoption renames the local refs under `synthesis/` before the
// fetch, and drops the remote-tracking refs that would block the branch.
#[test]
fn adoption_renames_the_legacy_refs_before_it_fetches() {
    let world = world_to_adopt();
    let opened = open(&world);

    opened.mount(&world);
    opened.stop();

    let repo = world.repo();
    assert!(repo.find_reference("refs/heads/synthesis-work/stream/x").is_ok());
    assert!(repo.find_reference("refs/heads/synthesis/stream/x").is_err());
    assert!(repo.find_reference("refs/remotes/origin/synthesis/stream/x").is_err());
    assert!(local_tip(&repo).is_some(), "the remote branch is adopted");
    assert_eq!(opened.status().migration.state, MigrationPhase::Adopted);
    assert!(opened.project().store_root().is_some());
}

// SBM-FR-WQNB: a request that comes while a mount runs is kept, and the running
// mount runs once more when it ends. Many requests make one more mount.
#[test]
fn a_request_during_a_mount_is_kept_and_runs_once_after_it() {
    let state = SynthesisState::default();
    assert!(state.begin_mount());
    assert!(!state.begin_mount());
    assert!(!state.begin_mount());
    assert!(state.finish_mount(), "one more mount is due");
    assert!(!state.finish_mount(), "and only one");
    assert!(state.begin_mount(), "the gate is free again");
    state.abandon_mount();
    assert!(state.begin_mount(), "an abandoned mount frees the gate");
}

// SBM-FR-WQNB, SBM-FR-OTGP, SBM-FR-FMOA: two mounts that start together on a
// legacy repository copy the content once. The author's branch does not move, the
// store root is set, and no blocker shows.
#[test]
fn two_mounts_at_once_move_the_drafts_once_and_show_no_blocker() {
    let world = legacy_world();
    let before = world.repo().head().unwrap().peel_to_commit().unwrap().id();
    let opened = open(&world);
    let barrier = std::sync::Barrier::new(2);

    std::thread::scope(|scope| {
        for _ in 0..2 {
            let handle = opened.app.handle().clone();
            let base = world.base.clone();
            let barrier = &barrier;
            scope.spawn(move || {
                barrier.wait();
                mount_with_base(&handle, Some(base));
            });
        }
    });
    opened.stop();

    let repo = world.repo();
    assert_eq!(repo.head().unwrap().peel_to_commit().unwrap().id(), before);
    let store_root = opened.project().store_root().expect("the store root is set");
    assert!(store_root.join(DRAFT).exists(), "the drafts are in the store root");
    let status = opened.status();
    assert_eq!(status.migration.state, MigrationPhase::Done);
    assert!(status.migration.blocker.is_none());
    assert!(!journal_exists(&world));
}

// SBM-FR-DPJE: the indexes took the content root before the mount set the store
// root. After the mount they read the store root, and the panels read again.
#[test]
fn the_mount_gives_the_indexes_the_store_root_and_tells_the_panels() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let world = legacy_world();
    let opened = open(&world);
    opened.app.manage(crate::bm25_index::Bm25Indexer::default());
    let indexer = opened.app.state::<crate::bm25_index::Bm25Indexer>();
    indexer.mount(&opened.project().require_root().unwrap());
    assert_eq!(
        indexer.root_fs().unwrap().synthesis_root().path(),
        world.repo_path.as_path(),
        "before the mount the indexes read the content root"
    );
    let changed = Arc::new(AtomicUsize::new(0));
    let sink = changed.clone();
    opened.app.listen(crate::drafts::DRAFTS_CHANGED, move |_| {
        sink.fetch_add(1, Ordering::SeqCst);
    });

    opened.mount(&world);
    opened.stop();

    let store_root = opened.project().store_root().expect("the store root is set");
    assert_eq!(indexer.root_fs().unwrap().synthesis_root().path(), store_root.as_path());
    assert!(changed.load(Ordering::SeqCst) >= 1, "a 'drafts changed' event was emitted");
}

// SBM-FR-DPJE: the library index, the attribution baseline, and the MCP servers
// took the content root before the mount set the store root. After the mount
// they read `library.toml` and `project.toml` of the store root.
#[test]
fn the_mount_gives_the_library_and_the_mcp_servers_the_store_root() {
    let world = legacy_world();
    world.write(
        ".synthesis/library.toml",
        "[assignments.\"src/main.rs\"]\ntype = \"spec\"\nscope = \"file\"\n",
    );
    crate::mcp::config::save_record(
        &crate::fs::RootFs::for_root(&world.repo_path),
        &crate::mcp::tests::stdio_record("docs"),
    )
    .unwrap();
    world.commit_all("override and server");
    let opened = open(&world);
    let global = tempfile::TempDir::new().unwrap();
    opened.app.manage(crate::global_settings::GlobalSettingsStore::with_path(
        global.path().join("synthesis.toml"),
    ));
    let (manager, ..) = crate::mcp::tests::test_manager();
    opened.app.manage(manager);
    opened.app.manage(crate::scanning::CandidateStore::default());
    opened.app.manage(crate::scanning::AttributionBaseline::default());
    let candidates = opened.app.state::<crate::scanning::CandidateStore>();
    let baseline = opened.app.state::<crate::scanning::AttributionBaseline>();
    let before = opened.project().require_root().unwrap();
    // The index that the open built before the store root was set: it holds no
    // override, because `library.toml` was not readable through that root.
    candidates.index(&before);
    candidates.update(&before, |index| index.assignments = Default::default()).unwrap();
    assert!(candidates.index(&before).assignments.assignments.is_empty());
    assert_eq!(baseline.current(), None);
    assert!(opened.app.state::<crate::mcp::McpManager>().snapshot("docs").is_none());

    opened.mount(&world);
    opened.stop();

    let after = opened.project().require_root().unwrap();
    assert!(
        candidates.index(&after).assignments.assignments.contains_key("src/main.rs"),
        "the index of the fresh root resolves the override"
    );
    assert_eq!(
        baseline.current(),
        after.synthesis_root().sha256_file(crate::scanning::LIBRARY_TOML_REL).ok(),
        "the baseline names the file of the store root"
    );
    assert!(baseline.current().is_some());
    let manager = opened.app.state::<crate::mcp::McpManager>();
    assert!(
        manager.snapshot("docs").is_some(),
        "the reconcile read the team record of the store root"
    );
}

// SBY-FR-XOMT, SBY-FR-VNAE: `share_draft` and the command reach the thread of the
// mounted store.
#[test]
fn a_share_reaches_the_thread_of_the_store() {
    use crate::synthesis_store::sync::tests::write_in;
    let world = legacy_world();
    let opened = open(&world);
    assert!(crate::synthesis_store::commands::share_drafts(
        opened.app.handle().clone(),
        Default::default()
    )
    .is_err());
    opened.mount(&world);
    let prompt = ".synthesis/drafts/Core/1a0773af064-0000-5406e765/files/Prompt.md";
    let text_at_tip = || {
        let repo = world.repo();
        let tip = repo.find_commit(local_tip(&repo).unwrap()).unwrap();
        let entry = tip.tree().unwrap().get_path(std::path::Path::new(prompt)).unwrap();
        let blob = repo.find_blob(entry.id()).unwrap();
        String::from_utf8(blob.content().to_vec()).unwrap()
    };
    let wait_for = |text: &str| {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while text_at_tip() != text {
            assert!(std::time::Instant::now() < deadline, "the share made no commit");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    };

    write_in(&world.store_dir(), prompt, "one\n");
    crate::synthesis_store::state::share_draft(opened.app.handle(), "1a0773af064-0000-5406e765");
    wait_for("one\n");

    write_in(&world.store_dir(), prompt, "two\n");
    crate::synthesis_store::commands::share_drafts(opened.app.handle().clone(), Default::default())
        .unwrap();
    wait_for("two\n");
    opened.stop();
}

// DSR-FR-WTTJ, DSR-FR-AKUD, DSR-FR-KKTH: the open of a project whose plan is a file on
// the branch of the author copies it to the storage root, and changes nothing there.
#[test]
fn an_open_takes_the_plan_of_an_older_version() {
    const PLAN: &str = crate::delivery::plan_file::PLAN_FLOW_ID;
    let world = legacy_world();
    let text = r#"{ "version": 3, "items": [], "edges": [] }"#;
    world.write("plans/a.flow", text);
    world.write(
        ".synthesis/project.toml",
        "[delivery.source]\nkind = 'file'\nflowId = 'plans/a.flow'\n",
    );
    world.commit_all("a plan in the project");
    let head = || world.repo().head().unwrap().peel_to_commit().unwrap().id();
    let before = head();
    let opened = open(&world);

    opened.mount(&world);
    opened.stop();

    let store = opened.project().store_root().expect("the storage root is the worktree");
    assert_eq!(std::fs::read_to_string(store.join(PLAN)).unwrap(), text);
    let root = opened.project().require_root().unwrap();
    let settings = crate::project_settings::load_delivery_settings_from(&root).unwrap();
    assert_eq!(settings.source, crate::delivery::settings::DeliverySourceChoice::plan());
    assert_eq!(head(), before);
    assert_eq!(std::fs::read_to_string(world.repo_path.join("plans/a.flow")).unwrap(), text);
    assert!(!world.repo_path.join(PLAN).exists());
}

// DSR-FR-WTTJ, DSR-FR-AKUD, SBY-FR-HVQI: another computer took over the old plan and
// changed it, or then moved the plan to GitHub. The open here joins that first, so the
// two have no conflict, and only a plan in the project makes a notice.
#[test]
fn an_open_joins_what_another_computer_did_with_the_plan() {
    use crate::synthesis_store::sync::tests::{colleague_does, write_in};
    const PLAN: &str = crate::delivery::plan_file::PLAN_FLOW_ID;
    const SETTINGS: &str = ".synthesis/project.toml";
    let task = |name: &str| {
        let item = serde_json::json!({ "id": "t1", "kind": "task", "name": name });
        serde_json::json!({ "version": 3, "edges": [], "items": [item] }).to_string()
    };
    let old = "[delivery.source]\nkind = 'file'\nflowId = 'plans/a.flow'\n";
    for (kind, theirs) in [
        ("file", "[delivery.source]\nkind = 'file'\nflowId = '.synthesis/plan.flow'\n"),
        ("github", "[delivery.source]\nkind = 'github'\n"),
    ] {
        let world = World::new();
        world.write("plans/a.flow", &task("Old"));
        world.commit_all("a plan in the project");
        let (repo, dir) = (world.repo(), world.store_dir());
        create_orphan_branch(&repo).unwrap();
        ensure_worktree(world.content.access(), &repo, &dir).unwrap();
        write_in(&dir, SETTINGS, old);
        let store = crate::synthesis_store::repo::open_store(&dir).unwrap();
        crate::synthesis_store::sync::commit_all(&store).unwrap();
        let bare = add_bare_remote(&repo, world.dir.path());
        crate::synthesis_store::sync::push_branch(&store, "origin", None).unwrap();
        colleague_does(&bare, world.dir.path(), |clone| {
            write_in(clone, PLAN, &task("Theirs"));
            write_in(clone, SETTINGS, theirs);
        });

        let opened = open(&world);
        opened.app.manage(crate::delivery::plan_watch::PlanWatcher::default());
        opened.mount(&world);
        opened.stop();

        assert_eq!(std::fs::read_to_string(dir.join(PLAN)).unwrap(), task("Theirs"), "{kind}");
        let root = opened.project().require_root().unwrap();
        let settings = crate::project_settings::load_delivery_settings_from(&root).unwrap();
        assert_eq!(settings.source.as_str(), kind);
        assert_eq!(store.state(), git2::RepositoryState::Clean, "{kind}");
        let watch = opened.app.state::<crate::delivery::plan_watch::PlanWatcher>();
        let told = watch.take_notice().map(|notice| notice.differs);
        assert_eq!(told, (kind == "file").then_some(true), "{kind}");
        watch.stop();
    }
}
