//! The project-local store, `.synthesis/local.toml` (PSS-FR-03): its read,
//! its one locked read-modify-write (PSS-FR-GHXF), and its write.

use super::{local_toml_path, synthesis_dir, LEGACY_RECENTLY_EDITED_KEY};
use crate::logging::{log_error, Domain, Unpublished, BUFFER};

/// PSS-FR-ZYDN: the refusal of a save whose read of `local.toml` failed for a
/// reason other than a missing file.
pub const ERR_LOCAL_STORE_UNREADABLE: &str = "local_store_unreadable";

/// Read the project-local config, repairing a missing or malformed file to
/// defaults (PSS-FR-10). Never errors: project-local state is per-machine
/// convenience, and a damaged file must not block opening the project.
///
/// Only the `load_*` paths use this read. A save reads through
/// [`update_local`], which refuses a damaged file instead (PSS-FR-ZYDN).
///
/// The file is read as a generic table rather than a struct because
/// `local.toml` is shared with every other project-local consumer. A typed
/// struct would silently drop the sections it does not declare, and the next
/// atomic write would delete them from disk.
///
/// PSS-FR-14: a `recently_edited` key written by an earlier layout is read back
/// with the rest and applied to nothing — no `load_*` command of this module
/// looks at it, so persisted data from that layout influences no command and no
/// widget. [`write_local`] is what takes it off disk.
pub(super) fn load_local(root: &crate::fs::RootFs) -> toml::Table {
    root.read_toml::<toml::Table>(local_toml_path(root)).unwrap_or_default()
}

/// PSS-FR-GHXF: change `local.toml` as one read-modify-write. The process-wide
/// lock is held from the read to the write, and `change` edits only its own
/// section, so two saves of different sections that run at the same time both
/// persist.
///
/// PSS-FR-ZYDN: only a missing file reads as an empty store. A file that exists
/// and cannot be read or parsed refuses the save with
/// [`ERR_LOCAL_STORE_UNREADABLE`], is logged, and is not written. An error from
/// `change` is returned as it is, and nothing is written.
pub(super) fn update_local(
    root: &crate::fs::RootFs,
    change: impl FnOnce(&mut toml::Table) -> Result<(), String>,
) -> Result<(), String> {
    let _guard = local_store_lock();
    let mut config = read_local_for_update(root)?;
    change(&mut config)?;
    write_local(root, &config).inspect_err(|e| {
        log_error(
            &Unpublished,
            &BUFFER,
            &[Domain::Backend],
            "project-local store write failed",
            crate::log_fields! { "path" => local_toml_path(root).display().to_string(), "error" => e },
        );
    })
}

/// The read half of [`update_local`], for a caller that holds the lock.
fn read_local_for_update(root: &crate::fs::RootFs) -> Result<toml::Table, String> {
    let path = local_toml_path(root);
    match root.read_toml::<toml::Table>(&path) {
        Ok(table) => Ok(table),
        Err(crate::fs::FsError::NotFound { .. }) => Ok(toml::Table::new()),
        Err(e) => {
            log_error(
                &Unpublished,
                &BUFFER,
                &[Domain::Backend],
                "project-local store unreadable; save refused",
                crate::log_fields! {
                    "path" => path.display().to_string(),
                    "error_kind" => e.kind_name(),
                },
            );
            Err(ERR_LOCAL_STORE_UNREADABLE.to_string())
        }
    }
}

/// One write of `local.toml` at a time in this process. A read-modify-write
/// that must not interleave with another holds it across its read too.
static LOCAL_STORE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub(super) fn local_store_lock() -> std::sync::MutexGuard<'static, ()> {
    LOCAL_STORE_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// Write the project-local config atomically (PSS-FR-04) and make sure
/// `.synthesis/` carries the ignore rules that keep `local.toml` out of the
/// repository (PSS-FR-03). The caller holds [`local_store_lock`].
pub(super) fn write_local(root: &crate::fs::RootFs, value: &toml::Table) -> Result<(), String> {
    // PSS-FR-14: the legacy recently-edited key is dropped by the ordinary write
    // path rather than by a migration command. Every `save_*` of this module
    // rewrites the whole table, so the first one a project performs takes the
    // key off disk and every other persisted value survives the write; a project
    // never written to again keeps a key that changes nothing.
    let dropped;
    let value = if value.contains_key(LEGACY_RECENTLY_EDITED_KEY) {
        let mut without = value.clone();
        without.remove(LEGACY_RECENTLY_EDITED_KEY);
        dropped = without;
        &dropped
    } else {
        // The ordinary path copies nothing: almost every project has no such
        // key, and every panel state save comes through here.
        value
    };
    let dir = synthesis_dir(root);
    // No explicit mkdir: every write primitive creates its parents on demand
    // (FSA-FR-05), so `.synthesis/` comes into being with the first file
    // written into it.
    // Best-effort: an ignore file that cannot be written must not lose the
    // user's setting, but it is attempted before the write so a fresh project
    // never commits its local state.
    let _ = root.ensure_gitignored(&dir);
    root.write_toml_atomic(local_toml_path(root), value).map_err(|e| e.to_string())
}
