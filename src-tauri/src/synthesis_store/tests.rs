//! Tests of the branch name and path rules, and the fixtures that the tests of
//! the other modules use.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use git2::Repository;

use super::*;
use crate::fs::{FsAccess, RootFs};

/// A temporary world: a repository with one commit, a place for the hidden
/// worktree, and the file instance that allows both.
pub(crate) struct World {
    pub dir: tempfile::TempDir,
    pub repo_path: PathBuf,
    pub base: PathBuf,
    pub content: RootFs,
}

impl World {
    pub fn new() -> World {
        let dir = tempfile::tempdir().expect("temporary directory");
        let root = dir.path().canonicalize().expect("canonical");
        let repo_path = root.join("project");
        let base = root.join("short");
        std::fs::create_dir_all(&repo_path).unwrap();
        std::fs::create_dir_all(&base).unwrap();
        init_repo(&repo_path);
        let access = FsAccess::builder()
            .allow_root(&repo_path)
            .allow_root(&base)
            .build()
            .expect("file instance");
        let content = RootFs::new(repo_path.clone(), Arc::new(access));
        World { dir, repo_path, base, content }
    }

    pub fn repo(&self) -> Repository {
        Repository::open(&self.repo_path).expect("open")
    }

    pub fn store_dir(&self) -> PathBuf {
        store_dir_in(&self.base, &self.repo_path)
    }

    pub fn write(&self, rel: &str, text: &str) {
        let path = self.repo_path.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    pub fn commit_all(&self, message: &str) {
        commit_everything(&self.repo(), message);
    }
}

pub(crate) fn init_repo(root: &Path) -> Repository {
    let repo = Repository::init(root).expect("init");
    {
        let mut config = repo.config().expect("config");
        config.set_str("user.name", "Test Author").unwrap();
        config.set_str("user.email", "test@example.com").unwrap();
        config.set_str("core.excludesFile", "").unwrap();
        config.set_str("core.autocrlf", "false").unwrap();
    }
    std::fs::write(root.join("README.md"), "seed\n").unwrap();
    commit_everything(&repo, "seed");
    repo
}

pub(crate) fn commit_everything(repo: &Repository, message: &str) {
    let mut index = repo.index().expect("index");
    index.add_all(["*"].iter(), git2::IndexAddOption::DEFAULT, None).expect("add");
    index.update_all(["*"].iter(), None).expect("update");
    index.write().expect("write");
    let tree = repo.find_tree(index.write_tree().expect("tree")).expect("tree");
    let signature = repo.signature().expect("signature");
    let parents: Vec<git2::Commit<'_>> =
        repo.head().ok().and_then(|head| head.peel_to_commit().ok()).into_iter().collect();
    let refs: Vec<&git2::Commit<'_>> = parents.iter().collect();
    repo.commit(Some("HEAD"), &signature, &signature, message, &tree, &refs).expect("commit");
}

/// A bare repository to push to, and the name of the remote in `repo`.
pub(crate) fn add_bare_remote(repo: &Repository, dir: &Path) -> PathBuf {
    let bare = dir.join("remote.git");
    Repository::init_bare(&bare).expect("bare");
    repo.remote("origin", bare.to_str().unwrap()).expect("remote");
    bare
}

// SBS-FR-DNXA, SBS-FR-CKMA:
#[test]
fn the_storage_branch_is_told_from_stream_branches() {
    assert!(is_store_branch_name("synthesis"));
    assert!(is_store_branch_name("origin/synthesis"));
    assert!(!is_store_branch_name("synthesis-work/stream/x"));
    assert!(!is_store_branch_name("origin/synthesis/stream/x"));
    assert!(!is_store_branch_name("main"));
    assert!(is_store_worktree_name("synthesis-store"));
    assert!(!is_store_worktree_name("w1a2b"));
}

// SBS-FR-TFAB:
#[test]
fn the_hidden_worktree_stands_under_the_short_data_root_by_repository() {
    let base = Path::new("/data/.synthesis");
    let first = store_dir_in(base, Path::new("/work/one"));
    let second = store_dir_in(base, Path::new("/work/two"));
    assert_ne!(first, second);
    assert_eq!(first.parent(), Some(base.join("sy").as_path()));
    assert_eq!(first, store_dir_in(base, Path::new("/work/one")));
    assert!(is_store_worktree_path(&first));
    assert!(!is_store_worktree_path(Path::new("/work/one")));
}

// SBS-FR-LGYN, SBS-FR-PCHW:
#[test]
fn a_co_located_project_has_its_own_folder_inside_the_store() {
    let store = Path::new("/data/.synthesis/sy/abc");
    assert_eq!(store_root_in(store, Path::new("")), store);
    assert_eq!(store_root_in(store, Path::new("apps/web")), store.join("apps/web"));
}

/// The drafts that the code under test shares, in place of a store thread.
pub(crate) struct ShareLog(std::sync::mpsc::Receiver<sync::Msg>);

impl ShareLog {
    pub(crate) fn install(app: &tauri::AppHandle<tauri::test::MockRuntime>) -> ShareLog {
        use crate::project_scope::ProjectStores as _;
        use tauri::Manager as _;
        if app.try_project_store::<state::SynthesisState>().is_none() {
            app.manage(state::SynthesisState::default());
        }
        let (worker, messages) = sync::Worker::recording();
        app.project_store::<state::SynthesisState>().install_worker(Some(worker));
        ShareLog(messages)
    }

    /// The ids that were shared since the last call, with `*` for a share of
    /// every draft.
    pub(crate) fn take(&self) -> Vec<String> {
        let ids = self.0.try_iter().filter_map(|message| match message {
            sync::Msg::Share(id) => Some(id),
            sync::Msg::ShareAll => Some("*".to_string()),
            _ => None,
        });
        ids.collect()
    }
}
