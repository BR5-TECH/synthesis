//! The proposals that an older build kept in a worktree (PCP-FR-VVZO).
//!
//! A proposal belongs to the project, so its files stand in the repository machine
//! store. An older build kept them in `.synthesis/proposals/` of the worktree that
//! was active. Each open brings them in. The sources of a proposal go only after
//! each copy equals its source.

use super::*;

/// Where an older build kept the proposals of a worktree.
const LEGACY_REL: &str = ".synthesis/proposals";

/// The files of a proposal. The record is last: a proposal is in the store when its
/// record is, and then its other files are too.
const EXTENSIONS: [&str; 6] =
    [HUNKS_EXT, CONTENT_EXT, PRIOR_EXT, UNDO_EXT, JOURNAL_EXT, RECORD_EXT];

/// PCP-FR-VVZO: bring the proposals of each worktree of the repository of `root` in.
pub(super) fn move_in<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    root: &fs::RootFs,
    store: &fs::RootFs,
) where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    // Two windows of one repository open at the same time. The second one then finds
    // the records of the first, and copies nothing over them.
    static MOVING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _turn = MOVING.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let (mut moved, mut failed) = (0, 0);
    for worktree in edit_destination::worktree_roots(root) {
        let Ok(from) = fs::resolve_under(worktree.path(), LEGACY_REL) else { continue };
        let Ok(entries) = worktree.list_dir(&from) else { continue };
        let ids: std::collections::BTreeSet<&str> = entries
            .iter()
            .filter_map(|entry| entry.name.rsplit_once('.'))
            .filter(|(id, ext)| EXTENSIONS.contains(ext) && is_valid_proposal_id(id))
            .map(|(id, _)| id)
            .collect();
        for id in ids {
            match move_one(&worktree, &from, store, id) {
                Ok(()) => moved += 1,
                Err(_) => failed += 1,
            }
        }
    }
    if moved + failed > 0 {
        logging::log_info(
            app,
            &BUFFER,
            &[Domain::Backend],
            "proposals moved to the repository store",
            log_fields! { "moved" => moved, "failed" => failed },
        );
    }
}

fn move_one(
    worktree: &fs::RootFs,
    from: &Path,
    store: &fs::RootFs,
    id: &str,
) -> Result<(), String> {
    let to = ensure_folder(store)?;
    let present: Vec<&str> = EXTENSIONS
        .into_iter()
        .filter(|ext| worktree.file_info(at(from, id, ext)).is_ok())
        .collect();
    // A record in the store is the newer one: an earlier move copied it, and could
    // not remove its source.
    if read_proposal(store, id).is_err() {
        for ext in &present {
            copy(worktree, from, store, &to, id, ext)?;
        }
    }
    for ext in present.iter().rev() {
        let removed = worktree.delete_under(from, format!("{id}.{ext}"), false);
        removed.map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Copy one file and read it back.
fn copy(
    worktree: &fs::RootFs,
    from: &Path,
    store: &fs::RootFs,
    to: &Path,
    id: &str,
    ext: &str,
) -> Result<(), String> {
    let bytes = worktree.read_bytes(at(from, id, ext)).map_err(|e| e.to_string())?;
    let target = at(to, id, ext);
    // EDN-FR-TMEN: the file of the operation is in the worktree that held it.
    let bytes = match ext {
        UNDO_EXT | JOURNAL_EXT => landed_in(worktree, &bytes)?,
        _ => bytes,
    };
    store.write_bytes_atomic(&target, &bytes).map_err(|e| e.to_string())?;
    match store.read_bytes(&target) {
        Ok(copied) if copied == bytes => Ok(()),
        _ => Err(ERR_WRITE_FAILED.to_string()),
    }
}

/// The same document, with the worktree as the place of its file.
fn landed_in(worktree: &fs::RootFs, bytes: &[u8]) -> Result<Vec<u8>, String> {
    let unreadable = |_| ERR_WRITE_FAILED.to_string();
    let text = std::str::from_utf8(bytes).map_err(|_| ERR_WRITE_FAILED.to_string())?;
    let mut document: toml::Table = toml::from_str(text).map_err(unreadable)?;
    if !document.contains_key("landedAt") {
        let landed = Target::active(worktree).landed;
        let value = toml::Value::try_from(landed).map_err(|_| ERR_WRITE_FAILED.to_string())?;
        document.insert("landedAt".to_string(), value);
    }
    toml::to_string(&document).map(String::into_bytes).map_err(|_| ERR_WRITE_FAILED.to_string())
}
