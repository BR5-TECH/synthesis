//! Two Git helpers that several scenarios share.

/// Write one file into a working copy and commit everything there.
pub(super) fn commit_file(repo: &git2::Repository, path: &str, content: &str, message: &str) {
    let workdir = repo.workdir().expect("a working copy").to_path_buf();
    std::fs::write(workdir.join(path), content).unwrap();
    let mut index = repo.index().expect("index");
    index.add_all(["*"].iter(), git2::IndexAddOption::DEFAULT, None).expect("add");
    index.update_all(["*"].iter(), None).expect("update");
    index.write().expect("write");
    let tree = repo.find_tree(index.write_tree().expect("tree")).expect("tree");
    let signature = repo.signature().expect("signature");
    let head = repo.head().unwrap().peel_to_commit().unwrap();
    repo.commit(Some("HEAD"), &signature, &signature, message, &tree, &[&head]).expect("commit");
}

pub(super) fn tip(repo: &git2::Repository, branch: &str) -> git2::Oid {
    repo.find_branch(branch, git2::BranchType::Local)
        .expect("branch")
        .get()
        .peel_to_commit()
        .expect("commit")
        .id()
}
