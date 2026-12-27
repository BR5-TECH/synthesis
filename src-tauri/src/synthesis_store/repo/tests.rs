use super::*;
use crate::synthesis_store::tests::{add_bare_remote, World};

// SBS-FR-KPQW:
#[test]
fn the_branch_starts_with_one_root_commit_that_holds_nothing() {
    let world = World::new();
    let repo = world.repo();
    let tip = create_orphan_branch(&repo).expect("branch");
    let commit = repo.find_commit(tip).unwrap();
    assert_eq!(commit.parent_count(), 0);
    assert_eq!(commit.tree().unwrap().len(), 0);
    // The call is safe to repeat and keeps the same root.
    assert_eq!(create_orphan_branch(&repo).unwrap(), tip);
    // The author's branch is not changed.
    assert_ne!(repo.head().unwrap().peel_to_commit().unwrap().id(), tip);
}

// SBS-FR-TFAB, SBS-FR-ZEQL:
#[test]
fn the_hidden_worktree_is_made_once_and_made_again_when_its_folder_is_gone() {
    let world = World::new();
    let repo = world.repo();
    create_orphan_branch(&repo).unwrap();
    let dir = world.store_dir();
    ensure_worktree(world.content.access(), &repo, &dir).expect("first");
    ensure_worktree(world.content.access(), &repo, &dir).expect("second");
    let store = open_store(&dir).expect("open");
    assert_eq!(store.head().unwrap().shorthand().unwrap(), "synthesis");
    assert!(repo.find_worktree(WORKTREE_NAME).is_ok());
    world.content.access().delete_path(&dir, true).unwrap();
    ensure_worktree(world.content.access(), &repo, &dir).expect("after removal");
    assert!(open_store(&dir).is_ok());
}

fn settle(world: &World, how: Settle) {
    settle_local_files(&world.content, &world.repo(), Path::new(""), how).unwrap();
}

fn read(world: &World, rel: &str) -> Option<String> {
    std::fs::read_to_string(world.repo_path.join(rel)).ok()
}

// SBS-FR-QEZD, SBS-FR-HDRM: a tracked ignore file stays as it is, and the marker
// that nothing would ignore goes. After the file leaves the index, both files
// are written.
#[test]
fn a_tracked_ignore_file_is_not_changed_and_leaves_no_marker() {
    let world = World::new();
    world.write(".synthesis/.gitignore", "/cache/\n");
    world.commit_all("tracked ignore");
    world.write(MARKER_FILE, "branch = \"synthesis\"\n");

    settle(&world, Settle::Replace);

    assert_eq!(read(&world, ".synthesis/.gitignore").as_deref(), Some("/cache/\n"));
    assert_eq!(read(&world, MARKER_FILE), None);

    std::fs::remove_file(world.repo_path.join(".synthesis/.gitignore")).unwrap();
    world.commit_all("removed");
    settle(&world, Settle::KeepOther);

    assert_eq!(read(&world, ".synthesis/.gitignore").as_deref(), Some(LOCAL_IGNORE));
    assert_eq!(read(&world, MARKER_FILE).as_deref(), Some("branch = \"synthesis\"\n"));
}

// SBS-FR-QEZD: a marker that the author committed is no change, whether it stands
// or an earlier version of the application deleted it.
#[test]
fn a_tracked_marker_stays_and_comes_back() {
    let world = World::new();
    world.write(".synthesis/.gitignore", "/cache/\n");
    world.write(MARKER_FILE, "branch = \"synthesis\"\n");
    world.commit_all("both files");

    settle(&world, Settle::Replace);
    assert!(read(&world, MARKER_FILE).is_some());
    std::fs::remove_file(world.repo_path.join(MARKER_FILE)).unwrap();
    settle(&world, Settle::KeepOther);

    assert_eq!(world.repo().statuses(None).unwrap().len(), 0, "Git shows no change");
}

// SBS-FR-XOXS: the open of a project and the mount of its store write the ignore
// file at one time, and the marker is hidden in each order. Two threads that start
// together find a missing lock in some of the rounds.
#[test]
fn the_open_and_the_mount_leave_the_marker_hidden_in_each_order() {
    let world = World::new();
    let folder = world.repo_path.join(".synthesis");
    std::fs::create_dir_all(&folder).unwrap();
    for round in 0..200 {
        std::fs::remove_dir_all(&folder).unwrap();
        std::fs::create_dir_all(&folder).unwrap();
        let start = std::sync::Barrier::new(2);
        std::thread::scope(|scope| {
            scope.spawn(|| {
                start.wait();
                world.content.ensure_gitignored(".synthesis").unwrap();
            });
            start.wait();
            settle(&world, Settle::Replace);
        });
        let hidden = read(&world, ".synthesis/.gitignore");
        assert_eq!(hidden.as_deref(), Some(LOCAL_IGNORE), "round {round}");
    }
}

// SBS-FR-LXOM: a checkout writes the file before the index names it.
#[test]
fn an_ignore_file_with_other_rules_is_replaced_by_a_mount_only() {
    let world = World::new();
    world.write(".synthesis/.gitignore", "/cache/\n");

    settle(&world, Settle::KeepOther);
    assert_eq!(read(&world, ".synthesis/.gitignore").as_deref(), Some("/cache/\n"));
    assert_eq!(read(&world, MARKER_FILE), None);

    settle(&world, Settle::Replace);
    assert_eq!(read(&world, ".synthesis/.gitignore").as_deref(), Some(LOCAL_IGNORE));
    assert!(read(&world, MARKER_FILE).is_some());
}

// SBS-FR-QEZD, SBS-FR-PCHW: the index is asked at the root offset.
#[test]
fn a_co_located_project_asks_the_index_at_its_own_folder() {
    let world = World::new();
    world.write("apps/web/.synthesis/.gitignore", "/cache/\n");
    world.write("apps/web/.synthesis/store.toml", "branch = \"synthesis\"\n");
    world.commit_all("co-located");
    let content = world.content.rerooted(world.repo_path.join("apps/web"));

    settle_local_files(&content, &world.repo(), Path::new("apps/web"), Settle::Replace).unwrap();

    assert_eq!(read(&world, "apps/web/.synthesis/.gitignore").as_deref(), Some("/cache/\n"));
    assert!(read(&world, "apps/web/.synthesis/store.toml").is_some());
}

// SBS-FR-WZPD, SBS-FR-BVKS, SBS-FR-RMVH:
#[test]
fn the_local_ignore_hides_the_folder_and_keeps_proofs_and_skills_visible() {
    let world = World::new();
    settle(&world, Settle::Replace);
    world.write(".synthesis/drafts/x/draft.toml", "id = 'x'\n");
    world.write(".synthesis/local.toml", "a = 1\n");
    world.write(".synthesis/proofs/run/proof.md", "proof\n");
    let repo = world.repo();
    let ignored = |path: &str| repo.is_path_ignored(path).unwrap();
    assert!(ignored(".synthesis/drafts/x/draft.toml"));
    assert!(ignored(".synthesis/local.toml"));
    assert!(ignored(".synthesis/.gitignore"));
    assert!(ignored(MARKER_FILE));
    assert!(!ignored(".synthesis/proofs/run/proof.md"));
    assert!(!ignored(".synthesis/skills/review/SKILL.md"));
    // A second call changes nothing.
    settle(&world, Settle::Replace);
}

// SBY-FR-HUFX:
#[test]
fn a_repository_with_no_commit_is_told_from_a_ready_one() {
    let dir = tempfile::tempdir().unwrap();
    let empty = Repository::init(dir.path()).unwrap();
    assert_eq!(readiness(&empty), Readiness::NoCommits);
    let world = World::new();
    assert_eq!(readiness(&world.repo()), Readiness::Ready);
}

// SBM-FR-DKVA:
#[test]
fn the_remote_is_asked_for_the_branch_and_the_branch_is_fetched() {
    let world = World::new();
    let repo = world.repo();
    let bare = add_bare_remote(&repo, world.dir.path());
    assert_eq!(remote_has_branch(&repo, "origin", None), Ok(false));
    let tip = create_orphan_branch(&repo).unwrap();
    let mut remote = repo.find_remote("origin").unwrap();
    remote.push(&["refs/heads/synthesis:refs/heads/synthesis"], None).unwrap();
    assert_eq!(remote_has_branch(&repo, "origin", None), Ok(true));
    assert_eq!(fetch_branch(&repo, "origin", None).unwrap(), Some(tip));
    assert_eq!(remote_tip(&repo, "origin"), Some(tip));
    assert!(bare.exists());
}

// SBM-FR-RPHN:
#[test]
fn an_adopted_branch_is_made_at_the_remote_tip() {
    let world = World::new();
    let repo = world.repo();
    add_bare_remote(&repo, world.dir.path());
    let tip = create_orphan_branch(&repo).unwrap();
    repo.find_remote("origin")
        .unwrap()
        .push(&["refs/heads/synthesis:refs/heads/synthesis"], None)
        .unwrap();
    repo.find_branch("synthesis", BranchType::Local).unwrap().delete().unwrap();
    assert!(local_tip(&repo).is_none());
    create_branch_at(&repo, tip).unwrap();
    assert_eq!(local_tip(&repo), Some(tip));
}

// SBS-FR-DNXA, SBS-FR-GSIT: the hidden worktree and the storage branch appear in
// no list of worktrees or branches, and no checkout or deletion names them.
#[test]
fn the_store_is_absent_from_every_list_and_cannot_be_checked_out_or_deleted() {
    let world = World::new();
    let repo = world.repo();
    create_orphan_branch(&repo).unwrap();
    let dir = world.store_dir();
    ensure_worktree(world.content.access(), &repo, &dir).unwrap();
    add_bare_remote(&repo, world.dir.path());
    repo.find_remote("origin")
        .unwrap()
        .push(&["refs/heads/synthesis:refs/heads/synthesis"], None)
        .unwrap();
    fetch_branch(&repo, "origin", None).unwrap();

    let context = crate::worktree::context_for(&world.repo_path).unwrap();
    assert_eq!(context.worktrees.len(), 1, "only the primary worktree is offered");
    assert!(context
        .branches
        .iter()
        .all(|b| !crate::synthesis_store::is_store_branch_name(&b.name)));
    let listed = crate::git::branches_for(&world.repo_path).unwrap();
    assert!(listed.iter().all(|b| !crate::synthesis_store::is_store_branch_name(&b.name)));
    assert!(!listed.is_empty());

    assert_eq!(
        crate::worktree::validate_activation_target(&world.repo_path, dir.to_str().unwrap()),
        Err(crate::worktree::ERR_NOT_A_WORKTREE.to_string()),
    );
    assert_eq!(
        crate::git::checkout_at(&world.repo_path, "synthesis").err(),
        Some(crate::changes::ERR_UNKNOWN_BRANCH.to_string()),
    );
}

/// Register the hidden worktree at `old` and leave one uncommitted note in it.
fn world_with_an_old_store(world: &World) -> std::path::PathBuf {
    let repo = world.repo();
    create_orphan_branch(&repo).unwrap();
    let old = world.base.join("old-store");
    ensure_worktree(world.content.access(), &repo, &old).unwrap();
    let note = old.join(".synthesis/notes/late.md");
    std::fs::create_dir_all(note.parent().unwrap()).unwrap();
    std::fs::write(&note, "late\n").unwrap();
    old
}

// SBS-FR-GMXC: a repository that moved on disk gets a new store directory. The
// old directory is committed before its registration is pruned.
#[test]
fn an_old_store_directory_is_committed_before_its_registration_is_pruned() {
    let world = World::new();
    let old = world_with_an_old_store(&world);
    let repo = world.repo();
    let new_dir = world.base.join("new-store");

    ensure_worktree(world.content.access(), &repo, &new_dir).unwrap();

    let saved = std::fs::read_to_string(new_dir.join(".synthesis/notes/late.md"));
    assert_eq!(saved.as_deref().ok(), Some("late\n"), "the note is on the branch");
    assert!(!old.exists(), "a committed directory is deleted with its registration");
}

// SBS-FR-GMXC: a commit that cannot be made keeps the old directory on disk.
#[test]
fn an_old_store_directory_that_cannot_be_committed_stays_on_disk() {
    let world = World::new();
    let old = world_with_an_old_store(&world);
    crate::synthesis_store::migration::tests::remove_identity(&world);
    let repo = world.repo();
    let new_dir = world.base.join("new-store");

    ensure_worktree(world.content.access(), &repo, &new_dir).unwrap();

    let kept = std::fs::read_to_string(old.join(".synthesis/notes/late.md"));
    assert_eq!(kept.as_deref().ok(), Some("late\n"), "the uncommitted note is not lost");
    assert!(open_store(&new_dir).is_ok());
    assert_eq!(repo.find_worktree(WORKTREE_NAME).unwrap().path(), new_dir.as_path());
}

// SBS-FR-GMXC, SBY-FR-VNAE: the move of a store publishes no unfinished text.
// The held draft and a private file are readable in the new worktree.
#[test]
fn an_old_store_with_a_held_draft_commits_no_unfinished_text() {
    use crate::synthesis_store::sync::tests::write_in;
    let world = World::new();
    let old = world_with_an_old_store(&world);
    let draft = ".synthesis/drafts/1a0773af064-0000-5406e765";
    write_in(&old, &format!("{draft}/draft.toml"), "x\n");
    write_in(&old, &format!("{draft}/files/p.md"), "unfinished\n");
    write_in(&old, ".synthesis/drafts/.gitignore", "conversation.jsonl\n");
    write_in(&old, &format!("{draft}/conversation.jsonl"), "private\n");
    let repo = world.repo();
    let new_dir = world.base.join("new-store");

    ensure_worktree(world.content.access(), &repo, &new_dir).unwrap();

    let tip = repo.find_branch(BRANCH, BranchType::Local).unwrap().get().peel_to_tree().unwrap();
    assert!(tip.get_path(Path::new(".synthesis/notes/late.md")).is_ok());
    assert!(tip.get_path(Path::new(&format!("{draft}/files/p.md"))).is_err());
    for (file, text) in [("files/p.md", "unfinished\n"), ("conversation.jsonl", "private\n")] {
        let carried = std::fs::read_to_string(new_dir.join(draft).join(file));
        assert_eq!(carried.as_deref().ok(), Some(text));
    }
    assert!(old.exists());
    assert!(open_store(&new_dir).is_ok());
}
