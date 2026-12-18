//! The doubles of the git branch exchange that tests of other modules share:
//! a remote that is a bare repository on disk, a working copy, and the agent's
//! side of the branch.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use git2::Repository;
use tempfile::TempDir;

use super::*;

/// A remote that is a bare repository on disk, with an optional fake token
/// to prove that no secret reaches an error or a record.
pub(crate) struct BareRemote {
    pub(crate) path: PathBuf,
    pub(crate) token: Option<&'static str>,
    pub(crate) calls: Mutex<u32>,
}

impl ExchangeRemote for BareRemote {
    fn endpoint(&self, _directory: &Path) -> Result<ExchangeEndpoint, ExchangeError> {
        *self.calls.lock().unwrap() += 1;
        Ok(ExchangeEndpoint {
            transfer_url: self.path.to_string_lossy().into_owned(),
            repository_url: "https://github.com/acme/widgets.git".to_string(),
            token: self.token.map(|t| SecretString::new(t.to_string())),
        })
    }
}

pub(crate) struct Fixture {
    pub(crate) _dirs: (TempDir, TempDir, TempDir),
    pub(crate) work: PathBuf,
    pub(crate) remote: BareRemote,
    /// A clone of the remote, where the "agent" works.
    pub(crate) agent: PathBuf,
}

pub(crate) fn write(root: &Path, path: &str, text: &str) {
    let full = root.join(path);
    std::fs::create_dir_all(full.parent().unwrap()).unwrap();
    std::fs::write(full, text).unwrap();
}

pub(crate) fn read(root: &Path, path: &str) -> Option<String> {
    std::fs::read_to_string(root.join(path)).ok()
}

/// Removes a test directory and everything in it, if it exists.
pub(crate) fn clear(dir: &Path) {
    let _ = std::fs::remove_dir_all(dir);
}

/// Makes a symbolic link at `root/path` that points at `target`.
#[cfg(unix)]
pub(crate) fn link(root: &Path, path: &str, target: &str) {
    std::os::unix::fs::symlink(target, root.join(path)).unwrap();
}

/// True when nothing, not even a dangling link, exists at `root/path`.
pub(crate) fn absent(root: &Path, path: &str) -> bool {
    std::fs::symlink_metadata(root.join(path)).is_err()
}

pub(crate) fn commit_all(repo: &Repository, message: &str) -> git2::Oid {
    let mut index = repo.index().unwrap();
    index.add_all(["*"].iter(), git2::IndexAddOption::DEFAULT, None).unwrap();
    index.update_all(["*"].iter(), None).unwrap();
    index.write().unwrap();
    let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
    let signature = git2::Signature::now("t", "t@example.com").unwrap();
    let parents: Vec<git2::Commit> =
        repo.head().ok().and_then(|h| h.peel_to_commit().ok()).into_iter().collect();
    let parents: Vec<&git2::Commit> = parents.iter().collect();
    repo.commit(Some("HEAD"), &signature, &signature, message, &tree, &parents).unwrap()
}

pub(crate) fn fixture() -> Fixture {
    let work_dir = TempDir::new().unwrap();
    let bare_dir = TempDir::new().unwrap();
    let agent_dir = TempDir::new().unwrap();
    Repository::init_bare(bare_dir.path()).unwrap();
    let repo = Repository::init(work_dir.path()).unwrap();
    write(work_dir.path(), "README.md", "hello\n");
    write(work_dir.path(), "src/lib.rs", "fn a() {}\n");
    write(work_dir.path(), ".gitignore", "target/\n");
    commit_all(&repo, "base");
    Fixture {
        work: work_dir.path().to_path_buf(),
        remote: BareRemote {
            path: bare_dir.path().to_path_buf(),
            token: None,
            calls: Mutex::new(0),
        },
        agent: agent_dir.path().to_path_buf(),
        _dirs: (work_dir, bare_dir, agent_dir),
    }
}

pub(crate) fn no_ignore(_: &str) -> bool {
    false
}

/// The agent's side: clone the exchange branch, commit, and push.
pub(crate) fn agent_pushes(f: &Fixture, ticket: &ExchangeTicket, edits: &[(&str, Option<&str>)]) {
    push_to_branch(&f.remote.path, &f.agent, &ticket.branch, edits);
}

/// Clone `branch` of the bare repository at `remote` into `scratch`, make the
/// edits (`None` removes the file), commit them, and push the branch.
pub(crate) fn push_to_branch(
    remote: &Path,
    scratch: &Path,
    branch: &str,
    edits: &[(&str, Option<&str>)],
) {
    let _ = std::fs::remove_dir_all(scratch);
    let clone = git2::build::RepoBuilder::new()
        .branch(branch)
        .clone(&remote.to_string_lossy(), scratch)
        .unwrap();
    for (path, text) in edits {
        match text {
            Some(text) => write(scratch, path, text),
            None => std::fs::remove_file(scratch.join(path)).unwrap(),
        }
    }
    commit_all(&clone, "agent work");
    let mut origin = clone.find_remote("origin").unwrap();
    let refspec = format!("refs/heads/{branch}:refs/heads/{branch}");
    origin.push(&[refspec.as_str()], None).unwrap();
}

pub(crate) fn head_of(dir: &Path) -> git2::Oid {
    Repository::open(dir).unwrap().head().unwrap().target().unwrap()
}

pub(crate) fn remote_branch(f: &Fixture, branch: &str) -> Option<git2::Oid> {
    let bare = Repository::open_bare(&f.remote.path).unwrap();
    let target = bare.find_reference(&format!("refs/heads/{branch}")).ok()?.target();
    target
}
