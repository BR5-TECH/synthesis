//! The deadline of a turn whose agent can wait for the author
//! (`EAC-execute-agent-cli.md` EAC-FR-MSFR).
//!
//! The runtimes bound a run by one fixed timeout. A launch with an author desk
//! gives them a longer one, and this clock ends the run at the turn's own
//! limit plus the time its escalation calls waited. A run that the clock ends
//! is reported as timed out, as a runtime timeout is.

use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crate::tools::author_tools::WaitClock;

/// How much longer than the turn's limit a runtime may let a run go, where
/// the clock ends it. Each question wait is at most 2 hours (PSS-FR-JFCB).
pub(super) const ALLOWANCE: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// How often the clock looks again while a call waits.
const LOOK_AGAIN: Duration = Duration::from_secs(1);

/// EAC-FR-MSFR: the timeout a runtime gets for a turn with `limit`.
pub(super) fn runtime_limit(limit: Duration, clocked: bool) -> Duration {
    if clocked {
        limit + ALLOWANCE
    } else {
        limit
    }
}

/// EAC-FR-MSFR: a future that ends when `limit` plus the waited time of
/// `clock` has passed since now, and no call waits.
pub(super) async fn expired(clock: &WaitClock, limit: Duration) {
    let started = tokio::time::Instant::now();
    loop {
        let deadline = started + limit + clock.waited();
        let now = tokio::time::Instant::now();
        if now >= deadline && !clock.is_waiting() {
            return;
        }
        let next = if clock.is_waiting() { now + LOOK_AGAIN } else { deadline };
        tokio::time::sleep_until(next.max(now + Duration::from_millis(10))).await;
    }
}

/// EAC-FR-MSFR: run `run` under the clock. Where the clock ends first, the
/// run is cancelled through `cancel`, `ended` is set, and the run is awaited
/// to its end, so the runtime still removes what it started.
pub(super) async fn bounded<F: Future>(
    run: F,
    clock: Option<&WaitClock>,
    limit: Duration,
    cancel: &super::CancellationToken,
    ended: &AtomicBool,
) -> F::Output {
    let Some(clock) = clock else {
        return run.await;
    };
    tokio::pin!(run);
    tokio::select! {
        output = &mut run => output,
        _ = expired(clock, limit) => {
            ended.store(true, Ordering::SeqCst);
            cancel.cancel();
            run.await
        }
    }
}

/// EAC-FR-MSFR: the clock of one launch.
pub(super) struct TurnClock<'a> {
    clock: Option<&'a WaitClock>,
    limit: Duration,
    ended: AtomicBool,
}

impl<'a> TurnClock<'a> {
    pub(super) fn new(clock: Option<&'a WaitClock>, limit: Duration) -> Self {
        Self { clock, limit, ended: AtomicBool::new(false) }
    }

    /// The timeout the runtime gets.
    pub(super) fn runtime_limit(&self) -> Duration {
        runtime_limit(self.limit, self.clock.is_some())
    }

    /// [`bounded`] under this clock.
    pub(super) async fn bounded<F: Future>(
        &self,
        run: F,
        cancel: &super::CancellationToken,
    ) -> F::Output {
        bounded(run, self.clock, self.limit, cancel, &self.ended).await
    }

    /// The end of a run: `TimedOut` where the clock ended it and the caller
    /// did not cancel it, else `end` as it is. A stop of the caller stays a
    /// cancellation.
    pub(super) fn end_of(&self, end: super::RunEnd, caller_cancelled: bool) -> super::RunEnd {
        if self.ended.load(Ordering::SeqCst) && end == super::RunEnd::Cancelled && !caller_cancelled
        {
            return super::RunEnd::TimedOut;
        }
        end
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // EAC-FR-MSFR: the clock ends at the limit where no call waited.
    #[tokio::test(start_paused = true)]
    async fn the_clock_ends_at_the_limit_with_no_wait() {
        let clock = WaitClock::default();
        let started = tokio::time::Instant::now();
        expired(&clock, Duration::from_secs(60)).await;
        assert_eq!(started.elapsed().as_secs(), 60);
    }

    // EAC-FR-MSFR: the clock does not end while a call waits, past the limit.
    #[tokio::test(start_paused = true)]
    async fn the_clock_does_not_end_while_a_call_waits() {
        let clock = WaitClock::default();
        clock.begin();
        let expiry = expired(&clock, Duration::from_secs(60));
        tokio::pin!(expiry);
        let waited = tokio::time::timeout(Duration::from_secs(600), &mut expiry).await;
        assert!(waited.is_err(), "the clock stays stopped while the call waits");
        clock.end();
        let started = tokio::time::Instant::now();
        expiry.await;
        let rest = started.elapsed().as_secs();
        assert!((60..=61).contains(&rest), "the whole limit is left after the wait: {rest} s");
    }

    // EAC-FR-MSFR, GXD-FR-WWDJ: the deadline moves later by the time a call
    // waited: a limit of 60 s with a wait from 10 s to 40 s ends at 90 s.
    #[tokio::test(start_paused = true)]
    async fn the_deadline_moves_by_the_waited_time() {
        let clock = std::sync::Arc::new(WaitClock::default());
        let started = tokio::time::Instant::now();
        let waits = clock.clone();
        let waiter = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(10)).await;
            waits.begin();
            tokio::time::sleep(Duration::from_secs(30)).await;
            waits.end();
        });
        expired(&clock, Duration::from_secs(60)).await;
        waiter.await.unwrap();
        let ended = started.elapsed().as_secs();
        assert!((90..=91).contains(&ended), "ended at {ended} s");
        assert_eq!(clock.waited(), Duration::from_secs(30));
    }

    // EAC-FR-MSFR: a run that the clock ends is cancelled and marked ended;
    // a run that ends first is not.
    #[tokio::test(start_paused = true)]
    async fn the_clock_cancels_a_run_that_outlives_it() {
        let clock = WaitClock::default();
        let cancel = crate::tools::agent_exec::ExecutionCancellation::new();
        let ended = AtomicBool::new(false);
        let watched = cancel.clone();
        let run = async move {
            while !watched.is_cancelled() {
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
            "stopped"
        };
        let out = bounded(run, Some(&clock), Duration::from_secs(30), &cancel, &ended).await;
        assert_eq!(out, "stopped");
        assert!(ended.load(Ordering::SeqCst));

        let cancel = crate::tools::agent_exec::ExecutionCancellation::new();
        let ended = AtomicBool::new(false);
        let out =
            bounded(async { "done" }, Some(&clock), Duration::from_secs(30), &cancel, &ended).await;
        assert_eq!(out, "done");
        assert!(!ended.load(Ordering::SeqCst) && !cancel.is_cancelled());
        assert_eq!(runtime_limit(Duration::from_secs(5), false), Duration::from_secs(5));
        let turn = TurnClock::new(Some(&clock), Duration::from_secs(5));
        use crate::tools::agent_exec::runtime::RunEnd;
        assert_eq!(turn.end_of(RunEnd::Cancelled, false), RunEnd::Cancelled, "not ended yet");
        turn.ended.store(true, Ordering::SeqCst);
        assert_eq!(turn.end_of(RunEnd::Cancelled, false), RunEnd::TimedOut);
        assert_eq!(turn.end_of(RunEnd::Cancelled, true), RunEnd::Cancelled, "the caller's stop");
        assert_eq!(turn.end_of(RunEnd::Exited, false), RunEnd::Exited);
        assert!(runtime_limit(Duration::from_secs(5), true) > Duration::from_secs(5));
    }
}
