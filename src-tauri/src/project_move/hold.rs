//! PMV-FR-VPTL: while a project moves, nothing new starts in it.

use std::sync::atomic::{AtomicU64, Ordering};

use crate::project_scope::ProjectStores as _;

/// A hold ends by itself, so that a laptop that went away does not keep a host
/// from its work.
const LIMIT_MS: u64 = 20 * 60_000;

/// One for each project.
#[derive(Default)]
pub struct MoveHold(AtomicU64);

impl MoveHold {
    pub fn hold(&self, now_ms: u64) {
        self.0.store(now_ms + LIMIT_MS, Ordering::SeqCst);
    }

    pub fn release(&self) {
        self.0.store(0, Ordering::SeqCst);
    }

    pub fn is_held(&self, now_ms: u64) -> bool {
        now_ms < self.0.load(Ordering::SeqCst)
    }
}

/// Whether the project of the running code moves now.
pub fn moves_now<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> bool {
    let now = crate::compute::manager::system_now_ms();
    app.try_project_store::<MoveHold>().is_some_and(|hold| hold.is_held(now))
}

#[cfg(test)]
mod tests {
    use super::*;

    // PMV-FR-VPTL: a hold ends with the move, and at the latest after its limit.
    #[test]
    fn a_hold_ends() {
        let hold = MoveHold::default();
        assert!(!hold.is_held(1));
        hold.hold(1);
        assert!(hold.is_held(LIMIT_MS) && !hold.is_held(LIMIT_MS + 1));
        hold.release();
        assert!(!hold.is_held(1));
    }
}
