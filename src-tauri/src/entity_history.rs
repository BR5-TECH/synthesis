//! The versions of one artifact (`HIS-history.md`): the list, the content of
//! one version beside another, and the restore of a version as one new commit.
//!
//! Git is the only source. The list of one `HEAD` commit never changes, so the
//! module keeps the last lists in memory and stores nothing (HIS-FR-09).

mod commands;
mod detail;
mod restore;
mod walk;

pub use commands::*;
pub use detail::{load_detail, CompareTo, DetailKind, FlowReference, VersionDetail};
pub use restore::{restore_in, RestoredVersion};
pub use walk::{list_versions_in, EntityVersion, EntityVersions, VersionStatus};

use crate::changes::repo_set::RepoSet;
use crate::fs::RootFs;

/// HIS-FR-EPWC: the hash names no version of the list.
pub const ERR_UNKNOWN_VERSION: &str = "unknown_version";
/// HIS-FR-MRTD: the refusals of a restore.
pub const ERR_VERSION_HAS_NO_FILE: &str = "version_has_no_file";
pub const ERR_UNCOMMITTED_CHANGES: &str = "uncommitted_changes";
pub const ERR_NOTHING_TO_RESTORE: &str = "nothing_to_restore";
pub const ERR_DETACHED_HEAD: &str = "detached_head";
pub const ERR_IN_SUBMODULE: &str = "in_submodule";

/// One artifact in the repository that owns it (HIS-FR-02, HIS-FR-08).
struct Entity {
    set: RepoSet,
    /// The index of the owner in `set`.
    owner: usize,
    /// The path inside that repository.
    spec: String,
}

impl Entity {
    fn open(root: &RootFs, entity_id: &str) -> Result<Entity, String> {
        crate::fs::resolve_inside(root, entity_id)
            .map_err(|_| crate::library::ERR_PATH_ESCAPES_ROOT.to_string())?;
        let set = RepoSet::open(root)?;
        let owner = set.owner_index(entity_id);
        let spec = set.members[owner].to_repo(entity_id);
        Ok(Entity { set, owner, spec })
    }

    fn member(&self) -> &crate::changes::repo_set::Member {
        &self.set.members[self.owner]
    }
}

#[cfg(test)]
mod tests;
