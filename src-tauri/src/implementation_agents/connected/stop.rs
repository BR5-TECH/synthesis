//! Why an ACP turn stops before its prompt returns (EAP-FR-BTUF,
//! EAC-FR-ZVRP).
//!
//! One value for the whole turn: the first cause wins. Every wait of the turn
//! (a pending permission, a terminal that runs, the prompt itself) ends when
//! it is set.

use std::sync::Arc;
use std::time::Duration;

use tokio::sync::watch;

use crate::implementation_agents::CancellationToken;

/// How often the caller's cancellation flag is read.
const CANCEL_POLL: Duration = Duration::from_millis(50);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::implementation_agents) enum StopCause {
    /// The caller cancelled the turn.
    Cancelled,
    /// The turn time limit passed.
    TimedOut,
    /// The durable sink could not keep an activity (EAC-FR-ZVRP).
    DurableFailed,
}

#[derive(Clone)]
pub(in crate::implementation_agents) struct Stop {
    sender: Arc<watch::Sender<Option<StopCause>>>,
}

impl Stop {
    pub(in crate::implementation_agents) fn new() -> Self {
        let (sender, _) = watch::channel(None);
        Stop { sender: Arc::new(sender) }
    }

    /// Set the cause, where none is set yet.
    pub(in crate::implementation_agents) fn stop(&self, cause: StopCause) {
        self.sender.send_if_modified(|held| {
            if held.is_none() {
                *held = Some(cause);
                true
            } else {
                false
            }
        });
    }

    pub(in crate::implementation_agents) fn cause(&self) -> Option<StopCause> {
        *self.sender.borrow()
    }

    /// Ends once a cause is set.
    pub(in crate::implementation_agents) async fn stopped(&self) {
        let mut receiver = self.sender.subscribe();
        let _ = receiver.wait_for(Option::is_some).await;
    }

    /// Set `Cancelled` when the caller cancels, and `TimedOut` after `limit`.
    /// The watch ends with the turn, when `done` is set.
    pub(in crate::implementation_agents) fn watch(
        &self,
        cancellation: CancellationToken,
        limit: Duration,
        done: Arc<std::sync::atomic::AtomicBool>,
    ) -> tokio::task::JoinHandle<()> {
        let stop = self.clone();
        tokio::spawn(async move {
            use std::sync::atomic::Ordering;
            let deadline = tokio::time::Instant::now() + limit;
            loop {
                if done.load(Ordering::SeqCst) || stop.cause().is_some() {
                    return;
                }
                if cancellation.is_cancelled() {
                    stop.stop(StopCause::Cancelled);
                    return;
                }
                if tokio::time::Instant::now() >= deadline {
                    stop.stop(StopCause::TimedOut);
                    return;
                }
                let next = (tokio::time::Instant::now() + CANCEL_POLL).min(deadline);
                tokio::select! {
                    _ = tokio::time::sleep_until(next) => {}
                    _ = stop.stopped() => return,
                }
            }
        })
    }
}
