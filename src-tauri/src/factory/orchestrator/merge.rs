//! FOR-FR-FASX, FOR-FR-OANR: `merge_factory_task(item_id, publication)`.

use tauri::{AppHandle, Runtime};

use crate::factory::FactoryError;
use crate::logging::LogBuffer;
use crate::streams::{StreamMergePublication, StreamMergeResult};

use super::effects::FactoryEffects;
use super::events::emit_if_changed;
use super::model::{ItemStatus, MergeOutcome, MergePublication};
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
        let snapshot = Snapshot::take(app, effects)?;
        let status = snapshot.view.status(item_id).ok_or_else(FactoryError::unknown_item)?;
        // FOR-FR-FASX: each item that is not `awaiting_merge` is refused with
        // its status.
        if status != ItemStatus::AwaitingMerge {
            return Err(FactoryError::new(status.as_str(), "The item does not wait for a merge."));
        }
        let record = snapshot.store.task(item_id).cloned().unwrap_or_default();
        let stream_id = record.stream_id.clone().ok_or_else(FactoryError::unknown_item)?;
        let branch = record.branch.clone().unwrap_or_default();
        // FOR-FR-OANR: a refused write returns `main_branch_write_unconfirmed`
        // and changes nothing.
        let outcome = match effects.merge(app, &stream_id, publication_of(publication, &branch))? {
            StreamMergeResult::Merged { commit, .. } => {
                let commit = commit.unwrap_or_default();
                update(&snapshot.home, |state| {
                    let record = state.task_mut(item_id);
                    record.merged = true;
                    record.merge_commit = Some(commit.clone());
                    Ok(())
                })?;
                match effects.remove_task_branch(app, &stream_id) {
                    Ok(()) => update(&snapshot.home, |state| {
                        let record = state.task_mut(item_id);
                        record.stream_id = None;
                        record.branch = None;
                        Ok(())
                    })?,
                    // The merge stands; the branch stays for the author.
                    Err(e) => op.note(
                        "factory task branch could not be removed",
                        crate::log_fields! { "item_id" => item_id, "code" => &e.code },
                    ),
                }
                // RCN-FR-EBQW: a completed merge waits for Reconcile.
                crate::factory::reconcile::add_pending_merge(app, buffer, item_id);
                MergeOutcome::Merged { commit }
            }
            StreamMergeResult::Conflicted { run_id, .. } => {
                update(&snapshot.home, |state| {
                    state.task_mut(item_id).merge_run = Some(run_id.clone());
                    Ok(())
                })?;
                MergeOutcome::Conflicted { merge_run_id: run_id }
            }
            StreamMergeResult::NothingToMerge => MergeOutcome::NothingToMerge,
        };
        let store = super::store::load(&snapshot.home)?;
        emit_if_changed(app, &snapshot.with_store(store), true);
        super::recompute::schedule(app);
        Ok(outcome)
    };
    let outcome = run().map_err(|e| op.refuse(e))?;
    let result = match &outcome {
        MergeOutcome::Merged { .. } => "merged",
        MergeOutcome::Conflicted { .. } => "conflicted",
        MergeOutcome::NothingToMerge => "nothing_to_merge",
    };
    op.done(crate::log_fields! { "item_id" => item_id, "result" => result });
    Ok(outcome)
}
