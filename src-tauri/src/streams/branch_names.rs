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

/// Write the new branch name into the record of each stream whose branch moved.
/// A record that cannot be written is logged and left; the next open of the
/// project finds the stream by its working copy.
pub fn on_branches_renamed<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    renamed: &[(String, String)],
) {
    let (Ok(store), Ok(fs)) = (commands::store(app), commands::store_fs(app)) else {
        return;
    };
    let key = commands::project_key(app);
    for mut stream in store::list_streams(&fs, &store, &key) {
        let Some(new) = renamed_to(renamed, &stream.branch) else {
            continue;
        };
        stream.branch = new.to_string();
        if let Err(reason) = store::write_stream(&fs, &store, &stream) {
            crate::logging::log_warn(
                app,
                &crate::logging::BUFFER,
                &[crate::logging::Domain::Backend],
                "a stream record could not take its new branch name",
                crate::log_fields! { "stream_id" => stream.id.clone(), "reason" => reason },
            );
        }
    }
    commands::announce(app, &key);
}
