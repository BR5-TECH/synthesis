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

/// What a background read asks GitHub for. The watch reads more than the state,
/// so its refusal does not delay the state, and an answer of one does not end the
/// wait of the other.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Read {
    State,
    Watch,
}

/// The project, the read, and the number of a pull request. The number is
/// `None` for a refused token, which holds for each pull request.
type Key = (String, Read, Option<u64>);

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
pub(crate) fn waits(project_key: &str, read: Read, number: u64) -> bool {
    let (held, now) = (refusals(), Instant::now());
    let key = |number| (project_key.to_string(), read, number);
    held.waits(&key(Some(number)), now) || held.waits(&key(None), now)
}

/// Note a failed read. Only a refusal starts a wait: a limit has the hold of the
/// request gate, and a broken connection says nothing about the pull request.
pub(crate) fn note_failure(project_key: &str, read: Read, number: u64, reason: &str) {
    let of = match code_of(reason) {
        crate::git::pull_requests::ERR_GITHUB_TOKEN_REJECTED => None,
        crate::git::pull_requests::ERR_PULL_REQUEST_NOT_FOUND => Some(number),
        _ => return,
    };
    refusals().refused((project_key.to_string(), read, of), Instant::now());
}

/// A read answered, so the token and the pull request are good for it.
pub(crate) fn clear(project_key: &str, read: Read, number: u64) {
    let mut held = refusals();
    held.0.remove(&(project_key.to_string(), read, Some(number)));
    held.0.remove(&(project_key.to_string(), read, None));
}

/// The author asked for a read in the project.
pub(crate) fn clear_project(project_key: &str) {
    refusals().0.retain(|(key, _, _), _| key != project_key);
}

/// The tokens changed, so each pull request is read again.
pub fn forget_pull_request_refusals() {
    refusals().0.clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    // RPR-FR-FZRA: the wait is 5 minutes, and each refusal doubles it, up to 1
    // hour.
    #[test]
    fn each_refusal_doubles_the_wait_up_to_one_hour() {
        let mut refusals = Refusals::default();
        let key = || ("p".to_string(), Read::State, Some(7));
        let mut now = Instant::now();
        assert!(!refusals.waits(&key(), now));
        for minutes in [5, 10, 20, 40, 60, 60] {
            refusals.refused(key(), now);
            let end = now + Duration::from_secs(minutes * 60);
            assert!(refusals.waits(&key(), end - Duration::from_secs(1)), "{minutes}");
            assert!(!refusals.waits(&key(), end), "{minutes}");
            now = end;
        }
        assert!(
            !refusals.waits(&("p".to_string(), Read::State, Some(8)), now),
            "another pull request"
        );
    }
}
