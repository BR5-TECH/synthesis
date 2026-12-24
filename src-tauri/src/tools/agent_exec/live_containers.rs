//! The agent containers of this process that are not yet removed
//! (EAC-FR-XPCH).
//!
//! A cancelled turn removes its container only after its run returns, and the
//! application exit does not wait for that. So each launch puts its container
//! here before the run starts, and takes it out when its removal is confirmed.
//! At exit, every container still here is removed, and the registry closes:
//! a launch that comes later starts no container (EAC-FR-KCVM).

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use super::*;

/// EAC-FR-XPCH: one bound for all the removals at exit together.
pub(crate) const EXIT_REMOVAL_BOUND: Duration = Duration::from_secs(10);

/// The containers that a launch created and did not yet remove, each with the
/// runtime that created it.
#[derive(Default)]
pub(crate) struct LiveContainers {
    state: Mutex<Registry>,
    /// Hears the names after each change, before the container of a new name
    /// starts. Only the service of an environment has it (RNV-FR-STRT).
    names_changed: std::sync::OnceLock<NamesChanged>,
}

type NamesChanged = Box<dyn Fn(Vec<String>) + Send + Sync>;

#[derive(Default)]
struct Registry {
    entries: HashMap<String, Arc<dyn DockerRuntime>>,
    /// EAC-FR-KCVM: the exit removal started. Under the same lock as the
    /// entries, so no registration slips in after the exit took them.
    closed: bool,
}

impl LiveContainers {
    /// The container `name` is about to be created by `runtime`. Answers
    /// `false`, and records nothing, after the exit removal started: that
    /// launch must not start its container (EAC-FR-KCVM).
    #[must_use]
    pub(crate) fn register(&self, name: &str, runtime: Arc<dyn DockerRuntime>) -> bool {
        let mut registry = self.lock();
        if registry.closed {
            return false;
        }
        registry.entries.insert(name.to_string(), runtime);
        self.tell(&registry);
        true
    }

    // Only the service of an environment uses it.
    #[cfg(any(feature = "windowless", test))]
    pub(crate) fn tell_names(&self, hears: NamesChanged) {
        let _ = self.names_changed.set(hears);
    }

    /// Under the lock, so the last call has the last names. An exit tells only at
    /// its end, because the removals of it can fail.
    fn tell(&self, registry: &Registry) {
        if !registry.closed {
            self.tell_these(registry.entries.keys().cloned().collect());
        }
    }

    fn tell_these(&self, names: Vec<String>) {
        if let Some(hears) = self.names_changed.get() {
            hears(names);
        }
    }

    /// The removal of `name` is confirmed, so the exit has nothing to do for
    /// it. A container whose removal failed stays, so the exit tries it again.
    /// The exit takes every entry once and puts none back.
    pub(crate) fn removed(&self, name: &str) {
        let mut registry = self.lock();
        registry.entries.remove(name);
        self.tell(&registry);
    }

    /// The names that are not yet removed, in no particular order.
    #[cfg(test)]
    pub(crate) fn names(&self) -> Vec<String> {
        self.lock().entries.keys().cloned().collect()
    }

    /// EAC-FR-KCVM: close the registry. Answers whether it still holds a
    /// container.
    fn close(&self) -> bool {
        let mut registry = self.lock();
        registry.closed = true;
        !registry.entries.is_empty()
    }

    /// EAC-FR-KCVM: close the registry and take every entry. No entry comes
    /// after this.
    fn close_and_take_all(&self) -> Vec<(String, Arc<dyn DockerRuntime>)> {
        let mut registry = self.lock();
        registry.closed = true;
        registry.entries.drain().collect()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Registry> {
        // A panic while the lock was held leaves a map that is still valid.
        self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

static LIVE: LazyLock<LiveContainers> = LazyLock::new(LiveContainers::default);

/// The registry of this process.
pub(crate) fn production() -> &'static LiveContainers {
    &LIVE
}

/// EAC-FR-XPCH, EAC-FR-KCVM: close `live` and remove every container it held,
/// at the same time, with one bound for all of them. Returns the names whose
/// removal was not confirmed.
pub(crate) async fn remove_all<S>(sink: &S, live: &LiveContainers, bound: Duration) -> Vec<String>
where
    S: LogSink + Clone + Send + Sync + 'static,
{
    let entries = live.close_and_take_all();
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
    live.tell_these(failed.clone());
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

/// RNV-FR-STRT: remove containers that an earlier process started. The answer is
/// whether Docker answers, and the names that are not gone. Where Docker is not
/// set up there is nothing to wait for.
#[cfg(feature = "windowless")]
pub(crate) async fn remove_by_name<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    names: Vec<String>,
) -> (bool, Vec<String>) {
    use tauri::Manager;
    let store = app.state::<GlobalSettingsStore>();
    let Ok(runtime) = AgentCliExecutor::default().runtime_for(&store) else {
        return (true, names);
    };
    if runtime.build_volumes().await.is_err() {
        return (false, names);
    }
    let mut left = Vec::new();
    for name in names {
        match runtime.remove_container(&name).await {
            Ok(runtime::ContainerRemoval::Gone) => {}
            _ => left.push(name),
        }
    }
    (true, left)
}

/// EAC-FR-XPCH: remove every agent container of this process before the
/// application exits. Runs on a thread of its own, so it never blocks inside
/// an asynchronous runtime.
pub fn remove_all_before_exit<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    // EAC-FR-KCVM: closed first, so no launch adds a container after the
    // check below.
    if !production().close() {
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
