//! The check of an execution directory, which each adapter makes before it
//! uses the directory (EAC-FR-06).

use std::path::{Path, PathBuf};

use super::DirectoryProblem;
use crate::fs::{EntryKind, FsAccess, FsError};

/// EAC-FR-06: `path` in its canonical spelling. Routed through `FsAccess`
/// rather than a bare path predicate, so a directory outside the session's
/// allowlist is refused here.
pub fn execution_directory(fs: &FsAccess, path: &Path) -> Result<PathBuf, DirectoryProblem> {
    let info = fs.file_info(path).map_err(|error| match error {
        FsError::NotFound { .. } => DirectoryProblem::Missing,
        FsError::NotADirectory { .. } => DirectoryProblem::NotADirectory,
        _ => DirectoryProblem::Inaccessible,
    })?;
    if info.kind != EntryKind::Dir {
        return Err(DirectoryProblem::NotADirectory);
    }
    // EAC-FR-02 states the execution directory is a **canonical** one, and
    // EAC-FR-ZKMR is the first rule to depend on it: a container is given this
    // path, and Git resolves the repository through paths in canonical form.
    Ok(crate::changes::canonicalize_lenient(path))
}
