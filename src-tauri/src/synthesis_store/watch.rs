//! The watch on the storage root of the `synthesis` branch.
//!
//! Any change under the moved set tells the background thread to commit. The
//! watch holds no logic of its own: the thread debounces and decides.

use std::path::Path;
use std::time::Duration;

use notify_debouncer_mini::notify::{RecommendedWatcher, RecursiveMode};
use notify_debouncer_mini::{new_debouncer, Debouncer};

use super::sync::Worker;

/// How long the watch collects events before it reports a batch.
const DEBOUNCE: Duration = Duration::from_millis(500);

/// A live watch. Dropping it ends the watch.
pub struct StoreWatch {
    _debouncer: Debouncer<RecommendedWatcher>,
}

/// Watch `<store_root>/.synthesis` and tell `worker` about each batch of
/// changes. Returns `None` where the watch cannot start: the thread still
/// commits at the next start, and the author's action never fails because of it.
pub fn start(store_root: &Path, worker: Worker) -> Option<StoreWatch> {
    let watched = store_root.join(".synthesis");
    let mut debouncer = new_debouncer(
        DEBOUNCE,
        crate::project_scope::context::wrap_handler(
            move |result: notify_debouncer_mini::DebounceEventResult| {
                if result.is_ok_and(|events| !events.is_empty()) {
                    worker.changed();
                }
            },
        ),
    )
    .ok()?;
    debouncer.watcher().watch(&watched, RecursiveMode::Recursive).ok()?;
    Some(StoreWatch { _debouncer: debouncer })
}
