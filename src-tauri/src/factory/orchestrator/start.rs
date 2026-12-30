//! FOR-FR-OEMA, FOR-FR-RGWB, FOR-FR-EHHU, FOR-FR-XJBO, FOR-FR-BIPY,
//! FOR-FR-KOML: the starts of the orchestrator.
//!
//! Each start holds the start lock of the project and decides on a snapshot
//! read under it, so an item never starts twice (FOR-FR-VCOV).

use tauri::{AppHandle, Runtime};

use crate::factory::error::{ERR_COST_GATE, ERR_PAUSED, ERR_UNKNOWN_ITEM};
use crate::factory::hld::TaskText;
use crate::factory::FactoryError;
use crate::graduation::GraduationRunState;
use crate::logging::LogBuffer;

use super::effects::FactoryEffects;
use super::model::{HeldBy, Hold, ItemStatus, Refused, StartResult};
use super::oplog::Op;
use super::snapshot::Snapshot;
use super::status::{latest_run, task_text_of};
use super::store::{start_lock_for, update, StateFile};

/// FOR-FR-BIPY: the task branch of the record of an item, where it still exists.
fn kept_branch<R: Runtime>(
    app: &AppHandle<R>,
    effects: &dyn FactoryEffects<R>,
    state: &StateFile,
    item_id: &str,
) -> Option<String> {
    state.task(item_id).and_then(|r| r.stream_id.clone()).filter(|s| effects.stream_exists(app, s))
}

/// FOR-FR-EHHU, FOR-FR-XJBO, FOR-FR-BIPY: start one `ready` item. The task
/// branch of its record is used again where it still exists; otherwise a new
/// one is made and recorded before the run starts. Answers the run id.
pub fn start_one<R: Runtime>(
    app: &AppHandle<R>,
    effects: &dyn FactoryEffects<R>,
    snapshot: &Snapshot,
    item_id: &str,
) -> Result<String, FactoryError> {
    // FOR-FR-AIUJ: an ad-hoc item starts as a task of the plan does. Its text is
    // its task, and its `openspec_change` is the change name of the run.
    let adhoc = snapshot.store.adhoc_item(item_id);
    let task_text = match adhoc {
        Some(a) => Some(TaskText::Task { task_id: a.task_id.clone() }),
        None => {
            let item = snapshot.plan.item(item_id).ok_or_else(FactoryError::unknown_item)?;
            task_text_of(item, snapshot.plan.state(item_id), &snapshot.store)
        }
    }
    .ok_or_else(|| {
        FactoryError::new(crate::factory::error::ERR_NO_TASK_TEXT, "The item has no text.")
    })?;
    let adhoc_change = adhoc.and_then(|a| a.openspec_change.as_deref());
    let current = super::store::load(&snapshot.home)?;
    let reuse = kept_branch(app, effects, &current, item_id);
    let stream_id = match reuse {
        Some(stream_id) => stream_id,
        None => {
            let branch = effects.create_task_branch(app, item_id)?;
            update(&snapshot.home, |state| {
                let record = state.task_mut(item_id);
                record.stream_id = Some(branch.stream_id.clone());
                record.branch = Some(branch.branch.clone());
                record.merged = false;
                record.pull_request = None;
                Ok(())
            })?;
            branch.stream_id
        }
    };
    // FOR-FR-EXTD: the run then works on the text that the author accepted.
    effects.write_waiting_edits(app, item_id, &stream_id);
    let run_id = match &task_text {
        TaskText::Task { task_id } => {
            effects.start_task_run(app, task_id, &stream_id, adhoc_change)?
        }
        TaskText::Openspec { change } => effects.start_change_run(app, &stream_id, change)?,
    };
    record_run(snapshot, item_id, &run_id)?;
    Ok(run_id)
}

/// FOR-FR-BIPY: add a run to the task record of its item. FOR-FR-FJZW,
/// FOR-FR-RGWB: the run ends the accepted start and the hold of the item in the
/// same write, so neither starts the item again after a discard.
fn record_run(snapshot: &Snapshot, item_id: &str, run_id: &str) -> Result<(), FactoryError> {
    update(&snapshot.home, |state| {
        let record = state.task_mut(item_id);
        if !record.runs.iter().any(|r| r == run_id) {
            record.runs.push(run_id.to_string());
        }
        state.accepted_starts.retain(|id| id != item_id);
        state.holds.retain(|h| h.item_id != item_id);
        Ok(())
    })
}

/// FOR-FR-OEMA: why an item does not start now, or `None` where it starts.
fn refusal_of(snapshot: &Snapshot, item_id: &str) -> Option<String> {
    refusal_unless(snapshot, item_id, |status| status == ItemStatus::Ready)
}

/// FOR-FR-EMCT: whether an item of this status can be restarted. The work of a
/// completed run stands, so its item is not.
fn restartable(status: ItemStatus) -> bool {
    use ItemStatus as S;
    matches!(status, S::Ready | S::Running | S::AwaitingAuthor | S::Failed)
}

/// FOR-FR-OEMA, FOR-FR-EMCT: the reason that keeps an item from a start: the
/// pause, a status that `startable` does not take, or the cost gate.
fn refusal_unless(
    snapshot: &Snapshot,
    item_id: &str,
    startable: impl Fn(ItemStatus) -> bool,
) -> Option<String> {
    if snapshot.store.pause.is_some() {
        return Some(ERR_PAUSED.to_string());
    }
    let Some(status) = snapshot.view.status(item_id) else {
        return Some(ERR_UNKNOWN_ITEM.to_string());
    };
    if !startable(status) {
        return Some(status.as_str().to_string());
    }
    if snapshot.gated.contains(item_id) {
        return Some(ERR_COST_GATE.to_string());
    }
    None
}

/// FOR-FR-RGWB: whether a hold may be recorded for an item of this status.
fn holdable(status: Option<ItemStatus>) -> bool {
    matches!(status, Some(ItemStatus::Ready | ItemStatus::Waiting | ItemStatus::Held))
}

/// Start each item of `ids` that may start, in queue order, and refuse the
/// others with their reason. FOR-FR-HZAK: an item that may start while no slot
/// is free is `queued`, with no branch and no run. A start claims its slot at
/// once, so the slot is read again before each one.
fn start_in_order<R: Runtime>(
    op: &Op<'_, R>,
    effects: &dyn FactoryEffects<R>,
    snapshot: &Snapshot,
    ids: &[String],
    result: &mut StartResult,
) {
    let mut ordered: Vec<&String> = ids.iter().collect();
    let rank = |id: &str| snapshot.view.order.iter().position(|o| o == id).unwrap_or(usize::MAX);
    ordered.sort_by_key(|id| rank(id));
    ordered.dedup();
    // FOR-FR-GKWB: one refresh of the base for all the branches of this start.
    let mut refreshed = false;
    for id in ordered {
        if let Some(reason) = refusal_of(snapshot, id) {
            result.refused.push(Refused { item_id: id.clone(), reason });
            continue;
        }
        if !effects.has_free_slot(op.app) {
            result.queued.push(id.clone());
            continue;
        }
        if !refreshed && kept_branch(op.app, effects, &snapshot.store, id).is_none() {
            effects.refresh_base(op.app);
            refreshed = true;
        }
        match start_one(op.app, effects, snapshot, id) {
            Ok(_) => result.started.push(id.clone()),
            Err(error) => {
                op.note(
                    "factory start of an item refused",
                    crate::log_fields! { "item_id" => id, "code" => &error.code },
                );
                result.refused.push(Refused { item_id: id.clone(), reason: error.code });
            }
        }
    }
}

/// FOR-FR-OEMA, FOR-FR-RGWB: `start_factory_runs(item_ids, hold)`.
pub fn start_factory_runs_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
    item_ids: Vec<String>,
    hold: Vec<Hold>,
) -> Result<StartResult, FactoryError> {
    let op = Op::start(app, buffer, "start_factory_runs");
    let home = super::store::home(app).map_err(|e| op.refuse(e))?;
    let lock = start_lock_for(&home.project_key);
    let _held = lock.lock().unwrap_or_else(|p| p.into_inner());
    let snapshot = Snapshot::take(app, effects).map_err(|e| op.refuse(e))?;
    let mut result = StartResult::default();
    let paused = snapshot.store.pause.is_some();
    // FOR-FR-RGWB: a hold whose items are all merged or dropped holds nothing.
    let finished = |id: &str| snapshot.view.status(id).is_none_or(ItemStatus::is_finished);
    let mut holds: Vec<Hold> = Vec::new();
    for h in hold {
        // FOR-FR-OEMA: while paused, each item is refused with `paused`, a
        // held one too, and no hold is stored.
        if paused {
            result.refused.push(Refused { item_id: h.item_id.clone(), reason: ERR_PAUSED.into() });
            continue;
        }
        if h.until.iter().all(|u| finished(u)) {
            continue;
        }
        if !holdable(snapshot.view.status(&h.item_id)) {
            let reason =
                snapshot.view.status(&h.item_id).map(|s| s.as_str()).unwrap_or(ERR_UNKNOWN_ITEM);
            result.refused.push(Refused { item_id: h.item_id.clone(), reason: reason.to_string() });
            continue;
        }
        result.held.push(h.item_id.clone());
        // FOR-FR-VTAO: a hold of the author replaces one by the Maintainer.
        holds.push(Hold { by: HeldBy::Author, ..h });
    }
    if !holds.is_empty() {
        update(&snapshot.home, |state| {
            for h in &holds {
                state.holds.retain(|x| x.item_id != h.item_id);
                state.holds.push(h.clone());
            }
            Ok(())
        })
        .map_err(|e| op.refuse(e))?;
    }
    let to_start: Vec<String> = item_ids
        .into_iter()
        .filter(|id| !result.held.contains(id) && !result.refused.iter().any(|r| r.item_id == *id))
        .collect();
    start_in_order(&op, effects, &snapshot, &to_start, &mut result);
    // FOR-FR-FJZW: the author decided these starts, so a slot starts them later.
    if !result.queued.is_empty() {
        update(&snapshot.home, |state| {
            result.queued.iter().for_each(|id| state.accept_start(id));
            Ok(())
        })
        .map_err(|e| op.refuse(e))?;
    }
    op.done(crate::log_fields! {
        "started" => result.started.len(),
        "queued" => result.queued.len(),
        "held" => result.held.len(),
        "refused" => result.refused.len(),
    });
    Ok(result)
}

/// FOR-FR-EMCT, FOR-FR-AQZL: `restart_factory_item(item_id)`. The start lock is
/// held over the discard and the start, so the orchestrator does not start the
/// item in between. Answers the new run id.
pub fn restart_item_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
    item_id: &str,
) -> Result<String, FactoryError> {
    let op = Op::start(app, buffer, "restart_factory_item");
    let run = || {
        let home = super::store::home(app)?;
        let lock = start_lock_for(&home.project_key);
        let _held = lock.lock().unwrap_or_else(|p| p.into_inner());
        let snapshot = Snapshot::take(app, effects)?;
        if let Some(reason) = refusal_unless(&snapshot, item_id, restartable) {
            return Err(FactoryError::passed_on(&reason));
        }
        if kept_branch(app, effects, &snapshot.store, item_id).is_none() {
            effects.refresh_base(app);
        }
        let old = latest_run(&snapshot.store, item_id, &snapshot.runs)
            .filter(|(_, run)| {
                !run.state.work_is_done() && run.state != GraduationRunState::Discarded
            })
            .map(|(id, run)| (id, run.sent_back.then(|| run.stream_id.clone())));
        if let Some((run_id, sent_back_on)) = &old {
            effects.discard_run(app, run_id)?;
            // FOR-FR-NZEI: the same correction again, and not the task.
            if let Some(stream_id) = sent_back_on {
                let fresh = effects.restart_sent_back_run(app, run_id, stream_id)?;
                record_run(&snapshot, item_id, &fresh)?;
                return Ok((fresh, true));
            }
        }
        start_one(app, effects, &snapshot, item_id).map(|run_id| (run_id, old.is_some()))
    };
    let (run_id, discarded) = run().map_err(|e| op.refuse(e))?;
    op.done(crate::log_fields! {
        "item_id" => item_id, "run_id" => &run_id, "discarded" => discarded
    });
    Ok(run_id)
}

/// FOR-FR-KDSM: `send_back_factory_item(item_id, instruction)`. Answers the new
/// run id.
pub fn send_back_item_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
    item_id: &str,
    instruction: &str,
) -> Result<String, FactoryError> {
    let op = Op::start(app, buffer, "send_back_factory_item");
    let run = || {
        let home = super::store::home(app)?;
        let lock = start_lock_for(&home.project_key);
        let _held = lock.lock().unwrap_or_else(|p| p.into_inner());
        let snapshot = Snapshot::take(app, effects)?;
        if let Some(reason) =
            refusal_unless(&snapshot, item_id, |status| status == ItemStatus::AwaitingMerge)
        {
            return Err(FactoryError::passed_on(&reason));
        }
        // An item that awaits its merge has a completed run.
        let (completed, _) = latest_run(&snapshot.store, item_id, &snapshot.runs)
            .ok_or_else(FactoryError::unknown_item)?;
        let run_id = effects.send_back_run(app, &completed, instruction)?;
        record_run(&snapshot, item_id, &run_id)?;
        Ok(run_id)
    };
    let run_id = run().map_err(|e| op.refuse(e))?;
    op.done(crate::log_fields! { "item_id" => item_id, "run_id" => &run_id });
    Ok(run_id)
}

/// FOR-FR-FJZW: whether an accepted start of an item of this status still
/// waits. A run of the item, or an approval that is gone, ends it.
fn start_stands(status: Option<ItemStatus>) -> bool {
    use ItemStatus as S;
    matches!(status, Some(S::Ready | S::Held | S::Waiting | S::Shelved))
}

/// FOR-FR-FJZW, FOR-FR-VTAO, FOR-FR-RGWB: drop the accepted starts that ended,
/// the holds by the Maintainer whose items are finished, and the hold of each
/// item that has a run. `record_run` drops the hold for a start of the Factory,
/// so the last one is for a run that the author started outside it.
fn drop_ended(snapshot: &Snapshot) -> Result<(), FactoryError> {
    let view = &snapshot.view;
    let has_run = |id: &str| view.item(id).is_some_and(|i| i.latest_run.is_some());
    let ended = |h: &Hold| {
        has_run(&h.item_id)
            || (h.by == HeldBy::Maintainer && !view.holds_standing.contains(&h.item_id))
    };
    let stale = |id: &String| !start_stands(view.status(id));
    if !snapshot.store.accepted_starts.iter().any(stale) && !snapshot.store.holds.iter().any(ended)
    {
        return Ok(());
    }
    update(&snapshot.home, |state| {
        state.accepted_starts.retain(|id| !stale(id));
        state.holds.retain(|h| !ended(h));
        Ok(())
    })
}

/// FOR-FR-KOML, FOR-FR-RGWB, FOR-FR-FJZW: start what the orchestrator starts by
/// itself: each held item whose hold ended, each accepted start, and each
/// `ready` item at the level `next_gate` that does not wait after a discard
/// (FOR-FR-GCCA), in queue order, while a slot is free. Nothing starts while
/// paused; a hold stays until its item can start. Answers the started items.
pub fn start_due<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
) -> Result<Vec<String>, FactoryError> {
    let op = Op::start(app, buffer, "factory_auto_start");
    let home = super::store::home(app)?;
    let lock = start_lock_for(&home.project_key);
    let _held = lock.lock().unwrap_or_else(|p| p.into_inner());
    let snapshot = Snapshot::take(app, effects)?;
    drop_ended(&snapshot)?;
    if snapshot.store.pause.is_some() {
        return Ok(Vec::new());
    }
    let mut due: Vec<String> = snapshot
        .view
        .holds_ended
        .iter()
        .filter(|id| !snapshot.gated.contains(*id))
        .cloned()
        .collect();
    for id in &snapshot.view.auto_start {
        if !due.contains(id) {
            due.push(id.clone());
        }
    }
    // FOR-FR-HZAK: with no free slot, nothing is read from the remote.
    if due.is_empty() || !effects.has_free_slot(app) {
        return Ok(Vec::new());
    }
    // FOR-FR-RGWB: a hold goes only with the run of its item (`record_run`). An
    // item whose start was refused keeps its hold, so the next pass tries it
    // again.
    let mut result = StartResult::default();
    start_in_order(&op, effects, &snapshot, &due, &mut result);
    op.done(crate::log_fields! {
        "started" => result.started.len(),
        "refused" => result.refused.len(),
    });
    Ok(result.started)
}

/// GRD-FR-GVUS, FOR-FR-HLXI: whether an item of the Factory waits for a free slot
/// alone. A plan that cannot be read waits for nothing.
pub fn an_item_waits_for_a_slot<R: Runtime>(
    app: &AppHandle<R>,
    effects: &dyn FactoryEffects<R>,
) -> bool {
    Snapshot::take(app, effects)
        .is_ok_and(|snapshot| snapshot.view.items.iter().any(|item| item.waits_for_slot))
}
