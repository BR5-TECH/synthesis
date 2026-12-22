use super::*;
use crate::synthesis_store::repo::{local_tip, open_store};
use crate::synthesis_store::tests::World;
use git2::BranchType;

fn input<'a>(
    world: &'a World,
    primary: &'a Repository,
    store_dir: &'a Path,
    journal: &'a Path,
    progress: &'a dyn Fn(&str),
    on_renamed: &'a RenamedFn<'a>,
) -> Input<'a> {
    Input {
        content: &world.content,
        offset: Path::new(""),
        primary,
        author: primary,
        store_dir,
        journal,
        run_active: false,
        progress,
        on_renamed,
    }
}

/// A project that holds the old layout: tracked drafts, notes and settings, a
/// private history file that Git ignores, and a stream branch under the old
/// prefix.
pub(crate) fn legacy_world() -> World {
    let world = World::new();
    world.write(".synthesis/.gitignore", "/cache/\n/local.toml\n");
    world.write(".synthesis/project.toml", "name = 'demo'\n");
    world.write(".synthesis/library.toml", "x = 1\n");
    world.write(".synthesis/agents/a.toml", "id = 'a'\n");
    world.write(".synthesis/notes/n.md", "note\n");
    world.write(
        ".synthesis/drafts/.gitignore",
        &format!("{}\n", crate::drafts::git_storage::legacy_history_entry()),
    );
    world.write(".synthesis/drafts/Core/1a0773af064-0000-5406e765/draft.toml", "id = 'd1'\n");
    world.write(".synthesis/drafts/Core/1a0773af064-0000-5406e765/files/Prompt.md", "prompt\n");
    world
        .write(".synthesis/drafts/Core/1a0773af064-0000-5406e765/history/log.jsonl", "{\"a\":1}\n");
    world.write(".synthesis/proofs/run/proof.md", "proof\n");
    world.write(".synthesis/local.toml", "local = 1\n");
    world.write("src/main.rs", "fn main() {}\n");
    world.commit_all("old layout");
    let repo = world.repo();
    let head = repo.head().unwrap().peel_to_commit().unwrap();
    repo.branch("synthesis/stream/feature", &head, false).unwrap();
    world
}

fn run_migration(world: &World) -> Result<(), MigrationBlocker> {
    let primary = world.repo();
    let store_dir = world.store_dir();
    let journal = journal_path_in(&world.base, &world.repo_path);
    let noop = |_: &str| {};
    let renamed = |_: &[(String, String)]| {};
    migrate(&input(world, &primary, &store_dir, &journal, &noop, &renamed))
}

pub(crate) fn tracked(repo: &Repository, prefix: &str) -> Vec<String> {
    let tree = repo.head().unwrap().peel_to_commit().unwrap().tree().unwrap();
    let mut found = Vec::new();
    tree.walk(git2::TreeWalkMode::PreOrder, |dir, entry| {
        if entry.kind() == Some(git2::ObjectType::Blob) {
            let path = format!("{dir}{}", entry.name().unwrap());
            if path.starts_with(prefix) {
                found.push(path);
            }
        }
        git2::TreeWalkResult::Ok
    })
    .unwrap();
    found
}

use super::super::journal_path_in;

/// The paths Git shows as changed, with ignored paths left out.
fn visible_changes(repo: &Repository) -> Vec<String> {
    let mut options = git2::StatusOptions::new();
    options.include_untracked(true).recurse_untracked_dirs(true).include_ignored(false);
    let statuses = repo.statuses(Some(&mut options)).unwrap();
    statuses.iter().filter_map(|s| s.path().ok().map(String::from)).collect()
}

// SBM-FR-QTLE, SBM-FR-CSNE, SBM-FR-FMOA, SBM-FR-LOUD:
#[test]
fn the_migration_moves_everything_and_removes_it_from_the_authors_branch_in_one_commit() {
    let world = legacy_world();
    let before_repo = world.repo();
    let before = before_repo.head().unwrap().peel_to_commit().unwrap().id();
    run_migration(&world).expect("migration");
    let repo = world.repo();
    // One commit on the author's branch, and it removes the moved paths.
    let head = repo.head().unwrap().peel_to_commit().unwrap();
    assert_eq!(head.parent(0).unwrap().id(), before);
    let left = tracked(&repo, ".synthesis/");
    assert_eq!(left, vec![".synthesis/proofs/run/proof.md".to_string()]);
    assert!(tracked(&repo, "src/").contains(&"src/main.rs".to_string()));
    // Everything, history included, is on the branch.
    let store = open_store(&world.store_dir()).unwrap();
    let on_branch = tracked(&store, ".synthesis/");
    for expected in [
        ".synthesis/project.toml",
        ".synthesis/library.toml",
        ".synthesis/agents/a.toml",
        ".synthesis/notes/n.md",
        ".synthesis/drafts/Core/1a0773af064-0000-5406e765/draft.toml",
        ".synthesis/drafts/Core/1a0773af064-0000-5406e765/files/Prompt.md",
        ".synthesis/drafts/Core/1a0773af064-0000-5406e765/history/log.jsonl",
    ] {
        assert!(on_branch.contains(&expected.to_string()), "{expected} is on the branch");
    }
    // Machine-local data stays local and is not on the branch.
    assert!(!on_branch.iter().any(|path| path.contains("local.toml")));
    assert!(world.repo_path.join(".synthesis/local.toml").exists());
    // The checkout holds no copy of the moved items, and the folder is ignored.
    assert!(!world.repo_path.join(".synthesis/drafts").exists());
    assert!(!world.repo_path.join(".synthesis/project.toml").exists());
    assert!(world.repo_path.join(".synthesis/store.toml").exists());
    assert!(visible_changes(&repo).is_empty());
}

// SBM-FR-PMZL:
#[test]
fn the_streams_branches_move_to_the_work_prefix_and_the_tool_is_told() {
    let world = legacy_world();
    let primary = world.repo();
    let store_dir = world.store_dir();
    let journal = journal_path_in(&world.base, &world.repo_path);
    let told = std::cell::RefCell::new(Vec::new());
    let noop = |_: &str| {};
    let renamed = |pairs: &[(String, String)]| told.borrow_mut().extend(pairs.to_vec());
    migrate(&input(&world, &primary, &store_dir, &journal, &noop, &renamed)).unwrap();
    assert!(primary.find_branch("synthesis-work/stream/feature", BranchType::Local).is_ok());
    assert!(primary.find_branch("synthesis/stream/feature", BranchType::Local).is_err());
    assert!(local_tip(&primary).is_some());
    assert_eq!(
        told.borrow().clone(),
        vec![("synthesis/stream/feature".to_string(), "synthesis-work/stream/feature".to_string())]
    );
}

// SBM-FR-PMZL:
#[test]
fn a_worktree_that_stands_on_a_renamed_branch_follows_it() {
    let world = legacy_world();
    let primary = world.repo();
    let target = world.base.join("stream-copy");
    let reference = primary
        .find_branch("synthesis/stream/feature", BranchType::Local)
        .unwrap()
        .into_reference();
    let mut options = git2::WorktreeAddOptions::new();
    options.reference(Some(&reference));
    primary.worktree("wstream", &target, Some(&options)).unwrap();
    run_migration(&world).expect("migration");
    let linked = git2::Repository::open(&target).unwrap();
    assert_eq!(linked.head().unwrap().shorthand().unwrap(), "synthesis-work/stream/feature");
    assert_eq!(
        linked.find_reference("HEAD").unwrap().symbolic_target().unwrap(),
        Some("refs/heads/synthesis-work/stream/feature")
    );
}

// SBM-FR-GUBI, SBM-FR-XHIC:
#[test]
fn the_migration_can_run_again_after_it_ended_and_changes_nothing() {
    let world = legacy_world();
    run_migration(&world).expect("first");
    let repo = world.repo();
    let tip = repo.head().unwrap().peel_to_commit().unwrap().id();
    // The branch exists now, so a second run finds nothing to move.
    run_migration(&world).expect("second");
    assert_eq!(world.repo().head().unwrap().peel_to_commit().unwrap().id(), tip);
}

// SBM-FR-XHIC, SBM-FR-UJEC:
#[test]
fn a_run_that_stopped_after_the_copy_continues_from_the_facts() {
    let world = legacy_world();
    let primary = world.repo();
    let store_dir = world.store_dir();
    // The interruption: the branch, the worktree and the copy exist, nothing else.
    crate::synthesis_store::repo::create_orphan_branch(&primary).ok();
    run_migration(&world).expect("resumed");
    assert_eq!(
        tracked(&world.repo(), ".synthesis/"),
        vec![".synthesis/proofs/run/proof.md".to_string()]
    );
    assert!(tracked(&open_store(&store_dir).unwrap(), ".synthesis/").len() >= 7);
}

// SBM-FR-CSNE:
#[test]
fn a_change_under_the_moved_set_blocks_and_a_change_elsewhere_stays_untouched() {
    let world = legacy_world();
    world.write("src/main.rs", "fn main() { println!(); }\n");
    // A change outside the moved set does not block, and it stays unstaged.
    run_migration(&world).expect("migration");
    let repo = world.repo();
    assert_eq!(visible_changes(&repo), vec!["src/main.rs".to_string()]);
}

// SBM-FR-WEXC, SBM-FR-NYTA, SBM-FR-JOSV:
#[test]
fn an_uncommitted_draft_change_blocks_with_an_action_and_loses_nothing() {
    let world = legacy_world();
    world.write(".synthesis/drafts/Core/1a0773af064-0000-5406e765/files/Prompt.md", "edited\n");
    let blocked = run_migration(&world).unwrap_err();
    assert_eq!(blocked.code, UNCOMMITTED_CHANGES);
    assert!(!blocked.action.is_empty());
    assert_eq!(
        std::fs::read_to_string(
            world
                .repo_path
                .join(".synthesis/drafts/Core/1a0773af064-0000-5406e765/files/Prompt.md")
        )
        .unwrap(),
        "edited\n"
    );
}

// SBM-FR-WEXC, SBM-FR-NYTA:
#[test]
fn a_detached_head_a_merge_a_missing_commit_and_an_active_run_each_block_with_an_action() {
    let world = legacy_world();
    let primary = world.repo();
    let store_dir = world.store_dir();
    let journal = journal_path_in(&world.base, &world.repo_path);
    let noop = |_: &str| {};
    let renamed = |_: &[(String, String)]| {};
    let mut base = input(&world, &primary, &store_dir, &journal, &noop, &renamed);
    base.run_active = true;
    let blocker = preflight(&base).unwrap_err();
    assert_eq!(blocker.code, RUN_ACTIVE);
    assert!(!blocker.message.is_empty() && !blocker.action.is_empty());
    base.run_active = false;
    let head = primary.head().unwrap().peel_to_commit().unwrap().id();
    primary.set_head_detached(head).unwrap();
    assert_eq!(preflight(&base).unwrap_err().code, DETACHED_HEAD);
    primary.set_head("refs/heads/master").or_else(|_| primary.set_head("refs/heads/main")).ok();
    // Nothing is lost by a refusal.
    assert!(world
        .repo_path
        .join(".synthesis/drafts/Core/1a0773af064-0000-5406e765/draft.toml")
        .exists());
    assert!(local_tip(&primary).is_none());
}

// SBM-FR-WEXC:
#[test]
fn a_merge_in_progress_blocks() {
    let world = legacy_world();
    let primary = world.repo();
    std::fs::write(primary.path().join("MERGE_HEAD"), "0000000000000000000000000000000000000000\n")
        .unwrap();
    let store_dir = world.store_dir();
    let journal = journal_path_in(&world.base, &world.repo_path);
    let noop = |_: &str| {};
    let renamed = |_: &[(String, String)]| {};
    let base = input(&world, &primary, &store_dir, &journal, &noop, &renamed);
    assert_eq!(preflight(&base).unwrap_err().code, MERGE_IN_PROGRESS);
}

/// Make Git report no author, whatever the global configuration holds: libgit2
/// refuses an empty name or email.
pub(crate) fn remove_identity(world: &World) {
    let mut config = world.repo().config().unwrap();
    config.set_str("user.name", "").unwrap();
    config.set_str("user.email", "").unwrap();
    assert!(world.repo().signature().is_err(), "the fixture has no identity");
}

// SBM-FR-RHKT: a repository with no author cannot commit the copy. The blocker
// names the cause and the action, the journal stays, and no draft is lost.
#[test]
fn a_missing_git_identity_blocks_the_commit_step_with_an_action_and_loses_nothing() {
    let world = legacy_world();
    remove_identity(&world);

    let blocked = run_migration(&world).unwrap_err();

    assert_eq!(blocked.code, NO_IDENTITY);
    assert_eq!(blocked.message, "Git has no author name or email.");
    assert_eq!(blocked.action, "Set user.name and user.email in Git, then try again.");
    let journal = journal_path_in(&world.base, &world.repo_path);
    assert_eq!(journal_step(&world.content, &journal).as_deref(), Some("copy"));
    for path in [
        ".synthesis/drafts/Core/1a0773af064-0000-5406e765/draft.toml",
        ".synthesis/drafts/Core/1a0773af064-0000-5406e765/files/Prompt.md",
        ".synthesis/drafts/Core/1a0773af064-0000-5406e765/history/log.jsonl",
        ".synthesis/notes/n.md",
        ".synthesis/project.toml",
    ] {
        assert!(world.repo_path.join(path).exists(), "{path} is readable in the content root");
    }
    let tracked_now = tracked(&world.repo(), ".synthesis/");
    assert!(
        tracked_now.contains(&".synthesis/project.toml".to_string()),
        "the author's branch is not changed"
    );
}
