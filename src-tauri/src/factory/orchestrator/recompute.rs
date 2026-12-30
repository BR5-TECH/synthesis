//! FOR-FR-MDXF, FOR-FR-VCOV, FOR-FR-KOML, FOR-FR-RGWB, DIB-FR-YWOK: the
//! orchestrator computes the statuses again on project open and on each
//! change of its sources, starts what is due, and emits the events.
//!
//! An event only schedules the work: the work runs on a thread of its own,
//! so no emitter waits for it. Events that come while the work runs are
//! folded into one more pass.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use tauri::{AppHandle, Runtime};

use crate::logging::{log_warn, Domain, LogBuffer, BUFFER};

use super::effects::{FactoryEffects, LiveEffects};
use super::events::emit_if_changed;
use super::snapshot::{adopt_runs, Snapshot};
use super::status::{latest_run, pull_request_merged};
use super::store::{home, update};

/// The state of the passes of one project.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PassState {
    pub running: bool,
    pub dirty: bool,
}

/// Whether a new pass starts now: not where one runs, which then makes one
/// more pass.
pub fn request_pass(state: &mut PassState) -> bool {
    if state.running {
        state.dirty = true;
        return false;
    }
    state.running = true;
    state.dirty = false;
    true
}

/// Whether the pass that ended runs again.
pub fn end_pass(state: &mut PassState) -> bool {
    if state.dirty {
        state.dirty = false;
        return true;
    }
    state.running = false;
    false
}

fn passes() -> &'static Mutex<HashMap<String, PassState>> {
    static PASSES: OnceLock<Mutex<HashMap<String, PassState>>> = OnceLock::new();
    PASSES.get_or_init(|| Mutex::new(HashMap::new()))
}

#[cfg(test)]
thread_local! {
    static SCHEDULED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// How many passes this test thread scheduled.
#[cfg(test)]
pub fn scheduled_for_test() -> usize {
    SCHEDULED.with(|s| s.get())
}

/// FOR-FR-MDXF: schedule one pass for the project of the running code. A
/// test counts the request and runs nothing.
pub fn schedule<R: Runtime>(app: &AppHandle<R>) {
    #[cfg(test)]
    {
        let _ = app;
        SCHEDULED.with(|s| s.set(s.get() + 1));
    }
    #[cfg(not(test))]
    schedule_live(app);
}

#[cfg_attr(test, allow(dead_code))]
fn schedule_live<R: Runtime>(app: &AppHandle<R>) {
    let key = crate::project_scope::context::current().unwrap_or_default();
    let start = {
        let mut map = passes().lock().unwrap_or_else(|p| p.into_inner());
        request_pass(map.entry(key.clone()).or_default())
    };
    if !start {
        return;
    }
    let app = app.clone();
    crate::project_scope::context::thread_spawn(move || loop {
        // A pass that panics ends, and the passes of the project go on.
        let pass = std::panic::AssertUnwindSafe(|| {
            recompute_impl(&app, &BUFFER, &LiveEffects);
            // FIN-FR-QNVK: an input that had to wait, for example for a move that
            // failed, starts now.
            crate::factory::intake::turns::with_turns(&app, |turns| {
                crate::factory::intake::turns::start_next(&app, turns);
            });
        });
        if std::panic::catch_unwind(pass).is_err() {
            log_warn(
                &app,
                &BUFFER,
                &[Domain::Backend],
                "factory pass ended on a panic",
                Default::default(),
            );
        }
        let again = {
            let mut map = passes().lock().unwrap_or_else(|p| p.into_inner());
            end_pass(map.entry(key.clone()).or_default())
        };
        if !again {
            break;
        }
    });
}

/// FOR-FR-VCOV, FOR-FR-OANR: bring the task records up to the run store: a
/// run of the record that the record does not list, and a pull request that
/// reads `merged`. Answers the task branches whose pull request merged.
fn settle_records<R: Runtime>(
    app: &AppHandle<R>,
    effects: &dyn FactoryEffects<R>,
) -> Result<Vec<(String, String)>, crate::factory::FactoryError> {
    let home = home(app)?;
    let runs = effects.runs(app);
    update(&home, |state| {
        adopt_runs(state, &runs);
        let mut merged = Vec::new();
        let ids: Vec<String> = state.tasks.iter().map(|record| record.item_id.clone()).collect();
        for item_id in ids {
            let Some(record) = state.task(&item_id) else { continue };
            if record.merged {
                continue;
            }
            // FOR-FR-FASX: the pull request of the latest run decides.
            let Some((_, run)) = latest_run(state, &item_id, &runs) else { continue };
            if !pull_request_merged(run) {
                continue;
            }
            let pull_request = run.pull_request.clone();
            let record = state.task_mut(&item_id);
            record.merged = true;
            // FOR-FR-BIPY: the pull request record is kept once it reads merged.
            record.pull_request = pull_request;
            if let Some(stream) = record.stream_id.clone() {
                merged.push((item_id.clone(), stream));
            }
        }
        Ok(merged)
    })
}

/// FOR-FR-MDXF: one pass. Errors are logged and end the pass.
pub fn recompute_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
) {
    let warn = |step: &str, code: &str| {
        log_warn(
            app,
            buffer,
            &[Domain::Backend],
            "factory pass step failed",
            crate::log_fields! { "step" => step, "code" => code },
        )
    };
    match settle_records(app, effects) {
        Ok(merged) => {
            for (item_id, stream) in merged {
                // RCN-FR-EBQW: a merge of a pull request waits for Reconcile.
                crate::factory::reconcile::add_pending_merge(app, buffer, &item_id);
                // RPR-FR-SRPD may have removed the stream already.
                let removed = if effects.stream_exists(app, &stream) {
                    effects.remove_task_branch(app, &stream)
                } else {
                    Ok(())
                }
                .and_then(|()| {
                    update(&home(app)?, |state| {
                        let record = state.task_mut(&item_id);
                        record.stream_id = None;
                        record.branch = None;
                        Ok(())
                    })
                });
                if let Err(e) = removed {
                    warn("remove_branch", &e.code);
                }
            }
        }
        Err(e) => return warn("settle", &e.code),
    }
    if let Err(e) = super::start::start_due(app, buffer, effects) {
        warn("start", &e.code);
    }
    // GRD-FR-LFVP: a drift run is the last one to get a slot.
    crate::graduation::dispatch_drift(app);
    match Snapshot::take(app, effects) {
        Ok(snapshot) => {
            crate::factory::brief::journal::note(app, buffer, &snapshot);
            emit_if_changed(app, &snapshot, false);
            crate::factory::inbox::ops::emit_if_changed(app, &snapshot);
            // MNT-FR-CDWI.
            crate::factory::maintainer::wake::look_for_signals(app, &snapshot);
        }
        Err(e) => warn("read", &e.code),
    }
}

/// FOR-FR-MDXF, FOR-FR-VCOV: a pass on project open.
pub fn on_project_opened<R: Runtime>(app: &AppHandle<R>) {
    // FBR-FR-DFFE.
    if let Err(e) = home(app).and_then(|home| crate::factory::brief::journal::trim(&home)) {
        log_warn(
            app,
            &BUFFER,
            &[Domain::Backend],
            "factory journal not trimmed",
            crate::log_fields! { "code" => &e.code },
        );
    }
    // FDS-FR-ZIGT.
    crate::factory::discussions::on_project_opened(app);
    // FIN-FR-DIMN.
    crate::factory::intake::turns::on_project_opened(app);
    // DRF-FR-CWCD.
    crate::factory::drift::planning::on_project_opened(app);
    // DRF-FR-QEZN.
    let turns = &crate::factory::drift::planning::LivePlanTurns;
    crate::factory::drift::report::on_project_opened(app, turns);
    // DRF-FR-CXFU.
    crate::factory::drift::rewriting::on_project_opened(app, turns);
    schedule(app);
}

/// TCV-FR-EPRR: a pass on a change of a file that a coverage result rests on. The
/// plan file has a watch of its own (`crate::delivery::plan_watch`). Called from the
/// project watcher with the changed project-relative paths.
pub fn note_changed_paths<R: Runtime>(app: &AppHandle<R>, changed: &[String]) {
    if crate::factory::coverage::rests_on_any(app, changed) {
        schedule(app);
    }
}

/// FOR-FR-MDXF, FOR-FR-NUTN, DIB-FR-YWOK: the events that make a pass.
pub const SOURCE_EVENTS: &[&str] = &[
    crate::graduation::GRADUATION_RUN_CHANGED,
    crate::delivery::source::DELIVERY_SOURCE_CHANGED,
    crate::delivery::github::GITHUB_DELIVERY_PLAN_CHANGED,
    crate::tasks::TASKS_CHANGED,
    crate::task_watcher::TASK_PROMPT_CHANGED,
    crate::factory::hld::HLD_INDEX_CHANGED,
    crate::map_plan::MAP_PLAN_PROPOSALS_CHANGED,
    crate::prompt_proposals::PROMPT_PROPOSALS_CHANGED,
    crate::factory::drift::DRIFT_CHANGED,
];

/// The project an event payload names (PWN-FR-AINZ).
fn project_of(payload: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(payload).ok()?;
    value.get(crate::project_scope::PROJECT_ID_FIELD)?.as_str().map(str::to_string)
}

/// FOR-FR-MDXF: listen to the source events. Called once at application
/// setup. Each event schedules a pass in the context of its project.
pub fn listen<R: Runtime>(app: &AppHandle<R>) {
    use tauri::Listener as _;
    for event in SOURCE_EVENTS {
        let handle = app.clone();
        app.listen_any(*event, move |e| match project_of(e.payload()) {
            Some(id) => crate::project_scope::context::run_in(&id, || schedule(&handle)),
            None => crate::project_scope::for_each_project(&handle, || schedule(&handle)),
        });
    }
}
