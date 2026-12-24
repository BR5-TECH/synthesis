//! The unpublished change requests of a feature: FOR-FR-KZHC (record one),
//! FOR-FR-HJIP (its order), and FOR-FR-IHWP (attach one). Their tasks are made
//! by `ops_create_tasks`.

use tauri::{AppHandle, Runtime};

use crate::factory::hld::ChangeRequestRef;
use crate::factory::FactoryError;
use crate::flow_validation::model::Kind;
use crate::logging::LogBuffer;

use super::effects::FactoryEffects;
use super::events::emit_if_changed;
use super::oplog::Op;
use super::ops_items::{link_change_request_impl, not_approvable};
use super::snapshot::Snapshot;
use super::store::{update, UnpublishedChangeRequest};

/// FOR-FR-KZHC: in-process `record_unpublished_change_request(feature_id,
/// draft_id)`. A pair that the state holds is not recorded again.
pub fn record_unpublished_change_request<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
    feature_id: &str,
    draft_id: &str,
) -> Result<(), FactoryError> {
    let op = Op::start(app, buffer, "record_unpublished_change_request");
    let run = || {
        let home = super::store::home(app)?;
        let added = update(&home, |state| {
            let known = state
                .unpublished
                .iter()
                .any(|u| u.feature_id == feature_id && u.draft_id == draft_id);
            if !known {
                state.unpublished.push(UnpublishedChangeRequest::new(feature_id, draft_id));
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

/// FOR-FR-HJIP: in-process `set_change_request_order(draft_id, after)`. A
/// draft with no record, or one whose task exists, keeps what it has.
pub fn set_change_request_order<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
    draft_id: &str,
    after: Vec<String>,
) -> Result<(), FactoryError> {
    let op = Op::start(app, buffer, "set_change_request_order");
    let count = after.len();
    let run = || {
        let home = super::store::home(app)?;
        let changed = update(&home, |state| {
            let record = state
                .unpublished
                .iter_mut()
                .find(|u| u.draft_id == draft_id && u.item_id.is_none() && u.after != after);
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

/// FOR-FR-IHWP: in-process `attach_change_request(item_id, draft_id)`: an
/// unpublished change request of a feature, or the change request of a task or
/// a defect that has none.
pub fn attach_change_request<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
    item_id: &str,
    draft_id: &str,
) -> Result<(), FactoryError> {
    let op = Op::start(app, buffer, "attach_change_request");
    let run = || {
        let snapshot = Snapshot::take(app, effects)?;
        let item = snapshot.plan.item(item_id).ok_or_else(FactoryError::unknown_item)?;
        match item.kind {
            Kind::Feature => {
                record_unpublished_change_request(app, buffer, effects, item_id, draft_id)?
            }
            Kind::Task | Kind::Defect
                if snapshot.view.item(item_id).is_some_and(|i| i.change_request.is_none()) =>
            {
                let change_request = ChangeRequestRef::Draft { draft_id: draft_id.to_string() };
                link_change_request_impl(app, buffer, effects, item_id, change_request)?;
            }
            _ => return Err(not_approvable()),
        }
        Ok(item.kind)
    };
    let kind = run().map_err(|e| op.refuse(e))?;
    op.done(crate::log_fields! { "item_id" => item_id, "kind" => format!("{kind:?}") });
    Ok(())
}
