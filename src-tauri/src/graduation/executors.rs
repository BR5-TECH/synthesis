//! The executor of each run (`../../../specifications/core/EXP-executor-pool.md`):
//! which one a run gets, and what the run does where that one cannot serve.

mod commands;
mod fleet;

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, MutexGuard};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Runtime};

pub use self::commands::*;
pub use self::fleet::{ExecutorState, ExecutorView};

use self::fleet::Fleet;
use super::*;
use crate::compute::ledger::{Placement, StoppedRun};
use crate::compute::set_aside::{aside_kind, AsideKind};
use crate::compute::ComputeError;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutorKind {
    ThisMachine,
    SshHost,
    VmProvider,
}

/// EXP-FR-RUNV: the executor that a run shows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunExecutor {
    /// The provider. Absent for the machine that holds the project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub label: String,
    pub kind: ExecutorKind,
}

/// The executor of each run that this process placed.
static SHOWN: LazyLock<Mutex<HashMap<String, RunExecutor>>> = LazyLock::new(Default::default);

fn shown() -> MutexGuard<'static, HashMap<String, RunExecutor>> {
    SHOWN.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Give one copy of a run its executor. A run that this process did not place
/// keeps the stored one.
pub(super) fn overlay(run: &mut GraduationRun) {
    if let Some(executor) = shown().get(&run.id) {
        run.executor = Some(executor.clone());
    }
}

/// EXP-FR-LOCK: the choice of an executor and the claim of its room are one
/// step for every project.
static PLACING: Mutex<()> = Mutex::new(());

/// The hold of a choice. It ends after the run claimed its slot.
pub(super) struct Placed(#[allow(dead_code)] Option<MutexGuard<'static, ()>>);

fn hold() -> MutexGuard<'static, ()> {
    PLACING.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// EXP-FR-LOGS.
fn log_executor<R: Runtime>(
    app: &AppHandle<R>,
    message: &'static str,
    run_id: &str,
    executor: Option<&str>,
    code: &str,
) {
    logging::log_info(
        app,
        &BUFFER,
        &[Domain::Backend, Domain::Remote],
        message,
        log_fields! {
            "run_id" => run_id,
            "provider_id" => executor.unwrap_or("this_machine"),
            "code" => code,
        },
    );
}

/// EXP-FR-PLAC, EXP-FR-KEEP, EXP-FR-PREF: give the run its executor. `None`
/// where no executor can take it, so the run stays queued (EXP-FR-WAIT).
pub(super) fn place<R: Runtime>(app: &AppHandle<R>, run: &GraduationRun) -> Option<Placed> {
    // EXP-FR-HERE.
    if run.is_pr_summary() || run.attempt().is_some() {
        return Some(Placed(None));
    }
    let held = hold();
    let Some(fleet) = Fleet::read(app) else {
        return Some(Placed(None));
    };
    let queue_key = run.queue_key();
    let earlier = fleet.manager.ledger.placement(&fleet.project_key, &queue_key);
    let keeps = run.holds_queue() && run.state != GraduationRunState::Waiting;
    let executor = match &earlier {
        Some(placement) if keeps => placement.provider_id.clone(),
        // A run of an earlier build holds its queue and has no executor. Its
        // sessions say where it is.
        None if keeps => match fleet.manager.ledger.sessions_of_run(&fleet.project_key, &run.id) {
            sessions if !sessions.is_empty() => Some(sessions[0].provider_id.clone()),
            _ => fleet.choose(&queue_key, None).unwrap_or_else(|| fleet.first()),
        },
        _ => fleet.choose(&queue_key, earlier.as_ref().map(|p| p.provider_id.as_deref()))?,
    };
    if earlier.is_some() || executor.is_some() || fleet.pool.has_provider() {
        let placement = Placement {
            project_key: fleet.project_key.clone(),
            queue_key,
            provider_id: executor.clone(),
            stopped: earlier.and_then(|p| p.stopped).filter(|stopped| stopped.run_id == run.id),
        };
        if let Err(error) = fleet.manager.ledger.place(placement) {
            log_executor(app, "executor not stored", &run.id, executor.as_deref(), error.code);
            // With no record, the turn would run on this machine.
            if executor.is_some() {
                return None;
            }
        }
    }
    shown().insert(run.id.clone(), fleet.shown(executor.as_deref()));
    if !keeps {
        log_executor(app, "executor given to a run", &run.id, executor.as_deref(), "ok");
        // EXP-FR-EVNT.
        crate::compute::commands::announce(app);
    }
    Some(Placed(Some(held)))
}

/// GRD-FR-WXEC: answers whether a new run of a queue would find an executor now.
pub(super) fn room<R: Runtime>(app: &AppHandle<R>) -> impl Fn(&str) -> bool {
    let fleet = Fleet::read(app);
    move |queue_key| fleet.as_ref().is_none_or(|fleet| fleet.choose(queue_key, None).is_some())
}

/// EXP-FR-ASID: what the outcome of a turn says of the executor of its run.
pub(super) fn note_outcome<R: Runtime>(
    app: &AppHandle<R>,
    project_key: &str,
    queue_key: &str,
    run_id: &str,
    failure: Option<&ComputeError>,
) {
    let Some(manager) = crate::compute::commands::manager(app) else { return };
    let Some(placement) = manager.ledger.placement(project_key, queue_key) else { return };
    let before = placement.stopped.clone().filter(|stopped| stopped.run_id == run_id);
    let stopped = failure.filter(|f| aside_kind(f.code).is_some()).and_then(|failure| {
        let id = placement.provider_id.as_deref()?;
        let tries = before.map_or(0, |stopped| stopped.tries).saturating_add(1);
        let provider = Fleet::providers(app, &manager).into_iter().find(|p| p.id == id);
        // A provider that is gone from the settings is not eligible.
        if let Some(provider) = provider {
            manager.aside.note(&provider, project_key, failure, tries, (manager.now_ms)());
        }
        log_executor(app, "executor set aside", run_id, Some(id), failure.code);
        Some(StoppedRun { run_id: run_id.to_string(), code: failure.code.to_string(), tries })
    });
    let _ = manager.ledger.place(Placement { stopped, ..placement });
    if failure.is_some() {
        crate::compute::commands::announce(app);
    }
}

/// What a run that its executor stopped does next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Next {
    /// It has another executor, or its own one answers again.
    Continue,
    Rest,
}

/// EXP-FR-NEXT, EXP-FR-BACK, EXP-FR-STAY.
pub(super) fn next_of<R: Runtime>(app: &AppHandle<R>, run: &GraduationRun) -> Next {
    // EXP-FR-AUTH: a pause, a discard, or a turn that runs is no such stop.
    let stopped_there = run.state == GraduationRunState::Interrupted
        && run
            .interruption
            .as_ref()
            .is_some_and(|i| i.reason == GraduationInterruptionReason::RemoteFailed);
    if !stopped_there {
        return Next::Rest;
    }
    let _held = hold();
    let Some(fleet) = Fleet::read(app) else { return Next::Rest };
    let queue_key = run.queue_key();
    let Some(placement) = fleet.manager.ledger.placement(&fleet.project_key, &queue_key) else {
        return Next::Rest;
    };
    let Some(stopped) = placement.stopped.clone().filter(|stopped| stopped.run_id == run.id) else {
        return Next::Rest;
    };
    let own = placement.provider_id.clone().unwrap_or_default();
    let waits = aside_kind(&stopped.code) == Some(AsideKind::NoAnswer);
    if waits && fleet.manager.aside.of(&own, &fleet.project_key).is_none() {
        return Next::Continue;
    }
    // Edits or a result that did not come back keep the run on its executor.
    let sessions = fleet.manager.ledger.sessions_of_run(&fleet.project_key, &run.id);
    if sessions.iter().any(|session| session.holds_machine()) {
        return Next::Rest;
    }
    let Some(executor) = fleet.choose(&queue_key, None) else { return Next::Rest };
    if executor == placement.provider_id {
        return Next::Rest;
    }
    log_executor(app, "executor changed", &run.id, executor.as_deref(), &stopped.code);
    let moved = Placement { provider_id: executor.clone(), stopped: None, ..placement };
    if fleet.manager.ledger.place(moved).is_err() {
        return Next::Rest;
    }
    shown().insert(run.id.clone(), fleet.shown(executor.as_deref()));
    Next::Continue
}

fn go_on<R: Runtime>(app: &AppHandle<R>, run_id: &str) {
    let (app, run_id) = (app.clone(), run_id.to_string());
    crate::project_scope::context::spawn_blocking(move || {
        let continued = continue_graduation_run(app.clone(), run_id.clone(), Default::default());
        logging::log_info(
            &app,
            &BUFFER,
            &[Domain::Backend, Domain::Remote],
            "graduation continued a run that its executor stopped",
            log_fields! { "run_id" => run_id, "continued" => continued.is_ok() },
        );
        crate::compute::commands::announce(&app);
    });
}

/// EXP-FR-NEXT: the loop of a run ended.
pub(super) fn settle<R: Runtime>(app: &AppHandle<R>, run: &GraduationRun) {
    if next_of(app, run) == Next::Continue {
        go_on(app, &run.id);
    }
}

/// EXP-FR-BACK: every run of the project that waits for its executor.
pub(super) fn offer_waiting<R: Runtime>(app: &AppHandle<R>, queue: &GraduationQueue) {
    for run in &queue.runs {
        settle(app, run);
    }
}

/// EXP-FR-FREE, EXP-FR-BACK: offer every open project a dispatch, and each run
/// that waits for its executor a new try. It runs apart from the caller, which
/// can hold the write of its own project.
pub(crate) fn offer_all<R: Runtime>(app: &AppHandle<R>) {
    let app = app.clone();
    crate::compute::commands::announce(&app);
    tauri::async_runtime::spawn_blocking(move || {
        crate::project_scope::for_each_project(&app, || {
            // Before the first read of the queue, the sweep comes first.
            let read =
                app.try_project_store::<GraduationState>().is_some_and(|state| state.was_read());
            let Some(queue) = read.then(|| queue::project_queue(&app)).flatten() else { return };
            offer_waiting(&app, &queue);
            dispatch_pending(&app);
        });
    });
}

/// EXP-FR-KEEP: the executor of a queue is forgotten with its stream.
pub(super) fn forget_queue(
    manager: &crate::compute::manager::ComputeManager,
    project_key: &str,
    queue_key: &str,
) {
    let _ = manager.ledger.change(|data| {
        data.placements.retain(|p| p.project_key != project_key || p.queue_key != queue_key);
    });
}
