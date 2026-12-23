//! The commands of assisted work (`AWK-assisted-work.md` contract surface).

use super::super::*;
use super::attempt;
use crate::project::OpenProject as _;
use crate::project_scope::ProjectStores;

/// AWK-FR-KRNE: what `get_assisted_work_availability` answers.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct AssistedWorkAvailability {
    pub reason: Option<String>,
}

/// AWK-FR-XNAG: a run that holds an open pull request.
fn require_open<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
) -> Result<GraduationRun, String> {
    let run = runs::load_run(app, run_id)?;
    let open = run.pull_request.as_ref().is_some_and(|held| held.state == PullRequestState::Open);
    if !open || !run.work_is_done() {
        return Err(format!("{ERR_RUN_STATE_NOT_PERMITTED}: {}", run.state.as_str()));
    }
    Ok(run)
}

/// AWK-FR-XNAG: stop assistance for one run. A current attempt ends.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn stop_run_assistance<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    run_id: String,
) -> Result<GraduationRun, String> {
    require_open(&app, &run_id)?;
    super::patch(&app, &run_id, |run| {
        let assist = run.assist.get_or_insert_default();
        assist.stopped = true;
        assist.mode = AssistMode::Stopped;
        assist.note(AssistActionKind::Stopped, crate::notes::now_rfc3339());
        true
    })?;
    attempt::end(&app, &run_id, AssistActionKind::Stopped, GraduationRunState::Waiting)?;
    {
        let state = app.try_project_store::<GraduationState>();
        let _write = state.as_ref().map(|state| state.write_guard());
        let mut run = runs::load_run(&app, &run_id)?;
        if run.state != GraduationRunState::Waiting {
            run.rest = None;
            transitions::transition(&app, &mut run, GraduationRunState::Waiting)?;
        }
    }
    let run = runs::load_run(&app, &run_id)?;
    super::log(&app, &run, "assisted work was stopped for a run", log_fields! {});
    Ok(run)
}

/// AWK-FR-ZCUP: let the run start attempts again, and read its pull request.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn resume_run_assistance<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    run_id: String,
) -> Result<GraduationRun, String> {
    require_open(&app, &run_id)?;
    super::patch(&app, &run_id, |run| {
        let assist = run.assist.get_or_insert_default();
        // The trigger of a stopped attempt can start a new one. The count
        // stays, so the limit still applies.
        if std::mem::take(&mut assist.stopped) {
            assist.handled_keys.clear();
        }
        assist.mode = AssistMode::Off;
        true
    })?;
    let run = runs::load_run(&app, &run_id)?;
    super::log(&app, &run, "assisted work was resumed for a run", log_fields! {});
    refresh_open_pull_requests_in_background(&app);
    runs::load_run(&app, &run_id)
}

/// AWK-FR-KRNE: why assisted work cannot run in the open project, if it cannot.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn get_assisted_work_availability<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
) -> Result<AssistedWorkAvailability, String> {
    let root = app.open_project_state().and_then(|state| state.root());
    let root = root.ok_or_else(|| ERR_NO_PROJECT_OPEN.to_string())?;
    let site = pull_request_end::gateway::Site { root, project_key: queue::project_key(&app) };
    let reason = pull_request_end::gateway::resolve(&app).assist_unavailable(&app, &site);
    Ok(AssistedWorkAvailability { reason })
}

/// GPP-FR-RHWE: start the read of the pull requests and of the waiting runs.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn watch_run_pull_requests<R: tauri::Runtime>(app: tauri::AppHandle<R>) -> Result<(), String> {
    refresh_open_pull_requests_in_background(&app);
    Ok(())
}
