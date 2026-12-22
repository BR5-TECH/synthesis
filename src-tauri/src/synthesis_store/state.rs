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
    gate: Mutex<MountGate>,
    /// The last count of the old copies on the code branch.
    pub(in crate::synthesis_store) old_copies: super::old_copies::Cache,
}

/// Whether a mount runs, and whether another one is due after it
/// (SBM-FR-WQNB).
#[derive(Default)]
struct MountGate {
    running: bool,
    due: bool,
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
    /// Ask to run a mount. `true` means that the caller runs it now and must end
    /// it with [`SynthesisState::finish_mount`]. `false` means that a mount runs:
    /// the request is kept, and that mount runs once more when it ends.
    pub fn begin_mount(&self) -> bool {
        let Ok(mut gate) = self.gate.lock() else {
            return true;
        };
        if gate.running {
            gate.due = true;
            return false;
        }
        gate.running = true;
        true
    }

    /// End a mount. `true` means that a request came during it, so the caller
    /// runs one more mount. `false` means that the gate is free.
    pub fn finish_mount(&self) -> bool {
        let Ok(mut gate) = self.gate.lock() else {
            return false;
        };
        if gate.due {
            gate.due = false;
            return true;
        }
        gate.running = false;
        false
    }

    /// Free the gate of a mount that stopped before it ended, for example by a
    /// panic. A request that was kept is dropped with it.
    pub fn abandon_mount(&self) {
        if let Ok(mut gate) = self.gate.lock() {
            gate.running = false;
            gate.due = false;
        }
    }

    /// Replace the watch on the storage root. The old one ends.
    pub fn install_watch(&self, watch: Option<StoreWatch>) {
        if let Ok(mut guard) = self.watch.lock() {
            *guard = watch;
        }
    }
}

/// Share one draft: commit it to the branch and push it (SBY-FR-XOMT). Called
/// where a decision of the author about the draft landed. Never blocks and never
/// fails. A project with no store ignores it.
pub fn share_draft<R: tauri::Runtime>(app: &tauri::AppHandle<R>, draft_id: &str) {
    use crate::project_scope::ProjectStores as _;
    if draft_id.is_empty() {
        return;
    }
    if let Some(worker) = app.try_project_store::<SynthesisState>().and_then(|s| s.worker()) {
        worker.share(draft_id);
    }
}
