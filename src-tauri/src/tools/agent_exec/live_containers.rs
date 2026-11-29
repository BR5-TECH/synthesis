//! The agent containers of this process that are not yet removed
//! (EAC-FR-XPCH).
//!
//! A cancelled turn removes its container only after its run returns, and the
//! application exit does not wait for that. So each launch puts its container
//! here before the run starts, and takes it out when its removal is confirmed.
//! At exit, every container still here is removed.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use super::*;

/// EAC-FR-XPCH: one bound for all the removals at exit together.
pub(crate) const EXIT_REMOVAL_BOUND: Duration = Duration::from_secs(10);

/// The containers that a launch created and did not yet remove, each with the
/// runtime that created it.
#[derive(Default)]
pub(crate) struct LiveContainers {
    entries: Mutex<HashMap<String, Arc<dyn DockerRuntime>>>,
}

impl LiveContainers {
    /// The container `name` is about to be created by `runtime`.
    pub(crate) fn register(&self, name: &str, runtime: Arc<dyn DockerRuntime>) {
        self.lock().insert(name.to_string(), runtime);
    }

    /// The removal of `name` is confirmed, so the exit has nothing to do for
    /// it. A container whose removal failed stays, so the exit tries it again.
    /// The exit takes every entry once and puts none back.
    pub(crate) fn removed(&self, name: &str) {
        self.lock().remove(name);
    }

    /// The names that are not yet removed, in no particular order.
    pub(crate) fn names(&self) -> Vec<String> {
        self.lock().keys().cloned().collect()
    }

    fn take_all(&self) -> Vec<(String, Arc<dyn DockerRuntime>)> {
        self.lock().drain().collect()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Arc<dyn DockerRuntime>>> {
        // A panic while the lock was held leaves a map that is still valid.
        self.entries.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

static LIVE: LazyLock<LiveContainers> = LazyLock::new(LiveContainers::default);

/// The registry of this process.
pub(crate) fn production() -> &'static LiveContainers {
    &LIVE
}

/// EAC-FR-XPCH: remove every container of `live` at the same time, with one
/// bound for all of them. Returns the names whose removal was not confirmed.
pub(crate) async fn remove_all<S>(sink: &S, live: &LiveContainers, bound: Duration) -> Vec<String>
where
    S: LogSink + Clone + Send + Sync + 'static,
{
    let entries = live.take_all();
    if entries.is_empty() {
        return Vec::new();
    }
    let names: Vec<String> = entries.iter().map(|(name, _)| name.clone()).collect();
    // Each removal records its own confirmation as it completes, so a bound
    // that passes names only the removals that did not confirm.
    let confirmed: Mutex<Vec<String>> = Mutex::new(Vec::new());
    let removals = entries.iter().map(|(name, runtime)| {
        let confirmed = &confirmed;
        async move {
            if super::launch_outcome::remove_confirmed(sink, runtime.as_ref(), name).await {
                confirmed
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .push(name.clone());
            }
        }
    });
    let _ = tokio::time::timeout(bound, futures_util::future::join_all(removals)).await;
    let confirmed = confirmed.into_inner().unwrap_or_else(|poisoned| poisoned.into_inner());
    let failed: Vec<String> =
        names.iter().filter(|name| !confirmed.contains(name)).cloned().collect();
    for name in &failed {
        logging::log_error(
            sink,
            &BUFFER,
            &[Domain::Ai, Domain::Backend],
            "agent container could not be removed before exit",
            log_fields! { "container" => name.as_str() },
        );
    }
    logging::log_info(
        sink,
        &BUFFER,
        &[Domain::Ai, Domain::Backend],
        "agent containers removed before exit",
        log_fields! {
            "containers" => names.len() as i64,
            "failed" => failed.len() as i64,
        },
    );
    failed
}

/// EAC-FR-XPCH: remove every agent container of this process before the
/// application exits. Runs on a thread of its own, so it never blocks inside
/// an asynchronous runtime.
pub fn remove_all_before_exit<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    if production().names().is_empty() {
        return;
    }
    let sink = app.clone();
    let done = crate::project_scope::context::thread_spawn(move || {
        tauri::async_runtime::block_on(async move {
            remove_all(&sink, production(), EXIT_REMOVAL_BOUND).await;
        });
    })
    .join();
    if done.is_err() {
        // The thread panicked. Nothing else can remove the containers now.
        logging::log_error(
            app,
            &BUFFER,
            &[Domain::Ai, Domain::Backend],
            "agent containers could not be removed before exit",
            log_fields! {},
        );
    }
}

#[cfg(test)]
#[path = "live_containers_tests.rs"]
mod tests;
