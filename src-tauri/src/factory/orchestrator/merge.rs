//! FOR-FR-FASX, FOR-FR-OANR, FOR-FR-UXLQ, FOR-FR-CIIC, FOR-FR-HWCT:
//! `merge_factory_task(item_id, publication)`, with the submodule writes of
//! `GSM-git-submodules.md` (GSM-FR-CVLN, GSM-FR-ANVO, GSM-FR-PQHS).

use tauri::{AppHandle, Runtime};

use crate::factory::error::ERR_MAIN_BRANCH_WRITE_UNCONFIRMED;
use crate::factory::FactoryError;
use crate::logging::LogBuffer;
use crate::streams::{MemberPointer, MemberWrite, StreamMergePublication, StreamMergeResult};

use super::effects::FactoryEffects;
use super::events::emit_if_changed;
use super::model::{ItemStatus, MergeOutcome, MergePublication, MergeWrite, MergeWriteState};
use super::oplog::Op;
use super::snapshot::Snapshot;
use super::store::update;

/// FOR-FR-FASX: the publication of `merge_work_stream`. A commit names the
/// task branch, and no item name.
fn publication_of(publication: MergePublication, branch: &str) -> StreamMergePublication {
    match publication {
        MergePublication::Commit => {
            StreamMergePublication::Commit { message: format!("Merge {branch}") }
        }
        MergePublication::Uncommitted => StreamMergePublication::Uncommitted,
    }
}

/// FOR-FR-CIIC: the row of one planned write. GSM-FR-PQHS: a write whose
/// branch already holds the work is `merged`.
fn row_of(write: &MemberWrite) -> MergeWrite {
    MergeWrite {
        repository: write.repository.clone(),
        branch: write.branch.clone(),
        files: write.files,
        state: if write.merged.is_some() {
            MergeWriteState::Merged
        } else {
            MergeWriteState::Pending
        },
        reason: None,
    }
}

/// FOR-FR-CIIC: a failed write keeps its reason. A refusal of the write check
/// keeps the write `pending`, because the author can confirm it and merge
/// again (FOR-FR-UXLQ).
fn fail(rows: &mut [MergeWrite], at: usize, error: &FactoryError) {
    if error.code == ERR_MAIN_BRANCH_WRITE_UNCONFIRMED {
        return;
    }
    if let Some(row) = rows.get_mut(at) {
        row.state = MergeWriteState::Failed;
        row.reason = Some(error.message.clone());
    }
}

/// FOR-FR-OANR, FOR-FR-HWCT: record the item as merged, and remove its task
/// branch. A branch that cannot be removed stays for the author.
fn record_merged<R: Runtime>(
    app: &AppHandle<R>,
    effects: &dyn FactoryEffects<R>,
    op: &Op<'_, R>,
    snapshot: &Snapshot,
    item_id: &str,
    stream_id: &str,
    commit: Option<String>,
) -> Result<(), FactoryError> {
    update(&snapshot.home, |state| {
        let record = state.task_mut(item_id);
        record.merged = true;
        record.merge_commit = commit.clone();
        Ok(())
    })?;
    match effects.remove_task_branch(app, stream_id) {
        Ok(()) => update(&snapshot.home, |state| {
            let record = state.task_mut(item_id);
            record.stream_id = None;
            record.branch = None;
            Ok(())
        })?,
        Err(e) => op.note(
            "factory task branch could not be removed",
            crate::log_fields! { "item_id" => item_id, "code" => &e.code },
        ),
    }
    Ok(())
}

/// The work of one merge, after the status check. A refusal carries the rows
/// as they stand (FOR-FR-CIIC).
fn run_merge<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
    op: &Op<'_, R>,
    snapshot: &Snapshot,
    item_id: &str,
    publication: MergePublication,
) -> Result<MergeOutcome, FactoryError> {
    let record = snapshot.store.task(item_id).cloned().unwrap_or_default();
    let stream_id = record.stream_id.clone().ok_or_else(FactoryError::unknown_item)?;
    let branch = record.branch.clone().unwrap_or_default();
    let plan = effects.plan_merge(app, &stream_id).map_err(|e| e.with_writes(Vec::new()))?;
    let mut rows: Vec<MergeWrite> = plan.iter().map(row_of).collect();
    // GSM-FR-CVLN, FOR-FR-UXLQ: every branch is checked before the first
    // write. A refused write changes nothing.
    effects.check_merge_writes(app, &stream_id, &plan).map_err(|e| e.with_writes(rows.clone()))?;

    // GSM-FR-ANVO: the members first, deepest first. GSM-FR-PQHS: a member
    // that is merged is skipped, and its branch commit is its pointer.
    let mut pointers: Vec<MemberPointer> = Vec::new();
    let main_at = plan.len().saturating_sub(1);
    for (at, write) in plan.iter().enumerate().take(main_at) {
        let commit = match &write.merged {
            Some(commit) => commit.clone(),
            None => match effects.merge_member(app, &stream_id, write, &pointers) {
                Ok(commit) => {
                    rows[at].state = MergeWriteState::Merged;
                    commit
                }
                Err(e) => {
                    fail(&mut rows, at, &e);
                    op.note(
                        "factory merge stopped in a submodule",
                        crate::log_fields! { "item_id" => item_id, "code" => &e.code },
                    );
                    return Err(e.with_writes(rows));
                }
            },
        };
        pointers.push(MemberPointer {
            repository: write.repository.clone(),
            parent: write.parent.clone().unwrap_or_default(),
            commit,
        });
    }

    // FOR-FR-HWCT: a base branch that already holds the work needs no write.
    let main_merged = plan.last().is_some_and(|w| w.merged.is_some());
    let result = if main_merged {
        Ok(StreamMergeResult::NothingToMerge)
    } else {
        effects.merge(app, &stream_id, publication_of(publication, &branch), &pointers)
    };
    let outcome = match result {
        Err(e) => {
            fail(&mut rows, main_at, &e);
            return Err(e.with_writes(rows));
        }
        Ok(StreamMergeResult::Merged { commit, .. }) => {
            let commit = commit.unwrap_or_default();
            if let Some(row) = rows.get_mut(main_at) {
                row.state = MergeWriteState::Merged;
            }
            record_merged(app, effects, op, snapshot, item_id, &stream_id, Some(commit.clone()))?;
            // RCN-FR-EBQW: a completed merge waits for Reconcile.
            crate::factory::reconcile::add_pending_merge(app, buffer, item_id);
            MergeOutcome::Merged { commit, writes: rows }
        }
        Ok(StreamMergeResult::Conflicted { run_id, .. }) => {
            update(&snapshot.home, |state| {
                state.task_mut(item_id).merge_run = Some(run_id.clone());
                Ok(())
            })?;
            MergeOutcome::Conflicted { merge_run_id: run_id, writes: rows }
        }
        Ok(StreamMergeResult::NothingToMerge) => {
            if let Some(row) = rows.get_mut(main_at) {
                row.state = MergeWriteState::Merged;
            }
            // FOR-FR-HWCT: merged with no merge commit.
            record_merged(app, effects, op, snapshot, item_id, &stream_id, None)?;
            MergeOutcome::NothingToMerge { writes: rows }
        }
    };
    Ok(outcome)
}

/// FOR-FR-FASX, FOR-FR-OANR.
pub fn merge_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
    item_id: &str,
    publication: MergePublication,
) -> Result<MergeOutcome, FactoryError> {
    let op = Op::start(app, buffer, "merge_factory_task");
    let run = || {
        // FOR-FR-CIIC: one merge of the project at a time. The status is read
        // under the lock, so a second merge of the same item sees it merged.
        let home = super::store::home(app).map_err(|e| e.with_writes(Vec::new()))?;
        let lock = super::store::merge_lock_for(&home.project_key);
        let _merging = lock.lock().unwrap_or_else(|p| p.into_inner());
        let snapshot = Snapshot::take(app, effects).map_err(|e| e.with_writes(Vec::new()))?;
        let status = snapshot
            .view
            .status(item_id)
            .ok_or_else(|| FactoryError::unknown_item().with_writes(Vec::new()))?;
        // FOR-FR-FASX: each item that is not `awaiting_merge` is refused with
        // its status.
        if status != ItemStatus::AwaitingMerge {
            return Err(FactoryError::new(status.as_str(), "The item does not wait for a merge.")
                .with_writes(Vec::new()));
        }
        let outcome = run_merge(app, buffer, effects, &op, &snapshot, item_id, publication);
        // A member write can stand also where the merge failed later, so the
        // state is read again on each outcome.
        let store = super::store::load(&snapshot.home)?;
        emit_if_changed(app, &snapshot.with_store(store), true);
        super::recompute::schedule(app);
        outcome
    };
    let outcome = run().map_err(|e| op.refuse(e))?;
    let (result, writes) = match &outcome {
        MergeOutcome::Merged { writes, .. } => ("merged", writes.len()),
        MergeOutcome::Conflicted { writes, .. } => ("conflicted", writes.len()),
        MergeOutcome::NothingToMerge { writes } => ("nothing_to_merge", writes.len()),
    };
    op.done(crate::log_fields! { "item_id" => item_id, "result" => result, "writes" => writes });
    Ok(outcome)
}
