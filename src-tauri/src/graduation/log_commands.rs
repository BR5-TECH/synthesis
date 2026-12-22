//! The reads of the log window: rows, the outline, and the detail of a call
//! (`GRS-graduation-run-log-storage.md`, "Tauri commands").

use super::logs::outline::{read_outline, GraduationLogOutline};
use super::logs::read::{ERR_UNKNOWN_PHASE, ERR_UNKNOWN_SCOPE, STATUS_UNAVAILABLE};
use super::logs::row_read::{
    read_call_detail, read_rows, GraduationCallDetail, GraduationLogRowPage, RowFilter, RowRequest,
    ScopeRead, ERR_UNKNOWN_FILTER,
};
use super::logs::{GraduationLogFailure, GraduationLogPassScope};
use super::*;

/// GRS-FR-CVXF: whether a turn of the scope goes on.
fn scope_is_live(run: &GraduationRun, phase_id: &str, scope: &GraduationLogPassScope) -> bool {
    // The phase that the records of the turn carry (GRS-FR-KJVN). A proof turn
    // is a turn of the work, whatever stage the run shows for it.
    let phase = match run.state {
        GraduationRunState::Working | GraduationRunState::Proving => GraduationVisualStage::Working,
        GraduationRunState::Reviewing => GraduationVisualStage::Review,
        _ => return false,
    };
    match scope {
        GraduationLogPassScope::Pass { pass } => phase.as_str() == phase_id && *pass == run.pass(),
        GraduationLogPassScope::Phase => phase.as_str() == phase_id,
        // A turn that belongs to no pass has a phase of its own.
        GraduationLogPassScope::RunLevel => true,
    }
}

/// One read of one scope: the checks, the read, and the damage it met.
fn read_scope<R: tauri::Runtime, T>(
    app: &tauri::AppHandle<R>,
    operation: &'static str,
    run_id: &str,
    phase_id: &str,
    pass: serde_json::Value,
    read: impl FnOnce(&ScopeRead<'_>) -> Result<T, String>,
) -> Result<T, String> {
    // The values named here are the caller's own identifiers and carry no
    // record content.
    let refuse = |code: &str| {
        logging::log_warn(
            app,
            &BUFFER,
            &[Domain::Backend],
            "graduation refused a run log read",
            log_fields! {
                "operation" => operation,
                "run_id" => run_id.to_string(),
                "phase_id" => phase_id.to_string(),
                "code" => code.to_string(),
            },
        );
    };
    if !GraduationVisualStage::from_id(phase_id) {
        refuse(ERR_UNKNOWN_PHASE);
        return Err(format!("{ERR_UNKNOWN_PHASE}: {phase_id}"));
    }
    let Ok(scope) = serde_json::from_value::<GraduationLogPassScope>(pass) else {
        refuse(ERR_UNKNOWN_SCOPE);
        return Err(ERR_UNKNOWN_SCOPE.to_string());
    };
    let run = runs::load_run(app, run_id).inspect_err(|reason| refuse(reason))?;
    let fs = store_fs(app)?;
    let paths = logs::paths_for(app, run_id)?;
    read(&ScopeRead {
        fs: &fs,
        paths: &paths,
        indexes: &run.logs,
        run_id,
        phase_id,
        scope: &scope,
        live: scope_is_live(&run, phase_id, &scope),
    })
    .inspect_err(|reason| refuse(reason))
}

/// GRS-FR-EYNU: the damage a read met is kept on the run, and a read that met
/// none clears it.
fn note_damage<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
    status: &str,
    failure: Option<&GraduationLogFailure>,
) {
    let met = failure.filter(|_| status == STATUS_UNAVAILABLE).cloned();
    if let Some(failure) = met.as_ref() {
        logging::log_warn(
            app,
            &BUFFER,
            &[Domain::Backend],
            "graduation could not read a run log stream whole",
            log_fields! {
                "run_id" => run_id.to_string(),
                "stream" => failure.stream.as_str().to_string(),
                "code" => failure.code.clone(),
            },
        );
    }
    read_failure::record_read_failure(app, run_id, GraduationLogStream::Activity, met);
}

/// GRS-FR-DZFW: one page of the rows of one scope. Read-only.
// Reason: the flat named parameters are the IPC contract with the frontend `invoke()`.
#[allow(clippy::too_many_arguments)]
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn read_graduation_log_rows<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    run_id: String,
    phase_id: String,
    pass: serde_json::Value,
    cursor: Option<logs::GraduationLogCursor>,
    limit: Option<u32>,
    query: Option<String>,
    filter: String,
    protocol: bool,
    parent: Option<u64>,
) -> Result<GraduationLogRowPage, String> {
    let page = read_scope(&app, "rows", &run_id, &phase_id, pass, |scope| {
        let filter =
            RowFilter::from_id(&filter).ok_or_else(|| format!("{ERR_UNKNOWN_FILTER}: {filter}"))?;
        read_rows(scope, &RowRequest { cursor, limit, query, filter, protocol, parent })
    })?;
    // The shape of the answer, and no part of what it holds.
    logging::log_debug(
        &app,
        &BUFFER,
        &[Domain::Backend],
        "graduation read one page of the rows of a run log",
        log_fields! {
            "run_id" => run_id.clone(),
            "phase_id" => phase_id.clone(),
            "status" => page.status.clone(),
            "search" => page.search.clone(),
            "rows" => page.rows.len() as i64,
            "matched_total" => page.matched_total as i64,
        },
    );
    note_damage(&app, &run_id, &page.status, page.failure.as_ref());
    Ok(page)
}

/// GRS-FR-MOSR: the outline of one scope. Read-only.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn read_graduation_log_outline<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    run_id: String,
    phase_id: String,
    pass: serde_json::Value,
) -> Result<GraduationLogOutline, String> {
    let outline =
        read_scope(&app, "outline", &run_id, &phase_id, pass, |scope| Ok(read_outline(scope)))?;
    logging::log_debug(
        &app,
        &BUFFER,
        &[Domain::Backend],
        "graduation read the outline of a run log",
        log_fields! {
            "run_id" => run_id.clone(),
            "phase_id" => phase_id.clone(),
            "status" => outline.status.clone(),
            "steps" => outline.steps.len() as i64,
            "calls" => outline.spans.len() as i64,
        },
    );
    note_damage(&app, &run_id, &outline.status, outline.failure.as_ref());
    Ok(outline)
}

/// GRS-FR-XLMB: the detail of one call. Read-only.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn read_graduation_call_detail<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    run_id: String,
    phase_id: String,
    pass: serde_json::Value,
    sequence: u64,
) -> Result<GraduationCallDetail, String> {
    let detail = read_scope(&app, "call_detail", &run_id, &phase_id, pass, |scope| {
        read_call_detail(scope, sequence)
    })?;
    logging::log_debug(
        &app,
        &BUFFER,
        &[Domain::Backend],
        "graduation read the detail of a call",
        log_fields! {
            "run_id" => run_id.clone(),
            "phase_id" => phase_id.clone(),
            "sequence" => sequence as i64,
            "state" => detail.state.clone(),
        },
    );
    Ok(detail)
}
