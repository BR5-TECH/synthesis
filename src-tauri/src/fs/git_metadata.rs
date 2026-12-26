//! FSA-FR-MJWX: no write reaches the metadata of a Git repository of the author.
//!
//! A file in `.git/hooks` runs at the next commit of the author, and a line in
//! `.git/config` can name a program that Git starts. So a caller that composes a
//! path, an agent among them, must not write there. The folders that the
//! application owns are exempt, because it keeps checkouts of its own there.

use std::path::{Component, Path};

use super::access::FsAccess;
use super::error::FsError;
use super::FsResult;

/// Characters that some file systems ignore in a name, as Git lists them.
fn is_ignored(c: char) -> bool {
    matches!(c, '\u{200c}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{206a}'..='\u{206f}' | '\u{feff}')
}

/// Whether a file system can take `part` for `.git`: in another letter case, with
/// dots or spaces at its end, with the name of a stream after it, as its short
/// name, or with characters that count for nothing.
pub fn names_git_metadata(part: &str) -> bool {
    let plain: String = part.chars().filter(|c| !is_ignored(*c)).collect();
    let name = plain.split(':').next().unwrap_or_default().trim_end_matches(['.', ' ']);
    name.eq_ignore_ascii_case(".git") || name.eq_ignore_ascii_case("git~1")
}

impl FsAccess {
    /// Refuse a write whose path goes into, or is, a `.git` entry below the root
    /// that contains it. It reads the disk only to follow links, where the
    /// instance follows them.
    pub(super) fn deny_git_metadata(&self, path: &Path) -> FsResult<()> {
        self.deny_git_below_root(&Self::normalize(path))?;
        if self.follow_symlinks {
            // A path that does not resolve is refused by the gate of its operation.
            if let Ok(resolved) = self.resolve_target(path) {
                self.deny_git_below_root(&resolved)?;
            }
        }
        Ok(())
    }

    fn deny_git_below_root(&self, path: &Path) -> FsResult<()> {
        let own = self.owned_roots.iter().map(|root| root.as_path()).chain(self.session_temp_dir());
        if own.into_iter().any(|root| path.starts_with(root)) {
            return Ok(());
        }
        let below = self.roots.iter().filter_map(|root| path.strip_prefix(root).ok());
        let Some(below) = below.min_by_key(|rest| rest.components().count()) else {
            return Ok(());
        };
        // A backslash is a separator on Windows and a part of a name elsewhere.
        let is_git = |part: Component<'_>| {
            part.as_os_str().to_string_lossy().split('\\').any(names_git_metadata)
        };
        match below.components().any(is_git) {
            true => Err(FsError::GitMetadata { path: path.to_path_buf() }),
            false => Ok(()),
        }
    }
}
