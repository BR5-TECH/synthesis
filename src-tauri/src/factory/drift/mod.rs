//! `DRF-drift-checks.md`: the drift check. An agent compares two parts of the
//! project, and the application keeps the differences that it can prove. A coding
//! agent compares with the code (the area `built`), and the default agent compares
//! the documents (the area `design`). A check changes nothing and blocks nothing.
//!
//! - [`start`], [`read`], and [`commands`] are the operations.
//! - [`run_side`] is what the drift run writes (`crate::graduation::driver`).
//! - [`answers`], [`text`], [`sources`], and [`history`] check what an agent
//!   answers against the pinned commit.
//! - [`report`] is what the default agent writes, for the area `design`, with
//!   [`plan_items`] for the texts of the plan.
//! - [`progress`] holds the rules of the parts and the limits.
//! - [`deciding`], [`hld_edits`], and [`planning`] are the answers of the author.
//!   [`rewriting`] asks the default agent for a new text of one of them.
//! - [`ending`] tells the agent that started a check about its end, and
//!   [`revising`] changes the text of a difference for it.
//!
//! The checks are one file in the Factory folder of the project, beside the
//! Factory state, and are never committed (DRF-FR-YIMS).

pub mod answers;
pub mod commands;
pub mod deciding;
pub mod ending;
pub mod history;
pub mod hld_edits;
pub mod input;
pub mod model;
pub mod plan_items;
pub mod planning;
pub mod progress;
pub mod read;
pub mod report;
pub mod revising;
pub mod rewriting;
pub mod run_side;
pub mod sources;
pub mod start;
pub mod text;

#[cfg(test)]
mod tests_answers;
#[cfg(test)]
pub(crate) mod tests_deciding;
#[cfg(test)]
mod tests_report;
#[cfg(test)]
mod tests_rules;

use std::sync::{Arc, Mutex};

use tauri::{AppHandle, Runtime};

use crate::factory::orchestrator::store::{home, lock_for, FactoryHome};
use crate::factory::FactoryError;
use crate::graduation::GraduationRunState;
use crate::project_scope::events::EmitToProject as _;

use model::{DriftChanged, DriftFile, StoredCheck, KEPT_CHECKS};

/// DRF-FR-VBVF: `"drift changed"`.
pub const DRIFT_CHANGED: &str = "drift-changed";
/// DRF-FR-VGRB.
pub const ERR_REQUEST_INVALID: &str = "request_invalid";
pub const ERR_UNKNOWN_CHECK: &str = "unknown_check";
pub const ERR_NOTHING_LEFT: &str = "nothing_left";
pub const ERR_AGENT_UNAVAILABLE: &str = "agent_unavailable";
/// DRF contract surface: the refusals of an answer of the author.
pub const ERR_UNKNOWN_DIFFERENCE: &str = "unknown_difference";
pub const ERR_DIFFERENCE_CHANGED: &str = "difference_changed";
pub const ERR_TEXT_CHANGED: &str = "text_changed";
pub const ERR_ALREADY_PLANNED: &str = "already_planned";
pub const ERR_NOTHING_TO_PLAN: &str = "nothing_to_plan";
pub use crate::prompt_proposals::ERR_PROPOSAL_PENDING;

const DRIFT_FILE: &str = "drift.json";
const DRIFT_VERSION: u32 = 1;

pub(crate) fn unknown_difference() -> FactoryError {
    FactoryError::new(ERR_UNKNOWN_DIFFERENCE, "The check has no such difference.")
}

pub(super) fn unknown_check() -> FactoryError {
    FactoryError::new(ERR_UNKNOWN_CHECK, "The project has no such drift check.")
}

fn file_path(home: &FactoryHome) -> std::path::PathBuf {
    home.dir.path().join(DRIFT_FILE)
}

fn lock(home: &FactoryHome) -> Arc<Mutex<()>> {
    lock_for(&format!("drift:{}", home.project_key))
}

/// DRF-FR-YIMS: the stored checks. No file is the empty state.
pub fn load(home: &FactoryHome) -> Result<DriftFile, FactoryError> {
    let path = file_path(home);
    if !home.dir.is_file(&path) {
        return Ok(DriftFile::default());
    }
    let text = home.dir.read_text(&path).map_err(|_| FactoryError::state_unavailable())?;
    serde_json::from_str(&text).map_err(|_| FactoryError::state_unavailable())
}

pub(crate) fn load_home<R: Runtime>(
    app: &AppHandle<R>,
) -> Result<(FactoryHome, DriftFile), FactoryError> {
    let home = home(app)?;
    let file = load(&home)?;
    Ok((home, file))
}

/// DRF-FR-YIMS: keep the newest checks, each one that the author still needs,
/// and each one whose run did not end: it goes on, or the author can continue it.
fn prune(file: &mut DriftFile) {
    let old = file.checks.len().saturating_sub(KEPT_CHECKS);
    let mut at = 0;
    file.checks.retain(|check| {
        at += 1;
        at > old || check.is_needed() || check.ended_at.is_none()
    });
}

/// Read, change, and write the checks under their lock. A change that returns an
/// error writes nothing.
pub fn update<T>(
    home: &FactoryHome,
    change: impl FnOnce(&mut DriftFile) -> Result<T, FactoryError>,
) -> Result<T, FactoryError> {
    let lock = lock(home);
    let _held = lock.lock().unwrap_or_else(|p| p.into_inner());
    let mut file = load(home)?;
    let before = file.clone();
    let out = change(&mut file)?;
    prune(&mut file);
    if file != before {
        file.version = DRIFT_VERSION;
        let text =
            serde_json::to_string_pretty(&file).map_err(|_| FactoryError::state_unavailable())?;
        home.dir
            .write_text_atomic(file_path(home), &text)
            .map_err(|_| FactoryError::state_unavailable())?;
    }
    Ok(out)
}

/// Change one check, and tell each reader (DRF-FR-VBVF).
pub fn change_check<R: Runtime, T>(
    app: &AppHandle<R>,
    check_id: &str,
    change: impl FnOnce(&mut StoredCheck) -> T,
) -> Result<T, FactoryError> {
    let home = home(app)?;
    let out = update(&home, |file| file.check_mut(check_id).map(change).ok_or_else(unknown_check))?;
    emit_changed(app, check_id);
    Ok(out)
}

/// The state of each run of `home`, from the index of the run order alone.
pub(super) fn run_states<R: Runtime>(
    app: &AppHandle<R>,
) -> impl Fn(&str) -> Option<GraduationRunState> {
    let states = crate::graduation::run_states(app);
    move |run_id: &str| states.get(run_id).copied()
}

/// DRF-FR-VBVF: emit `"drift changed"` for one check.
pub fn emit_changed<R: Runtime>(app: &AppHandle<R>, check_id: &str) {
    let Ok((_, file)) = load_home(app) else { return };
    let Some(check) = file.check(check_id) else { return };
    let state = check.state(run_states(app));
    let payload = DriftChanged {
        check_id: check_id.to_string(),
        running: state.goes_on(),
        open: check.open_counts().total(),
    };
    let _ = app.emit_project(DRIFT_CHANGED, payload);
}
