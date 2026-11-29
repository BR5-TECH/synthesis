//! One in-process lock per draft id.
//!
//! The blocking commands of this module run on a thread pool, so two of them
//! can change one draft at the same time. Each read-modify-write of a draft's
//! `draft.toml` or prompt file holds this lock from its read to its last write,
//! so a rename and a prompt save of one draft cannot leave two prompt files,
//! and a stamp of `updated_at` cannot put back a name or a status that another
//! write changed (DRS-FR-12, DRS-FR-25).
//!
//! The lock is synchronous: hold it only on a blocking thread, never across an
//! `await`. It is not reentrant: a function that holds it calls only helpers
//! that do not take it again.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};

type LockMap = HashMap<String, Arc<Mutex<()>>>;

static DRAFT_LOCKS: LazyLock<Mutex<LockMap>> = LazyLock::new(|| Mutex::new(HashMap::new()));

fn locks() -> MutexGuard<'static, LockMap> {
    DRAFT_LOCKS.lock().unwrap_or_else(|e| e.into_inner())
}

/// Run `work` while this process holds the lock of draft `id`. Work on other
/// drafts runs in parallel.
pub(crate) fn with_draft_lock<T>(id: &str, work: impl FnOnce() -> T) -> T {
    let entry = Arc::clone(locks().entry(id.to_string()).or_default());
    let outcome = {
        let _held = entry.lock().unwrap_or_else(|e| e.into_inner());
        work()
    };
    // Remove the entry when no other caller holds or waits for it. A caller
    // gets a clone only under the map lock, so a count of two (the map and
    // this caller) read under that lock means nobody else has one.
    let mut map = locks();
    if Arc::strong_count(&entry) == 2 {
        map.remove(id);
    }
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    // DRS-FR-12: two callers of one draft never run their work at the same
    // time. Each worker checks that it is alone inside the lock.
    #[test]
    fn work_on_one_draft_never_overlaps() {
        let inside = AtomicUsize::new(0);
        let overlaps = AtomicUsize::new(0);
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| {
                    for _ in 0..200 {
                        with_draft_lock("draft-lock-test-one", || {
                            if inside.fetch_add(1, Ordering::SeqCst) != 0 {
                                overlaps.fetch_add(1, Ordering::SeqCst);
                            }
                            std::thread::yield_now();
                            inside.fetch_sub(1, Ordering::SeqCst);
                        });
                    }
                });
            }
        });
        assert_eq!(overlaps.load(Ordering::SeqCst), 0);
    }

    // DRS-FR-12: the lock of one draft does not block work on another. The
    // worker of draft b runs while the lock of draft a is held.
    #[test]
    fn work_on_another_draft_is_not_blocked() {
        with_draft_lock("draft-lock-test-a", || {
            let ran = std::thread::scope(|scope| {
                scope.spawn(|| with_draft_lock("draft-lock-test-b", || true)).join().unwrap()
            });
            assert!(ran);
        });
    }

    // The map keeps no entry for a draft that nobody holds.
    #[test]
    fn a_released_lock_leaves_no_entry() {
        with_draft_lock("draft-lock-test-released", || ());
        assert!(!locks().contains_key("draft-lock-test-released"));
    }
}
