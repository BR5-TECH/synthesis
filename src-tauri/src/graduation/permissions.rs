//! The author's answer to a pending permission (GXD-FR-DMEX).

use super::*;

/// GXD-FR-DMEX: the run is not known.
pub const ERR_RUN_NOT_FOUND: &str = "run_not_found";

/// GXD-FR-DMEX: answer one pending permission of a run with the chosen
/// option, and return the run. A refusal records nothing.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn answer_graduation_permission<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    run_id: String,
    request_id: String,
    option_id: String,
) -> Result<GraduationRun, String> {
    let state = app.try_project_store::<GraduationState>();
    let _write = state.as_ref().map(|state| state.write_guard());
    // GXD-FR-DMEX names this refusal `run_not_found`.
    let mut run = runs::load_run(&app, &run_id).map_err(|error| {
        if error == ERR_UNKNOWN_RUN {
            ERR_RUN_NOT_FOUND.to_string()
        } else {
            error
        }
    })?;
    if let Err(code) = live_turn::answer(&run_id, &request_id, &option_id) {
        logging::log_warn(
            &app,
            &BUFFER,
            &[Domain::Backend],
            "graduation refused a permission answer",
            log_fields! { "run_id" => run_id.clone(), "request_id" => request_id, "code" => code.clone() },
        );
        return Err(code);
    }
    runs::save_run_logged(&app, &mut run, "answer_permission")?;
    logging::log_info(
        &app,
        &BUFFER,
        &[Domain::Ai, Domain::Backend],
        "graduation answered a pending permission",
        log_fields! { "run_id" => run_id, "request_id" => request_id, "outcome" => "selected" },
    );
    Ok(run)
}
