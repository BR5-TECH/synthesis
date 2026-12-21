//! The per-project state of the `synthesis` branch store: its status and the
//! handle of its background thread.

use std::sync::Mutex;

use super::status::{self, StatusCell, SynthesisStatus};
use super::sync::Worker;
use super::watch::StoreWatch;

/// One per open project, kept in the project scope.
#[derive(Default)]
pub struct SynthesisState {
    status: StatusCell,
    worker: Mutex<Option<Worker>>,
    watch: Mutex<Option<StoreWatch>>,
}

impl SynthesisState {
    /// The status now.
    pub fn status(&self) -> SynthesisStatus {
        self.status.get()
    }

    /// Change the status and tell the window when it changed.
    pub fn set<R: tauri::Runtime>(
        &self,
        app: &tauri::AppHandle<R>,
        change: impl FnOnce(&mut SynthesisStatus),
    ) {
        if let Some(changed) = self.status.update(change) {
            status::announce(app, &changed);
        }
    }

    /// The handle of the background thread, when one runs.
    pub fn worker(&self) -> Option<Worker> {
        self.worker.lock().ok().and_then(|guard| guard.clone())
    }

    /// Replace the background thread. The old one ends.
    pub fn install_worker(&self, worker: Option<Worker>) {
        let Ok(mut guard) = self.worker.lock() else {
            return;
        };
        if let Some(old) = guard.take() {
            old.stop();
        }
        *guard = worker;
    }
}

impl SynthesisState {
    /// Replace the watch on the storage root. The old one ends.
    pub fn install_watch(&self, watch: Option<StoreWatch>) {
        if let Ok(mut guard) = self.watch.lock() {
            *guard = watch;
        }
    }
}

/// Tell the branch store that something under the storage root changed.
/// Never blocks and never fails. A project with no branch ignores it.
pub fn request_sync<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    use crate::project_scope::ProjectStores as _;
    if let Some(state) = app.try_project_store::<SynthesisState>() {
        if let Some(worker) = state.worker() {
            worker.changed();
        }
    }
}
