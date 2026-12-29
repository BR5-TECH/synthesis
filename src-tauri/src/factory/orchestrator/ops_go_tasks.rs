//! FOR-FR-GXWP: `go_feature_tasks`. It adds named unpublished tasks of one
//! feature to the plan, and lets those tasks alone run. A feature that is in
//! the plan can take new work in this way, and no other item of it changes.
//!
//! Each step finds what the step before made, so the same call continues after
//! a failure.

use std::collections::HashSet;

use tauri::{AppHandle, Runtime};

use crate::factory::error::{ERR_NOTHING_TO_CREATE, ERR_UNKNOWN_TASK};
use crate::factory::settings::change_record;
use crate::factory::FactoryError;
use crate::logging::LogBuffer;
use crate::project_settings::factory_settings::{AutonomyLevel, ItemAutonomy};

use super::effects::FactoryEffects;
use super::events::emit_if_changed;
use super::model::{
    ApprovalState, FactoryItem, FeatureTask, FeatureTasksAnswer, FeatureTasksError,
};
use super::oplog::Op;
use super::ops_create_tasks::{add_feature_tasks_impl, CreateTasks};
use super::ready::approve_at_and_mark;
use super::snapshot::Snapshot;

/// The named tasks with their plan items, as the plan holds them now.
fn placed(snapshot: &Snapshot, task_ids: &[String]) -> Vec<FeatureTask> {
    let place =
        |id: &String| FeatureTask { task_id: id.clone(), item_id: snapshot.plan_item_of(id) };
    task_ids.iter().map(place).collect()
}

/// What stopped the release, with the task that it is about. Boxed, so the step
/// returns a small value.
type ReleaseError = Box<(FactoryError, Option<String>)>;

/// Whether nothing is left to do for the task: its creation ended, and where
/// `approve` asks for it, the item is approved and runs to the next gate.
pub fn is_placed(snapshot: &Snapshot, task_id: &str, approve: bool) -> bool {
    let open = snapshot.unpublished().iter().any(|u| u.task_id == task_id);
    let item = snapshot.plan_item_of(task_id).and_then(|id| snapshot.view.item(&id));
    let runs = |i: &FactoryItem| {
        let goes = i.level == AutonomyLevel::NextGate || i.status.is_finished();
        i.approval == ApprovalState::Approved && goes
    };
    !open && item.is_some_and(|i| !approve || runs(i))
}

/// Add the named tasks that are not in the plan. `None` where each one is in it.
fn add<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
    feature_id: &str,
    task_ids: &[String],
) -> Result<Option<FeatureTasksAnswer>, FactoryError> {
    let snapshot = Snapshot::take(app, effects)?;
    let open: HashSet<String> = snapshot
        .unpublished()
        .into_iter()
        .filter(|u| u.feature_id == feature_id && task_ids.contains(&u.task_id))
        .map(|u| u.task_id)
        .collect();
    // A task that is neither open nor under the feature is not this call's.
    let of_feature = |id: &String| {
        let item = snapshot.plan_item_of(id).and_then(|item| snapshot.plan.item(&item));
        item.is_some_and(|item| item.parent_id.as_deref() == Some(feature_id))
    };
    if task_ids.is_empty() || task_ids.iter().any(|id| !open.contains(id) && !of_feature(id)) {
        return Err(FactoryError::new(
            ERR_UNKNOWN_TASK,
            "This task is not a task of this feature.",
        ));
    }
    if open.is_empty() {
        return Ok(None);
    }
    let args = CreateTasks {
        feature_id,
        plan_revision: &snapshot.plan.revision,
        order: &[],
        only: Some(&open),
        approve: false,
    };
    match add_feature_tasks_impl(app, buffer, effects, args) {
        // Another call added them after the look above.
        Err(e) if e.code == ERR_NOTHING_TO_CREATE => Ok(None),
        answer => answer.map(Some),
    }
}

/// Approve each new plan item, and then let it run. The level is last, because an
/// approved item at the level `next_gate` starts at once.
fn release<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
    tasks: &[FeatureTask],
) -> Result<Option<FactoryError>, ReleaseError> {
    let items: Vec<(&String, &String)> =
        tasks.iter().filter_map(|t| Some((&t.task_id, t.item_id.as_ref()?))).collect();
    let general = |e: FactoryError| Box::new((e, None));
    let mut status_error = None;
    for (task_id, item_id) in &items {
        let about = |e: FactoryError| Box::new((e, Some(task_id.to_string())));
        let snapshot = Snapshot::take(app, effects).map_err(about)?;
        let done = snapshot
            .view
            .item(item_id)
            .is_some_and(|i| i.approval == ApprovalState::Approved || i.status.is_finished());
        if !done {
            let answer = approve_at_and_mark(app, buffer, effects, item_id, None).map_err(about)?;
            status_error = status_error.or(answer.status_error);
        }
    }
    let snapshot = Snapshot::take(app, effects).map_err(general)?;
    change_record(&snapshot.root, |record| {
        record.item_autonomy.retain(|m| !items.iter().any(|(_, id)| **id == m.item_id));
        let next =
            |id: &String| ItemAutonomy { item_id: id.clone(), level: AutonomyLevel::NextGate };
        record.item_autonomy.extend(items.iter().map(|(_, id)| next(id)));
        Ok(())
    })
    .map_err(general)?;
    Ok(status_error)
}

/// FOR-FR-GXWP: `go_feature_tasks(feature_id, task_ids, approve)`.
pub fn go_feature_tasks_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
    feature_id: &str,
    task_ids: &[String],
    approve: bool,
) -> Result<FeatureTasksAnswer, FactoryError> {
    let op = Op::start(app, buffer, "go_feature_tasks");
    let run = || {
        if let Some(added) = add(app, buffer, effects, feature_id, task_ids)? {
            if !added.complete {
                return Ok(added);
            }
        }
        let tasks = placed(&Snapshot::take(app, effects)?, task_ids);
        let released = if approve { release(app, buffer, effects, &tasks) } else { Ok(None) };
        if let Ok(after) = Snapshot::take(app, effects) {
            emit_if_changed(app, &after, true);
        }
        super::recompute::schedule(app);
        Ok(match released {
            Ok(status_error) => {
                FeatureTasksAnswer { tasks, complete: true, error: None, status_error }
            }
            Err(stopped) => {
                let (error, task_id) = *stopped;
                op.note(
                    "factory go for the tasks of a feature is not complete",
                    crate::log_fields! { "feature_id" => feature_id, "code" => &error.code },
                );
                let error = FeatureTasksError { code: error.code, message: error.message, task_id };
                FeatureTasksAnswer {
                    tasks,
                    complete: false,
                    error: Some(error),
                    status_error: None,
                }
            }
        })
    };
    let answer = run().map_err(|e| op.refuse(e))?;
    op.done(crate::log_fields! {
        "feature_id" => feature_id,
        "count" => answer.tasks.len(),
        "complete" => answer.complete,
        "approve" => approve,
    });
    Ok(answer)
}
