//! The delegations of one open project: the runs that are live, and the slots of
//! the sub-agents that work (DLG-FR-VAXG).

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use super::DelegationRun;

/// DLG-FR-VAXG: the sub-agents that work at one time.
pub const MAX_SUB_AGENTS: usize = 5;

/// How often a queued task looks for a cancel while it waits.
const CANCEL_POLL: Duration = Duration::from_millis(50);

#[derive(Default)]
pub struct Delegations {
    runs: Mutex<HashMap<String, Arc<DelegationRun>>>,
    working: Arc<(Mutex<usize>, Condvar)>,
}

/// The slot of one working sub-agent, freed on drop.
pub struct SlotGuard(Arc<(Mutex<usize>, Condvar)>);

impl Drop for SlotGuard {
    fn drop(&mut self) {
        let (lock, cvar) = &*self.0;
        let mut working = lock.lock().unwrap_or_else(|e| e.into_inner());
        *working = working.saturating_sub(1);
        cvar.notify_all();
    }
}

impl Delegations {
    /// Wait for a free slot. `None` where `cancelled` is set first.
    pub fn acquire(&self, cancelled: &AtomicBool) -> Option<SlotGuard> {
        let (lock, cvar) = &*self.working;
        let mut working = lock.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if cancelled.load(Ordering::SeqCst) {
                return None;
            }
            if let Some(slot) = self.take(&mut working) {
                return Some(slot);
            }
            working = cvar.wait_timeout(working, CANCEL_POLL).unwrap_or_else(|e| e.into_inner()).0;
        }
    }

    /// A slot where one is free, with `working` locked by the caller.
    fn take(&self, working: &mut usize) -> Option<SlotGuard> {
        (*working < MAX_SUB_AGENTS).then(|| {
            *working += 1;
            SlotGuard(Arc::clone(&self.working))
        })
    }

    pub fn insert(&self, run: Arc<DelegationRun>) {
        let id = run.id();
        self.runs.lock().unwrap_or_else(|e| e.into_inner()).insert(id, run);
    }

    pub fn remove(&self, id: &str) {
        self.runs.lock().unwrap_or_else(|e| e.into_inner()).remove(id);
    }

    pub fn get(&self, id: &str) -> Option<Arc<DelegationRun>> {
        self.runs.lock().unwrap_or_else(|e| e.into_inner()).get(id).cloned()
    }

    /// DLG-FR-PIGN: the project closes, so every live task is interrupted.
    pub fn interrupt_all(&self) {
        let runs: Vec<_> =
            self.runs.lock().unwrap_or_else(|e| e.into_inner()).values().cloned().collect();
        for run in runs {
            run.interrupt();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // DLG-FR-VAXG: five sub-agents hold a slot, a sixth gets none until one is
    // free, and a cancelled waiter gets none.
    #[test]
    fn a_sixth_sub_agent_gets_no_slot_until_one_is_free() {
        let delegations = Delegations::default();
        let never = AtomicBool::new(false);
        let mut held: Vec<_> =
            (0..MAX_SUB_AGENTS).map(|_| delegations.acquire(&never).unwrap()).collect();
        let free = || delegations.take(&mut delegations.working.0.lock().unwrap());
        assert!(free().is_none());
        assert!(delegations.acquire(&AtomicBool::new(true)).is_none());
        held.pop();
        assert!(delegations.acquire(&never).is_some());
    }
}
