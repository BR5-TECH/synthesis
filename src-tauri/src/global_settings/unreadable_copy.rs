//! GSS-FR-13 / GSS-FR-TVIZ: the copy of an unreadable `synthesis.toml` that is
//! kept before the store is repaired to defaults.

use std::path::{Path, PathBuf};

use super::{GlobalSettingsStore, PersistedState};
use crate::fs::FsError;
use crate::logging::{log_error, log_info, log_warn, Domain, Unpublished, BUFFER};

/// Read `synthesis.toml` into a `PersistedState`, or return defaults when the
/// file is missing or malformed (GSS-FR-13: repair, never panic).
///
/// A file that exists and cannot be read or parsed is copied beside it first
/// (GSS-FR-13). The second value is the path of a copy that is still owed: the
/// copy failed, so each save must try it again before it writes
/// (GSS-FR-TVIZ).
pub(super) fn load_or_default(
    access: &crate::fs::RootFs,
    path: &Path,
) -> (PersistedState, Option<PathBuf>) {
    match access.read_toml::<PersistedState>(path) {
        Ok(state) => (state, None),
        Err(FsError::NotFound { .. }) => (PersistedState::default(), None),
        Err(e) => {
            let copy = copy_path_for(path, &compact_utc_stamp());
            log_warn(
                &Unpublished,
                &BUFFER,
                &[Domain::Backend],
                "global settings repairs an unreadable store to defaults",
                crate::log_fields! {
                    "path" => path.display().to_string(),
                    "error_kind" => e.kind_name(),
                },
            );
            let owed = copy_unreadable(access, path, &copy).err().map(|_| copy);
            (PersistedState::default(), owed)
        }
    }
}

/// GSS-FR-TVIZ: copy `path` to `copy`. A success logs the path of the copy; a
/// failure is an `ERROR` and returns its reason. A source that is gone needs no
/// copy, so it counts as done.
pub(super) fn copy_unreadable(
    access: &crate::fs::RootFs,
    path: &Path,
    copy: &Path,
) -> Result<(), String> {
    match access.access().copy_path(path, copy) {
        Ok(()) => {
            log_info(
                &Unpublished,
                &BUFFER,
                &[Domain::Backend],
                "global settings kept a copy of the unreadable store",
                crate::log_fields! { "copy_path" => copy.display().to_string() },
            );
            Ok(())
        }
        Err(FsError::NotFound { .. }) => {
            log_info(
                &Unpublished,
                &BUFFER,
                &[Domain::Backend],
                "the unreadable global settings store is gone; no copy is needed",
                crate::log_fields! { "path" => path.display().to_string() },
            );
            Ok(())
        }
        Err(e) => {
            log_error(
                &Unpublished,
                &BUFFER,
                &[Domain::Backend],
                "global settings could not copy the unreadable store",
                crate::log_fields! {
                    "path" => path.display().to_string(),
                    "copy_path" => copy.display().to_string(),
                    "error_kind" => e.kind_name(),
                },
            );
            Err(format!(
                "the unreadable synthesis.toml could not be copied to {}: {e}",
                copy.display()
            ))
        }
    }
}

/// GSS-FR-13: `synthesis.toml.unreadable-<stamp>` beside `path`.
pub(super) fn copy_path_for(path: &Path, stamp: &str) -> PathBuf {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    path.with_file_name(format!("{name}.unreadable-{stamp}"))
}

/// GSS-FR-TVIZ: the current UTC time as `YYYYMMDDTHHMMSSZ`.
pub(super) fn compact_utc_stamp() -> String {
    compact_stamp_of(&super::now_iso8601())
}

/// `YYYY-MM-DDTHH:MM:SSZ` to `YYYYMMDDTHHMMSSZ`.
pub(super) fn compact_stamp_of(iso: &str) -> String {
    iso.chars().filter(|c| *c != '-' && *c != ':').collect()
}

impl GlobalSettingsStore {
    /// GSS-FR-TVIZ: try again the copy that failed at load, before a save
    /// writes. While it fails, the save returns its reason and writes nothing.
    pub(super) fn settle_owed_copy(
        &self,
        access: &crate::fs::RootFs,
        path: &Path,
    ) -> Result<(), String> {
        let mut owed = self.owed_copy.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(copy) = owed.as_ref() {
            copy_unreadable(access, path, copy)?;
            *owed = None;
        }
        Ok(())
    }
}
