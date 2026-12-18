//! The removal of a container whose start did not finish (EAP-FR-OMXF,
//! EAP-FR-ZEWQ).
//!
//! A start can create a container and then fail, or the turn can stop while
//! the start waits. In both cases no handle comes back, so nothing else can
//! remove the container. The guard removes it by name: at once on a failure
//! path, and from a spawned task when the start future is dropped.

use super::BoxFuture;

/// The removal that a guard runs.
type Removal = Box<dyn FnOnce() -> BoxFuture<'static, ()> + Send>;

/// Removes a container unless the start that made it finished.
pub struct RemoveOnDrop {
    removal: Option<Removal>,
}

impl RemoveOnDrop {
    /// A guard that runs `removal` unless it is disarmed.
    pub fn new(removal: impl FnOnce() -> BoxFuture<'static, ()> + Send + 'static) -> Self {
        RemoveOnDrop { removal: Some(Box::new(removal)) }
    }

    /// The start finished: the handle removes the container from now on.
    pub fn disarm(mut self) {
        self.removal = None;
    }

    /// The start failed: remove the container now.
    pub async fn remove_now(mut self) {
        if let Some(removal) = self.removal.take() {
            removal().await;
        }
    }
}

impl Drop for RemoveOnDrop {
    fn drop(&mut self) {
        let Some(removal) = self.removal.take() else { return };
        // The start future was dropped: the removal runs on its own task.
        // Outside a runtime there is nothing to run it on.
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn(removal());
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use tokio::sync::Notify;

    use super::*;

    fn counting(notify: Arc<Notify>) -> RemoveOnDrop {
        RemoveOnDrop::new(move || Box::pin(async move { notify.notify_one() }))
    }

    // EAP-FR-OMXF, EAP-FR-ZEWQ: a dropped guard removes the container on its
    // own task; a disarmed guard removes nothing.
    #[tokio::test]
    async fn a_dropped_guard_removes_and_a_disarmed_guard_does_not() {
        let removed = Arc::new(Notify::new());
        drop(counting(removed.clone()));
        removed.notified().await;

        let kept = Arc::new(Notify::new());
        counting(kept.clone()).disarm();
        // A removal would store a permit; none is stored.
        let waited = tokio::time::timeout(std::time::Duration::ZERO, kept.notified()).await;
        assert!(waited.is_err(), "a disarmed guard removes nothing");
    }

    // EAP-FR-OMXF: a failed start removes the container before it returns.
    #[tokio::test]
    async fn remove_now_runs_the_removal_in_place() {
        let removed = Arc::new(Notify::new());
        counting(removed.clone()).remove_now().await;
        // The permit is stored, so the wait ends at once.
        removed.notified().await;
    }
}
