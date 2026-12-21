//! The tests of the merge of a task branch that holds commits in a git
//! submodule (`GSM-git-submodules.md` GSM-FR-CVLN, GSM-FR-ANVO, GSM-FR-PQHS),
//! on real repositories.

use std::path::PathBuf;

use git2::{Oid, Repository};

use super::super::merge;
use super::{merge_member_in, plan_in, MemberPointer};
use crate::changes::repo_set::tests::fixture::{commit_all, write, Superproject};

/// A superproject with the submodule `lib`, and the task branch `task` in a
/// worktree whose own checkout of `lib` holds one new commit that the task
/// branch records.
struct Task {
    sp: Superproject,
    worktree: PathBuf,
    /// The commit of `lib` that the task branch records.
    target: Oid,
}

fn identity(repo: &Repository) {
    let mut config = repo.config().unwrap();
    config.set_str("user.name", "Test").unwrap();
    config.set_str("user.email", "test@example.com").unwrap();
}

fn task() -> Task {
    let sp = Superproject::new(&[("a.txt", "a")]);
    sp.add_submodule("", "lib", &[("x.txt", "x")]);
    let main = sp.main();
    let head = main.head().unwrap().peel_to_commit().unwrap();
    let branch = main.branch("task", &head, false).unwrap();
    let worktree = sp.tmp.path().join("task-wt");
    let mut opts = git2::WorktreeAddOptions::new();
    opts.reference(Some(branch.get()));
    main.worktree("task-wt", &worktree, Some(&opts)).unwrap();
    let wt = Repository::open(&worktree).unwrap();
    identity(&wt);
    // The worktree has no checkout of `lib`, so the test clones it there.
    let url = sp.sub("lib").find_remote("origin").unwrap().url().unwrap().to_string();
    let _ = std::fs::remove_dir_all(worktree.join("lib"));
    let lib = Repository::clone(&url, worktree.join("lib")).unwrap();
    identity(&lib);
    write(&lib, "y.txt", "y");
    let target = commit_all(&lib, "task work in lib");
    commit_all(&wt, "record lib");
    Task { sp, worktree, target }
}

fn tip(repo: &Repository, branch: &str) -> Oid {
    repo.find_branch(branch, git2::BranchType::Local).unwrap().get().peel_to_commit().unwrap().id()
}

// GSM-FR-CVLN, GSM-FR-ANVO, FOR-FR-CIIC: the plan names the member whose
// commits the task branch holds, with its branch and its count of files, and
// the main repository last. It writes nothing.
#[test]
fn the_plan_names_each_member_and_the_main_repository_last() {
    let t = task();
    let main = t.sp.main();
    let base_lib = tip(&t.sp.sub("lib"), "main");
    let writes = plan_in(&main, "main", "task", &t.worktree).unwrap();
    let names: Vec<&str> = writes.iter().map(|w| w.repository.as_str()).collect();
    assert_eq!(names, ["lib", ""]);
    assert_eq!(writes[0].parent.as_deref(), Some(""));
    assert_eq!(writes[0].branch, "main");
    assert_eq!(writes[0].files, Some(1));
    assert_eq!(writes[0].target, t.target.to_string());
    assert!(writes[0].merged.is_none() && writes[1].merged.is_none());
    assert_eq!(writes[1].branch, "main");
    assert_eq!(tip(&t.sp.sub("lib"), "main"), base_lib, "a plan writes nothing");
}

// GSM-FR-ANVO: the member merges first, from the commits of the task branch's
// checkout. The main merge then records the commit that the member merge gave,
// and the base checkout with the moved member is not refused as dirty.
#[test]
fn a_member_merges_first_and_the_main_merge_records_it() {
    let t = task();
    let main = t.sp.main();
    let writes = plan_in(&main, "main", "task", &t.worktree).unwrap();
    let commit = merge_member_in(&t.sp.root(), &t.worktree, "task", &writes[0], &[]).unwrap();
    assert_eq!(commit, t.target.to_string(), "a fast-forward");
    assert_eq!(tip(&t.sp.sub("lib"), "main"), t.target);
    assert!(t.sp.root().join("lib/y.txt").exists());
    assert!(t.sp.sub("lib").find_reference("refs/synthesis/factory-merge").is_err());

    assert!(merge::refuse_dirty(&t.worktree, Some(&t.sp.root())).is_err());
    merge::refuse_dirty_except(&t.worktree, Some(&t.sp.root()), &["lib".to_string()]).unwrap();
    let pointer = Oid::from_str(&commit).unwrap();
    let mut prepared = merge::prepare_with_pointers(
        &main,
        tip(&main, "main"),
        tip(&main, "task"),
        &[("lib".to_string(), pointer)],
    )
    .unwrap();
    assert!(prepared.conflicted_paths.is_empty());
    let tree = main.find_tree(prepared.index.write_tree_to(&main).unwrap()).unwrap();
    assert_eq!(tree.get_path(std::path::Path::new("lib")).unwrap().id(), pointer);
}

// GSM-FR-PQHS: a member that merged stays merged, and a new plan finds it
// merged, so a new merge writes only the rest.
#[test]
fn a_new_plan_finds_a_merged_member_merged() {
    let t = task();
    let main = t.sp.main();
    let writes = plan_in(&main, "main", "task", &t.worktree).unwrap();
    merge_member_in(&t.sp.root(), &t.worktree, "task", &writes[0], &[]).unwrap();
    let again = plan_in(&main, "main", "task", &t.worktree).unwrap();
    assert_eq!(again[0].merged, Some(t.target.to_string()));
    assert!(again[1].merged.is_none(), "the main repository is not merged yet");
    let same = merge_member_in(&t.sp.root(), &t.worktree, "task", &again[0], &[]).unwrap();
    assert_eq!(same, t.target.to_string(), "a merged member writes nothing");
}

// GSM-FR-ANVO: where the member's branch moved since the task started, the
// member merge makes a merge commit, and the main merge records that commit.
#[test]
fn a_moved_member_branch_gets_a_merge_commit() {
    let t = task();
    let base_lib = t.sp.sub("lib");
    write(&base_lib, "z.txt", "z");
    let moved = commit_all(&base_lib, "work on main");
    commit_all(&t.sp.main(), "record moved lib");
    let main = t.sp.main();
    let writes = plan_in(&main, "main", "task", &t.worktree).unwrap();
    let commit = merge_member_in(&t.sp.root(), &t.worktree, "task", &writes[0], &[]).unwrap();
    let merged = base_lib.find_commit(Oid::from_str(&commit).unwrap()).unwrap();
    let parents: Vec<Oid> = merged.parent_ids().collect();
    assert_eq!(parents, [moved, t.target]);
    assert!(t.sp.root().join("lib/y.txt").exists() && t.sp.root().join("lib/z.txt").exists());
    // Both sides moved the pointer; the pointer of the member merge settles it.
    let pointer = merged.id();
    let mut prepared = merge::prepare_with_pointers(
        &main,
        tip(&main, "main"),
        tip(&main, "task"),
        &[("lib".to_string(), pointer)],
    )
    .unwrap();
    assert!(prepared.conflicted_paths.is_empty());
    let tree = main.find_tree(prepared.index.write_tree_to(&main).unwrap()).unwrap();
    assert_eq!(tree.get_path(std::path::Path::new("lib")).unwrap().id(), pointer);
}

// GSM-FR-ANVO: a member records the commit of a deeper member that merged
// first, given as a pointer whose parent is the member.
#[test]
fn a_pointer_of_a_deeper_member_is_recorded_by_its_parent() {
    let t = task();
    let main = t.sp.main();
    let writes = plan_in(&main, "main", "task", &t.worktree).unwrap();
    let inner = t.target; // any commit object that the member holds after the carry
    let pointers = [MemberPointer {
        repository: "lib/inner".into(),
        parent: "lib".into(),
        commit: inner.to_string(),
    }];
    let commit = merge_member_in(&t.sp.root(), &t.worktree, "task", &writes[0], &pointers).unwrap();
    let lib = t.sp.sub("lib");
    let tree = lib.find_commit(Oid::from_str(&commit).unwrap()).unwrap().tree().unwrap();
    let entry = tree.get_path(std::path::Path::new("inner")).unwrap();
    assert_eq!(entry.id(), inner);
    assert_eq!(entry.filemode(), 0o160000);
}
