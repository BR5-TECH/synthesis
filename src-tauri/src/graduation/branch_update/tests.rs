//! The write of an update into a working copy (`RBU-run-branch-update.md`).

use std::path::Path;

use git2::{Oid, Repository};

use super::apply;
use super::merge::{plan, MergePlan};

fn write(root: &Path, path: &str, content: &str) {
    let target = root.join(path);
    std::fs::create_dir_all(target.parent().unwrap()).unwrap();
    std::fs::write(target, content).unwrap();
}

/// The tree of `files`, with no change to the working copy.
fn tree(repo: &Repository, files: &[(&str, &str)]) -> Oid {
    let mut index = git2::Index::new().unwrap();
    for (path, content) in files {
        let entry = git2::IndexEntry {
            ctime: git2::IndexTime::new(0, 0),
            mtime: git2::IndexTime::new(0, 0),
            dev: 0,
            ino: 0,
            mode: 0o100644,
            uid: 0,
            gid: 0,
            file_size: content.len() as u32,
            id: repo.blob(content.as_bytes()).unwrap(),
            flags: 0,
            flags_extended: 0,
            path: path.as_bytes().to_vec(),
        };
        index.add(&entry).unwrap();
    }
    index.write_tree_to(repo).unwrap()
}

fn read(root: &Path, path: &str) -> Option<String> {
    std::fs::read_to_string(root.join(path)).ok()
}

// RBU-FR-KDRL, RBU-FR-CZWN: a write makes the changed paths hold the new tree,
// and the write back puts each of them as it was. No other file is touched.
#[test]
fn a_write_and_its_write_back_touch_the_changed_paths_alone() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let repo = Repository::init(&root).unwrap();
    let before = [("kept.txt", "kept\n"), ("changed.txt", "old\n"), ("gone/file.txt", "go\n")];
    let after = [("kept.txt", "kept\n"), ("changed.txt", "new\n"), ("added/a[1].txt", "add\n")];
    for (path, content) in before {
        write(&root, path, content);
    }
    write(&root, "added/a1.txt", "the author's\n");
    let (before, after) = (tree(&repo, &before), tree(&repo, &after));

    assert_eq!(apply::check_free(&root, before, after), Ok(true));
    apply::write(&root, before, after).unwrap();

    assert_eq!(read(&root, "changed.txt").as_deref(), Some("new\n"));
    assert_eq!(read(&root, "added/a[1].txt").as_deref(), Some("add\n"));
    assert!(!root.join("gone").exists(), "a removed file leaves no empty folder");

    apply::write(&root, after, before).unwrap();

    assert_eq!(read(&root, "changed.txt").as_deref(), Some("old\n"));
    assert_eq!(read(&root, "gone/file.txt").as_deref(), Some("go\n"));
    assert_eq!(read(&root, "added/a[1].txt"), None);
    assert_eq!(read(&root, "added/a1.txt").as_deref(), Some("the author's\n"));
}

// RBU-FR-HMBQ: a write that would destroy a file that neither tree holds, such
// as an ignored file, is refused.
#[test]
fn a_write_over_a_file_outside_the_captured_tree_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let repo = Repository::init(&root).unwrap();
    write(&root, "local.env", "secret of the author\n");
    write(&root, "out/cache.bin", "cache\n");
    let before = tree(&repo, &[]);

    for (name, after) in [
        ("the same path", tree(&repo, &[("local.env", "from the target\n")])),
        ("a file where a folder stands", tree(&repo, &[("out", "a file\n")])),
        ("a folder where a file stands", tree(&repo, &[("local.env/x", "x\n")])),
    ] {
        assert_eq!(apply::check_free(&root, before, after), Ok(false), "{name}");
    }
}

/// A commit of `tree` on `HEAD`, or on no reference where `parent` is given.
fn commit(repo: &Repository, tree: Oid, parent: Option<Oid>) -> Oid {
    let signature = git2::Signature::now("t", "t@localhost").unwrap();
    let tree = repo.find_tree(tree).unwrap();
    let parent = parent.map(|id| repo.find_commit(id).unwrap());
    let parents: Vec<_> = parent.iter().collect();
    let update = parents.is_empty().then_some("HEAD");
    repo.commit(update, &signature, &signature, "c", &tree, &parents).unwrap()
}

// RBU-FR-KDRL, RBU-FR-YIZS: a marked file keeps the bytes of each side, also of
// a text that is not UTF-8.
#[test]
fn a_marked_file_keeps_bytes_that_are_not_utf_8() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let repo = Repository::init(&root).unwrap();
    std::fs::write(root.join("latin.txt"), b"caf\xe9\n").unwrap();
    let mut index = repo.index().unwrap();
    index.add_path(Path::new("latin.txt")).unwrap();
    index.write().unwrap();
    let base = commit(&repo, index.write_tree().unwrap(), None);
    // The target deletes the file that the run changes.
    let target = commit(&repo, tree(&repo, &[]), Some(base));
    std::fs::write(root.join("latin.txt"), b"caf\xe9 au lait\n").unwrap();

    let Ok(MergePlan::Merge(merge)) = plan(&root, &base.to_string(), &[], target) else {
        panic!("a merge");
    };

    let entry =
        repo.find_tree(merge.merged_tree).unwrap().get_path(Path::new("latin.txt")).unwrap();
    let marked = repo.find_blob(entry.id()).unwrap().content().to_vec();
    assert!(marked.windows(13).any(|bytes| bytes == b"caf\xe9 au lait\n"), "{marked:?}");
}

// RBU-FR-HMBQ: a write does not move a submodule that is checked out here.
#[test]
fn a_write_that_moves_a_checked_out_submodule_is_found() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let repo = Repository::init(&root).unwrap();
    let at = |revision: &str| {
        let mut modules = repo.treebuilder(None).unwrap();
        modules.insert("lib", Oid::from_str(revision).unwrap(), 0o160000).unwrap();
        modules.write().unwrap()
    };
    let (before, after) = (at(&"1".repeat(40)), at(&"2".repeat(40)));

    assert_eq!(apply::moves_checked_out_submodule(&root, before, after), Ok(false));
    write(&root, "lib/.git", "gitdir: elsewhere\n");
    assert_eq!(apply::moves_checked_out_submodule(&root, before, after), Ok(true));
}
