//! The files of the execution directory, served to an ACP agent
//! (EAP-FR-SPMT, EAP-FR-TZJK).
//!
//! Every access goes through an `FsAccess` rooted at the execution directory
//! that follows symbolic links and checks each hop (FSA-FR-27), so a path that
//! leaves the directory through a link is refused as a path outside it.

use std::path::{Path, PathBuf};

use crate::fs::{FsAccess, FsError};

/// The largest file an agent reads in one request.
const MAX_READ_BYTES: u64 = 16 * 1024 * 1024;

/// JSON-RPC: invalid params (EAP-FR-SPMT).
pub(super) const INVALID_PARAMS: i64 = -32602;
/// JSON-RPC: an internal error, for a file that could not be read or written.
pub(super) const INTERNAL_ERROR: i64 = -32603;

/// Why a request of the agent was not served.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum FsRefusal {
    /// EAP-FR-SPMT: the path is not absolute.
    NotAbsolute,
    /// EAP-FR-SPMT: the path does not resolve inside the workspace root.
    OutsideRoot,
    /// EAP-FR-TZJK: the path names `.git` or something inside it.
    GitMetadata,
    /// The file could not be read or written. The kind of the failure alone.
    Failed(&'static str),
}

impl FsRefusal {
    /// The JSON-RPC error code and message. The message names no path.
    pub(super) fn rpc(&self) -> (i64, String) {
        match self {
            FsRefusal::NotAbsolute => (INVALID_PARAMS, "the path is not absolute".into()),
            FsRefusal::OutsideRoot => {
                (INVALID_PARAMS, "the path is outside the workspace root".into())
            }
            FsRefusal::GitMetadata => {
                (INVALID_PARAMS, "the repository metadata is not served".into())
            }
            FsRefusal::Failed(kind) => (INTERNAL_ERROR, format!("the file access failed: {kind}")),
        }
    }

    /// Whether the refusal is one of the path rules, which give a
    /// `diagnostic` activity (EAP-FR-SPMT).
    pub(super) fn is_path_rule(&self) -> bool {
        !matches!(self, FsRefusal::Failed(_))
    }

    pub(super) fn code(&self) -> &'static str {
        match self {
            FsRefusal::NotAbsolute => "not_absolute",
            FsRefusal::OutsideRoot => "outside_root",
            FsRefusal::GitMetadata => "git_metadata",
            FsRefusal::Failed(kind) => kind,
        }
    }
}

/// The execution directory as the agent names it.
pub(super) struct ServedWorkspace {
    access: FsAccess,
    host_root: PathBuf,
    /// The workspace root: the path the agent names the directory by
    /// (EAP-FR-MVLQ).
    root: String,
}

fn failed(error: &FsError) -> FsRefusal {
    match error {
        FsError::EscapesAllowedRoots { .. } | FsError::SymlinkCycle { .. } => {
            FsRefusal::OutsideRoot
        }
        other => FsRefusal::Failed(other.kind_name()),
    }
}

/// EAP-FR-TZJK: whether a path component names the repository metadata, in
/// any letter case (a case-insensitive file system maps `.GIT` to `.git`).
fn is_git(part: &str) -> bool {
    part.eq_ignore_ascii_case(".git")
}

/// The kind of a failed build, which names no path.
fn build_failure(error: &crate::fs::FsAccessBuildError) -> &'static str {
    use crate::fs::FsAccessBuildError as E;
    match error {
        E::NoRoots => "no_roots",
        E::RootNotADirectory { .. } => "root_not_a_directory",
        E::RootNotCanonical { .. } => "root_not_canonical",
        E::SessionTemp(_) => "session_temp",
        E::AppDataDir(_) => "app_data_dir",
        E::MixedProfile => "mixed_profile",
        E::GrantRefused { .. } => "grant_refused",
    }
}

impl ServedWorkspace {
    /// A served workspace of `host_root`, which the agent names `root`.
    pub(super) fn new(host_root: &Path, root: String) -> Result<Self, String> {
        let access = FsAccess::builder()
            .allow_root(host_root)
            .follow_symlinks(true)
            .build()
            .map_err(|e| build_failure(&e).to_string())?;
        Ok(ServedWorkspace { access, host_root: host_root.to_path_buf(), root })
    }

    /// EAP-FR-SPMT, EAP-FR-TZJK: the host path of an agent path, and the path
    /// relative to the workspace root. The rules here are lexical; the link
    /// rule is the `FsAccess` gate's.
    pub(super) fn resolve(&self, path: &str) -> Result<(PathBuf, String), FsRefusal> {
        if !path.starts_with('/') {
            return Err(FsRefusal::NotAbsolute);
        }
        let mut parts: Vec<&str> = Vec::new();
        for part in path.split('/') {
            match part {
                "" | "." => {}
                ".." => {
                    if parts.pop().is_none() {
                        return Err(FsRefusal::OutsideRoot);
                    }
                }
                other => parts.push(other),
            }
        }
        let root: Vec<&str> = self.root.split('/').filter(|p| !p.is_empty()).collect();
        if parts.len() < root.len() || parts[..root.len()] != root[..] {
            return Err(FsRefusal::OutsideRoot);
        }
        let relative = &parts[root.len()..];
        // EAP-FR-TZJK: `.git` in any letter case, as the agent names it.
        if relative.iter().any(|part| is_git(part)) {
            return Err(FsRefusal::GitMetadata);
        }
        let mut host = self.host_root.clone();
        for part in relative {
            host.push(part);
        }
        // EAP-FR-SPMT, EAP-FR-TZJK: where the path lands after its links are
        // followed (a dangling link included) must be inside the root and
        // outside every `.git` folder.
        let target = self.access.resolve_target(&host).map_err(|e| failed(&e))?;
        // The instance holds the root canonical, as the target is.
        let canonical = self.access.roots().first().unwrap_or(&self.host_root);
        let inside = target.strip_prefix(canonical).map_err(|_| FsRefusal::OutsideRoot)?;
        if inside.components().any(|c| is_git(&c.as_os_str().to_string_lossy())) {
            return Err(FsRefusal::GitMetadata);
        }
        Ok((host, relative.join("/")))
    }

    /// EAP-FR-TZJK: read a text file, from the 1-based `line`, at most `limit`
    /// lines.
    pub(super) fn read(
        &self,
        path: &str,
        line: Option<u64>,
        limit: Option<u64>,
    ) -> Result<String, FsRefusal> {
        let (host, _) = self.resolve(path)?;
        let bytes =
            self.access.read_regular_bytes(&host, MAX_READ_BYTES).map_err(|e| failed(&e))?;
        let text = String::from_utf8(bytes).map_err(|_| FsRefusal::Failed("not_utf8"))?;
        if line.is_none() && limit.is_none() {
            return Ok(text);
        }
        let skip = line.unwrap_or(1).saturating_sub(1) as usize;
        let take = limit.map(|l| l as usize).unwrap_or(usize::MAX);
        let lines: Vec<&str> = text.split_inclusive('\n').skip(skip).take(take).collect();
        Ok(lines.concat())
    }

    /// EAP-FR-TZJK: write a text file, with its missing parent folders. The
    /// answer is the path relative to the workspace root.
    pub(super) fn write(&self, path: &str, content: &str) -> Result<String, FsRefusal> {
        let (host, relative) = self.resolve(path)?;
        if relative.is_empty() {
            return Err(FsRefusal::Failed("is_a_directory"));
        }
        self.access.write_text_atomic(&host, content).map_err(|e| failed(&e))?;
        Ok(relative)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // EAP-FR-SPMT: a root given through a link (macOS `/var` is a link to
    // `/private/var`) still serves the files inside it.
    #[cfg(unix)]
    #[test]
    fn a_root_given_through_a_link_still_serves() {
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().join("real");
        std::fs::create_dir(&real).unwrap();
        std::os::unix::fs::symlink(&real, dir.path().join("alias")).unwrap();
        let served = ServedWorkspace::new(&dir.path().join("alias"), "/workspace".into()).unwrap();
        assert_eq!(served.write("/workspace/a.txt", "x").unwrap(), "a.txt");
        assert_eq!(served.read("/workspace/a.txt", None, None).unwrap(), "x");
    }

    fn served(root: &str) -> (tempfile::TempDir, ServedWorkspace) {
        let dir = tempfile::tempdir().unwrap();
        let canonical = crate::changes::canonicalize_lenient(dir.path());
        let served = ServedWorkspace::new(&canonical, root.to_string()).unwrap();
        (dir, served)
    }

    // EAP-FR-SPMT: a relative path, and a path outside the workspace root,
    // are refused with -32602.
    #[test]
    fn a_relative_or_outside_path_is_refused() {
        let (_dir, served) = served("/workspace");
        assert_eq!(served.read("notes.md", None, None), Err(FsRefusal::NotAbsolute));
        assert_eq!(served.read("/etc/passwd", None, None), Err(FsRefusal::OutsideRoot));
        assert_eq!(
            served.read("/workspace/../etc/passwd", None, None),
            Err(FsRefusal::OutsideRoot)
        );
        assert_eq!(served.read("/workspaces/a", None, None), Err(FsRefusal::OutsideRoot));
        assert_eq!(FsRefusal::OutsideRoot.rpc().0, INVALID_PARAMS);
        assert_eq!(FsRefusal::NotAbsolute.rpc().0, INVALID_PARAMS);
    }

    // EAP-FR-TZJK: `.git` and anything inside it is refused for read and write.
    #[test]
    fn the_git_folder_is_refused_for_read_and_write() {
        let (dir, served) = served("/workspace");
        std::fs::create_dir(dir.path().join(".git")).unwrap();
        std::fs::write(dir.path().join(".git/config"), "x").unwrap();
        assert_eq!(served.read("/workspace/.git/config", None, None), Err(FsRefusal::GitMetadata));
        assert_eq!(served.write("/workspace/.git", "x"), Err(FsRefusal::GitMetadata));
        assert_eq!(served.write("/workspace/a/.git/hooks/x", "x"), Err(FsRefusal::GitMetadata));
        assert_eq!(std::fs::read_to_string(dir.path().join(".git/config")).unwrap(), "x");
    }

    // EAP-FR-SPMT: a symbolic link that leaves the directory is refused as a
    // path outside it.
    #[cfg(unix)]
    #[test]
    fn a_link_out_of_the_directory_is_refused() {
        let (dir, served) = served("/workspace");
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join("secret.txt"), "s").unwrap();
        std::os::unix::fs::symlink(outside.path(), dir.path().join("out")).unwrap();
        assert_eq!(
            served.read("/workspace/out/secret.txt", None, None),
            Err(FsRefusal::OutsideRoot)
        );
        assert_eq!(served.write("/workspace/out/new.txt", "x"), Err(FsRefusal::OutsideRoot));
        assert!(!outside.path().join("new.txt").exists());
    }

    // EAP-FR-TZJK: `line` and `limit` select lines; a write creates the file
    // and its missing parent folders and answers the relative path.
    #[test]
    fn read_honours_line_and_limit_and_write_creates_parents() {
        let (dir, served) = served("/home/me/project");
        std::fs::write(dir.path().join("a.txt"), "one\ntwo\nthree\nfour\n").unwrap();
        assert_eq!(
            served.read("/home/me/project/a.txt", None, None).unwrap(),
            "one\ntwo\nthree\nfour\n"
        );
        assert_eq!(
            served.read("/home/me/project/a.txt", Some(2), Some(2)).unwrap(),
            "two\nthree\n"
        );
        assert_eq!(served.read("/home/me/project/a.txt", Some(4), None).unwrap(), "four\n");
        assert_eq!(served.read("/home/me/project/a.txt", None, Some(1)).unwrap(), "one\n");
        let relative = served.write("/home/me/project/src/deep/new.rs", "fn main() {}").unwrap();
        assert_eq!(relative, "src/deep/new.rs");
        assert_eq!(
            std::fs::read_to_string(dir.path().join("src/deep/new.rs")).unwrap(),
            "fn main() {}"
        );
    }

    // EAP-FR-TZJK: `.git` in any letter case is refused for read and write.
    #[test]
    fn the_git_folder_is_refused_in_any_letter_case() {
        let (dir, served) = served("/workspace");
        std::fs::create_dir(dir.path().join(".git")).unwrap();
        std::fs::write(dir.path().join(".git/config"), "x").unwrap();
        for path in ["/workspace/.GIT/config", "/workspace/.Git/HEAD", "/workspace/a/.gIt/x"] {
            assert_eq!(served.read(path, None, None), Err(FsRefusal::GitMetadata), "{path}");
            assert_eq!(served.write(path, "y"), Err(FsRefusal::GitMetadata), "{path}");
        }
        assert_eq!(std::fs::read_to_string(dir.path().join(".git/config")).unwrap(), "x");
        // A name that only holds `.git` is a plain file.
        assert!(served.write("/workspace/.gitignore", "target\n").is_ok());
        assert!(served.write("/workspace/my.git", "x").is_ok());
    }

    // EAP-FR-TZJK: a link whose target is the `.git` folder, or a file in it,
    // is refused for read and write after the link is followed.
    #[cfg(unix)]
    #[test]
    fn a_link_into_the_git_folder_is_refused() {
        let (dir, served) = served("/workspace");
        std::fs::create_dir(dir.path().join(".git")).unwrap();
        std::fs::write(dir.path().join(".git/config"), "x").unwrap();
        std::os::unix::fs::symlink(".git", dir.path().join("g")).unwrap();
        std::os::unix::fs::symlink(".git/config", dir.path().join("cfg")).unwrap();
        assert_eq!(served.read("/workspace/g/config", None, None), Err(FsRefusal::GitMetadata));
        assert_eq!(served.write("/workspace/g/hooks/pre-commit", "x"), Err(FsRefusal::GitMetadata));
        assert_eq!(served.read("/workspace/cfg", None, None), Err(FsRefusal::GitMetadata));
        assert_eq!(served.write("/workspace/cfg", "y"), Err(FsRefusal::GitMetadata));
        assert_eq!(std::fs::read_to_string(dir.path().join(".git/config")).unwrap(), "x");
        assert!(!dir.path().join(".git/hooks").exists());
    }

    // EAP-FR-SPMT: a dangling link to a place outside the root is refused for
    // write, and nothing is made outside; a write with missing parents inside
    // the root still works.
    #[cfg(unix)]
    #[test]
    fn a_dangling_link_out_of_the_root_is_refused() {
        let (dir, served) = served("/workspace");
        let outside = tempfile::tempdir().unwrap();
        let gone = outside.path().join("not-yet");
        std::os::unix::fs::symlink(&gone, dir.path().join("out")).unwrap();
        assert_eq!(served.write("/workspace/out", "x"), Err(FsRefusal::OutsideRoot));
        assert_eq!(served.write("/workspace/out/deep/new.txt", "x"), Err(FsRefusal::OutsideRoot));
        assert!(!gone.exists());
        assert_eq!(served.write("/workspace/new/deep/a.txt", "x").unwrap(), "new/deep/a.txt");
    }

    // EAP-FR-SPMT: a missing file is a failure, not a path refusal.
    #[test]
    fn a_missing_file_is_a_failure_of_its_own() {
        let (_dir, served) = served("/workspace");
        let refusal = served.read("/workspace/none.txt", None, None).unwrap_err();
        assert!(!refusal.is_path_rule());
        assert_eq!(refusal.rpc().0, INTERNAL_ERROR);
    }
}
