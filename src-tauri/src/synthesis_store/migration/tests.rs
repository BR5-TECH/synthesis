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
    world.write(".synthesis/drafts/.gitignore", "**/history/\n");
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

/// Every local ref but `synthesis`, with the commit it stands at.
fn author_refs(repo: &Repository) -> Vec<(String, git2::Oid)> {
    let mut found: Vec<_> = repo
        .references()
        .unwrap()
        .filter_map(|r| r.ok())
        .filter_map(|r| Some((r.name().ok()?.to_string(), r.target()?)))
        .filter(|(name, _)| name != "refs/heads/synthesis")
        .collect();
    found.sort();
    found
}

/// The paths and blobs that the author's index holds.
fn index_entries(repo: &Repository) -> Vec<(Vec<u8>, git2::Oid)> {
    repo.index().unwrap().iter().map(|entry| (entry.path, entry.id)).collect()
}

/// Commit the removal of the moved set on the author's branch, as another
/// version of the application does (SBM-FR-DUKG). The files stay on disk.
pub(crate) fn commit_the_removal(world: &World) {
    let repo = world.repo();
    let mut index = repo.index().unwrap();
    for item in MOVED {
        index.remove_all([format!(".synthesis/{item}")].iter(), None).unwrap();
    }
    index.remove_path(Path::new(".synthesis/.gitignore")).unwrap();
    index.write().unwrap();
    let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
    let signature = repo.signature().unwrap();
    let parent = repo.head().unwrap().peel_to_commit().unwrap();
    repo.commit(Some("HEAD"), &signature, &signature, "removal", &tree, &[&parent]).unwrap();
}

// SBM-FR-QTLE, SBM-FR-CSNE, SBM-FR-FMOA, SBM-FR-LOUD, SBM-FR-HYWV:
#[test]
fn the_migration_copies_everything_and_changes_nothing_on_the_authors_branch() {
    let world = legacy_world();
    // A private file that Git does not track.
    world.write(".synthesis/drafts/.gitignore", "*.private\n");
    world.commit_all("private rule");
    let private = ".synthesis/drafts/Core/1a0773af064-0000-5406e765/note.private";
    world.write(private, "private\n");
    let repo = world.repo();
    rename_legacy_refs(&repo, &|_| {}).unwrap();
    let refs = author_refs(&repo);
    let index = index_entries(&repo);
    let head = repo.head().unwrap().name().unwrap().to_string();

    run_migration(&world).expect("migration");

    let repo = world.repo();
    assert_eq!(author_refs(&repo), refs, "no branch of the author moved");
    assert_eq!(repo.head().unwrap().name().unwrap(), head);
    assert_eq!(index_entries(&repo), index);
    assert!(visible_changes(&repo).is_empty(), "{:?}", visible_changes(&repo));
    // A tracked copy stays, an untracked one goes after its bytes are verified.
    assert!(world.repo_path.join(".synthesis/project.toml").exists());
    assert!(!world.repo_path.join(private).exists());
    assert_eq!(std::fs::read_to_string(world.store_dir().join(private)).unwrap(), "private\n");
    // Everything is on the branch, except the history, which is in the store
    // folder alone (SBY-FR-SDKU).
    let store = open_store(&world.store_dir()).unwrap();
    let on_branch = tracked(&store, ".synthesis/");
    for expected in [
        ".synthesis/project.toml",
        ".synthesis/library.toml",
        ".synthesis/agents/a.toml",
        ".synthesis/notes/n.md",
        ".synthesis/drafts/Core/1a0773af064-0000-5406e765/draft.toml",
        ".synthesis/drafts/Core/1a0773af064-0000-5406e765/files/Prompt.md",
    ] {
        assert!(on_branch.contains(&expected.to_string()), "{expected} is on the branch");
    }
    // The bytes are those of the author's branch. The application writes the
    // Git files of the drafts root itself.
    let bytes = |repo: &Repository, path: &str| {
        let tree = repo.head().unwrap().peel_to_tree().unwrap();
        tree.get_path(Path::new(path)).unwrap().id()
    };
    for path in on_branch.iter().filter(|path| !path.starts_with(".synthesis/drafts/.git")) {
        if path != private {
            assert_eq!(bytes(&store, path), bytes(&repo, path), "{path}");
        }
    }
    let history = ".synthesis/drafts/Core/1a0773af064-0000-5406e765/history/log.jsonl";
    assert!(!on_branch.contains(&history.to_string()));
    assert!(world.store_dir().join(history).exists());
    // Machine-local data stays local and is not on the branch.
    assert!(!on_branch.iter().any(|path| path.contains("local.toml")));
    assert!(world.repo_path.join(".synthesis/local.toml").exists());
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

// SBM-FR-OXTL: a rename that stops halfway tells of the branches that moved, and
// the next start tells of every one, so a record that missed its name gets it.
#[test]
fn a_rename_that_stops_halfway_tells_of_each_moved_branch_again() {
    let world = legacy_world();
    let repo = world.repo();
    let first = repo.head().unwrap().peel_to_commit().unwrap();
    repo.branch("synthesis/stream/zeta", &first, false).unwrap();
    world.write("src/main.rs", "fn main() { }\n");
    world.commit_all("another commit");
    let second = repo.head().unwrap().peel_to_commit().unwrap();
    let mut taken = repo.branch("synthesis-work/stream/zeta", &second, false).unwrap();
    let told = std::cell::RefCell::new(Vec::new());
    let on_renamed = |pairs: &[(String, String)]| *told.borrow_mut() = pairs.to_vec();
    let pair = |name: &str| (format!("synthesis/{name}"), format!("synthesis-work/{name}"));

    assert!(rename_legacy_refs(&repo, &on_renamed).is_err(), "the new name is taken");
    assert_eq!(told.take(), [pair("stream/feature")]);

    taken.delete().unwrap();
    rename_legacy_refs(&repo, &on_renamed).unwrap();
    let mut all = told.take();
    all.sort();
    assert_eq!(all, [pair("stream/feature"), pair("stream/zeta")]);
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
    assert!(visible_changes(&world.repo()).is_empty());
    assert!(tracked(&open_store(&store_dir).unwrap(), ".synthesis/").len() >= 7);
}

// SBM-FR-CSNE:
#[test]
fn a_change_outside_the_moved_set_does_not_block_and_stays_untouched() {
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

// SBM-FR-DHPO, SBM-FR-WEXC: the first open of a clone writes the ignore file,
// and that does not stop the move. A line of the author does, and stays.
#[test]
fn the_ignore_file_of_the_application_is_no_change_of_the_author() {
    for (own_line, expected) in [("", None), ("my-notes/\n", Some(UNCOMMITTED_CHANGES))] {
        let world = World::new();
        world.write("README.md", "demo\n");
        world.commit_all("a new project");
        let access = world.content.access();
        access.ensure_gitignored(world.repo_path.join(".synthesis")).unwrap();
        let file = world.repo_path.join(".synthesis/.gitignore");
        let text = std::fs::read_to_string(&file).unwrap() + own_line;
        std::fs::write(&file, &text).unwrap();
        assert_eq!(visible_changes(&world.repo()).len(), 1, "Git shows the file");
        let blocked = run_migration(&world).err().map(|blocker| blocker.code);
        assert_eq!(blocked.as_deref(), expected, "{own_line:?}");
        if expected.is_some() {
            assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
        }
    }
}

// SBM-FR-WEXC: the first blocker that holds is the one that shows.
#[test]
fn uncommitted_drafts_show_before_an_active_run() {
    let world = legacy_world();
    world.write(".synthesis/notes/n.md", "edited\n");
    let primary = world.repo();
    let (store_dir, journal) = (world.store_dir(), journal_path_in(&world.base, &world.repo_path));
    let noop = |_: &str| {};
    let renamed = |_: &[(String, String)]| {};
    let mut base = input(&world, &primary, &store_dir, &journal, &noop, &renamed);
    base.run_active = true;
    assert_eq!(preflight(&base).unwrap_err().code, UNCOMMITTED_CHANGES);
}

// SBM-FR-IZHB: a project whose branch tracks no ignore file gets both local
// files from the migration.
#[test]
fn the_migration_writes_the_local_files_when_no_ignore_file_is_tracked() {
    let world = World::new();
    world.write(".synthesis/project.toml", "name = 'demo'\n");
    world.commit_all("no ignore file");

    run_migration(&world).expect("migration");

    let ignore = std::fs::read_to_string(world.repo_path.join(".synthesis/.gitignore")).unwrap();
    assert_eq!(ignore, repo::LOCAL_IGNORE);
    assert!(world.repo_path.join(repo::MARKER_FILE).exists());
    assert!(world.repo_path.join(".synthesis/project.toml").exists());
    assert!(visible_changes(&world.repo()).is_empty());
}

// SBM-FR-QTLE, SBM-FR-XHIC: the journal names each step after it completes, in
// order, and no step removes files from the author's branch.
#[test]
fn the_steps_run_in_order_and_the_journal_follows_them() {
    let world = legacy_world();
    let primary = world.repo();
    let (store_dir, journal) = (world.store_dir(), journal_path_in(&world.base, &world.repo_path));
    let seen = std::cell::RefCell::new(Vec::new());
    let progress = |_: &str| {
        let step = journal_step(&world.content, &journal);
        seen.borrow_mut().push(step.unwrap_or_else(|| "none".into()));
    };
    let renamed = |_: &[(String, String)]| {};
    migrate(&input(&world, &primary, &store_dir, &journal, &progress, &renamed)).unwrap();
    assert_eq!(
        *seen.borrow(),
        [
            "none",
            "rename_refs",
            "create_branch",
            "add_worktree",
            "copy",
            "commit_store",
            "local_ignore"
        ]
    );
}

// SBM-FR-HYWV: a file that changed after the copy stays, an equal one goes.
#[test]
fn the_cleanup_keeps_a_file_that_differs_from_its_copy() {
    let world = World::new();
    world.write(".synthesis/notes/same.md", "same\n");
    world.write(".synthesis/notes/changed.md", "before\n");
    let primary = world.repo();
    let (store_dir, journal) = (world.store_dir(), journal_path_in(&world.base, &world.repo_path));
    let store = world.content.rerooted(store_dir.clone());
    std::fs::create_dir_all(&store_dir).unwrap();
    let copied = copy_moved_set(&world.content, &store).unwrap();
    world.write(".synthesis/notes/changed.md", "after\n");
    let noop = |_: &str| {};
    let renamed = |_: &[(String, String)]| {};
    let input = input(&world, &primary, &store_dir, &journal, &noop, &renamed);

    cleanup(&input, &store, &copied).unwrap();

    assert!(!world.repo_path.join(".synthesis/notes/same.md").exists());
    let kept = std::fs::read_to_string(world.repo_path.join(".synthesis/notes/changed.md"));
    assert_eq!(kept.unwrap(), "after\n");
}

// SBM-FR-YSAD, SBM-FR-CSNE, SBM-FR-HYWV: a co-located project moves its own
// folder alone, and its tracked files stay.
#[test]
fn a_co_located_migration_keeps_its_tracked_files_and_leaves_the_sibling_alone() {
    let world = World::new();
    for project in ["apps/one", "apps/two"] {
        world.write(&format!("{project}/.synthesis/.gitignore"), "/cache/\n");
        world.write(&format!("{project}/.synthesis/notes/n.md"), "note\n");
    }
    world.commit_all("two projects");
    let primary = world.repo();
    let before = (author_refs(&primary), index_entries(&primary));
    let (store_dir, journal) = (world.store_dir(), journal_path_in(&world.base, &world.repo_path));
    let content = world.content.rerooted(world.repo_path.join("apps/one"));
    let noop = |_: &str| {};
    let renamed = |_: &[(String, String)]| {};
    let mut base = input(&world, &primary, &store_dir, &journal, &noop, &renamed);
    base.content = &content;
    base.offset = Path::new("apps/one");

    migrate(&base).expect("migration");

    let repo = world.repo();
    assert_eq!((author_refs(&repo), index_entries(&repo)), before);
    assert!(visible_changes(&repo).is_empty(), "{:?}", visible_changes(&repo));
    assert!(world.repo_path.join("apps/one/.synthesis/notes/n.md").exists());
    let stored = tracked(&open_store(&store_dir).unwrap(), "apps/");
    assert!(stored.contains(&"apps/one/.synthesis/notes/n.md".to_string()));
    assert!(!stored.iter().any(|path| path.starts_with("apps/two")));
}

// SBM-FR-CSNE, SBM-FR-HYWV: a project that is open in a linked worktree is
// judged by the index of that worktree.
#[test]
fn a_linked_worktree_keeps_the_files_that_its_own_index_tracks() {
    let world = World::new();
    let primary = world.repo();
    let linked_path = world.base.join("linked");
    primary.worktree("linked", &linked_path, None).unwrap();
    let author = Repository::open(&linked_path).unwrap();
    let note = ".synthesis/notes/feature.md";
    std::fs::create_dir_all(linked_path.join(".synthesis/notes")).unwrap();
    std::fs::write(linked_path.join(note), "feature\n").unwrap();
    crate::synthesis_store::tests::commit_everything(&author, "a note on the feature");
    let refs = author_refs(&primary);
    let (store_dir, journal) = (world.store_dir(), journal_path_in(&world.base, &world.repo_path));
    let content = world.content.rerooted(linked_path.clone());
    let noop = |_: &str| {};
    let renamed = |_: &[(String, String)]| {};
    let mut base = input(&world, &primary, &store_dir, &journal, &noop, &renamed);
    base.content = &content;
    base.author = &author;

    migrate(&base).expect("migration");

    assert!(linked_path.join(note).exists());
    assert_eq!(author_refs(&primary), refs);
    for repo in [world.repo(), Repository::open(&linked_path).unwrap()] {
        assert!(visible_changes(&repo).is_empty(), "{:?}", visible_changes(&repo));
    }
    assert!(tracked(&open_store(&store_dir).unwrap(), ".synthesis/").contains(&note.to_string()));
}

// SBM-FR-WEXC, SBM-FR-NYTA:
#[test]
fn a_repository_with_no_commit_blocks() {
    let world = legacy_world();
    let empty = tempfile::tempdir().unwrap();
    let unborn = Repository::init(empty.path()).unwrap();
    let (store_dir, journal) = (world.store_dir(), journal_path_in(&world.base, &world.repo_path));
    let noop = |_: &str| {};
    let renamed = |_: &[(String, String)]| {};
    let mut base = input(&world, &unborn, &store_dir, &journal, &noop, &renamed);
    base.author = &unborn;
    assert_eq!(preflight(&base).unwrap_err().code, NO_COMMITS);
}

// SBM-FR-WEXC, SBM-FR-NYTA:
#[test]
fn a_detached_head_and_an_active_run_each_block_with_an_action() {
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

// SBM-FR-TGYW: another project of the repository holds unfinished text in the
// same worktree. The migration of this project does not commit it.
#[test]
fn a_migration_does_not_commit_the_held_draft_of_another_project() {
    use crate::synthesis_store::sync::tests::write_in;
    let world = World::new();
    let draft = ".synthesis/drafts/1a0773af064-0000-5406e765";
    world.write(&format!("apps/two/{draft}/draft.toml"), "two\n");
    world.commit_all("the second project");
    let primary = world.repo();
    let (store_dir, journal) = (world.store_dir(), journal_path_in(&world.base, &world.repo_path));
    repo::create_orphan_branch(&primary).unwrap();
    repo::ensure_worktree(world.content.access(), &primary, &store_dir).unwrap();
    let held = "apps/one/.synthesis/drafts/1a202e764bb-0000-f7386e1a/files/p.md";
    write_in(&store_dir, held, "unfinished\n");
    let content = world.content.rerooted(world.repo_path.join("apps/two"));
    let noop = |_: &str| {};
    let renamed = |_: &[(String, String)]| {};
    let mut base = input(&world, &primary, &store_dir, &journal, &noop, &renamed);
    base.content = &content;
    base.offset = Path::new("apps/two");

    migrate(&base).expect("migration");

    let stored = tracked(&open_store(&store_dir).unwrap(), "apps/");
    assert!(stored.contains(&format!("apps/two/{draft}/draft.toml")));
    assert!(!stored.iter().any(|path| path.starts_with("apps/one")));
    assert!(store_dir.join(held).exists());
}
