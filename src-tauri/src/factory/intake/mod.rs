//! The Factory intake (`FIN-factory-intake.md`): the way in for work that
//! starts outside the application. A source sends a **request** in free text.
//! The planning agent answers it in a thread of its own: it asks, or it proposes
//! one package. The author gives the Go, as for all work.
//!
//! A source is an adapter that calls the operations of [`ops`]. It holds no rule
//! of the intake. The tools of an external agent are the first one
//! (`crate::tools::intake`).
//!
//! The requests are one file in the Factory folder of the project, beside the
//! Factory state. A state is never stored: [`state`] derives it.

pub mod model;
pub mod ops;
pub mod reading;
pub mod state;
pub mod turns;

#[cfg(test)]
mod tests;

use std::sync::{Arc, Mutex};

use tauri::{AppHandle, Runtime};

use crate::comments::{DiscussionTarget, FactorySurface};
use crate::factory::orchestrator::store::{home, lock_for, FactoryHome};
use crate::factory::FactoryError;
use crate::project_scope::events::EmitToProject as _;

use model::IntakeFile;

/// FIN-FR-ULRB: `"intake changed"`.
pub const INTAKE_CHANGED: &str = "intake-changed";

const INTAKE_FILE: &str = "intake.json";
const INTAKE_VERSION: u32 = 1;

/// FIN-FR-MZXT: the thread of a request.
pub fn target_of(request_id: &str) -> DiscussionTarget {
    DiscussionTarget::Factory {
        surface: FactorySurface::Intake,
        subject: Some(request_id.to_string()),
    }
}

/// The request of a thread, or `None` for another thread.
pub fn request_of(target: &DiscussionTarget) -> Option<&str> {
    match target.factory_owner() {
        Some((FactorySurface::Intake, subject)) => subject,
        _ => None,
    }
}

fn file_path(home: &FactoryHome) -> std::path::PathBuf {
    home.dir.path().join(INTAKE_FILE)
}

pub(crate) fn lock(home: &FactoryHome, what: &str) -> Arc<Mutex<()>> {
    lock_for(&format!("intake-{what}:{}", home.project_key))
}

/// FIN-FR-AKQF: the stored requests. No file is no request.
pub fn load(home: &FactoryHome) -> Result<IntakeFile, FactoryError> {
    let path = file_path(home);
    if !home.dir.is_file(&path) {
        return Ok(IntakeFile::default());
    }
    let text = home.dir.read_text(&path).map_err(|_| FactoryError::state_unavailable())?;
    serde_json::from_str(&text).map_err(|_| FactoryError::state_unavailable())
}

/// Read, change, and write the requests under their lock. A change that answers
/// an error writes nothing.
pub fn update<T>(
    home: &FactoryHome,
    change: impl FnOnce(&mut IntakeFile) -> Result<T, FactoryError>,
) -> Result<T, FactoryError> {
    let lock = lock(home, "file");
    let _held = lock.lock().unwrap_or_else(|p| p.into_inner());
    let mut file = load(home)?;
    let before = file.clone();
    let out = change(&mut file)?;
    if file != before {
        file.version = INTAKE_VERSION;
        let text =
            serde_json::to_string_pretty(&file).map_err(|_| FactoryError::state_unavailable())?;
        home.dir
            .write_text_atomic(file_path(home), &text)
            .map_err(|_| FactoryError::state_unavailable())?;
    }
    Ok(out)
}

/// FIN-FR-ULRB.
pub fn emit_changed<R: Runtime>(app: &AppHandle<R>, request_id: &str) {
    let _ = app.emit_project(INTAKE_CHANGED, serde_json::json!({ "requestId": request_id }));
    // DIB-FR-YWOK: the pass emits the change of the decision inbox.
    crate::factory::orchestrator::recompute::schedule(app);
}

/// FIN-FR-ULRB: the author answered, resolved, or reopened in a thread. Another
/// thread than that of a request changes nothing here.
pub fn note_thread<R: Runtime>(app: &AppHandle<R>, target: &DiscussionTarget) {
    if let Some(request_id) = request_of(target) {
        emit_changed(app, request_id);
    }
}

/// The stored requests of the open project.
fn load_open<R: Runtime>(app: &AppHandle<R>) -> Result<(FactoryHome, IntakeFile), FactoryError> {
    let home = home(app)?;
    let file = load(&home)?;
    Ok((home, file))
}
