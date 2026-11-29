//! The revert of a run's commits (`GRD-graduation.md` GRD-FR-BLCR,
//! GRD-FR-TMFL, GRD-FR-TXNE): all or nothing, under the index hold, and never
//! over uncommitted work.

use super::*;

fn access(worktree: &Path) -> crate::fs::FsAccess {
    crate::fs::FsAccess::builder()
        .allow_root(worktree.to_path_buf())
        .build()
        .expect("the working copy")
}

/// A commit on the stream's branch that writes `text` to `file`.
fn commit_file(worktree: &Path, file: &str, text: &str) -> String {
    access(worktree).write_text_atomic(worktree.join(file), text).expect("the file is writable");
    let repo = git2::Repository::open(worktree).expect("the stream's repository");
    let mut index = repo.index().expect("the index");
    index.add_all(["*"].iter(), git2::IndexAddOption::DEFAULT, None).expect("staged");
    index.write().expect("written");
    let tree = repo.find_tree(index.write_tree().expect("a tree")).expect("a tree");
    let signature = repo.signature().expect("a signature");
    let head = repo.head().and_then(|head| head.peel_to_commit()).expect("the head");
    repo.commit(Some("HEAD"), &signature, &signature, file, &tree, &[&head])
        .expect("committed")
        .to_string()
}

fn head_of(worktree: &Path) -> String {
    let repo = git2::Repository::open(worktree).expect("the stream's repository");
    let head = repo.head().and_then(|head| head.peel_to_commit()).expect("the head");
    head.id().to_string()
}

fn read(worktree: &Path, file: &str) -> Option<String> {
    access(worktree).read_text(worktree.join(file)).ok()
}

// GRD-FR-BLCR, GRD-FR-TXNE: a clean revert adds one revert commit for each run
// commit on top of the branch, and the working tree holds the tree from before
// the run.
#[test]
fn a_clean_revert_adds_one_commit_for_each_run_commit_and_restores_the_tree() {
    let fx = Fixture::new();
    let worktree = fx.stream("editor").worktree();
    let before = head_of(&worktree);
    let first = commit_file(&worktree, "a.txt", "1\n");
    let second = commit_file(&worktree, "b.txt", "2\n");

    let reverted = crate::graduation::revert_run_commits(&worktree, &[first, second.clone()])
        .expect("reverted");

    assert_eq!(reverted, 2);
    let repo = git2::Repository::open(&worktree).expect("the stream's repository");
    let head = repo.head().and_then(|head| head.peel_to_commit()).expect("the head");
    let parent = head.parent(0).expect("the first revert");
    assert_eq!(parent.parent(0).expect("the run's last commit").id().to_string(), second);
    let original = repo.find_commit(git2::Oid::from_str(&before).unwrap()).unwrap();
    assert_eq!(head.tree_id(), original.tree_id(), "the tree is the one from before the run");
    assert_eq!(read(&worktree, "a.txt"), None);
    assert_eq!(read(&worktree, "b.txt"), None);
    assert_eq!(repo.state(), git2::RepositoryState::Clean);
    let statuses = repo.statuses(None).expect("statuses");
    assert!(statuses.is_empty(), "the working tree matches the new head");
}

// GRD-FR-TXNE: a commit that does not revert cleanly refuses the whole revert
// with `revert_conflict` and its short id. The revert of the newer commit,
// which applies cleanly, is not kept: the branch, the index and the working
// tree are as before, and no conflict marker is written.
#[test]
fn a_conflict_on_a_later_step_changes_nothing() {
    let fx = Fixture::new();
    let worktree = fx.stream("editor").worktree();
    let first = commit_file(&worktree, "a.txt", "1\n");
    let second = commit_file(&worktree, "b.txt", "2\n");
    // The author changes the run's first file after the run.
    let author = commit_file(&worktree, "a.txt", "author\n");

    let refused = crate::graduation::revert_run_commits(&worktree, &[first.clone(), second]);

    assert_eq!(refused, Err(format!("{ERR_REVERT_CONFLICT}: {}", &first[..12])));
    assert_eq!(head_of(&worktree), author, "the branch did not move");
    assert_eq!(read(&worktree, "a.txt").as_deref(), Some("author\n"), "no conflict marker");
    assert_eq!(read(&worktree, "b.txt").as_deref(), Some("2\n"), "no step is kept");
    let repo = git2::Repository::open(&worktree).expect("the stream's repository");
    assert!(!repo.index().expect("the index").has_conflicts());
    assert_eq!(repo.state(), git2::RepositoryState::Clean);
    assert!(repo.statuses(None).expect("statuses").is_empty());
}

// GRD-FR-TMFL: a worktree with uncommitted work refuses the revert with
// `revert_worktree_dirty`, and the work and the branch stay as they are.
#[test]
fn uncommitted_work_refuses_the_revert() {
    let fx = Fixture::new();
    let worktree = fx.stream("editor").worktree();
    let first = commit_file(&worktree, "a.txt", "1\n");
    access(&worktree).write_text_atomic(worktree.join("notes.txt"), "mine\n").expect("written");

    let refused = crate::graduation::revert_run_commits(&worktree, std::slice::from_ref(&first));

    assert_eq!(refused, Err(ERR_REVERT_WORKTREE_DIRTY.to_string()));
    assert_eq!(head_of(&worktree), first);
    assert_eq!(read(&worktree, "notes.txt").as_deref(), Some("mine\n"));
    assert_eq!(read(&worktree, "a.txt").as_deref(), Some("1\n"));
}

// GRD-FR-TMFL: the check folder is not uncommitted work, so it does not refuse
// the revert, and the revert leaves it in place.
#[test]
fn the_check_folder_does_not_refuse_the_revert() {
    let fx = Fixture::new();
    let worktree = fx.stream("editor").worktree();
    let first = commit_file(&worktree, "a.txt", "1\n");
    let report = worktree.join(".synthesis-checks").join("report.md");
    access(&worktree).write_text_atomic(&report, "green\n").expect("written");

    crate::graduation::revert_run_commits(&worktree, &[first]).expect("reverted");

    assert_eq!(read(&worktree, "a.txt"), None);
    assert_eq!(access(&worktree).read_text(&report).ok().as_deref(), Some("green\n"));
}

// GRD-FR-TMFL: while another write holds the index, the revert is refused with
// `revert_index_held` and changes nothing.
#[test]
fn a_held_index_refuses_the_revert() {
    let fx = Fixture::new();
    let worktree = fx.stream("editor").worktree();
    let first = commit_file(&worktree, "a.txt", "1\n");
    let repo = git2::Repository::open(&worktree).expect("the stream's repository");
    let _held = crate::git::index_lock::IndexLock::try_acquire(&repo)
        .expect("the lock can be taken")
        .expect("the index is free");

    let refused = crate::graduation::revert_run_commits(&worktree, std::slice::from_ref(&first));

    assert_eq!(refused, Err(ERR_REVERT_INDEX_HELD.to_string()));
    assert_eq!(head_of(&worktree), first);
    assert_eq!(read(&worktree, "a.txt").as_deref(), Some("1\n"));
}

// GRD-FR-TXNE: a file the author saves after the dirty check, and before the
// move, stops the safe move before it writes anything. The move reports no
// written file, so the put-back changes nothing, and the author's text stays.
#[test]
fn a_move_stopped_by_an_author_edit_writes_nothing_and_keeps_the_edit() {
    let fx = Fixture::new();
    let worktree = fx.stream("editor").worktree();
    let run = commit_file(&worktree, "a.txt", "run\n");
    let repo = git2::Repository::open(&worktree).expect("the stream's repository");
    let original = repo.head().and_then(|head| head.peel_to_commit()).expect("the head");
    let tip = crate::graduation::commit::revert_in_memory(&repo, &original, &[run])
        .expect("the revert in memory");
    access(&worktree).write_text_atomic(worktree.join("a.txt"), "author\n").expect("saved");

    let mut written = Vec::new();
    let moved = crate::graduation::commit::move_to(&repo, &tip, &mut written);

    assert!(moved.is_err(), "the safe move does not write over the author's file");
    assert!(written.is_empty(), "nothing was written, so nothing is put back");
    assert_eq!(read(&worktree, "a.txt").as_deref(), Some("author\n"));
    assert_eq!(head_of(&worktree), original.id().to_string(), "the branch did not move");
}

// GRD-FR-TXNE: the put-back writes the files a failed move wrote, as the
// original head holds them, and leaves every other file alone.
#[test]
fn the_put_back_restores_only_the_files_it_is_given() {
    let fx = Fixture::new();
    let worktree = fx.stream("editor").worktree();
    commit_file(&worktree, "a.txt", "before\n");
    commit_file(&worktree, "b.txt", "before\n");
    let repo = git2::Repository::open(&worktree).expect("the stream's repository");
    let original = repo.head().and_then(|head| head.peel_to_commit()).expect("the head");
    access(&worktree).write_text_atomic(worktree.join("a.txt"), "moved\n").expect("written");
    access(&worktree).write_text_atomic(worktree.join("b.txt"), "author\n").expect("written");

    crate::graduation::commit::restore_paths(&repo, &original, &["a.txt".into()])
        .expect("put back");

    assert_eq!(read(&worktree, "a.txt").as_deref(), Some("before\n"));
    assert_eq!(read(&worktree, "b.txt").as_deref(), Some("author\n"));
}
