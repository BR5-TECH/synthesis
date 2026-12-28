use serde_json::{json, Value};

use super::*;
use crate::synthesis_store::repo::{create_orphan_branch, ensure_worktree};
use crate::synthesis_store::tests::{add_bare_remote, World};

/// A world with the branch and its worktree made.
pub(crate) fn with_store() -> (World, std::path::PathBuf) {
    let world = World::new();
    let repo = world.repo();
    create_orphan_branch(&repo).unwrap();
    let dir = world.store_dir();
    ensure_worktree(world.content.access(), &repo, &dir).unwrap();
    (world, dir)
}

pub(crate) fn write_in(dir: &std::path::Path, rel: &str, text: &str) {
    let path = dir.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

// SBY-FR-ZNHC, SBY-FR-PXOZ:
#[test]
fn a_change_is_committed_once_and_a_clean_tree_makes_no_commit() {
    let (world, dir) = with_store();
    let store = open_store(&dir).unwrap();
    let pass = || commit_shared(&store, &Shares::default()).unwrap().outcome;
    assert_eq!(pass(), CommitOutcome::Nothing);
    write_in(&dir, ".synthesis/notes/n.toml", "note\n");
    assert_eq!(pass(), CommitOutcome::Committed);
    assert_eq!(pass(), CommitOutcome::Nothing);
    let head = store.head().unwrap().peel_to_commit().unwrap();
    assert_eq!(head.message().unwrap(), "synthesis: update 1 files");
    drop(world);
}

// SBY-FR-ZNHC:
#[test]
fn a_commit_to_the_branch_leaves_the_authors_checkout_alone() {
    let (world, dir) = with_store();
    let author = world.repo();
    let before_head = author.head().unwrap().peel_to_commit().unwrap().id();
    world.write("src/work.txt", "in progress\n");
    let store = open_store(&dir).unwrap();
    write_in(&dir, ".synthesis/notes/n.md", "note\n");
    commit_shared(&store, &Shares::default()).unwrap();
    assert_eq!(author.head().unwrap().peel_to_commit().unwrap().id(), before_head);
    let status = author.statuses(None).unwrap();
    let paths: Vec<String> =
        status.iter().filter_map(|s| s.path().ok().map(String::from)).collect();
    assert_eq!(paths, vec!["src/work.txt".to_string()]);
    assert!(author.index().unwrap().get_path(std::path::Path::new("src/work.txt"), 0).is_none());
}

// SBY-FR-GMPS, SBY-FR-FBSE:
#[test]
fn the_branch_is_pushed_and_the_pending_count_falls_to_zero() {
    let (world, dir) = with_store();
    let repo = world.repo();
    let bare = add_bare_remote(&repo, world.dir.path());
    let store = open_store(&dir).unwrap();
    write_in(&dir, ".synthesis/drafts/a/draft.toml", "id = 'a'\n");
    commit_all(&store).unwrap();
    assert_eq!(pending_commits(&store, "origin"), 2);
    assert_eq!(push_step(&dir, "origin", None), PushEnd::Synced);
    assert_eq!(pending_commits(&store, "origin"), 0);
    let remote = git2::Repository::open_bare(&bare).unwrap();
    assert!(remote.find_reference("refs/heads/synthesis").is_ok());
    // A later commit is pending again.
    write_in(&dir, ".synthesis/drafts/b/draft.toml", "id = 'b'\n");
    commit_all(&store).unwrap();
    assert_eq!(pending_commits(&store, "origin"), 1);
}

/// Clone the remote branch into a second worktree-less repository and commit a
/// file there, as a colleague does.
pub(crate) fn colleague_pushes(
    bare: &std::path::Path,
    base: &std::path::Path,
    rel: &str,
    text: &str,
) {
    colleague_does(bare, base, |clone| write_in(clone, rel, text));
}

/// [`colleague_pushes`] with any change of the files.
pub(crate) fn colleague_does(
    bare: &std::path::Path,
    base: &std::path::Path,
    change: impl FnOnce(&std::path::Path),
) {
    let clone_dir = base.join("colleague");
    let clone = git2::Repository::clone(bare.to_str().unwrap(), &clone_dir).expect("clone");
    {
        let mut config = clone.config().unwrap();
        config.set_str("user.name", "Colleague").unwrap();
        config.set_str("user.email", "colleague@example.com").unwrap();
    }
    let branch = clone.find_reference("refs/remotes/origin/synthesis").unwrap();
    let commit = branch.peel_to_commit().unwrap();
    clone.branch("synthesis", &commit, true).unwrap();
    clone.set_head("refs/heads/synthesis").unwrap();
    clone.checkout_head(Some(git2::build::CheckoutBuilder::new().force())).unwrap();
    change(&clone_dir);
    crate::synthesis_store::tests::commit_everything(&clone, "colleague");
    clone
        .find_remote("origin")
        .unwrap()
        .push(&["refs/heads/synthesis:refs/heads/synthesis"], None)
        .unwrap();
}

// SBY-FR-EAIK, SBY-FR-GMPS:
#[test]
fn a_diverged_remote_is_joined_and_never_forced() {
    let (world, dir) = with_store();
    let repo = world.repo();
    let bare = add_bare_remote(&repo, world.dir.path());
    let store = open_store(&dir).unwrap();
    write_in(&dir, ".synthesis/drafts/a/draft.toml", "id = 'a'\n");
    commit_all(&store).unwrap();
    assert_eq!(push_step(&dir, "origin", None), PushEnd::Synced);
    colleague_pushes(&bare, world.dir.path(), ".synthesis/drafts/c/draft.toml", "id = 'c'\n");
    write_in(&dir, ".synthesis/drafts/b/draft.toml", "id = 'b'\n");
    commit_all(&store).unwrap();
    assert_eq!(push_step(&dir, "origin", None), PushEnd::Synced);
    let remote = git2::Repository::open_bare(&bare).unwrap();
    let tip = remote.find_reference("refs/heads/synthesis").unwrap().peel_to_commit().unwrap();
    let tree = tip.tree().unwrap();
    for rel in ["a", "b", "c"] {
        let path = format!(".synthesis/drafts/{rel}/draft.toml");
        assert!(tree.get_path(std::path::Path::new(&path)).is_ok(), "{path} is on the remote");
    }
    assert!(dir.join(".synthesis/drafts/c/draft.toml").exists());
}

// SBY-FR-OBYW:
#[test]
fn a_conflict_stays_in_the_hidden_worktree_and_nothing_is_forced() {
    let (world, dir) = with_store();
    let repo = world.repo();
    let bare = add_bare_remote(&repo, world.dir.path());
    let store = open_store(&dir).unwrap();
    write_in(&dir, ".synthesis/notes/n.md", "base\n");
    commit_all(&store).unwrap();
    assert_eq!(push_step(&dir, "origin", None), PushEnd::Synced);
    colleague_pushes(&bare, world.dir.path(), ".synthesis/notes/n.md", "theirs\n");
    write_in(&dir, ".synthesis/notes/n.md", "mine\n");
    commit_all(&store).unwrap();
    assert_eq!(push_step(&dir, "origin", None), PushEnd::Conflict);
    assert_ne!(open_store(&dir).unwrap().state(), RepositoryState::Clean);
    // The step waits for the author and never commits into the merge.
    assert_eq!(commit_all(&open_store(&dir).unwrap()), Err(REASON_CONFLICT.to_string()));
    let remote = git2::Repository::open_bare(&bare).unwrap();
    let tip = remote.find_reference("refs/heads/synthesis").unwrap().peel_to_commit().unwrap();
    assert_eq!(tip.message().unwrap(), "colleague");
}

/// What two computers have in common before each one changes the plan.
#[derive(Clone, Copy, PartialEq)]
enum Common {
    Plan,
    NoPlan,
    /// Each one took over the plan of an older version, and then changed it.
    OldPlan,
    /// Each one started the branch, so no commit is common.
    Nothing,
}

// SBY-FR-HVQI, SBY-FR-UVHN: two people change the plan. Changes of different items
// join, where the text of the file has a conflict too, and where the two have no
// earlier plan. A conflict keeps the plan of this computer whole, also where Git finds
// none in the text, and the merge state stays.
#[test]
fn two_changes_of_the_plan_join_by_item() {
    const PLAN: &str = crate::delivery::plan_file::PLAN_FLOW_ID;
    let task = |id: &str, name: &str| json!({ "id": id, "kind": "task", "name": name });
    let feature = |id: &str| json!({ "id": id, "kind": "feature", "name": id });
    let child = json!({ "id": "t9", "kind": "task", "name": "Child", "parentId": "f1" });
    // One line has a conflict of the text on each change. Many lines have none.
    let line = |items: &[Value]| json!({ "version": 3, "items": items, "edges": [] }).to_string();
    let lines = |items: &[Value]| {
        let plan = json!({ "version": 3, "items": items, "edges": [] });
        serde_json::to_string_pretty(&plan).unwrap() + "\n"
    };
    let far = [task("t1", "A"), task("t2", "B"), task("t3", "C"), task("t4", "D")];
    let with = |first: &[Value], last: &[Value]| [first, &far[..], last].concat();
    let a = task("t1", "A");
    for (case, common, base, ours, theirs, joined) in [
        (
            "two items",
            Common::Plan,
            line(std::slice::from_ref(&a)),
            line(&[a.clone(), task("t-ours", "Mine")]),
            line(&[a.clone(), task("t-theirs", "Yours")]),
            Some(vec!["t1", "t-theirs", "t-ours"]),
        ),
        (
            "one field",
            Common::Plan,
            line(std::slice::from_ref(&a)),
            line(&[task("t1", "Mine")]),
            line(&[task("t1", "Yours")]),
            None,
        ),
        (
            "a child of a feature that goes",
            Common::Plan,
            lines(&with(&[feature("f1")], &[])),
            lines(&with(&[], &[])),
            lines(&with(&[feature("f1")], &[child])),
            None,
        ),
        (
            "each makes a plan",
            Common::NoPlan,
            String::new(),
            line(&[task("t-ours", "Mine")]),
            line(&[task("t-theirs", "Yours")]),
            Some(vec!["t-theirs", "t-ours"]),
        ),
        (
            "each takes over one old plan",
            Common::OldPlan,
            line(&[a.clone(), task("t2", "B"), task("t3", "C")]),
            line(&[a.clone(), task("t2", "B"), task("t3", "Mine")]),
            line(&[task("t1", "Yours"), task("t3", "C")]),
            Some(vec!["t1", "t3"]),
        ),
        (
            "each starts the branch",
            Common::Nothing,
            String::new(),
            line(&[task("t-ours", "Mine")]),
            line(&[task("t-theirs", "Yours")]),
            Some(vec!["t-theirs", "t-ours"]),
        ),
    ] {
        let (world, dir) = with_store();
        let bare = add_bare_remote(&world.repo(), world.dir.path());
        let store = open_store(&dir).unwrap();
        if common == Common::Nothing {
            let other_dir = world.dir.path().join("other");
            let other = crate::synthesis_store::tests::init_repo(&other_dir);
            write_in(&other_dir, PLAN, &theirs);
            crate::synthesis_store::tests::commit_everything(&other, "colleague");
            let head = other.head().unwrap().name().unwrap().to_string();
            let mut remote = other.remote("origin", bare.to_str().unwrap()).unwrap();
            remote.push(&[&format!("{head}:refs/heads/synthesis")], None).unwrap();
        } else {
            if common == Common::Plan {
                write_in(&dir, PLAN, &base);
                commit_all(&store).unwrap();
            }
            assert_eq!(push_step(&dir, "origin", None), PushEnd::Synced, "{case}");
            if common == Common::OldPlan {
                write_in(&dir, PLAN, &base);
                commit_all(&store).unwrap();
                colleague_pushes(&bare, &world.dir.path().join("first"), PLAN, &base);
            }
            colleague_pushes(&bare, world.dir.path(), PLAN, &theirs);
        }
        write_in(&dir, PLAN, &ours);
        commit_all(&store).unwrap();

        let end = push_step(&dir, "origin", None);

        let here = std::fs::read_to_string(dir.join(PLAN)).unwrap();
        let remote = remote_text(&bare, PLAN).unwrap();
        let clean = open_store(&dir).unwrap().state() == RepositoryState::Clean;
        match joined {
            Some(joined) => {
                assert_eq!((end, clean), (PushEnd::Synced, true), "{case}");
                assert_eq!(here, remote, "{case}");
                let plan = crate::flow_validation::model::parse_valid(&here).unwrap();
                let ids: Vec<&str> = plan.items.iter().map(|i| i.id.as_str()).collect();
                assert_eq!(ids, joined, "{case}");
            }
            None => {
                assert_eq!((end, clean), (PushEnd::Conflict, false), "{case}");
                assert_eq!((here, remote), (ours, theirs), "{case}");
            }
        }
    }
}

// SBY-FR-CVJD, SBY-FR-OQNH:
#[test]
fn a_push_to_a_remote_that_is_gone_fails_with_a_code() {
    let (world, dir) = with_store();
    let repo = world.repo();
    let bare = add_bare_remote(&repo, world.dir.path());
    std::fs::remove_dir_all(&bare).unwrap();
    assert!(matches!(push_step(&dir, "origin", None), PushEnd::Failed(_)));
}

// SBY-FR-LRXU:
#[test]
fn the_wait_after_a_failure_doubles_and_stops_at_the_cap() {
    let timing = Timing::default();
    assert_eq!(timing.backoff(1), timing.retry_first);
    assert_eq!(timing.backoff(2), timing.retry_first * 2);
    assert_eq!(timing.backoff(30), timing.retry_max);
}

// SBY-FR-EAIK, SBY-FR-GMPS: a write that lands before the join is committed,
// and the join does not overwrite it.
#[test]
fn a_write_before_the_join_is_committed_and_kept() {
    let (world, dir) = with_store();
    let repo = world.repo();
    let bare = add_bare_remote(&repo, world.dir.path());
    let store = open_store(&dir).unwrap();
    write_in(&dir, ".synthesis/drafts/a/draft.toml", "id = 'a'\n");
    commit_all(&store).unwrap();
    assert_eq!(push_step(&dir, "origin", None), PushEnd::Synced);
    colleague_pushes(&bare, world.dir.path(), ".synthesis/drafts/c/draft.toml", "id = 'c'\n");
    crate::synthesis_store::repo::fetch_branch(&store, "origin", None).unwrap();
    // The write lands after the last commit and before the join.
    write_in(&dir, ".synthesis/notes/late.md", "late\n");

    join_remote(&store, "origin").unwrap();

    assert_eq!(std::fs::read_to_string(dir.join(".synthesis/notes/late.md")).unwrap(), "late\n");
    let tree = store.head().unwrap().peel_to_commit().unwrap().tree().unwrap();
    assert!(tree.get_path(std::path::Path::new(".synthesis/notes/late.md")).is_ok());
    assert!(dir.join(".synthesis/drafts/c/draft.toml").exists());
}

// SBY-FR-EAIK: the fast-forward never overwrites a file that has a change the
// branch does not hold. It fails, the branch stays, and the file stays.
#[test]
fn a_fast_forward_does_not_overwrite_a_dirty_file() {
    let (world, dir) = with_store();
    let repo = world.repo();
    let bare = add_bare_remote(&repo, world.dir.path());
    let store = open_store(&dir).unwrap();
    write_in(&dir, ".synthesis/notes/n.md", "base\n");
    commit_all(&store).unwrap();
    assert_eq!(push_step(&dir, "origin", None), PushEnd::Synced);
    let before = store.head().unwrap().peel_to_commit().unwrap().id();
    colleague_pushes(&bare, world.dir.path(), ".synthesis/notes/n.md", "theirs\n");
    crate::synthesis_store::repo::fetch_branch(&store, "origin", None).unwrap();
    let theirs = store
        .find_reference("refs/remotes/origin/synthesis")
        .unwrap()
        .peel_to_commit()
        .unwrap()
        .id();
    write_in(&dir, ".synthesis/notes/n.md", "mine\n");

    assert!(fast_forward_safely(&store, theirs).is_err());

    assert_eq!(std::fs::read_to_string(dir.join(".synthesis/notes/n.md")).unwrap(), "mine\n");
    assert_eq!(store.head().unwrap().peel_to_commit().unwrap().id(), before);
    // The next tick commits the file, and the join then merges it.
    assert_eq!(commit_all(&store).unwrap(), CommitOutcome::Committed);
}

// SBY-FR-EAIK: with a clean tree the fast-forward moves the files and the branch.
#[test]
fn a_fast_forward_of_a_clean_tree_moves_the_files_and_the_branch() {
    let (world, dir) = with_store();
    let repo = world.repo();
    let bare = add_bare_remote(&repo, world.dir.path());
    let store = open_store(&dir).unwrap();
    write_in(&dir, ".synthesis/notes/n.md", "base\n");
    commit_all(&store).unwrap();
    assert_eq!(push_step(&dir, "origin", None), PushEnd::Synced);
    colleague_pushes(&bare, world.dir.path(), ".synthesis/notes/n.md", "theirs\n");
    crate::synthesis_store::repo::fetch_branch(&store, "origin", None).unwrap();

    assert_eq!(join_remote(&store, "origin").unwrap(), JoinOutcome::FastForwarded);

    assert_eq!(std::fs::read_to_string(dir.join(".synthesis/notes/n.md")).unwrap(), "theirs\n");
    assert_eq!(commit_all(&store).unwrap(), CommitOutcome::Nothing);
}

// SBY-FR-EAIK: a note that was written after the last commit, and that the
// remote also changes, is committed by the join and is not lost.
#[test]
fn a_join_keeps_an_uncommitted_note_that_the_remote_also_changes() {
    let (world, dir) = with_store();
    let repo = world.repo();
    let bare = add_bare_remote(&repo, world.dir.path());
    let store = open_store(&dir).unwrap();
    write_in(&dir, ".synthesis/notes/n.md", "base\n");
    commit_all(&store).unwrap();
    assert_eq!(push_step(&dir, "origin", None), PushEnd::Synced);
    colleague_pushes(&bare, world.dir.path(), ".synthesis/notes/n.md", "theirs\n");
    crate::synthesis_store::repo::fetch_branch(&store, "origin", None).unwrap();
    write_in(&dir, ".synthesis/notes/late.md", "late\n");
    write_in(&dir, ".synthesis/notes/n.md", "mine\n");

    let outcome = join_remote(&store, "origin").unwrap();

    assert!(matches!(outcome, JoinOutcome::Merged | JoinOutcome::Conflict), "{outcome:?}");
    assert_eq!(std::fs::read_to_string(dir.join(".synthesis/notes/late.md")).unwrap(), "late\n");
    let tree = store.head().unwrap().peel_to_commit().unwrap().tree().unwrap();
    assert!(tree.get_path(std::path::Path::new(".synthesis/notes/late.md")).is_ok());
}

/// A thread of the store with short waits, and the states that it publishes.
struct Running {
    worker: Worker,
    states: mpsc::Receiver<SyncState>,
}

struct TestHost(std::sync::Mutex<mpsc::Sender<SyncState>>);

impl Host for TestHost {
    fn token(&self) -> Option<String> {
        None
    }
    fn publish(&self, state: SyncState) {
        let _ = self.0.lock().unwrap().send(state);
    }
    fn record(&self, _: logging::LogLevel, _: &str, _: logging::Fields) {}
}

impl Running {
    fn start(dir: &std::path::Path) -> Running {
        Running::with(dir, Some("origin"), Duration::from_millis(1))
    }

    fn with(dir: &std::path::Path, remote: Option<&str>, commit_debounce: Duration) -> Running {
        let (sender, states) = mpsc::channel();
        let timing = Timing {
            commit_debounce,
            push_debounce: Duration::from_millis(1),
            retry_first: Duration::from_secs(600),
            retry_max: Duration::from_secs(600),
        };
        let config = WorkerConfig {
            store_dir: dir.to_path_buf(),
            remote_name: remote.map(str::to_string),
            timing,
        };
        Running { worker: spawn(config, TestHost(std::sync::Mutex::new(sender))), states }
    }

    /// Read the states until one fits. The limit only ends a broken test.
    fn wait_for(&self, fits: impl Fn(&SyncState) -> bool) -> SyncState {
        loop {
            let state = self.states.recv_timeout(Duration::from_secs(30)).expect("a state");
            if fits(&state) {
                return state;
            }
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.worker.stop();
    }
}

const DRAFT: &str = ".synthesis/drafts/Core/1a0773af064-0000-5406e765";

fn remote_text(bare: &std::path::Path, path: &str) -> Option<String> {
    let remote = git2::Repository::open_bare(bare).unwrap();
    let tree = remote.find_reference("refs/heads/synthesis").ok()?.peel_to_tree().ok()?;
    let blob = remote.find_blob(tree.get_path(std::path::Path::new(path)).ok()?.id()).ok()?;
    Some(String::from_utf8(blob.content().to_vec()).unwrap())
}

// SBY-FR-ZNHC, SBY-FR-KDUW, SBY-FR-QHPR: the thread pushes a note and holds the
// draft. The share pushes the draft.
#[test]
fn the_thread_holds_a_draft_until_it_is_shared() {
    let (world, dir) = with_store();
    let bare = add_bare_remote(&world.repo(), world.dir.path());
    write_in(&dir, &format!("{DRAFT}/draft.toml"), "name = 'x'\n");
    write_in(&dir, &format!("{DRAFT}/files/x.md"), "text\n");
    write_in(&dir, ".synthesis/notes/n.toml", "note\n");
    let running = Running::start(&dir);

    let state = running.wait_for(|state| state.state == SyncPhase::Synced);
    assert_eq!(state.held_drafts, 1);
    assert_eq!(remote_text(&bare, ".synthesis/notes/n.toml").as_deref(), Some("note\n"));
    assert_eq!(remote_text(&bare, &format!("{DRAFT}/files/x.md")), None);

    running.worker.share("1a0773af064-0000-5406e765");
    running.wait_for(|state| state.state == SyncPhase::Synced && state.held_drafts == 0);
    assert_eq!(remote_text(&bare, &format!("{DRAFT}/files/x.md")).as_deref(), Some("text\n"));

    // An edit is held again, and the pass that makes no commit starts no push.
    write_in(&dir, &format!("{DRAFT}/files/x.md"), "unfinished\n");
    running.worker.changed();
    let next = running.states.recv_timeout(Duration::from_secs(30)).expect("a state");
    assert_eq!((next.state, next.held_drafts), (SyncPhase::Synced, 1));
    assert_eq!(remote_text(&bare, &format!("{DRAFT}/files/x.md")).as_deref(), Some("text\n"));
}

// SBY-FR-LEGR: a held draft that the remote changes stops the merge. The share
// starts it, and Git reports the conflict.
#[test]
fn the_thread_waits_for_a_share_when_the_remote_changes_a_held_draft() {
    let (world, dir) = with_store();
    let bare = add_bare_remote(&world.repo(), world.dir.path());
    let prompt = format!("{DRAFT}/files/x.md");
    write_in(&dir, &format!("{DRAFT}/draft.toml"), "name = 'x'\n");
    write_in(&dir, &prompt, "base\n");
    commit_all(&open_store(&dir).unwrap()).unwrap();
    assert_eq!(push_step(&dir, "origin", None), PushEnd::Synced);
    colleague_pushes(&bare, world.dir.path(), &prompt, "theirs\n");
    write_in(&dir, &prompt, "mine\n");
    let running = Running::start(&dir);

    let state = running.wait_for(|state| state.state == SyncPhase::Waiting);
    assert_eq!(state.held_drafts, 1);
    assert_eq!(std::fs::read_to_string(dir.join(&prompt)).unwrap(), "mine\n");

    running.worker.share_all();
    running.wait_for(|state| state.state == SyncPhase::Conflict);
    assert_eq!(remote_text(&bare, &prompt).as_deref(), Some("theirs\n"));
    // The text of the author is in the local commit and in the file.
    let store = open_store(&dir).unwrap();
    let tree = store.head().unwrap().peel_to_tree().unwrap();
    let blob = store.find_blob(tree.get_path(std::path::Path::new(&prompt)).unwrap().id()).unwrap();
    assert_eq!(blob.content(), b"mine\n");
    assert!(std::fs::read_to_string(dir.join(&prompt)).unwrap().contains("mine"));

    // SBY-FR-NDLS: the author ends the merge, and the sync goes on.
    write_in(&dir, &prompt, "both\n");
    let theirs = store.find_reference("refs/remotes/origin/synthesis").unwrap();
    let theirs = theirs.peel_to_commit().unwrap();
    let ours = store.head().unwrap().peel_to_commit().unwrap();
    let mut index = store.index().unwrap();
    index.add_path(std::path::Path::new(&prompt)).unwrap();
    index.write().unwrap();
    let tree = store.find_tree(index.write_tree().unwrap()).unwrap();
    let author = store.signature().unwrap();
    store.commit(Some("HEAD"), &author, &author, "merge", &tree, &[&ours, &theirs]).unwrap();
    store.cleanup_state().unwrap();
    running.worker.changed();
    running.wait_for(|state| state.state == SyncPhase::Synced);
    assert_eq!(remote_text(&bare, &prompt).as_deref(), Some("both\n"));
}

/// The draft `DRAFT` on the branch and on the remote.
fn shared_draft(world: &World, dir: &std::path::Path) -> std::path::PathBuf {
    let bare = add_bare_remote(&world.repo(), world.dir.path());
    write_in(dir, &format!("{DRAFT}/draft.toml"), "name = 'x'\n");
    write_in(dir, &format!("{DRAFT}/files/x.md"), "base\n");
    commit_all(&open_store(dir).unwrap()).unwrap();
    assert_eq!(push_step(dir, "origin", None), PushEnd::Synced);
    bare
}

// SBY-FR-LEGR, SBY-FR-EAIK: after the share, changes of different files merge.
#[test]
fn a_share_after_the_wait_merges_changes_of_different_files() {
    let (world, dir) = with_store();
    let bare = shared_draft(&world, &dir);
    let image = format!("{DRAFT}/assets/a.png");
    colleague_pushes(&bare, world.dir.path(), &image, "image\n");
    write_in(&dir, &format!("{DRAFT}/files/x.md"), "mine\n");
    let running = Running::start(&dir);
    running.wait_for(|state| state.state == SyncPhase::Waiting);
    // A retry tries again and moves nothing.
    running.worker.retry();
    running.wait_for(|state| state.state == SyncPhase::Pushing);
    running.wait_for(|state| state.state == SyncPhase::Waiting);

    running.worker.share("1a0773af064-0000-5406e765");

    running.wait_for(|state| state.state == SyncPhase::Synced);
    assert_eq!(remote_text(&bare, &image).as_deref(), Some("image\n"));
    assert_eq!(remote_text(&bare, &format!("{DRAFT}/files/x.md")).as_deref(), Some("mine\n"));
    assert!(dir.join(&image).exists());
}

// SBY-FR-KDUW, SBY-FR-FBSE: the count moves while a failed push waits.
#[test]
fn a_held_draft_is_counted_while_a_push_retry_is_owed() {
    let (world, dir) = with_store();
    let bare = shared_draft(&world, &dir);
    std::fs::remove_dir_all(bare).unwrap();
    let running = Running::start(&dir);
    running.wait_for(|state| state.state == SyncPhase::Failed);

    write_in(&dir, &format!("{DRAFT}/files/x.md"), "unfinished\n");
    running.worker.changed();

    let state = running.wait_for(|state| state.held_drafts == 1);
    assert_eq!(state.state, SyncPhase::Failed);
}

// SBY-FR-QHPR: a share does not wait for the debounce of a save.
#[test]
fn a_share_does_not_wait_for_the_debounce() {
    let (world, dir) = with_store();
    let bare = add_bare_remote(&world.repo(), world.dir.path());
    write_in(&dir, &format!("{DRAFT}/draft.toml"), "name = 'x'\n");
    let running = Running::with(&dir, Some("origin"), Duration::from_secs(600));

    running.worker.share("1a0773af064-0000-5406e765");

    running.wait_for(|state| state.state == SyncPhase::Synced && state.held_drafts == 0);
    assert!(remote_text(&bare, &format!("{DRAFT}/draft.toml")).is_some());
}

// SBY-FR-QHPR, SBY-FR-AWTG: another process holds the index. The share stays
// requested, and the next pass carries it.
#[test]
fn a_share_that_failed_is_carried_by_the_next_attempt() {
    let (world, dir) = with_store();
    let bare = shared_draft(&world, &dir);
    let running = Running::start(&dir);
    running.wait_for(|state| state.state == SyncPhase::Synced);
    let lock = open_store(&dir).unwrap().path().join("index.lock");
    std::fs::write(&lock, "").unwrap();
    write_in(&dir, &format!("{DRAFT}/files/x.md"), "decided\n");
    running.worker.share("1a0773af064-0000-5406e765");
    running.wait_for(|state| state.state == SyncPhase::Failed);

    std::fs::remove_file(&lock).unwrap();
    running.worker.changed();

    running.wait_for(|state| state.state == SyncPhase::Synced && state.held_drafts == 0);
    assert_eq!(remote_text(&bare, &format!("{DRAFT}/files/x.md")).as_deref(), Some("decided\n"));
}

// SBY-FR-YPCA, SBY-FR-KDUW: without a remote, a share is a local commit.
#[test]
fn a_share_without_a_remote_commits_locally() {
    let (_world, dir) = with_store();
    write_in(&dir, &format!("{DRAFT}/draft.toml"), "name = 'x'\n");
    let running = Running::with(&dir, None, Duration::from_millis(1));
    let state = running.wait_for(|state| state.held_drafts == 1);
    assert_eq!(state.state, SyncPhase::LocalOnly);

    running.worker.share_all();

    running.wait_for(|state| state.state == SyncPhase::LocalOnly && state.held_drafts == 0);
    let tree = open_store(&dir).unwrap().head().unwrap().peel_to_tree().unwrap().id();
    let store = open_store(&dir).unwrap();
    let path = format!("{DRAFT}/draft.toml");
    assert!(store.find_tree(tree).unwrap().get_path(std::path::Path::new(&path)).is_ok());
}
