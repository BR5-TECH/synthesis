use super::*;
use crate::synthesis_store::repo::{create_orphan_branch, ensure_worktree};
use crate::synthesis_store::tests::{add_bare_remote, World};

/// A world with the branch and its worktree made.
fn with_store() -> (World, std::path::PathBuf) {
    let world = World::new();
    let repo = world.repo();
    create_orphan_branch(&repo).unwrap();
    let dir = world.store_dir();
    ensure_worktree(world.content.access(), &repo, &dir).unwrap();
    (world, dir)
}

fn write_in(dir: &std::path::Path, rel: &str, text: &str) {
    let path = dir.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

#[test]
fn a_change_is_committed_once_and_a_clean_tree_makes_no_commit() {
    let (world, dir) = with_store();
    let store = open_store(&dir).unwrap();
    assert_eq!(commit_all(&store).unwrap(), CommitOutcome::Nothing);
    write_in(&dir, ".synthesis/drafts/a/draft.toml", "id = 'a'\n");
    assert_eq!(commit_all(&store).unwrap(), CommitOutcome::Committed);
    assert_eq!(commit_all(&store).unwrap(), CommitOutcome::Nothing);
    let head = store.head().unwrap().peel_to_commit().unwrap();
    assert_eq!(head.message().unwrap(), "synthesis: update 1 files");
    drop(world);
}

#[test]
fn a_commit_to_the_branch_leaves_the_authors_checkout_alone() {
    let (world, dir) = with_store();
    let author = world.repo();
    let before_head = author.head().unwrap().peel_to_commit().unwrap().id();
    world.write("src/work.txt", "in progress\n");
    let store = open_store(&dir).unwrap();
    write_in(&dir, ".synthesis/notes/n.md", "note\n");
    commit_all(&store).unwrap();
    assert_eq!(author.head().unwrap().peel_to_commit().unwrap().id(), before_head);
    let status = author.statuses(None).unwrap();
    let paths: Vec<String> = status.iter().filter_map(|s| s.path().ok().map(String::from)).collect();
    assert_eq!(paths, vec!["src/work.txt".to_string()]);
    assert!(author.index().unwrap().get_path(std::path::Path::new("src/work.txt"), 0).is_none());
}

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
fn colleague_pushes(bare: &std::path::Path, base: &std::path::Path, rel: &str, text: &str) {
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
    write_in(&clone_dir, rel, text);
    crate::synthesis_store::tests::commit_everything(&clone, "colleague");
    clone
        .find_remote("origin")
        .unwrap()
        .push(&["refs/heads/synthesis:refs/heads/synthesis"], None)
        .unwrap();
}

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

#[test]
fn a_push_to_a_remote_that_is_gone_fails_with_a_code() {
    let (world, dir) = with_store();
    let repo = world.repo();
    let bare = add_bare_remote(&repo, world.dir.path());
    std::fs::remove_dir_all(&bare).unwrap();
    assert!(matches!(push_step(&dir, "origin", None), PushEnd::Failed(_)));
}

#[test]
fn the_wait_after_a_failure_doubles_and_stops_at_the_cap() {
    let timing = Timing::default();
    assert_eq!(timing.backoff(1), timing.retry_first);
    assert_eq!(timing.backoff(2), timing.retry_first * 2);
    assert_eq!(timing.backoff(30), timing.retry_max);
}
