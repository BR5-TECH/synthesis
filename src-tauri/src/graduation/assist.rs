//! Assisted work (`AWK-assisted-work.md`): the application watches the pull
//! request of each `waiting` run, and wakes the maintainer agent only on a
//! state that asks for work. The agent works as further passes of the same run.

mod attempt;
mod branch;
mod commands;
mod context;
mod finish;
mod prepare;
pub(crate) mod remote;
mod triggers;
mod watch;

use super::*;
use crate::project_scope::ProjectStores;
use crate::project_settings::assisted_work::AssistSettings;

pub(crate) use attempt::{continue_rest, end_with_pull_request, ended_meanwhile, settle_ended};
pub use commands::*;
pub(crate) use finish::{finish_attempt, finish_clean_update, Finished};
pub(crate) use prepare::prepare_attempt;
pub(crate) use triggers::{repairs_of, Repairs};
pub(crate) use watch::watch;

/// AWK-FR-KRNE: the two reasons assisted work is not available.
pub const NO_GITHUB_TOKEN: &str = "no_github_token";
pub const NO_AGENT: &str = "no_agent";

/// The settings of the open project, or off where they cannot be read.
fn settings_of<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> AssistSettings {
    use crate::project::OpenProject as _;
    let root = app.open_project_state().and_then(|state| state.require_synthesis_root().ok());
    let Some(root) = root else {
        return AssistSettings::default();
    };
    AssistSettings::try_read(&root).unwrap_or_else(|reason| {
        logging::log_warn(
            app,
            &BUFFER,
            &[Domain::Backend],
            "assisted work could not read its settings and stays off",
            log_fields! { "reason" => reason },
        );
        AssistSettings::default()
    })
}

/// Change one run record under the hold of every record write. Nothing is
/// written where `change` answers false.
fn patch<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
    change: impl FnOnce(&mut GraduationRun) -> bool,
) -> Result<(), String> {
    let state = app.try_project_store::<GraduationState>();
    let _write = state.as_ref().map(|state| state.write_guard());
    let mut run = runs::load_run(app, run_id)?;
    if !change(&mut run) {
        return Ok(());
    }
    runs::save_run(app, &mut run)
}

/// AWK-FR-FKIM: one record of assisted work, with typed codes only.
fn log<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &GraduationRun,
    message: &str,
    mut fields: crate::logging::Fields,
) {
    fields.insert("run_id".to_string(), run.id.clone().into());
    if let Some(held) = run.pull_request.as_ref() {
        fields.insert("number".to_string(), held.number.into());
    }
    logging::log_info(app, &BUFFER, &[Domain::Ai, Domain::Backend], message, fields);
}
