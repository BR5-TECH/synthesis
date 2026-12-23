//! GRD-FR-LCWE / GBX-FR-PZLR: the exchange branch of a run that ended.
//!
//! A run that completes, is discarded, or is reverted has its exchange branch
//! deleted on the project remote. The delete runs off the caller's thread,
//! because it can reach the network and the caller holds the store. A run
//! that never pushed a branch contacts no remote. A failed delete is a `WARN`
//! record and changes nothing of the run.

use std::path::PathBuf;

use super::record::GraduationRun;
use crate::logging::BUFFER;

/// Where the run's private exchange refs are: its working copy, else the
/// project's own repository. A linked worktree shares its refs with the
/// project's repository, so either one finds them.
fn exchange_directory<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &GraduationRun,
) -> PathBuf {
    super::direct::target_worktree(app, run).unwrap_or_else(|| PathBuf::from(&run.project_key))
}

/// Delete the run's exchange branch in the background.
pub(super) fn delete_run_exchange_branch<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &GraduationRun,
) {
    // REX-FR-KILL: a run that ended reads no remote session.
    super::remote_run::end_run(app, run);
    let directory = exchange_directory(app, run);
    let remote = crate::git_exchange::GithubExchangeRemote {
        app: app.clone(),
        project_key: run.project_key.clone(),
    };
    let (app, run_id) = (app.clone(), run.id.clone());
    tauri::async_runtime::spawn_blocking(move || {
        // REX-FR-KILL: a push of the run that is in progress ends first, or it
        // makes the branch again. The delete writes its own record for each
        // outcome (GBX-FR-PZLR).
        let _ = crate::tools::agent_exec::remote::after_pushes(&run_id, || {
            crate::git_exchange::delete_exchange_branch(&app, &BUFFER, &remote, &directory, &run_id)
        });
    });
}
