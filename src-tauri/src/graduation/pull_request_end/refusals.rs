//! The wait after GitHub refused the read of a pull request
//! (`RPR-run-pull-request.md` RPR-FR-LAWK, RPR-FR-FZRA).
//!
//! GitHub asks a client that polls to stop where an answer keeps refusing. The
//! waits are in memory, so a restart reads each pull request again.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

/// The wait after the first refusal.
const FIRST_WAIT: Duration = Duration::from_secs(5 * 60);
const LONGEST_WAIT: Duration = Duration::from_secs(60 * 60);

/// The project and the number of a pull request.
type Key = (String, u64);

#[derive(Default)]
struct Refusals(HashMap<Key, (u32, Instant)>);

impl Refusals {
    fn waits(&self, key: &Key, now: Instant) -> bool {
        self.0.get(key).is_some_and(|(_, until)| now < *until)
    }

    fn refused(&mut self, key: Key, now: Instant) {
        let count = self.0.get(&key).map_or(0, |(count, _)| *count);
        let wait = FIRST_WAIT.saturating_mul(1 << count.min(8)).min(LONGEST_WAIT);
        self.0.insert(key, (count + 1, now + wait));
    }
}

static REFUSALS: LazyLock<Mutex<Refusals>> = LazyLock::new(Mutex::default);

fn refusals() -> std::sync::MutexGuard<'static, Refusals> {
    REFUSALS.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn code_of(reason: &str) -> &str {
    crate::git::pull_requests::error_code(reason)
}

/// RPR-FR-LAWK: whether a failed read stops the reads that are left.
pub(crate) fn stops_the_rest(reason: &str) -> bool {
    let code = code_of(reason);
    code == crate::github_gate::ERR_RATE_LIMITED
        || code == crate::git::pull_requests::ERR_GITHUB_TOKEN_REJECTED
}

/// RPR-FR-FZRA: whether the background leaves out this pull request now.
pub(crate) fn waits(project_key: &str, number: u64) -> bool {
    refusals().waits(&(project_key.to_string(), number), Instant::now())
}

/// Note a failed read. Only a refusal starts a wait: a limit has the hold of the
/// request gate, and a broken connection says nothing about the pull request.
pub(crate) fn note_failure(project_key: &str, number: u64, reason: &str) {
    let code = code_of(reason);
    if code == crate::git::pull_requests::ERR_GITHUB_TOKEN_REJECTED
        || code == crate::git::pull_requests::ERR_PULL_REQUEST_NOT_FOUND
    {
        refusals().refused((project_key.to_string(), number), Instant::now());
    }
}

/// A read answered, or the author asked for one.
pub(crate) fn clear(project_key: &str, number: u64) {
    refusals().0.remove(&(project_key.to_string(), number));
}

/// The author asked for a read of every stream of the project.
pub(crate) fn clear_project(project_key: &str) {
    refusals().0.retain(|(key, _), _| key != project_key);
}

#[cfg(test)]
mod tests {
    use super::*;

    // RPR-FR-FZRA: the wait is 5 minutes, and each refusal doubles it, up to 1
    // hour.
    #[test]
    fn each_refusal_doubles_the_wait_up_to_one_hour() {
        let mut refusals = Refusals::default();
        let key = || ("p".to_string(), 7);
        let mut now = Instant::now();
        assert!(!refusals.waits(&key(), now));
        for minutes in [5, 10, 20, 40, 60, 60] {
            refusals.refused(key(), now);
            let end = now + Duration::from_secs(minutes * 60);
            assert!(refusals.waits(&key(), end - Duration::from_secs(1)), "{minutes}");
            assert!(!refusals.waits(&key(), end), "{minutes}");
            now = end;
        }
        assert!(!refusals.waits(&("p".to_string(), 8), now), "another pull request");
    }
}
