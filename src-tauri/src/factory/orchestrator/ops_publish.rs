//! The unpublished change requests of a feature: FOR-FR-KZHC (record one),
//! FOR-FR-NVRM, FOR-FR-EWIO, and FOR-FR-JWAH (`publish_change_request`).

use tauri::{AppHandle, Runtime};

use crate::delivery::github::edits::GithubDeliveryEdit;
use crate::factory::error::{
    ERR_LINK_FAILED, ERR_NOT_A_FEATURE, ERR_PUBLISH_UNSUPPORTED, ERR_UNKNOWN_DRAFT,
};
use crate::factory::hld::ChangeRequestRef;
use crate::factory::FactoryError;
use crate::flow_validation::model::Kind;
use crate::logging::LogBuffer;

use super::effects::FactoryEffects;
use super::events::emit_if_changed;
use super::model::FactoryItem;
use super::oplog::Op;
use super::ops_items::{item_of, link_change_request_impl, link_draft, not_approvable};
use super::plan::PlanSource;
use super::snapshot::Snapshot;
use super::store::{update, UnpublishedChangeRequest};

fn unknown_draft() -> FactoryError {
    FactoryError::new(ERR_UNKNOWN_DRAFT, "This draft is not a change request of this feature.")
}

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
                state.unpublished.push(UnpublishedChangeRequest {
                    feature_id: feature_id.to_string(),
                    draft_id: draft_id.to_string(),
                });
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

/// FOR-FR-EWIO: the body of the new task: the prompt with the HLD line of
/// the feature (GDP-FR-XLST).
fn task_body(prompt: &str, hld: &[String]) -> String {
    crate::delivery::github::plan_fields::with_hld(prompt.trim_end(), hld)
}

/// FOR-FR-NVRM, FOR-FR-EWIO, FOR-FR-JWAH: `publish_change_request(feature_id,
/// draft_id)`.
pub fn publish_change_request_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
    feature_id: &str,
    draft_id: &str,
) -> Result<FactoryItem, FactoryError> {
    let op = Op::start(app, buffer, "publish_change_request");
    let run = || {
        let key = super::store::home(app)?.project_key;
        let lock = super::store::publish_lock_for(&key);
        let _held = lock.lock().unwrap_or_else(|p| p.into_inner());
        let snapshot = Snapshot::take(app, effects)?;
        // FOR-FR-NVRM: each refusal comes before the first write.
        let feature = snapshot.plan.item(feature_id).ok_or_else(FactoryError::unknown_item)?;
        if feature.kind != Kind::Feature {
            return Err(FactoryError::new(ERR_NOT_A_FEATURE, "The item is not a feature."));
        }
        let recorded = snapshot
            .unpublished()
            .iter()
            .any(|u| u.feature_id == feature_id && u.draft_id == draft_id);
        if !recorded {
            return Err(unknown_draft());
        }
        if snapshot.plan.source != PlanSource::Github {
            return Err(FactoryError::new(
                ERR_PUBLISH_UNSUPPORTED,
                "Only a plan on GitHub takes a published change request.",
            ));
        }
        let prompt = crate::drafts::read_draft_prompt(&snapshot.root, draft_id)
            .map_err(|_| unknown_draft())?;
        let hld = snapshot.plan.state(feature_id).map(|s| s.hld.clone()).unwrap_or_default();
        // FOR-FR-EWIO: the feature is the container, so it is the parent.
        let (_, created) = crate::delivery::github::edits::apply_edit_with_id(
            app,
            GithubDeliveryEdit::CreateItem {
                item_kind: Kind::Task,
                name: prompt.draft.name.clone(),
                container_id: Some(feature_id.to_string()),
                description: Some(task_body(&prompt.content, &hld)),
                due: None,
                parent_id: None,
                milestone_id: None,
                labels: Vec::new(),
            },
        )
        .map_err(FactoryError::from_delivery)?;
        let task_id = created.ok_or_else(FactoryError::unknown_item)?;
        crate::synthesis_store::state::share_draft(app, draft_id);
        // FOR-FR-JWAH: the record goes with the create, so a second publish
        // never makes a second task.
        update(&snapshot.home, |state| {
            state.unpublished.retain(|u| !(u.feature_id == feature_id && u.draft_id == draft_id));
            Ok(())
        })?;
        let link = Snapshot::take(app, effects)
            .and_then(|after| link_draft(app, &after, &task_id, draft_id));
        if let Err(e) = link {
            return Err(FactoryError::new(
                ERR_LINK_FAILED,
                format!("The task is created, and its draft link failed: {}", e.message),
            )
            .with_item_id(&task_id));
        }
        let snapshot = Snapshot::take(app, effects)?;
        emit_if_changed(app, &snapshot, true);
        super::recompute::schedule(app);
        let item = item_of(&snapshot, &task_id)?;
        Ok((item, task_id))
    };
    let (item, task_id) = run().map_err(|e| op.refuse(e))?;
    op.done(crate::log_fields! { "feature_id" => feature_id, "item_id" => task_id });
    Ok(item)
}

#[cfg(test)]
mod tests {
    use super::task_body;
    use crate::factory::error::ERR_LINK_FAILED;
    use crate::factory::FactoryError;

    // FOR-FR-JWAH: a `link_failed` refusal names the item id of the new task,
    // and the field reaches the frontend as `itemId`.
    #[test]
    fn a_link_failed_refusal_names_the_new_task() {
        let error = FactoryError::new(ERR_LINK_FAILED, "x").with_item_id("issue-9");
        assert_eq!(error.item_id(), Some("issue-9"));
        let json = serde_json::to_value(&error).unwrap();
        assert_eq!(json["code"], "link_failed");
        assert_eq!(json["itemId"], "issue-9");
        assert!(FactoryError::new(ERR_LINK_FAILED, "x").item_id().is_none());
    }

    // FOR-FR-EWIO: the body of the task is the prompt with the HLD line of
    // the feature, and a feature with no citation adds no line.
    #[test]
    fn the_task_body_is_the_prompt_with_the_hld_line() {
        let ids = vec!["FA-19".to_string(), "FA-4".to_string()];
        assert_eq!(
            task_body("## Intent\n\nText.\n\n", &ids),
            "## Intent\n\nText.\n\nHLD: FA-19, FA-4"
        );
        assert_eq!(task_body("Text.", &[]), "Text.");
    }
}
