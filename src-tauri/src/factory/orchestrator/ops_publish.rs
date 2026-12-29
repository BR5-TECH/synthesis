//! The unpublished tasks of a feature: FOR-FR-KZHC (record one),
//! FOR-FR-HJIP (its order), and FOR-FR-IHWP (attach one). Their tasks are made
//! by `ops_create_tasks`.

use tauri::{AppHandle, Runtime};

use crate::factory::hld::TaskText;
use crate::factory::FactoryError;
use crate::flow_validation::model::Kind;
use crate::logging::LogBuffer;

use super::effects::FactoryEffects;
use super::events::emit_if_changed;
use super::oplog::Op;
use super::ops_items::{link_task_text_impl, not_approvable};
use super::snapshot::Snapshot;
use super::store::{update, UnpublishedTask};

/// FOR-FR-KZHC: in-process `record_unpublished_task(feature_id,
/// task_id)`. A pair that the state holds is not recorded again.
pub fn record_unpublished_task<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
    feature_id: &str,
    task_id: &str,
) -> Result<(), FactoryError> {
    record_unpublished_task_after(app, buffer, effects, feature_id, task_id, Vec::new())
}

/// The same with the order of FOR-FR-HJIP, in one write. A record that the state
/// holds already keeps its order.
pub fn record_unpublished_task_after<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
    feature_id: &str,
    task_id: &str,
    after: Vec<String>,
) -> Result<(), FactoryError> {
    let op = Op::start(app, buffer, "record_unpublished_task");
    let run = || {
        let home = super::store::home(app)?;
        let added = update(&home, |state| {
            let known = state
                .unpublished
                .iter()
                .any(|u| u.feature_id == feature_id && u.task_id == task_id);
            if !known {
                state
                    .unpublished
                    .push(UnpublishedTask { after, ..UnpublishedTask::new(feature_id, task_id) });
            }
            Ok(!known)
        })?;
        // The statuses do not change, so the event is forced.
        if added {
            if let Ok(snapshot) = Snapshot::take(app, effects) {
                emit_if_changed(app, &snapshot, true);
            }
        }
        Ok(added)
    };
    let added = run().map_err(|e| op.refuse(e))?;
    op.done(crate::log_fields! { "feature_id" => feature_id, "added" => added });
    Ok(())
}

/// FOR-FR-HJIP: in-process `set_task_order(task_id, after)`. A
/// task with no record, or one whose task exists, keeps what it has.
pub fn set_task_order<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
    task_id: &str,
    after: Vec<String>,
) -> Result<(), FactoryError> {
    let op = Op::start(app, buffer, "set_task_order");
    let count = after.len();
    let run = || {
        let home = super::store::home(app)?;
        let changed = update(&home, |state| {
            let record = state
                .unpublished
                .iter_mut()
                .find(|u| u.task_id == task_id && u.item_id.is_none() && u.after != after);
            Ok(record.map(|u| u.after = after).is_some())
        })?;
        if changed {
            if let Ok(snapshot) = Snapshot::take(app, effects) {
                emit_if_changed(app, &snapshot, true);
            }
        }
        Ok(changed)
    };
    let changed = run().map_err(|e| op.refuse(e))?;
    op.done(crate::log_fields! { "after" => count, "changed" => changed });
    Ok(())
}

/// FOR-FR-IHWP: in-process `attach_task(item_id, task_id)`: an
/// unpublished task of a feature, or the text of a task or a defect that has
/// none.
pub fn attach_task<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
    item_id: &str,
    task_id: &str,
) -> Result<(), FactoryError> {
    let op = Op::start(app, buffer, "attach_task");
    let run = || {
        let snapshot = Snapshot::take(app, effects)?;
        let item = snapshot.plan.item(item_id).ok_or_else(FactoryError::unknown_item)?;
        match item.kind {
            Kind::Feature => record_unpublished_task(app, buffer, effects, item_id, task_id)?,
            Kind::Task | Kind::Defect
                if snapshot.view.item(item_id).is_some_and(|i| i.task_text.is_none()) =>
            {
                let task_text = TaskText::Task { task_id: task_id.to_string() };
                link_task_text_impl(app, buffer, effects, item_id, task_text)?;
            }
            _ => return Err(not_approvable()),
        }
        Ok(item.kind)
    };
    let kind = run().map_err(|e| op.refuse(e))?;
    op.done(crate::log_fields! { "item_id" => item_id, "kind" => format!("{kind:?}") });
    Ok(())
}
