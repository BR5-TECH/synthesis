//! A computer that has a project, for the tests of a move.

use std::path::Path;

use super::records::Shelves;
use super::Ground;

/// One computer with the project.
pub struct Computer {
    pub folder: tempfile::TempDir,
    pub ground: Ground,
}

pub fn computer(name: &str) -> Computer {
    copy_on(tempfile::tempdir().unwrap(), name)
}

pub fn copy_on(folder: tempfile::TempDir, name: &str) -> Computer {
    let root = folder.path().canonicalize().unwrap();
    let anchor = root.join(name);
    for made in [anchor.clone(), root.join("short"), root.join("data")] {
        std::fs::create_dir_all(made).unwrap();
    }
    let repo = git2::Repository::init(&anchor).unwrap();
    let mut config = repo.config().unwrap();
    config.set_str("user.name", "A").unwrap();
    config.set_str("user.email", "a@example.com").unwrap();
    std::fs::write(anchor.join("spec.md"), "# Spec").unwrap();
    let mut index = repo.index().unwrap();
    index.add_path(Path::new("spec.md")).unwrap();
    index.write().unwrap();
    let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
    let by = repo.signature().unwrap();
    repo.commit(Some("HEAD"), &by, &by, "x", &tree, &[]).unwrap();
    crate::synthesis_store::repo::create_orphan_branch(&repo).unwrap();
    let ground =
        Ground::at(&anchor, Path::new(""), &root.join("short"), &root.join("data")).unwrap();
    let store = Shelves::new(&ground).store();
    crate::synthesis_store::repo::ensure_worktree(&ground.fs, &repo, &store).unwrap();
    Computer { folder, ground }
}

impl Computer {
    pub fn put(&self, name: &str, text: &str) {
        let path = Shelves::new(&self.ground).path(name).unwrap();
        self.ground.fs.write_text_atomic(path, text).unwrap();
    }

    pub fn get(&self, name: &str) -> Option<String> {
        let path = Shelves::new(&self.ground).path(name).unwrap();
        self.ground.fs.read_text(path).ok()
    }

    pub fn remove(&self, name: &str) {
        std::fs::remove_file(Shelves::new(&self.ground).path(name).unwrap()).unwrap();
    }
}
