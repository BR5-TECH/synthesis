use super::*;

struct Copy {
    folder: tempfile::TempDir,
    repo: Repository,
}

fn copy() -> Copy {
    let folder = tempfile::tempdir().unwrap();
    let mut options = git2::RepositoryInitOptions::new();
    options.initial_head("main");
    let repo = Repository::init_opts(folder.path(), &options).unwrap();
    let mut config = repo.config().unwrap();
    config.set_str("user.name", "A").unwrap();
    config.set_str("user.email", "a@example.com").unwrap();
    Copy { folder, repo }
}

impl Copy {
    fn commit(&self, file: &str, text: &str) -> Oid {
        std::fs::write(self.folder.path().join(file), text).unwrap();
        let mut index = self.repo.index().unwrap();
        index.add_path(Path::new(file)).unwrap();
        index.write().unwrap();
        let tree = self.repo.find_tree(index.write_tree().unwrap()).unwrap();
        let by = self.repo.signature().unwrap();
        let parent = self.repo.head().ok().and_then(|head| head.peel_to_commit().ok());
        let parents: Vec<_> = parent.iter().collect();
        self.repo.commit(Some("HEAD"), &by, &by, text, &tree, &parents).unwrap()
    }

    fn describe(&self) -> Code {
        describe(&self.repo, &self.repo, "").unwrap()
    }

    /// Bring the objects of `from` here, as a move does. Gives the size of the pack.
    fn take(&self, from: &Copy) -> Code {
        let code = from.describe();
        let spare = tempfile::tempdir().unwrap();
        let folder = spare.path().canonicalize().unwrap();
        let fs = FsAccess::builder().allow_root(&folder).build().unwrap();
        let file = folder.join("pack");
        if pack(&from.repo, &code, &haves(&self.repo).unwrap(), &fs, &file).unwrap() {
            receive(&self.repo, &fs, &file).unwrap();
        }
        verify(&self.repo, &code).unwrap();
        code
    }

    fn text(&self, file: &str) -> String {
        std::fs::read_to_string(self.folder.path().join(file)).unwrap()
    }
}

// PMV-FR-NGVA, PMV-FR-HZLH, PMV-FR-DGKE: each branch, tag, and private ref arrives
// with its commits, and no remote is necessary.
#[test]
fn a_new_copy_has_each_ref_of_the_source() {
    let source = copy();
    let first = source.commit("a.txt", "one");
    let commit = source.repo.find_commit(first).unwrap();
    source.repo.branch("side", &commit, false).unwrap();
    let by = source.repo.signature().unwrap();
    source.repo.tag("v1", commit.as_object(), &by, "first", false).unwrap();
    source.repo.reference("refs/synthesis/exchange/x", first, false, "").unwrap();
    source.repo.remote("origin", "https://me:secret@example.com/a/b.git").unwrap();
    source.commit("a.txt", "two");

    let target = copy();
    let code = target.take(&source);
    configure(&target.repo, &code).unwrap();
    settle_new(&target.repo, &code).unwrap();
    assert_eq!(target.describe().refs, code.refs);
    assert_eq!(
        (target.describe().head, target.text("a.txt")),
        ("refs/heads/main".into(), "two".into())
    );
    let url = target.repo.find_remote("origin").unwrap().url().unwrap().to_string();
    assert_eq!(url, "https://example.com/a/b.git");
    let clean = target.repo.statuses(None).unwrap().is_empty();
    assert!(clean, "the files are those of the branch");
}

// PMV-FR-MUGP, PMV-FR-CFOI: a branch goes forward with its files, a branch that is
// ahead stays, and one with new commits on both sides is named.
#[test]
fn a_known_copy_only_goes_forward() {
    let source = copy();
    source.commit("a.txt", "one");
    let target = copy();
    let code = target.take(&source);
    settle_new(&target.repo, &code).unwrap();

    source.commit("a.txt", "two");
    let code = target.take(&source);
    let (forward, diverged) = compare(&target.repo, &code).unwrap();
    assert!(diverged.is_empty());
    forward.apply(&target.repo).unwrap();
    assert_eq!((target.text("a.txt"), target.describe().refs), ("two".into(), code.refs));

    target.commit("a.txt", "three");
    let ahead = target.describe().refs;
    let (forward, diverged) = compare(&target.repo, &target.take(&source)).unwrap();
    forward.apply(&target.repo).unwrap();
    assert!(diverged.is_empty() && target.describe().refs == ahead);

    source.commit("b.txt", "other");
    source.commit("b.txt", "more");
    let (_, diverged) = compare(&target.repo, &target.take(&source)).unwrap();
    let named = Diverged {
        kind: "branch".into(),
        name: "main".into(),
        source: Some(2),
        destination: Some(1),
    };
    assert_eq!(diverged, [named]);
}

// PMV-FR-CWJQ: a history with a gap is not used.
#[test]
fn a_part_of_the_history_is_not_enough() {
    let source = copy();
    source.commit("a.txt", "one");
    let target = copy();
    let error = verify(&target.repo, &source.describe()).unwrap_err();
    assert_eq!(error.code, super::super::ERR_DAMAGED);
}

// PMV-FR-NGVA: a submodule goes along with a commit that its remote does not have.
#[test]
fn a_submodule_takes_its_own_commits_along() {
    let part = copy();
    part.commit("p.txt", "part");
    let source = copy();
    source.commit("a.txt", "one");
    let url = part.folder.path().to_str().unwrap();
    let mut added = source.repo.submodule(url, Path::new("libs/part"), true).unwrap();
    added.clone(None).unwrap();
    added.add_finalize().unwrap();
    let inner = Repository::open(source.folder.path().join("libs/part")).unwrap();
    let mut config = inner.config().unwrap();
    config.set_str("user.name", "A").unwrap();
    config.set_str("user.email", "a@example.com").unwrap();
    drop(config);
    let inner = Copy { folder: tempfile::tempdir().unwrap(), repo: inner };
    let by = inner.repo.signature().unwrap();
    let parent = inner.repo.head().unwrap().peel_to_commit().unwrap();
    let own = inner
        .repo
        .commit(Some("HEAD"), &by, &by, "own", &parent.tree().unwrap(), &[&parent])
        .unwrap();
    let mut index = source.repo.index().unwrap();
    index.add_path(Path::new("libs/part")).unwrap();
    index.write().unwrap();
    source.commit("a.txt", "two");

    let target = copy();
    let code = target.take(&source);
    settle_new(&target.repo, &code).unwrap();
    let found = submodules(&source.repo);
    assert_eq!(found.iter().map(|(path, _)| path.as_str()).collect::<Vec<_>>(), ["libs/part"]);
    let (repo, made) = open_submodule(&target.repo, "libs/part").unwrap();
    assert!(made);
    let there = Copy { folder: tempfile::tempdir().unwrap(), repo };
    let code = there.take(&inner);
    settle_new(&there.repo, &code).unwrap();
    assert_eq!(there.repo.head().unwrap().target(), Some(own));
    assert!(target.repo.statuses(None).unwrap().is_empty());

    // PMV-FR-MUGP: a later move brings a commit of the submodule that is on no branch.
    inner.repo.set_head_detached(own).unwrap();
    let parent = inner.repo.find_commit(own).unwrap();
    let blob = inner.repo.blob(b"next").unwrap();
    let mut tree = inner.repo.treebuilder(Some(&parent.tree().unwrap())).unwrap();
    tree.insert("p.txt", blob, 0o100644).unwrap();
    let tree = inner.repo.find_tree(tree.write().unwrap()).unwrap();
    let next = inner.repo.commit(Some("HEAD"), &by, &by, "next", &tree, &[&parent]).unwrap();
    let mut index = source.repo.index().unwrap();
    index.add_path(Path::new("libs/part")).unwrap();
    index.write().unwrap();
    source.commit("a.txt", "three");
    let (forward, _) = compare(&target.repo, &target.take(&source)).unwrap();
    forward.apply(&target.repo).unwrap();
    there.take(&inner);
    follow_parents(&target.repo).unwrap();
    assert_eq!(there.repo.head().unwrap().target(), Some(next));
    let file = target.folder.path().join("libs/part/p.txt");
    assert_eq!(std::fs::read_to_string(file).unwrap(), "next");
    assert!(target.repo.statuses(None).unwrap().is_empty());
}

// PMV-FR-CWJQ: a link in the files of the other side does not lead a submodule out of
// the project.
#[cfg(unix)]
#[test]
fn a_submodule_stays_in_the_project() {
    let (project, other) = (copy(), copy());
    other.commit("a.txt", "mine");
    let root = project.folder.path();
    std::os::unix::fs::symlink(other.folder.path(), root.join("link")).unwrap();
    for path in ["link", "../other", "."] {
        assert_eq!(folder_of(&project.repo, path).unwrap_err().code, super::super::ERR_DAMAGED);
        assert!(open_submodule(&project.repo, path).is_err(), "{path}");
    }
    assert!(folder_of(&project.repo, "libs/one").is_ok());
}

// PMV-FR-DGKE, PMV-FR-ALGR: no remote carries a credential to the other side.
#[test]
fn a_remote_loses_its_credential() {
    for (url, clean) in [
        ("https://me:secret@h/x.git", "https://h/x.git"),
        ("HTTPS://secret@h/x.git", "HTTPS://h/x.git"),
        ("ssh://git:secret@h:22/x", "ssh://git@h:22/x"),
        ("ssh://git@h/x", "ssh://git@h/x"),
        ("git@h:x.git", "git@h:x.git"),
        ("https://h/a@b", "https://h/a@b"),
        ("file:///work/x", "file:///work/x"),
    ] {
        assert_eq!(without_credential(url), clean);
    }
    let source = copy();
    source.commit("a.txt", "one");
    let mut config = source.repo.config().unwrap();
    config.set_str("branch.main.remote", "https://secret@h/x").unwrap();
    config.set_str("branch.main.merge", "refs/heads/main").unwrap();
    let sent = serde_json::to_string(&source.describe()).unwrap();
    assert!(sent.contains("refs/heads/main") && !sent.contains("secret"), "{sent}");
}

// PMV-FR-HZLH: a pack that an end of the program broke off is not the pack.
#[test]
fn a_pack_has_its_name_only_when_it_is_whole() {
    let source = copy();
    source.commit("a.txt", "one");
    let folder = tempfile::tempdir().unwrap();
    let folder = folder.path().canonicalize().unwrap();
    let fs = FsAccess::builder().allow_root(&folder).build().unwrap();
    std::fs::write(folder.join("pack.new"), "a part").unwrap();
    assert!(pack(&source.repo, &source.describe(), &[], &fs, &folder.join("pack")).unwrap());
    assert!(std::fs::read(folder.join("pack")).unwrap().starts_with(b"PACK"));
    assert!(!folder.join("pack.new").exists());
}
