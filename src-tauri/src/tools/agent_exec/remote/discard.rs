//! The runs that the author discarded (REX-FR-KILL). Their turns send and
//! bring back nothing, and the delete of the exchange branch of a run waits for
//! a push that is in progress (GRD-FR-LCWE).

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex};

#[derive(Default)]
pub(super) struct Gate {
    discarded: AtomicBool,
    /// Held while a turn of the run sends or brings back its code.
    pub(super) push: tokio::sync::Mutex<()>,
}

impl Gate {
    pub(super) fn discarded(&self) -> bool {
        self.discarded.load(Ordering::SeqCst)
    }
}

static GATES: LazyLock<Mutex<HashMap<String, Arc<Gate>>>> = LazyLock::new(Default::default);

pub(super) fn gate_of(run_id: &str) -> Arc<Gate> {
    let mut gates = GATES.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    gates.entry(run_id.to_string()).or_default().clone()
}

/// Set it before the cancel of the turn, so that the turn reads it.
pub fn mark_discarded(run_id: &str) {
    gate_of(run_id).discarded.store(true, Ordering::SeqCst);
}

/// A discard that failed leaves the run as it was.
pub fn unmark_discarded(run_id: &str) {
    gate_of(run_id).discarded.store(false, Ordering::SeqCst);
}

#[cfg(test)]
pub fn is_discarded(run_id: &str) -> bool {
    gate_of(run_id).discarded()
}

/// Run `delete` after each push of the run that is in progress. The thread must
/// not run a task of the async runtime.
pub fn after_pushes<T>(run_id: &str, delete: impl FnOnce() -> T) -> T {
    let gate = gate_of(run_id);
    let _push = gate.push.blocking_lock();
    delete()
}
