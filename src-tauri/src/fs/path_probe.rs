//! FSA-FR-19 exception, deliberate and narrow: questions about a path that
//! lies outside every root an `FsAccess` instance holds, by construction.
//!
//! A CLI binary that the user named or that detection found on `PATH`
//! (AII-FR-05, OSM-FR-EZKW) stands anywhere on the machine, and so does a
//! vendor's own login folder (AIC-FR-30) or another worktree of the repository.
//! The shared instance would refuse every real path of that kind. Each probe
//! asks the operating system for the kind of the entry or its mode bits, and
//! nothing else. It reads no content and changes nothing.
//!
//! A path that an instance can reach is asked through the instance instead
//! (`FsAccess::is_dir`, `FsAccess::is_file`, `FsAccess::exists`).

use std::path::{Path, PathBuf};

/// Whether a regular file stands at `path`, following links.
pub fn probe_is_file(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|meta| meta.is_file())
}

/// Whether a directory stands at `path`, following links.
pub fn probe_is_dir(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|meta| meta.is_dir())
}

/// The text of one small file of the author that the author named, such as a key
/// file or the SSH configuration. `~` is the home folder.
pub fn read_user_text(path: &str, most_bytes: u64) -> Option<String> {
    let path = match path.strip_prefix("~/") {
        Some(below) => dirs::home_dir()?.join(below),
        None => std::path::PathBuf::from(path),
    };
    let meta = std::fs::metadata(&path).ok()?;
    if !meta.is_file() || meta.len() > most_bytes {
        return None;
    }
    std::fs::read_to_string(&path).ok()
}

/// The folders in one folder that the author chooses a project from
/// (`RNV-remote-environments.md` RNV-FR-FLDR).
pub struct UserFolder {
    /// The folder with no link and no `..` in its path.
    pub path: std::path::PathBuf,
    /// The names, sorted. A hidden folder is not in the list.
    pub folders: Vec<String>,
    /// The names of the files, on the same terms.
    pub files: Vec<String>,
}

/// List one folder, following links. No content is read.
pub fn list_user_folder(path: &Path) -> std::io::Result<UserFolder> {
    let path = std::fs::canonicalize(path)?;
    let (mut folders, mut files) = (Vec::new(), Vec::new());
    for entry in std::fs::read_dir(&path)?.flatten() {
        let Ok(name) = entry.file_name().into_string() else { continue };
        if name.starts_with('.') {
            continue;
        }
        let kind = if probe_is_dir(&entry.path()) { &mut folders } else { &mut files };
        kind.push(name);
    }
    folders.sort_by_key(|name| name.to_lowercase());
    files.sort_by_key(|name| name.to_lowercase());
    Ok(UserFolder { path, folders, files })
}

/// Whether any entry stands at `path`: a file, a directory, or a link, also a
/// link whose target is not there. The entry itself is read and no link is
/// followed.
pub fn probe_exists(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok()
}

/// Whether `path` is a file that this process may execute, following links.
/// On a platform with no mode bits, a regular file is enough.
#[cfg(unix)]
pub fn probe_is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path)
        .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
}

/// Whether `path` is a file that this process may execute, following links.
/// On a platform with no mode bits, a regular file is enough.
#[cfg(not(unix))]
pub fn probe_is_executable(path: &Path) -> bool {
    probe_is_file(path)
}

/// `path` with each link resolved, or `path` itself where nothing stands there.
pub fn real_path(path: impl AsRef<Path>) -> PathBuf {
    let path = path.as_ref();
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    // AII-FR-05, OSM-FR-EZKW: a binary is an executable regular file. A
    // directory, an absent path, and on Unix a file without an execute bit
    // are not.
    #[test]
    fn a_binary_is_an_executable_regular_file() {
        let root = tempfile::tempdir().unwrap();
        let binary = root.path().join("tool");
        std::fs::write(&binary, b"#!/bin/sh\n").unwrap();
        assert!(probe_is_file(&binary));
        assert!(!probe_is_dir(&binary));
        assert!(probe_is_dir(root.path()));
        assert!(probe_exists(&binary) && !probe_exists(&root.path().join("absent")));
        assert!(!probe_is_executable(root.path()), "a directory is not a binary");
        assert!(!probe_is_executable(&root.path().join("absent")));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert!(!probe_is_executable(&binary), "no execute bit yet");
            std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o755)).unwrap();
            assert!(probe_is_executable(&binary));
        }
    }

    // FSA-FR-19: a probe follows a link to a directory where the guarded
    // instance does not, and a link whose target is gone still exists.
    #[cfg(unix)]
    #[test]
    fn a_probe_follows_links_and_the_instance_does_not() {
        let root = tempfile::tempdir().unwrap();
        let target = root.path().join("target");
        std::fs::create_dir(&target).unwrap();
        let link = root.path().join("link");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        let fs = crate::fs::FsAccess::builder().allow_root(root.path()).build().unwrap();
        assert!(probe_is_dir(&link), "the probe follows the link");
        assert!(!fs.is_dir(&link), "the instance does not");

        let dangling = root.path().join("dangling");
        std::os::unix::fs::symlink(root.path().join("gone"), &dangling).unwrap();
        assert!(probe_exists(&dangling) && !probe_is_dir(&dangling) && !probe_is_file(&dangling));
    }
}
