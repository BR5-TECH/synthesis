//! The registry of the one running search (SCC-FR-12, SCC-FR-14).

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use super::Stop;

/// The at-most-one running search (SCC-FR-12), plus the id counter.
#[derive(Default)]
pub struct SearchRegistry {
    inner: Mutex<Option<(String, Stop)>>,
    next: AtomicUsize,
}

impl SearchRegistry {
    /// A fresh id, unique for the lifetime of the running application.
    pub(super) fn next_id(&self) -> String {
        format!("search-{}", self.next.fetch_add(1, Ordering::SeqCst))
    }

    /// SCC-FR-12: install `id` as the running search, superseding whatever was
    /// running. The superseded search ends itself with `reason = "superseded"`,
    /// so a caller never has to cancel before starting.
    pub(super) fn install(&self, id: &str) -> Stop {
        let stop = Stop::new();
        let mut guard = match self.inner.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        if let Some((_, previous)) = guard.replace((id.to_string(), stop.clone())) {
            previous.supersede();
        }
        stop
    }

    /// SCC-FR-14: stop `id` if it is the running search. An id that has already
    /// ended is a no-op, not an error.
    pub(super) fn cancel(&self, id: &str) {
        let guard = match self.inner.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        if let Some((running, stop)) = guard.as_ref() {
            if running == id {
                stop.cancel();
            }
        }
    }

    /// Drop `id` from the registry once it has ended — but only if it is still
    /// the running one, so a search that ended because it was superseded does
    /// not evict its successor on the way out.
    pub(super) fn retire(&self, id: &str) {
        let mut guard = match self.inner.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        if guard.as_ref().is_some_and(|(running, _)| running == id) {
            *guard = None;
        }
    }

    /// Stop whatever is running, as part of a project close or worktree change.
    /// The search ends with `cancelled` and emits its one terminal event.
    pub fn cancel_running(&self) {
        let guard = match self.inner.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        if let Some((_, stop)) = guard.as_ref() {
            stop.cancel();
        }
    }
}
