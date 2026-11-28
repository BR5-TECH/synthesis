//! FSA-FR-19 / FSA-FR-23: what kind of entry stands at a path, read through
//! the guarded instance.
//!
//! These replace the `Path` predicates `exists`, `is_dir` and `is_file`, which
//! stat a path outside every guard and follow links on the way. Each one reads
//! the entry itself with [`FsAccess::file_info`] and follows no link, so a link
//! to a directory is not a directory here. A path that the instance refuses or
//! cannot read is not there.
//!
//! The same three are methods of [`RootFs`] too. They shadow the `Path`
//! methods that `RootFs` reaches through `Deref`, so `root.exists()` does not
//! compile and cannot read the root's own path outside the guard.

use std::path::Path;

use super::access::{EntryKind, FsAccess, RootFs};

impl FsAccess {
    /// Whether a directory stands at `path`.
    pub fn is_dir(&self, path: impl AsRef<Path>) -> bool {
        self.file_info(path).is_ok_and(|info| info.kind == EntryKind::Dir)
    }

    /// Whether a regular file stands at `path`.
    pub fn is_file(&self, path: impl AsRef<Path>) -> bool {
        self.file_info(path).is_ok_and(|info| info.kind == EntryKind::File)
    }

    /// Whether any entry stands at `path`: a file, a directory, a link (also
    /// one whose target is not there), or another kind.
    pub fn exists(&self, path: impl AsRef<Path>) -> bool {
        self.file_info(path).is_ok()
    }
}

impl RootFs {
    /// Whether a directory stands at `path`, relative to the root or absolute.
    pub fn is_dir(&self, path: impl AsRef<Path>) -> bool {
        self.file_info(path).is_ok_and(|info| info.kind == EntryKind::Dir)
    }

    /// Whether a regular file stands at `path`, relative to the root or
    /// absolute.
    pub fn is_file(&self, path: impl AsRef<Path>) -> bool {
        self.file_info(path).is_ok_and(|info| info.kind == EntryKind::File)
    }

    /// Whether any entry stands at `path`, relative to the root or absolute.
    pub fn exists(&self, path: impl AsRef<Path>) -> bool {
        self.file_info(path).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // FSA-FR-19, FSA-FR-23: each predicate reads the entry itself, follows no
    // link, and answers false for a path outside the instance's roots.
    #[test]
    fn each_predicate_reads_the_entry_itself_through_the_guard() {
        let root = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let dir = root.path().join("dir");
        let file = root.path().join("file");
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(&file, b"x").unwrap();
        std::fs::write(outside.path().join("other"), b"x").unwrap();
        let fs = FsAccess::builder().allow_root(root.path()).build().unwrap();

        assert!(fs.is_dir(&dir) && !fs.is_file(&dir) && fs.exists(&dir));
        assert!(fs.is_file(&file) && !fs.is_dir(&file) && fs.exists(&file));
        let absent = root.path().join("absent");
        assert!(!fs.is_dir(&absent) && !fs.is_file(&absent) && !fs.exists(&absent));
        let other = outside.path().join("other");
        assert!(!fs.is_file(&other) && !fs.exists(&other), "outside the roots is not there");

        #[cfg(unix)]
        {
            let link = root.path().join("link");
            std::os::unix::fs::symlink(&dir, &link).unwrap();
            assert!(!fs.is_dir(&link), "a link to a directory is not a directory");
            let dangling = root.path().join("dangling");
            std::os::unix::fs::symlink(root.path().join("gone"), &dangling).unwrap();
            assert!(fs.exists(&dangling), "a link whose target is gone is an entry");
            assert!(!fs.is_file(&dangling));
        }
    }

    // FSA-FR-19: the `RootFs` predicates answer relative to the root and
    // shadow the `Path` methods.
    #[test]
    fn the_root_predicates_answer_relative_to_the_root() {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir(root.path().join("dir")).unwrap();
        std::fs::write(root.path().join("file"), b"x").unwrap();
        let root_fs = RootFs::for_root(root.path());
        assert!(root_fs.is_dir("dir") && root_fs.is_file("file") && root_fs.exists("file"));
        assert!(root_fs.is_dir(""), "the root itself is a directory");
        assert!(!root_fs.exists("absent"));
    }
}
