//! `MNT-maintainer.md`: the Maintainer, the agent of the `floor` role slot that
//! keeps the approved work moving. This module is plain code: it finds the
//! signals (`signals`), wakes the agent for them (`wake`), carries out its few
//! actions inside their limits (`ops`), and keeps a record of each one.
//!
//! The keys, the pending signals, the running event turn, and the actions are
//! one file in the Factory folder of the project, beside the Factory state.

mod awake;
mod facts;
pub mod model;
pub mod ops;
pub mod results;
pub mod signals;
#[cfg(test)]
mod tests_facts;
#[cfg(test)]
mod tests_ops;
#[cfg(test)]
mod tests_results;
#[cfg(test)]
mod tests_signals;
#[cfg(test)]
mod tests_wake;
pub mod triage;
pub mod wake;

use tauri::{AppHandle, Runtime};

use crate::factory::orchestrator::store::{lock_for, FactoryHome};
use crate::factory::FactoryError;
use crate::project_scope::events::EmitToProject as _;

use model::MaintainerFile;

/// MNT contract surface: `"maintainer actions changed"`, payload `{}`.
pub const MAINTAINER_ACTIONS_CHANGED: &str = "maintainer-actions-changed";

const MAINTAINER_FILE: &str = "maintainer.json";
const MAINTAINER_VERSION: u32 = 1;

/// The stored state. No file is the empty state. A file that does not read is
/// an error, so no write replaces it with less.
pub fn load(home: &FactoryHome) -> Result<MaintainerFile, FactoryError> {
    let path = home.dir.path().join(MAINTAINER_FILE);
    if !home.dir.is_file(&path) {
        return Ok(MaintainerFile::default());
    }
    let text = home.dir.read_text(&path).map_err(|_| FactoryError::state_unavailable())?;
    serde_json::from_str(&text).map_err(|_| FactoryError::state_unavailable())
}

/// Read, change, and write the state under its lock. A change that returns an
/// error writes nothing.
pub fn update<T>(
    home: &FactoryHome,
    change: impl FnOnce(&mut MaintainerFile) -> Result<T, FactoryError>,
) -> Result<T, FactoryError> {
    let lock = lock_for(&format!("maintainer:{}", home.project_key));
    let _held = lock.lock().unwrap_or_else(|p| p.into_inner());
    let mut state = load(home)?;
    let before = state.clone();
    let out = change(&mut state)?;
    if state != before {
        state.version = MAINTAINER_VERSION;
        let text =
            serde_json::to_string_pretty(&state).map_err(|_| FactoryError::state_unavailable())?;
        home.dir
            .write_text_atomic(home.dir.path().join(MAINTAINER_FILE), &text)
            .map_err(|_| FactoryError::state_unavailable())?;
    }
    Ok(out)
}

fn emit_changed<R: Runtime>(app: &AppHandle<R>) {
    let _ = app.emit_project(MAINTAINER_ACTIONS_CHANGED, serde_json::json!({}));
}
