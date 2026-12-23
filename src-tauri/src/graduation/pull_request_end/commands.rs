//! The commands of the pull request end (`RPR-run-pull-request.md` contract
//! surface): `get_run_pull_request`, `refresh_run_pull_request`,
//! `refresh_stream_pull_requests` and `create_run_pull_request`.

use super::super::*;
use super::{refresh, status_of};

/// RPR-FR-INSP: the target branch, the pull request and the note of a run. It
/// writes nothing. An unknown run answers `unknown_run`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn get_run_pull_request<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    run_id: String,
) -> Result<RunPullRequestStatus, String> {
    runs::load_run(&app, &run_id).map(|run| status_of(&run))
}

/// RPR-FR-ONCM, RPR-FR-SRPD: read the state of the run's pull request now. The
/// run record is updated, and the stream is removed where RPR-FR-SRPD applies.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn refresh_run_pull_request<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    run_id: String,
) -> Result<RunPullRequestStatus, String> {
    let run = runs::load_run(&app, &run_id)?;
    if let Some(held) = run.pull_request.as_ref().filter(|_| !run.stream_id.is_empty()) {
        if held.state == PullRequestState::Merged {
            refresh::remove_merged_stream(&app, &run.stream_id);
        } else {
            // RPR-FR-FZRA: the author asked. A read that fails is logged and
            // keeps the last state.
            super::refusals::clear(&run.project_key, held.number);
            let _ = refresh::read_state(&app, &run.project_key, &run.stream_id, held, true);
        }
    }
    runs::load_run(&app, &run_id).map(|run| status_of(&run))
}

/// RPR-FR-GXVM: read the pull request state of every stream of the project now,
/// and answer when the read is done.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn refresh_stream_pull_requests<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
) -> Result<StreamPullRequestRefresh, String> {
    let unread = refresh::refresh_streams_now(&app);
    logging::log_info(
        &app,
        &BUFFER,
        &[Domain::Backend, Domain::Remote],
        "the pull requests of the streams were read on request",
        log_fields! { "unread" => unread },
    );
    Ok(StreamPullRequestRefresh { unread })
}

/// RPR-FR-TPMQ: run the pull request end of a completed run again. A run that
/// holds an open or a merged pull request answers it and creates nothing. Any
/// run that is not of a kind with an end answers `pull_request_not_applicable`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn create_run_pull_request<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    run_id: String,
) -> Result<RunPullRequestStatus, String> {
    super::run_end(&app, &run_id)
}
