//! The revert of a run's commits (`GRD-graduation.md` GRD-FR-BLCR,
//! GRD-FR-TMFL, GRD-FR-TXNE): all or nothing, under the index hold, and never
//! over uncommitted work at a path the revert changes.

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

// GRD-FR-TMFL: uncommitted work at paths the revert does not change does not
// refuse it. An unrelated tracked edit and an untracked file stay as they are.
#[test]
fn uncommitted_work_beside_the_reverted_paths_is_kept() {
    let fx = Fixture::new();
    let worktree = fx.stream("editor").worktree();
    commit_file(&worktree, "tracked.txt", "committed\n");
    let run = commit_file(&worktree, "a.txt", "1\n");
    access(&worktree).write_text_atomic(worktree.join("tracked.txt"), "edit\n").expect("written");
    access(&worktree).write_text_atomic(worktree.join("notes.txt"), "mine\n").expect("written");

    let reverted = crate::graduation::revert_run_commits(&worktree, std::slice::from_ref(&run));

    assert_eq!(reverted, Ok(1));
    assert_eq!(read(&worktree, "a.txt"), None, "the run's file is gone");
    assert_eq!(read(&worktree, "tracked.txt").as_deref(), Some("edit\n"));
    assert_eq!(read(&worktree, "notes.txt").as_deref(), Some("mine\n"));
    let repo = git2::Repository::open(&worktree).expect("the stream's repository");
    let status = |path: &str| repo.status_file(Path::new(path)).expect("a status");
    assert_eq!(status("tracked.txt"), git2::Status::WT_MODIFIED, "the edit stays uncommitted");
    assert_eq!(status("notes.txt"), git2::Status::WT_NEW, "the file stays untracked");
}

// GRD-FR-TMFL: an uncommitted edit at a path the revert changes refuses the
// revert with `revert_worktree_dirty`, and the edit and the branch stay.
#[test]
fn an_edit_at_a_reverted_path_refuses_the_revert() {
    let fx = Fixture::new();
    let worktree = fx.stream("editor").worktree();
    let run = commit_file(&worktree, "a.txt", "1\n");
    access(&worktree).write_text_atomic(worktree.join("a.txt"), "author\n").expect("written");

    let refused = crate::graduation::revert_run_commits(&worktree, std::slice::from_ref(&run));

    assert_eq!(refused, Err(ERR_REVERT_WORKTREE_DIRTY.to_string()));
    assert_eq!(head_of(&worktree), run);
    assert_eq!(read(&worktree, "a.txt").as_deref(), Some("author\n"));
    let repo = git2::Repository::open(&worktree).expect("the stream's repository");
    let status = repo.status_file(Path::new("a.txt")).expect("a status");
    assert_eq!(status, git2::Status::WT_MODIFIED, "the index did not change");
}

// GRD-FR-TMFL: a change that is staged alone, with the working file as the
// index holds it, at a path the revert changes refuses the revert.
#[test]
fn a_staged_change_at_a_reverted_path_refuses_the_revert() {
    let fx = Fixture::new();
    let worktree = fx.stream("editor").worktree();
    let run = commit_file(&worktree, "a.txt", "1\n");
    access(&worktree).write_text_atomic(worktree.join("a.txt"), "staged\n").expect("written");
    let repo = git2::Repository::open(&worktree).expect("the stream's repository");
    let mut index = repo.index().expect("the index");
    index.add_path(Path::new("a.txt")).expect("staged");
    index.write().expect("written");
    assert_eq!(repo.status_file(Path::new("a.txt")).unwrap(), git2::Status::INDEX_MODIFIED);

    let refused = crate::graduation::revert_run_commits(&worktree, std::slice::from_ref(&run));

    assert_eq!(refused, Err(ERR_REVERT_WORKTREE_DIRTY.to_string()));
    assert_eq!(head_of(&worktree), run);
    assert_eq!(read(&worktree, "a.txt").as_deref(), Some("staged\n"));
    let status = repo.status_file(Path::new("a.txt")).expect("a status");
    assert_eq!(status, git2::Status::INDEX_MODIFIED, "the staged change stays staged");
}

/// A commit on the stream's branch that removes `path`, a file or a folder.
fn commit_removal(worktree: &Path, path: &str) -> String {
    access(worktree).delete_path(worktree.join(path), true).expect("removed");
    let repo = git2::Repository::open(worktree).expect("the stream's repository");
    let mut index = repo.index().expect("the index");
    index.remove_all([path].iter(), None).expect("unstaged");
    index.write().expect("written");
    let tree = repo.find_tree(index.write_tree().expect("a tree")).expect("a tree");
    let signature = repo.signature().expect("a signature");
    let head = repo.head().and_then(|head| head.peel_to_commit()).expect("the head");
    repo.commit(Some("HEAD"), &signature, &signature, path, &tree, &[&head])
        .expect("committed")
        .to_string()
}

// GRD-FR-TMFL: an untracked file at a path that the revert writes back, here a
// file the run removed, refuses the revert, and the file stays.
#[test]
fn an_untracked_file_where_the_revert_writes_refuses_the_revert() {
    let fx = Fixture::new();
    let worktree = fx.stream("editor").worktree();
    commit_file(&worktree, "a.txt", "before\n");
    let run = commit_removal(&worktree, "a.txt");
    access(&worktree).write_text_atomic(worktree.join("a.txt"), "mine\n").expect("written");

    let refused = crate::graduation::revert_run_commits(&worktree, std::slice::from_ref(&run));

    assert_eq!(refused, Err(ERR_REVERT_WORKTREE_DIRTY.to_string()));
    assert_eq!(head_of(&worktree), run);
    assert_eq!(read(&worktree, "a.txt").as_deref(), Some("mine\n"));
}

// GRD-FR-TMFL: an untracked file in place of a folder that the revert writes
// into refuses the revert, and the file stays.
#[test]
fn an_untracked_file_in_place_of_a_reverted_folder_refuses_the_revert() {
    let fx = Fixture::new();
    let worktree = fx.stream("editor").worktree();
    commit_file(&worktree, "dir/b.txt", "before\n");
    let run = commit_removal(&worktree, "dir");
    access(&worktree).write_text_atomic(worktree.join("dir"), "a file\n").expect("written");

    let refused = crate::graduation::revert_run_commits(&worktree, std::slice::from_ref(&run));

    assert_eq!(refused, Err(ERR_REVERT_WORKTREE_DIRTY.to_string()));
    assert_eq!(head_of(&worktree), run);
    assert_eq!(read(&worktree, "dir").as_deref(), Some("a file\n"));
}

// GRD-FR-TMFL: the scratch folder of a plan update is not uncommitted work, so
// it does not refuse the revert, and the revert leaves it in place.
#[test]
fn the_scratch_folder_does_not_refuse_the_revert() {
    let fx = Fixture::new();
    let worktree = fx.stream("editor").worktree();
    let run = commit_file(&worktree, "a.txt", "1\n");
    let plan = worktree.join(".synthesis-plan").join("plan.md");
    access(&worktree).write_text_atomic(&plan, "plan\n").expect("written");

    crate::graduation::revert_run_commits(&worktree, &[run]).expect("reverted");

    assert_eq!(read(&worktree, "a.txt"), None);
    assert_eq!(access(&worktree).read_text(&plan).ok().as_deref(), Some("plan\n"));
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

// GRD-FR-BLCR, GRD-FR-TXNE: a revert after an author commit that does not
// conflict lands on top of that commit. The newest run commit is reverted
// first, each revert commit is titled `Revert <short id>`, the author's file
// stays, and the run's files are gone.
#[test]
fn a_revert_lands_on_top_of_a_later_author_commit() {
    let fx = Fixture::new();
    let worktree = fx.stream("editor").worktree();
    let first = commit_file(&worktree, "a.txt", "1\n");
    let second = commit_file(&worktree, "b.txt", "2\n");
    let author = commit_file(&worktree, "author.txt", "mine\n");

    let reverted =
        crate::graduation::revert_run_commits(&worktree, &[first.clone(), second.clone()]);

    assert_eq!(reverted, Ok(2));
    let repo = git2::Repository::open(&worktree).expect("the stream's repository");
    let head = repo.head().and_then(|head| head.peel_to_commit()).expect("the head");
    let before = head.parent(0).expect("the first revert");
    assert_eq!(before.parent(0).expect("the author commit").id().to_string(), author);
    assert_eq!(before.message().ok(), Some(format!("Revert {}", &second[..12]).as_str()));
    assert_eq!(head.message().ok(), Some(format!("Revert {}", &first[..12]).as_str()));
    assert_eq!(read(&worktree, "author.txt").as_deref(), Some("mine\n"));
    assert_eq!(read(&worktree, "a.txt"), None);
    assert_eq!(read(&worktree, "b.txt"), None);
    assert_eq!(repo.state(), git2::RepositoryState::Clean);
    assert!(repo.statuses(None).expect("statuses").is_empty());
}

/// GTC-FR-19: the index lock is free, and its file is gone.
fn assert_index_free(worktree: &Path) {
    let repo = git2::Repository::open(worktree).expect("the stream's repository");
    let git_dir = crate::fs::FsAccess::builder()
        .allow_root(repo.path().to_path_buf())
        .build()
        .expect("the git directory");
    assert!(!git_dir.exists(repo.path().join("synthesis-index.lock")), "the lock file is gone");
    let held = crate::git::index_lock::IndexLock::try_acquire(&repo).expect("the lock");
    assert!(held.is_some(), "the index is free");
}

// GRD-FR-TMFL: the revert releases the index hold after every outcome: a
// refusal for uncommitted work, a revision that is not valid, a conflict, and
// a clean revert.
#[test]
fn every_outcome_releases_the_index() {
    let fx = Fixture::new();
    let worktree = fx.stream("editor").worktree();
    let run = commit_file(&worktree, "a.txt", "1\n");
    let later = commit_file(&worktree, "b.txt", "2\n");

    access(&worktree).write_text_atomic(worktree.join("b.txt"), "edit\n").expect("written");
    let dirty = crate::graduation::revert_run_commits(&worktree, std::slice::from_ref(&later));
    assert_eq!(dirty, Err(ERR_REVERT_WORKTREE_DIRTY.to_string()));
    assert_index_free(&worktree);
    commit_file(&worktree, "b.txt", "edit\n");

    let invalid = crate::graduation::revert_run_commits(&worktree, &["not a revision".into()]);
    assert!(invalid.is_err());
    assert_index_free(&worktree);

    let conflict = crate::graduation::revert_run_commits(&worktree, std::slice::from_ref(&later));
    assert_eq!(conflict, Err(format!("{ERR_REVERT_CONFLICT}: {}", &later[..12])));
    assert_index_free(&worktree);

    crate::graduation::revert_run_commits(&worktree, &[run]).expect("reverted");
    assert_index_free(&worktree);
}

// GRD-FR-TXNE: a file the failed move created, which the original head does
// not hold, is taken out of the tree and the index again, so the worktree is
// as it was.
#[test]
fn the_put_back_removes_a_file_the_move_created() {
    let fx = Fixture::new();
    let worktree = fx.stream("editor").worktree();
    commit_file(&worktree, "a.txt", "before\n");
    let repo = git2::Repository::open(&worktree).expect("the stream's repository");
    let original = repo.head().and_then(|head| head.peel_to_commit()).expect("the head");
    // What a move that stopped part of the way leaves: a new file, staged.
    access(&worktree).write_text_atomic(worktree.join("new.txt"), "moved\n").expect("written");
    let mut index = repo.index().expect("the index");
    index.add_path(Path::new("new.txt")).expect("staged");
    index.write().expect("written");

    crate::graduation::commit::restore_paths(&repo, &original, &["new.txt".into()])
        .expect("put back");

    assert_eq!(read(&worktree, "new.txt"), None, "the created file is gone");
    let statuses = repo.statuses(None).expect("statuses");
    assert!(statuses.is_empty(), "the tree and the index are as the original head");
}

// GRD-FR-TXNE: the put-back reads each path as a path, not as a pattern, so a
// written file named like a pattern does not reach the author's other files.
#[test]
fn the_put_back_reads_a_path_with_pattern_characters_as_a_path() {
    let fx = Fixture::new();
    let worktree = fx.stream("editor").worktree();
    commit_file(&worktree, "a1.txt", "before\n");
    commit_file(&worktree, "a[1].txt", "before\n");
    let repo = git2::Repository::open(&worktree).expect("the stream's repository");
    let original = repo.head().and_then(|head| head.peel_to_commit()).expect("the head");
    access(&worktree).write_text_atomic(worktree.join("a[1].txt"), "moved\n").expect("written");
    access(&worktree).write_text_atomic(worktree.join("a1.txt"), "author\n").expect("written");

    crate::graduation::commit::restore_paths(&repo, &original, &["a[1].txt".into()])
        .expect("put back");

    assert_eq!(read(&worktree, "a[1].txt").as_deref(), Some("before\n"));
    assert_eq!(read(&worktree, "a1.txt").as_deref(), Some("author\n"), "the author's file is kept");
}

// GRD-FR-TMFL: an ignored file where the revert writes a file back is work at
// that path, so the revert refuses `revert_worktree_dirty` and keeps it.
#[test]
fn an_ignored_file_where_the_revert_writes_refuses_and_is_kept() {
    let fx = Fixture::new();
    let worktree = fx.stream("editor").worktree();
    commit_file(&worktree, "local.cfg", "tracked\n");
    let repo = git2::Repository::open(&worktree).expect("the stream's repository");
    let mut index = repo.index().expect("the index");
    index.remove_path(Path::new("local.cfg")).expect("removed from the index");
    index.write().expect("written");
    let tree = repo.find_tree(index.write_tree().expect("a tree")).expect("a tree");
    let signature = repo.signature().expect("a signature");
    let head = repo.head().and_then(|head| head.peel_to_commit()).expect("the head");
    let run = repo
        .commit(Some("HEAD"), &signature, &signature, "run removes local.cfg", &tree, &[&head])
        .expect("committed")
        .to_string();
    let exclude = repo.commondir().join("info").join("exclude");
    crate::fs::FsAccess::builder()
        .allow_root(repo.commondir().to_path_buf())
        .build()
        .expect("the Git folder")
        .write_text_atomic(&exclude, "local.cfg\n")
        .expect("the exclude file is written");
    access(&worktree).write_text_atomic(worktree.join("local.cfg"), "author\n").expect("written");
    let repo = git2::Repository::open(&worktree).expect("read again, with the new exclude");
    assert!(
        repo.status_file(Path::new("local.cfg")).expect("a status").is_ignored(),
        "the file is ignored, not only untracked"
    );
    let before = head_of(&worktree);

    let refused = crate::graduation::revert_run_commits(&worktree, &[run]);

    assert_eq!(refused, Err(crate::graduation::ERR_REVERT_WORKTREE_DIRTY.to_string()));
    assert_eq!(read(&worktree, "local.cfg").as_deref(), Some("author\n"));
    assert_eq!(head_of(&worktree), before);
}
