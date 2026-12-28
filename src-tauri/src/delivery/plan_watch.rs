//! PST-FR-JIVM: the watch of the plan file. The file is on the branch
//! `synthesis`, which no other watch reports by its content, and a merge of that
//! branch can change it (SBY-FR-HVQI).

use std::sync::Mutex;
use std::time::Duration;

use notify_debouncer_mini::notify::{RecommendedWatcher, RecursiveMode};
use notify_debouncer_mini::{new_debouncer, DebounceEventResult, Debouncer};
use tauri::{AppHandle, Runtime};

use super::plan_file::{announce_text, PlanMoved, PLAN_FILE_NAME, PLAN_FLOW_ID};
use crate::fs::RootFs;
use crate::logging::{Domain, BUFFER};
use crate::project_scope::ProjectStores as _;

/// The window of the other watches of the project.
const DEBOUNCE: Duration = Duration::from_millis(300);

/// The watch of the open project. A new one replaces it.
#[derive(Default)]
pub struct PlanWatcher {
    watch: Mutex<Option<Debouncer<RecommendedWatcher>>>,
    /// DSR-FR-AKUD: an adoption that no window told yet.
    notice: Mutex<Option<PlanMoved>>,
}

impl PlanWatcher {
    fn set(&self, watch: Option<Debouncer<RecommendedWatcher>>) {
        *self.watch.lock().unwrap_or_else(|p| p.into_inner()) = watch;
    }

    pub fn stop(&self) {
        self.set(None);
    }

    pub fn set_notice(&self, moved: PlanMoved) {
        *self.notice.lock().unwrap_or_else(|p| p.into_inner()) = Some(moved);
    }

    pub fn take_notice(&self) -> Option<PlanMoved> {
        self.notice.lock().unwrap_or_else(|p| p.into_inner()).take()
    }
}

/// Watch the folder of the plan file, so that a file that is made later counts.
/// A watch that cannot start is logged and stops nothing.
pub fn start<R: Runtime>(app: &AppHandle<R>, root: &RootFs) {
    let Some(watcher) = app.try_project_store::<PlanWatcher>() else { return };
    watcher.stop();
    let store = root.synthesis_root();
    let folder = store.path().join(".synthesis");
    let (handle, watched) = (app.clone(), store.clone());
    let last = Mutex::new(checksum(&store));
    let on_batch = move |result: DebounceEventResult| {
        let Ok(events) = result else { return };
        if events.iter().any(|e| e.path.file_name().is_some_and(|n| n == PLAN_FILE_NAME)) {
            let now = checksum(&watched);
            let before = std::mem::replace(&mut *last.lock().unwrap(), now.clone());
            if now.is_some() != before.is_some() {
                // DSR-FR-RHUM: the source depends on the plan file.
                super::source::announce(&handle);
            }
            if now != before {
                changed(&handle, now.as_deref());
            }
        }
    };
    let started = new_debouncer(DEBOUNCE, crate::project_scope::context::wrap_handler(on_batch))
        .and_then(|mut debouncer| {
            debouncer.watcher().watch(&folder, RecursiveMode::NonRecursive)?;
            Ok(debouncer)
        });
    match started {
        Ok(debouncer) => watcher.set(Some(debouncer)),
        Err(e) => crate::logging::log_warn(
            app,
            &BUFFER,
            &[Domain::Backend],
            "plan file watch could not be started",
            crate::log_fields! { "reason" => e.to_string() },
        ),
    }
}

fn checksum(store: &RootFs) -> Option<String> {
    store.sha256_file(store.join(PLAN_FLOW_ID)).ok()
}

/// The plan file changed on disk. FOR-FR-MDXF: the Factory computes again. A
/// text that this application did not write goes to the surfaces too.
pub(crate) fn changed<R: Runtime>(app: &AppHandle<R>, checksum: Option<&str>) {
    crate::factory::orchestrator::recompute::schedule(app);
    let Some(checksum) = checksum else { return };
    let tracker = app.try_project_store::<crate::artifacts::ContentTracker>();
    let own = tracker.as_ref().and_then(|t| t.current(PLAN_FLOW_ID));
    if own.as_deref() != Some(checksum) {
        if let Some(tracker) = &tracker {
            tracker.record(PLAN_FLOW_ID, checksum);
        }
        announce_text(app, checksum);
    }
}
