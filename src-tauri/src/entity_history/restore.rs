//! The restore of a version as one new commit (HIS-FR-06, HIS-FR-CZIK,
//! HIS-FR-MRTD, HIS-FR-YHPA).

use std::path::{Path, PathBuf};

use git2::{ErrorCode, Status};
use serde::Serialize;

use super::detail::{bytes_of, find};
use super::walk::{file_in, short, walk_of};
use super::*;
use crate::fs::{FsError, RootFs};

/// What `restore_version` returns.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoredVersion {
    pub commit_id: String,
    pub short_id: String,
}

/// A restore that passed every check: what it writes and where.
pub(super) struct Plan {
    path: PathBuf,
    content: Vec<u8>,
    message: String,
}

/// HIS-FR-MRTD: the checks of a restore. It writes nothing.
pub(super) fn plan(root: &RootFs, entity_id: &str, hash: &str) -> Result<Plan, String> {
    let refused = |code: &str| Err(code.to_string());
    let entity = Entity::open(root, entity_id)?;
    let member = entity.member();
    let repo = &member.repo;
    if !member.is_main() {
        return refused(ERR_IN_SUBMODULE);
    }
    if repo.head_detached().unwrap_or(false) {
        return refused(ERR_DETACHED_HEAD);
    }
    let walk = walk_of(&entity)?;
    let version = &walk.versions[find(&walk, hash)?];
    let Some(content) = bytes_of(repo, version.blob)? else {
        return refused(ERR_VERSION_HAS_NO_FILE);
    };
    match repo.status_file(Path::new(&entity.spec)) {
        Ok(Status::CURRENT) => {}
        // Neither HEAD, the index, nor the working tree holds the file.
        Err(e) if e.code() == ErrorCode::NotFound => {}
        Ok(_) => return refused(ERR_UNCOMMITTED_CHANGES),
        Err(e) => return Err(format!("failed to read the file status: {}", e.message())),
    }
    let head = repo.head().and_then(|head| head.peel_to_tree()).map_err(|e| e.to_string())?;
    if file_in(&head, &entity.spec) == version.blob {
        return refused(ERR_NOTHING_TO_RESTORE);
    }
    crate::artifacts::check_flow_body(root, entity_id, &String::from_utf8_lossy(&content))?;
    let name = entity_id.rsplit('/').next().unwrap_or(entity_id);
    Ok(Plan {
        path: crate::fs::resolve_under(root.path(), entity_id).map_err(|e| e.to_string())?,
        content,
        message: format!("Restore {name} to version {}", version.shown.short_hash),
    })
}

/// Write the version and commit that one path.
pub fn restore_in(root: &RootFs, entity_id: &str, hash: &str) -> Result<RestoredVersion, String> {
    let plan = plan(root, entity_id, hash)?;
    let before = match root.read_bytes(&plan.path) {
        Ok(bytes) => Some(bytes),
        Err(FsError::NotFound { .. }) => None,
        Err(e) => return Err(e.to_string()),
    };
    root.write_bytes_atomic(&plan.path, &plan.content).map_err(|e| e.to_string())?;
    match crate::git::commit_exact_paths(root, &plan.message, &[entity_id.to_string()]) {
        Ok(made) => {
            Ok(RestoredVersion { short_id: short(&made.commit_id), commit_id: made.commit_id })
        }
        Err(reason) => {
            // HIS-FR-YHPA: no commit, so the file is as it was.
            let undone = match before {
                Some(bytes) => root.write_bytes_atomic(&plan.path, &bytes),
                None => root.access().delete_path(&plan.path, false),
            };
            Err(match undone {
                Ok(()) => reason,
                Err(e) => format!("{reason}. The file could not be put back: {e}"),
            })
        }
    }
}
