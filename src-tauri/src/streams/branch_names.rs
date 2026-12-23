//! The branch names of streams after the prefix moved from `synthesis/` to
//! `synthesis-work/`.
//!
//! The ref `synthesis` holds the storage branch and cannot coexist with refs
//! below `synthesis/`. A migration renames the branches in the repository and
//! then tells this module, which brings the stream records to the new names.

use super::*;

/// The new name of a branch that the migration renamed, or `None` for a branch
/// it left alone.
fn renamed_to<'a>(renamed: &'a [(String, String)], branch: &str) -> Option<&'a str> {
    renamed.iter().find(|(old, _)| old == branch).map(|(_, new)| new.as_str())
}

/// Write the new branch name into the record of each stream whose branch, or
/// whose base branch, moved (SBM-FR-NZVI).
/// A record that cannot be written is logged and left; the next open of the
/// project finds the stream by its working copy.
pub fn on_branches_renamed<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    renamed: &[(String, String)],
) {
    let warn = |stream_id: &str, reason: String| {
        crate::logging::log_warn(
            app,
            &crate::logging::BUFFER,
            &[crate::logging::Domain::Backend],
            "a stream record could not take its new branch name",
            crate::log_fields! { "stream_id" => stream_id, "reason" => reason },
        );
    };
    let (store, fs) = match commands::store(app).and_then(|s| Ok((s, commands::store_fs(app)?))) {
        Ok(stores) => stores,
        Err(reason) => return warn("", reason),
    };
    let key = commands::project_key(app);
    // A command that writes a stream record must not write the old name back.
    let held = app.try_project_store::<StreamState>();
    let write = held.as_ref().map(|state| state.write_guard());
    let mut written: i64 = 0;
    for mut stream in store::list_streams(&fs, &store, &key) {
        let (branch, base) =
            (renamed_to(renamed, &stream.branch), renamed_to(renamed, &stream.base_branch));
        if branch.is_none() && base.is_none() {
            continue;
        }
        if let Some(new) = branch {
            stream.branch = new.to_string();
        }
        if let Some(new) = base {
            stream.base_branch = new.to_string();
        }
        match store::write_stream(&fs, &store, &stream) {
            Ok(()) => written += 1,
            Err(reason) => warn(&stream.id, reason),
        }
    }
    drop(write);
    crate::logging::log_info(
        app,
        &crate::logging::BUFFER,
        &[crate::logging::Domain::Backend],
        "stream records took the new branch names",
        crate::log_fields! { "streams" => written },
    );
    commands::announce(app, &key);
}
