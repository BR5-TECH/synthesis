//! The commands of the `synthesis` branch store.

use super::state::SynthesisState;
use super::status::SynthesisStatus;
use crate::project_scope::ProjectStores as _;

/// The status of the branch store: the migration and the push.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn get_synthesis_status<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
) -> Result<SynthesisStatus, String> {
    Ok(app.project_store::<SynthesisState>().status())
}

/// Try the push of the branch now, and tell the background thread to look for
/// changes. Returns the status as it stands.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn retry_synthesis_sync<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
) -> Result<SynthesisStatus, String> {
    let state = app.project_store::<SynthesisState>();
    if let Some(worker) = state.worker() {
        worker.changed();
        worker.retry();
    }
    Ok(state.status())
}

/// Run the decision of the branch store again: the migration of a project that
/// has no branch, or the mount of one that has it. The author uses it after
/// the step that a blocker named.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn start_synthesis_migration<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
) -> Result<SynthesisStatus, String> {
    let state = app.project_store::<SynthesisState>();
    super::mount::on_content_root_mounted(&app);
    Ok(state.status())
}

/// Make the local branch that removes the old copies of the moved content from
/// the code branch (SBM-FR-TJXE). It moves no branch of the author and pushes
/// nothing.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn remove_old_synthesis_copies<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
) -> Result<SynthesisStatus, String> {
    super::old_copies::remove(&app)?;
    Ok(app.project_store::<SynthesisState>().status())
}

/// Share every draft that is only on this machine (SBY-FR-VNAE). Returns the
/// status as it stands; the background thread reports the result.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn share_drafts<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
) -> Result<SynthesisStatus, String> {
    let state = app.project_store::<SynthesisState>();
    let worker = state.worker().ok_or(super::old_copies::ERR_NO_STORE)?;
    worker.share_all();
    Ok(state.status())
}
