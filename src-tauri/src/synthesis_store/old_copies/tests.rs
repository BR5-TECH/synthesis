//! The old copies that the code branch tracks, and the branch that removes them.

use super::*;
use crate::synthesis_store::migration::tests::{legacy_world, remove_identity, tracked};
use crate::synthesis_store::mount::tests::{open, Opened};
use crate::synthesis_store::repo::{open_store, LOCAL_IGNORE, MARKER_FILE};
use crate::synthesis_store::status::MigrationPhase;
use crate::synthesis_store::tests::{add_bare_remote, commit_everything, World};

const PROMPT: &str = ".synthesis/drafts/Core/1a0773af064-0000-5406e765/files/Prompt.md";

fn mounted(world: &World) -> Opened {
    let opened = open(world);
    opened.mount(world);
    opened.stop();
    opened
}

fn old_copies(opened: &Opened) -> Option<OldCopies> {
    opened.status().migration.old_copies
}

fn head_name(repo: &Repository) -> String {
    repo.head().unwrap().shorthand().unwrap().to_string()
}

/// Every path under `prefix` that a local branch tracks, read without the code
/// under test.
fn branch_paths(repo: &Repository, branch: &str, prefix: &str) -> Vec<String> {
    let tree = repo.find_branch(branch, BranchType::Local).unwrap().get().peel_to_tree().unwrap();
    let mut index = git2::Index::new().unwrap();
    index.read_tree(&tree).unwrap();
    let paths = index.iter().map(|entry| String::from_utf8(entry.path).unwrap());
    paths.filter(|path| path.starts_with(prefix)).collect()
}

/// Commit one change to `synthesis` through the object store alone. It uses no
/// index file, so the background thread of the store cannot meet it.
fn change_store(repo: &Repository, path: &str, content: Option<&str>) {
    let tip = repo.find_commit(repo::local_tip(repo).unwrap()).unwrap();
    let mut index = git2::Index::new().unwrap();
    index.read_tree(&tip.tree().unwrap()).unwrap();
    match content {
        Some(text) => {
            let mut entry = index.iter().next().unwrap();
            entry.id = repo.blob(text.as_bytes()).unwrap();
            entry.path = path.as_bytes().to_vec();
            index.add(&entry).unwrap();
        }
        None => index.remove_path(Path::new(path)).unwrap(),
    }
    let tree = repo.find_tree(index.write_tree_to(repo).unwrap()).unwrap();
    let author = repo.signature().unwrap();
    repo.commit(Some("refs/heads/synthesis"), &author, &author, "change", &tree, &[&tip]).unwrap();
}

/// The old copies of [`legacy_world`].
const OLD: [&str; 8] = [
    ".synthesis/.gitignore",
    ".synthesis/agents/a.toml",
    ".synthesis/drafts/.gitignore",
    ".synthesis/drafts/Core/1a0773af064-0000-5406e765/draft.toml",
    ".synthesis/drafts/Core/1a0773af064-0000-5406e765/files/Prompt.md",
    ".synthesis/library.toml",
    ".synthesis/notes/n.md",
    ".synthesis/project.toml",
];

const ONLY_COPY: &str = ".synthesis/drafts/Core/1a202e764bb-0000-f7386e1a/draft.toml";
const PROOF: &str = ".synthesis/proofs/run/proof.md";

fn branch_exists(repo: &Repository, name: &str) -> bool {
    repo.find_branch(name, BranchType::Local).is_ok()
}

fn is_clean(repo: &Repository) -> bool {
    let mut options = git2::StatusOptions::new();
    options.include_untracked(true).recurse_untracked_dirs(true).include_ignored(false);
    repo.statuses(Some(&mut options)).unwrap().is_empty()
}

/// Put the author's branch and checkout at the tip of `branch`, as a merge of
/// its pull request and a pull do.
fn fast_forward_to(world: &World, branch: &str) {
    let repo = world.repo();
    let tip = repo.find_branch(branch, BranchType::Local).unwrap().get().peel_to_commit().unwrap();
    repo.reset(tip.as_object(), git2::ResetType::Hard, None).unwrap();
}

// SBM-FR-PVQN, SBM-FR-HAUC: the status names the branch and the count after a
// migration, and the checkout stays clean.
#[test]
fn a_migrated_project_reports_the_old_copies_of_its_branch() {
    let world = legacy_world();
    let opened = mounted(&world);

    let found = old_copies(&opened).expect("old copies");
    assert_eq!(found.count as usize, OLD.len());
    assert_eq!(found.base, head_name(&world.repo()));
    assert_eq!(found.branch, None);
    assert_eq!(opened.status().migration.state, MigrationPhase::Done);
    assert!(is_clean(&world.repo()));
}

// SBM-FR-TJXE, SBM-FR-ZNWA: the branch deletes the old copies and nothing else.
// HEAD, the index and the checkout do not change, and a second call makes no
// second branch.
#[test]
fn the_removal_branch_deletes_only_the_old_copies_and_moves_nothing_else() {
    let world = legacy_world();
    let opened = mounted(&world);
    let repo = world.repo();
    let before = repo.head().unwrap().peel_to_commit().unwrap();
    let removed = old_copies(&opened).unwrap().count as usize;

    remove(opened.app.handle()).expect("removal branch");

    assert_eq!(old_copies(&opened).unwrap().branch.as_deref(), Some(REMOVAL_BRANCH));
    assert_eq!(repo.head().unwrap().peel_to_commit().unwrap().id(), before.id());
    assert!(is_clean(&world.repo()));
    let made = repo.find_branch(REMOVAL_BRANCH, BranchType::Local).unwrap();
    let commit = made.get().peel_to_commit().unwrap();
    assert_eq!(commit.parent_count(), 1);
    assert_eq!(commit.parent(0).unwrap().id(), before.id());
    let diff = repo
        .diff_tree_to_tree(Some(&before.tree().unwrap()), Some(&commit.tree().unwrap()), None)
        .unwrap();
    assert_eq!(diff.deltas().len(), removed);
    assert!(diff.deltas().all(|delta| delta.status() == git2::Delta::Deleted));
    assert_eq!(branch_paths(&repo, REMOVAL_BRANCH, ".synthesis/"), [PROOF]);

    remove(opened.app.handle()).expect("second call");
    let again = repo.find_branch(REMOVAL_BRANCH, BranchType::Local).unwrap();
    assert_eq!(again.get().target(), Some(commit.id()));
    assert!(!branch_exists(&repo, &format!("{REMOVAL_BRANCH}-2")));
}

// SBM-FR-HAUC, SBS-FR-QEZD: when the removal reaches the branch, the report ends
// and the local files are settled.
#[test]
fn the_report_ends_when_the_branch_holds_the_removal() {
    let world = legacy_world();
    let opened = mounted(&world);
    assert!(!world.repo_path.join(MARKER_FILE).exists());
    remove(opened.app.handle()).unwrap();
    fast_forward_to(&world, REMOVAL_BRANCH);

    refresh(opened.app.handle());

    assert_eq!(old_copies(&opened), None);
    let ignore = std::fs::read_to_string(world.repo_path.join(".synthesis/.gitignore")).unwrap();
    assert_eq!(ignore, LOCAL_IGNORE);
    assert!(world.repo_path.join(MARKER_FILE).exists());
    assert!(is_clean(&world.repo()));
    // A call with nothing to remove makes no branch.
    let repo = world.repo();
    repo.find_branch(REMOVAL_BRANCH, BranchType::Local).unwrap().delete().unwrap();
    remove(opened.app.handle()).unwrap();
    assert!(!branch_exists(&repo, REMOVAL_BRANCH));
}

// SBM-FR-PVQN: the remote default branch is the base. A feature branch that is
// older than the removal reports nothing.
#[test]
fn the_remote_default_branch_is_the_base_and_not_the_checked_out_branch() {
    let world = legacy_world();
    let repo = world.repo();
    let default = head_name(&repo);
    add_bare_remote(&repo, world.dir.path());
    let head = repo.head().unwrap().peel_to_commit().unwrap();
    let tracking = format!("refs/remotes/origin/{default}");
    repo.reference(&tracking, head.id(), true, "test").unwrap();
    repo.branch("feature", &head, false).unwrap();
    repo.set_head("refs/heads/feature").unwrap();
    world.write("src/feature.rs", "\n");
    commit_everything(&repo, "feature work");
    let opened = mounted(&world);
    assert_eq!(old_copies(&opened).unwrap().base, format!("origin/{default}"));

    remove(opened.app.handle()).unwrap();

    let made = repo.find_branch(REMOVAL_BRANCH, BranchType::Local).unwrap();
    let commit = made.get().peel_to_commit().unwrap();
    assert_eq!(commit.parent(0).unwrap().id(), head.id(), "the feature work is not in it");

    // The pull request merged and a fetch moved the tracking ref.
    repo.reference(&tracking, commit.id(), true, "test").unwrap();
    refresh(opened.app.handle());
    assert_eq!(old_copies(&opened), None);
    assert!(tracked(&repo, ".synthesis/").contains(&PROMPT.to_string()));
}

// SBM-FR-ROLB: a draft that `synthesis` never held stays on the branch, and so
// does one with content that it never held. A draft that it held and then
// deleted is an old copy.
#[test]
fn work_that_the_store_never_held_is_kept_and_a_deleted_draft_is_not() {
    let world = legacy_world();
    let opened = mounted(&world);
    change_store(&world.repo(), PROMPT, None);
    world.write(ONLY_COPY, "id = 'only'\n");
    world.write(".synthesis/notes/n.md", "edited on the branch later\n");
    world.commit_all("work of a colleague");

    refresh(opened.app.handle());
    assert_eq!(old_copies(&opened).unwrap().count as usize, OLD.len() - 1);
    remove(opened.app.handle()).unwrap();

    let left = branch_paths(&world.repo(), REMOVAL_BRANCH, ".synthesis/");
    assert_eq!(left, [ONLY_COPY, ".synthesis/notes/n.md", PROOF]);
    assert_eq!(old_copies(&opened).unwrap().branch.as_deref(), Some(REMOVAL_BRANCH));
}

// SBM-FR-HAUC, SBM-FR-ROLB: a kept draft that reaches `synthesis` later becomes
// an old copy, although the base did not move.
#[test]
fn a_kept_draft_that_reaches_the_store_later_becomes_an_old_copy() {
    let world = legacy_world();
    let opened = mounted(&world);
    world.write(ONLY_COPY, "id = 'only'\n");
    world.commit_all("a draft of a colleague");
    refresh(opened.app.handle());
    assert_eq!(old_copies(&opened).unwrap().count as usize, OLD.len());

    change_store(&world.repo(), ONLY_COPY, Some("id = 'only'\n"));
    change_store(&world.repo(), ONLY_COPY, Some("id = 'edited'\n"));
    refresh(opened.app.handle());

    assert_eq!(old_copies(&opened).unwrap().count as usize, OLD.len() + 1);
}

// SBM-FR-ROLB: the Git files that the application writes are old copies, also
// when the store holds none of them.
#[test]
fn the_git_files_are_old_copies_whatever_the_store_holds() {
    let world = World::new();
    for file in [".gitignore", "drafts/.gitignore", "drafts/.gitattributes"] {
        world.write(&format!(".synthesis/{file}"), "x\n");
    }
    world.commit_all("git files");
    let repo = world.repo();
    repo::create_orphan_branch(&repo).unwrap();

    let found = report(&repo, Path::new(""), &mut None).unwrap().expect("old copies");

    assert_eq!(found.count, 3);
}

// SBM-FR-ZNWA: a removal branch that is older than the copies cannot remove
// them, so it is not ready and a new one is made.
#[test]
fn a_merged_removal_branch_is_not_ready_for_copies_that_came_later() {
    let world = legacy_world();
    let opened = mounted(&world);
    remove(opened.app.handle()).unwrap();
    fast_forward_to(&world, REMOVAL_BRANCH);
    refresh(opened.app.handle());
    let late = ".synthesis/notes/late.md";
    change_store(&world.repo(), late, Some("late\n"));
    world.write(late, "late\n");
    let repo = world.repo();
    let mut index = repo.index().unwrap();
    index.add_all([late], git2::IndexAddOption::FORCE, None).unwrap();
    index.write().unwrap();
    world.commit_all("an older application writes a note");

    refresh(opened.app.handle());
    let found = old_copies(&opened).unwrap();
    assert_eq!((found.count, found.branch), (1, None));
    remove(opened.app.handle()).unwrap();

    let second = format!("{REMOVAL_BRANCH}-2");
    assert_eq!(old_copies(&opened).unwrap().branch.as_ref(), Some(&second));
    assert_eq!(branch_paths(&repo, &second, ".synthesis/"), [PROOF]);
}

// SBM-FR-ZNWA: more work on the base does not make a removal branch stale.
#[test]
fn a_removal_branch_stays_ready_while_the_base_gets_other_work() {
    let world = legacy_world();
    let opened = mounted(&world);
    remove(opened.app.handle()).unwrap();
    world.write("src/other.rs", "\n");
    world.commit_all("other work");

    remove(opened.app.handle()).unwrap();

    assert_eq!(old_copies(&opened).unwrap().branch.as_deref(), Some(REMOVAL_BRANCH));
    assert!(!branch_exists(&world.repo(), &format!("{REMOVAL_BRANCH}-2")));
}

// SBM-FR-TJXE: staged, unstaged and untracked work stays, and nothing is pushed.
#[test]
fn the_removal_leaves_work_in_progress_and_the_remote_alone() {
    let world = legacy_world();
    let repo = world.repo();
    let bare = Repository::open(add_bare_remote(&repo, world.dir.path())).unwrap();
    let opened = mounted(&world);
    world.write("src/staged.rs", "staged\n");
    let mut index = repo.index().unwrap();
    index.add_path(Path::new("src/staged.rs")).unwrap();
    index.write().unwrap();
    world.write("src/main.rs", "changed\n");
    world.write("src/untracked.rs", "untracked\n");
    let state = || {
        let repo = world.repo();
        let mut options = git2::StatusOptions::new();
        options.include_untracked(true).recurse_untracked_dirs(true);
        let statuses = repo.statuses(Some(&mut options)).unwrap();
        statuses
            .iter()
            .map(|entry| (entry.path().unwrap().to_string(), entry.status()))
            .collect::<Vec<_>>()
    };
    let before = state();
    assert_eq!(before.len(), 3);

    remove(opened.app.handle()).unwrap();

    assert_eq!(state(), before);
    assert_eq!(std::fs::read(world.repo_path.join("src/main.rs")).unwrap(), b"changed\n");
    assert!(branch_exists(&repo, REMOVAL_BRANCH));
    assert!(!branch_exists(&bare, REMOVAL_BRANCH));
}

// SBM-FR-TJXE: with no author name the operation fails with a code and makes
// nothing.
#[test]
fn a_missing_git_identity_makes_no_removal_branch() {
    let world = legacy_world();
    let opened = mounted(&world);
    let before = opened.status().migration;
    remove_identity(&world);

    assert_eq!(remove(opened.app.handle()), Err("no_identity".to_string()));

    assert!(!branch_exists(&world.repo(), REMOVAL_BRANCH));
    assert_eq!(opened.status().migration, before);
}

// SBM-FR-PVQN: the published HEAD of the remote names the base. A remote with no
// tracking ref leaves the checked out branch as the base.
#[test]
fn the_published_head_of_the_remote_names_the_base() {
    let world = legacy_world();
    let repo = world.repo();
    add_bare_remote(&repo, world.dir.path());
    assert_eq!(base_of(&repo).unwrap().name, head_name(&repo));
    let head = repo.head().unwrap().peel_to_commit().unwrap();
    repo.reference("refs/remotes/origin/develop", head.id(), true, "test").unwrap();
    repo.reference_symbolic(
        "refs/remotes/origin/HEAD",
        "refs/remotes/origin/develop",
        true,
        "test",
    )
    .unwrap();

    assert_eq!(base_of(&repo).unwrap().name, "origin/develop");
}

// SBM-FR-HAUC: the notice of the project watcher starts the new count.
#[test]
fn a_notice_of_a_moved_ref_ends_the_report() {
    let world = legacy_world();
    let opened = mounted(&world);
    remove(opened.app.handle()).unwrap();
    fast_forward_to(&world, REMOVAL_BRANCH);
    assert!(old_copies(&opened).is_some());

    note_refs_changed(opened.app.handle());

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while old_copies(&opened).is_some() {
        assert!(std::time::Instant::now() < deadline, "the notice changed no status");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

// SBM-FR-PVQN: a store that is not mounted any more has no old copies to report.
#[test]
fn a_blocked_mount_clears_the_report() {
    let world = legacy_world();
    let opened = mounted(&world);
    assert!(old_copies(&opened).is_some());
    let journal = crate::synthesis_store::journal_path_in(&world.base, &world.repo_path);
    std::fs::write(journal, "step = \"create_branch\"\n").unwrap();
    let repo = world.repo();
    repo.set_head_detached(repo.head().unwrap().target().unwrap()).unwrap();

    opened.mount(&world);

    assert_eq!(opened.status().migration.state, MigrationPhase::Blocked);
    assert_eq!(old_copies(&opened), None);
}

// SBS-FR-LXOM: a refresh keeps other rules, because a checkout can be writing
// the file. A mount replaces them.
#[test]
fn a_refresh_keeps_other_ignore_rules_and_a_mount_replaces_them() {
    let world = legacy_world();
    let opened = mounted(&world);
    remove(opened.app.handle()).unwrap();
    fast_forward_to(&world, REMOVAL_BRANCH);
    let ignore = world.repo_path.join(".synthesis/.gitignore");
    std::fs::write(&ignore, "/cache/\n").unwrap();

    refresh(opened.app.handle());
    assert_eq!(std::fs::read_to_string(&ignore).unwrap(), "/cache/\n");

    opened.mount(&world);
    opened.stop();
    assert_eq!(std::fs::read_to_string(&ignore).unwrap(), LOCAL_IGNORE);
}

// SBM-FR-ZNWA: a branch of that name that still tracks old copies is not
// touched. The next free name is used.
#[test]
fn a_branch_of_the_same_name_with_old_copies_is_left_alone() {
    let world = legacy_world();
    let repo = world.repo();
    let head = repo.head().unwrap().peel_to_commit().unwrap();
    repo.branch(REMOVAL_BRANCH, &head, false).unwrap();
    let opened = mounted(&world);
    assert_eq!(old_copies(&opened).unwrap().branch, None);

    remove(opened.app.handle()).unwrap();

    let second = format!("{REMOVAL_BRANCH}-2");
    assert_eq!(old_copies(&opened).unwrap().branch, Some(second));
    let first = repo.find_branch(REMOVAL_BRANCH, BranchType::Local).unwrap();
    assert_eq!(first.get().target(), Some(head.id()));
}

// SBM-FR-YSAD: a co-located project counts and removes its own folder alone.
#[test]
fn a_co_located_project_removes_the_copies_of_its_own_folder() {
    let world = World::new();
    for project in ["apps/one", "apps/two"] {
        world.write(&format!("{project}/.synthesis/project.toml"), "name = 'x'\n");
    }
    world.commit_all("two projects");
    let repo = world.repo();
    repo::create_orphan_branch(&repo).unwrap();
    repo::ensure_worktree(world.content.access(), &repo, &world.store_dir()).unwrap();
    let stored = world.store_dir().join("apps/one/.synthesis");
    std::fs::create_dir_all(&stored).unwrap();
    std::fs::write(stored.join("project.toml"), "name = 'x'\n").unwrap();
    commit_everything(&open_store(&world.store_dir()).unwrap(), "store");

    assert_eq!(make_removal_branch(&repo, Path::new("apps/one"), &mut None), Ok(1));

    let left = branch_paths(&repo, REMOVAL_BRANCH, "apps/");
    assert_eq!(left, ["apps/two/.synthesis/project.toml"]);
}

// SBM-FR-PVQN: a project with no store has no old copies and refuses the
// removal.
#[test]
fn a_project_with_no_store_makes_no_branch() {
    let world = legacy_world();
    let opened = open(&world);

    refresh(opened.app.handle());

    assert_eq!(old_copies(&opened), None);
    assert_eq!(remove(opened.app.handle()), Err(ERR_NO_STORE.to_string()));
    assert!(!branch_exists(&world.repo(), REMOVAL_BRANCH));
}

// SBM-FR-PVQN, SBM-FR-HAUC: a teammate who adopts the branch has the same old
// copies on the code branch.
#[test]
fn an_adopted_project_reports_the_old_copies_too() {
    let world = legacy_world();
    let first = mounted(&world);
    drop(first);
    let bare = add_bare_remote(&world.repo(), world.dir.path());
    let default = head_name(&world.repo());
    let source = world.repo();
    let mut remote = source.find_remote("origin").unwrap();
    remote
        .push(
            &["refs/heads/synthesis".to_string(), format!("refs/heads/{default}")]
                .map(|name| format!("{name}:{name}")),
            None,
        )
        .unwrap();
    let other = World::new();
    let repo = other.repo();
    repo.remote("origin", bare.to_str().unwrap()).unwrap();
    repo.find_remote("origin").unwrap().fetch(&[&default], None, None).unwrap();
    let tip = repo.find_reference(&format!("refs/remotes/origin/{default}")).unwrap();
    let tip = tip.peel_to_commit().unwrap();
    repo.reset(tip.as_object(), git2::ResetType::Hard, None).unwrap();

    let opened = mounted(&other);

    assert_eq!(opened.status().migration.state, MigrationPhase::Adopted);
    let found = old_copies(&opened).expect("old copies");
    assert_eq!(found.base, format!("origin/{default}"));
    assert!(found.count > 0);
    assert!(is_clean(&other.repo()));
}

// SBY-FR-RCNA: the shape that the window reads.
#[test]
fn the_status_names_the_old_copies_in_camel_case_and_omits_none() {
    let mut status = crate::synthesis_store::SynthesisStatus::default();
    let empty = serde_json::to_value(&status).unwrap();
    assert!(empty["migration"].get("oldCopies").is_none());
    status.migration.old_copies =
        Some(OldCopies { base: "origin/main".into(), count: 3, branch: None });
    let value = serde_json::to_value(&status).unwrap();
    assert_eq!(
        value["migration"]["oldCopies"],
        serde_json::json!({ "base": "origin/main", "count": 3 })
    );
}
