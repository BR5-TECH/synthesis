//! The project-wide scheduler: which queued run starts next, and how many runs
//! the project works at once (GRD-FR-KKKN, GRD-FR-NYSH, GRD-FR-IJKV,
//! GRD-FR-KPET, GRD-FR-GRHC).

use crate::project::OpenProject as _;
use crate::project_scope::ProjectStores;
use std::collections::BTreeSet;

use super::*;
use crate::project_settings::GraduationConcurrency;

/// RNC-FR-UPDT: whether the loop of a run works in the project now.
pub fn any_run_in_a_turn<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> bool {
    app.try_project_store::<GraduationState>()
        .is_some_and(|state| !state.claimed_queues().is_empty())
}

/// GRD-FR-GRHC: what the project's slots hold now, and which queued runs wait
/// for a slot alone.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraduationCapacity {
    /// PSS-FR-JRWC: an integer of one or more, or the text `unlimited`.
    pub limit: GraduationConcurrency,
    /// GRD-FR-KKKN: how many slots are held.
    pub in_use: u32,
    /// GRD-FR-GRHC: the queued runs that wait for a project slot alone.
    pub waiting_for_slot: Vec<String>,
    /// GRD-FR-WXEC: the queued runs that wait for an executor alone.
    pub waiting_for_executor: Vec<String>,
    /// GRD-FR-WXEC: no executor of the pool can take a run now.
    pub executors_full: bool,
}

/// PSS-FR-JRWC: the open project's limit, one where it cannot be read.
pub(super) fn concurrency_limit<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
) -> GraduationConcurrency {
    app.open_project_state()
        .and_then(|state| state.require_root().ok())
        .and_then(|root| crate::project_settings::load_project_config_from(&root).ok())
        .and_then(|config| config.graduation_concurrency_limit)
        .unwrap_or_default()
}

/// GRD-FR-NYSH: offer every free slot to the oldest eligible queued run of the
/// whole project.
///
/// The pass walks the project's run order once. A run is started when its queue
/// is free and the project has a free slot. A run that holds its queue already
/// holds its slot (GRD-FR-KKKN), so it starts at once and takes no new claim on
/// the limit. A direct run whose pinned worktree is not on its pinned branch is
/// passed over and records why (GRD-FR-XRDY), so the run behind it may start. A
/// run that needs a slot starts nothing while no slot is free, which is how a
/// limit lowered below the slots held starts nothing (GRD-FR-IJKV).
pub(crate) fn dispatch_pending<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    dispatch_with(app, |run_id, key| driver::spawn(app, run_id, key));
    // GRD-FR-FSQF: what is left goes to the next item of the Factory.
    if has_free_slot(app) {
        crate::factory::orchestrator::recompute::schedule(app);
    }
}

/// [`dispatch_pending`], with the act of starting one run supplied.
///
/// `start` answers whether the run took its queue and a project slot. A test
/// binds a starter that claims without driving a turn, so the order and the
/// count of starts are observable without an execution agent.
pub(super) fn dispatch_with<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    mut start: impl FnMut(&str, &str) -> bool,
) {
    if super::remote_run::waits_for_credentials(app) {
        return;
    }
    let Some(state) = app.try_project_store::<GraduationState>() else {
        return;
    };
    // One pass at a time: two ends of runs must not each offer a slot to a
    // different queue.
    let _pass = state.dispatch_guard();
    let Some(queue) = queue::project_queue(app) else {
        return;
    };
    let limit = concurrency_limit(app);
    let mut holders = queue::slot_holders(&queue);
    let mut passed_over: BTreeSet<String> = BTreeSet::new();
    let mut said_full = false;
    for run in queue::dispatch_candidates(&queue) {
        // GRD-FR-LFVP: a drift run starts after the Factory (`dispatch_drift`).
        if run.is_drift() {
            continue;
        }
        let in_use = state.slots_in_use(&holders);
        if !run.holds_slot() && !limit.permits(in_use) {
            if !said_full {
                said_full = true;
                logging::log_debug(
                    app,
                    &BUFFER,
                    &[Domain::Backend],
                    "graduation found no free project slot",
                    log_fields! { "in_use" => in_use as i64 },
                );
            }
            continue;
        }
        let key = run.queue_key();
        if passed_over.contains(&key) || state.holder_of(&key).is_some() {
            continue;
        }
        if let Some(target) = run.direct_target.as_ref() {
            let hold = direct::dispatch_hold(target);
            let held = hold.is_some();
            direct::record_hold(app, &run.id, hold);
            if held {
                continue;
            }
        }
        // GRD-FR-XCTR: a run with no executor blocks no other queue.
        let Some(_placed) = executors::place(app, run) else {
            continue;
        };
        if start(&run.id, &key) {
            holders.insert(run.id.clone());
            logging::log_info(
                app,
                &BUFFER,
                &[Domain::Backend],
                "graduation started a queued run",
                log_fields! {
                    "run_id" => run.id.clone(),
                    "in_use" => state.slots_in_use(&holders) as i64,
                },
            );
        }
        // The queue has now started a run, or its claim was refused. Either
        // way no later member of it may start in this pass (GRD-FR-BNTC).
        passed_over.insert(key);
    }
}

/// GRD-FR-LFVP, GRD-FR-GVUS: whether a run that is no drift run waits for a
/// project slot alone. A direct run held for its branch is not eligible
/// (GRD-FR-XRDY), and a run that no executor can take waits for no slot.
fn other_run_waits<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    state: &GraduationState,
    queue: &GraduationQueue,
) -> bool {
    let has_room = executors::room(app);
    queue::dispatch_candidates(queue).into_iter().any(|run| {
        let key = run.queue_key();
        let held = |target| direct::dispatch_hold(target).is_some();
        !run.is_drift()
            && !run.holds_slot()
            && state.holder_of(&key).is_none()
            && !run.direct_target.as_ref().is_some_and(held)
            && has_room(&key)
    })
}

/// GRD-FR-LFVP: start the oldest queued drift run, where a slot is free and no
/// other run waits for it. The pass of the Factory calls this after it started
/// what is due, so an item of the Factory comes first.
pub fn dispatch_drift<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    dispatch_drift_with(app, |run_id, key| driver::spawn(app, run_id, key));
}

/// [`dispatch_drift`], with the act of starting one run supplied.
pub(super) fn dispatch_drift_with<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    mut start: impl FnMut(&str, &str) -> bool,
) {
    // The index alone says whether a drift run waits, so most passes open no
    // run record.
    let waits = |entry: &QueueIndexEntry| entry.drift && entry.state == GraduationRunState::Queued;
    let (Ok(fs), Ok(base)) = (store::store_fs(app), store::store_base(app)) else {
        return;
    };
    if !store::read_queue_index(&fs, &base, &queue::project_key(app)).runs.iter().any(waits)
        || super::remote_run::waits_for_credentials(app)
    {
        return;
    }
    let Some(state) = app.try_project_store::<GraduationState>() else {
        return;
    };
    let _pass = state.dispatch_guard();
    let Some(queue) = queue::project_queue(app) else {
        return;
    };
    let candidates = queue::dispatch_candidates(&queue);
    let Some(run) = candidates.into_iter().find(|run| run.is_drift()) else {
        return;
    };
    let key = run.queue_key();
    let in_use = state.slots_in_use(&queue::slot_holders(&queue));
    if state.holder_of(&key).is_some()
        || !concurrency_limit(app).permits(in_use)
        || other_run_waits(app, &state, &queue)
    {
        return;
    }
    if start(&run.id, &key) {
        logging::log_info(
            app,
            &BUFFER,
            &[Domain::Backend],
            "graduation started a queued drift run",
            log_fields! { "run_id" => run.id.clone(), "in_use" => in_use as i64 },
        );
    }
}

/// GRD-FR-GVUS: whether another run or an item of the Factory waits for the slot
/// of a drift run that works now.
pub(crate) fn drift_slot_is_wanted<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> bool {
    let (Some(state), Some(queue)) =
        (app.try_project_store::<GraduationState>(), queue::project_queue(app))
    else {
        return false;
    };
    let in_use = state.slots_in_use(&queue::slot_holders(&queue));
    concurrency_limit(app).is_full(in_use)
        && (other_run_waits(app, &state, &queue)
            || crate::factory::orchestrator::start::an_item_waits_for_a_slot(
                app,
                &crate::factory::orchestrator::effects::LiveEffects,
            ))
}

/// GRD-FR-GRHC: the project's capacity.
///
/// A run waits for a slot alone when it is the earliest eligible member of its
/// queue, the queue holds no run, and the limit is full. Where the limit is not
/// full, such a run can wait for an executor alone (GRD-FR-WXEC). A direct run
/// held for its branch is not eligible (GRD-FR-XRDY) and is never listed.
pub fn graduation_capacity_of<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> GraduationCapacity {
    let limit = concurrency_limit(app);
    let queue = queue::project_queue(app);
    let holders = queue.as_ref().map(queue::slot_holders).unwrap_or_default();
    let in_use = app
        .try_project_store::<GraduationState>()
        .map(|state| state.slots_in_use(&holders))
        .unwrap_or(holders.len());
    let limit_full = limit.is_full(in_use);
    let has_room = executors::room(app);
    let executors_full = !has_room("");
    let mut waiting = Vec::new();
    if limit_full || executors_full {
        if let Some(queue) = queue {
            let mut seen: BTreeSet<String> = BTreeSet::new();
            for run in queue::dispatch_candidates(&queue) {
                // GRD-FR-XRDY: read from the worktree now, because the hold a
                // record carries is written by a pass that reached the run.
                let held = run
                    .direct_target
                    .as_ref()
                    .is_some_and(|target| direct::dispatch_hold(target).is_some());
                // A run claimed a moment ago still reads `queued` until its first
                // turn is recorded, so the claim in memory names the queue too.
                let claimed = app
                    .try_project_store::<GraduationState>()
                    .is_some_and(|state| state.holder_of(&run.queue_key()).is_some());
                if held || claimed || run.holds_slot() || !seen.insert(run.queue_key()) {
                    continue;
                }
                if limit_full || !has_room(&run.queue_key()) {
                    waiting.push(run.id.clone());
                }
            }
        }
    }
    let (waiting_for_slot, waiting_for_executor) =
        if limit_full { (waiting, Vec::new()) } else { (Vec::new(), waiting) };
    GraduationCapacity {
        limit,
        in_use: in_use as u32,
        waiting_for_slot,
        waiting_for_executor,
        executors_full,
    }
}

/// GRD-FR-KPNP: whether a new run of a free queue would work at once.
pub fn has_free_slot<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> bool {
    if super::remote_run::waits_for_credentials(app) {
        return false;
    }
    let capacity = graduation_capacity_of(app);
    !capacity.limit.is_full(capacity.in_use as usize) && !capacity.executors_full
}

/// RNV-FR-REST: whether a run of the project works now or waits to be started.
pub fn any_run_works<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> bool {
    any_run_in_a_turn(app)
        || queue::project_queue(app)
            .is_some_and(|queue| !queue::dispatch_candidates(&queue).is_empty())
}

/// CLH-FR-TWUH: whether a run works, or goes on by itself when a remote answers.
/// A run that waits for the author does not count.
pub fn any_run_goes_on<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> bool {
    any_run_works(app)
        || queue::project_queue(app).is_some_and(|queue| {
            queue.runs.iter().any(|run| {
                goes_on(run.state, run.assist.as_ref().and_then(|assist| assist.wait_reason))
            })
        })
}

fn goes_on(state: GraduationRunState, reason: Option<super::AssistWaitReason>) -> bool {
    state == GraduationRunState::Waiting
        && reason.is_some_and(super::AssistWaitReason::ends_by_itself)
}

/// GRD-FR-GRHC: what the project's slots hold now, and which queued runs wait
/// for a slot alone.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn get_graduation_capacity<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
) -> Result<GraduationCapacity, String> {
    Ok(graduation_capacity_of(&app))
}

#[cfg(test)]
mod tests {
    use super::*;

    // CLH-FR-TWUH: a run that waits for a remote keeps its host on. One that waits
    // for a person does not.
    #[test]
    fn only_a_run_that_waits_for_no_person_goes_on() {
        use crate::graduation::AssistWaitReason::*;
        use GraduationRunState::{AwaitingAuthor, Blocked, Waiting};
        for (state, reason, expected) in [
            (Waiting, Some(WaitsForChecks), true),
            (Waiting, Some(CreatingPullRequest), true),
            (Waiting, Some(WaitsForAgent), true),
            (Waiting, Some(CheckNeedsAuthor), false),
            (Waiting, Some(ChecksUnreadable), false),
            (Waiting, Some(WaitsForReview), false),
            (Waiting, Some(WaitsForMerge), false),
            (Waiting, None, false),
            (AwaitingAuthor, Some(WaitsForChecks), false),
            (Blocked, None, false),
        ] {
            assert_eq!(goes_on(state, reason), expected, "{state:?} {reason:?}");
        }
    }
}
