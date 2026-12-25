//! FOR-FR-BBHQ, FOR-FR-DFYJ, FOR-FR-DBTP, FOR-FR-TCQT: queue changes. A change
//! is a list of steps applied in list order to a copy of the plan. It never
//! creates or removes a plan item. A result that `FGV-flow-graph-validation.md`
//! refuses is refused whole with `flow_invalid` and its report.

use std::collections::HashMap;

use tauri::{AppHandle, Runtime};

use crate::delivery::github::edits::GithubDeliveryEdit;
use crate::factory::FactoryError;
use crate::flow_validation::model::{parse_valid, Edge, EdgeType, FlowDocument};

use super::fingerprint::fingerprint_of;
use super::model::{ApprovalState, QueueChange, QueuePreview, QueueStep};
use super::plan::{Plan, PlanSource};
use super::snapshot::Snapshot;
use super::status::approval_state;
use super::waits::queue_order_with;

fn has_item(doc: &FlowDocument, id: &str) -> Result<(), FactoryError> {
    doc.items.iter().any(|i| i.id == id).then_some(()).ok_or_else(FactoryError::unknown_item)
}

/// An edge id that the document does not use yet.
fn new_edge_id(doc: &FlowDocument) -> String {
    (1..)
        .map(|n| format!("e-factory-{n}"))
        .find(|id| !doc.edges.iter().any(|e| e.id == *id))
        .expect("an unused id exists")
}

/// FOR-FR-BBHQ: apply one step to the document.
fn apply_step(doc: &mut FlowDocument, step: &QueueStep) -> Result<(), FactoryError> {
    for id in step.item_ids() {
        has_item(doc, id)?;
    }
    let is_blocks = |e: &Edge, from: &str, to: &str| {
        e.edge_type == EdgeType::Blocks && e.from == from && e.to == to
    };
    match step {
        QueueStep::AddEdge { from, to } => {
            if !doc.edges.iter().any(|e| is_blocks(e, from, to)) {
                let id = new_edge_id(doc);
                doc.edges.push(Edge {
                    id,
                    from: from.clone(),
                    to: to.clone(),
                    edge_type: EdgeType::Blocks,
                });
            }
        }
        QueueStep::RemoveEdge { from, to } => doc.edges.retain(|e| !is_blocks(e, from, to)),
        // GDP-FR-URZL: the tracker holds this relation, and the plan document
        // does not.
        QueueStep::AddExternalBlocker { .. } | QueueStep::RemoveExternalBlocker { .. } => {}
        QueueStep::SetPriority { item_id, priority } => {
            if let Some(item) = doc.items.iter_mut().find(|i| i.id == *item_id) {
                item.priority = Some(*priority);
            }
        }
        QueueStep::SetRelease { item_id, release } => {
            if let Some(item) = doc.items.iter_mut().find(|i| i.id == *item_id) {
                item.release = release.clone().filter(|r| !r.trim().is_empty());
            }
        }
        QueueStep::Move { item_id, container_id } => {
            if let Some(item) = doc.items.iter_mut().find(|i| i.id == *item_id) {
                item.parent_id = Some(container_id.clone());
            }
        }
    }
    Ok(())
}

/// FOR-FR-BBHQ: the plan that the change makes, or the refusal of the whole
/// change.
pub fn apply_change(
    doc: &FlowDocument,
    change: &QueueChange,
) -> Result<FlowDocument, FactoryError> {
    let mut out = doc.clone();
    for step in change {
        apply_step(&mut out, step)?;
    }
    let body = serde_json::to_string(&out).map_err(|_| FactoryError::state_unavailable())?;
    parse_valid(&body).map_err(FactoryError::flow_invalid)
}

/// FOR-FR-DBTP: the preview of a change on the plan of the snapshot. It writes
/// nothing.
pub fn preview(snapshot: &Snapshot, change: &QueueChange) -> Result<QueuePreview, FactoryError> {
    let after = apply_change(&snapshot.plan.document, change)?;
    let before_overlaps = crate::flow_overlap::overlaps(&snapshot.plan.document);
    let after_overlaps = crate::flow_overlap::overlaps(&after);
    let added = after_overlaps.iter().filter(|o| !before_overlaps.contains(o)).cloned().collect();
    let removed = before_overlaps.iter().filter(|o| !after_overlaps.contains(o)).cloned().collect();
    // FOR-FR-NUES: a queue change keeps each scope fingerprint, so this lists
    // an item only where its fingerprint does change.
    let changed_plan =
        Plan::of(snapshot.plan.source.clone(), after.clone(), snapshot.plan.states.clone());
    let fingerprints: HashMap<String, Option<String>> = after
        .items
        .iter()
        .map(|i| (i.id.clone(), fingerprint_of(&snapshot.root, &changed_plan, &snapshot.store, i)))
        .collect();
    let approvals_reset = snapshot
        .view
        .items
        .iter()
        .filter(|i| i.approval == ApprovalState::Approved)
        // FOR-FR-SJGA: a queue change names no ad-hoc item and resets none.
        .filter(|i| i.kind != super::model::FactoryItemKind::Adhoc)
        .filter(|i| {
            let fp = fingerprints.get(&i.item_id).cloned().flatten();
            approval_state(&snapshot.store, &i.item_id, fp.as_deref()) != ApprovalState::Approved
        })
        .map(|i| i.item_id.clone())
        .collect();
    let adhoc_ids: Vec<String> = snapshot.store.adhoc.iter().map(|a| a.id.clone()).collect();
    Ok(QueuePreview {
        order: queue_order_with(&after, &adhoc_ids),
        // FOR-FR-TNQM: every overlap after the change, so an empty change
        // answers the overlaps of the current plan.
        overlaps: after_overlaps,
        added_overlaps: added,
        removed_overlaps: removed,
        approvals_reset,
    })
}

/// PST-FR-09: write a Flow file through the save of `PST-project-storage.md`,
/// with its main branch write check.
pub fn write_flow<R: Runtime>(
    app: &AppHandle<R>,
    flow_id: &str,
    document: &FlowDocument,
) -> Result<(), FactoryError> {
    let body =
        serde_json::to_string_pretty(document).map_err(|_| FactoryError::state_unavailable())?;
    crate::artifacts::save_artifact_contents_blocking(app, flow_id, &format!("{body}\n"))
        .map(|_| ())
        .map_err(|e| FactoryError::passed_on(&e))
}

/// The GitHub edit of one step, with the tracker instant of the item it
/// changes.
fn github_edit(step: &QueueStep, updated_at: &HashMap<String, String>) -> GithubDeliveryEdit {
    let at = |id: &str| updated_at.get(id).cloned().unwrap_or_default();
    match step.clone() {
        QueueStep::AddEdge { from, to } => GithubDeliveryEdit::AddEdge {
            updated_at: at(&to),
            from,
            to,
            edge_type: EdgeType::Blocks,
        },
        QueueStep::RemoveEdge { from, to } => GithubDeliveryEdit::RemoveEdge {
            updated_at: at(&to),
            from,
            to,
            edge_type: EdgeType::Blocks,
        },
        QueueStep::AddExternalBlocker { item_id, url } => {
            GithubDeliveryEdit::AddExternalBlocker { updated_at: at(&item_id), item_id, url }
        }
        QueueStep::RemoveExternalBlocker { item_id, url } => {
            GithubDeliveryEdit::RemoveExternalBlocker { updated_at: at(&item_id), item_id, url }
        }
        QueueStep::SetPriority { item_id, priority } => {
            GithubDeliveryEdit::SetPriority { updated_at: at(&item_id), item_id, priority }
        }
        QueueStep::SetRelease { item_id, release } => {
            GithubDeliveryEdit::SetRelease { updated_at: at(&item_id), item_id, release }
        }
        QueueStep::Move { item_id, container_id } => GithubDeliveryEdit::Move {
            updated_at: at(&item_id),
            item_id,
            container_id: Some(container_id),
        },
    }
}

/// FOR-FR-TCQT: write all steps of a change to the plan: to the Flow file in
/// one write, or through the edits of `GDP-github-delivery-plan.md` in step
/// order. The change is checked whole before the first write.
pub fn write_change<R: Runtime>(
    app: &AppHandle<R>,
    plan: &Plan,
    change: &QueueChange,
) -> Result<(), FactoryError> {
    let after = apply_change(&plan.document, change)?;
    match &plan.source {
        // WQU-FR-LFBP: a Flow file holds no relation to an issue outside it.
        PlanSource::File { .. }
            if change.iter().any(|s| {
                matches!(
                    s,
                    QueueStep::AddExternalBlocker { .. } | QueueStep::RemoveExternalBlocker { .. }
                )
            }) =>
        {
            Err(FactoryError::new(
                crate::delivery::source::ERR_NOT_GITHUB_SOURCE,
                "Only a plan in a GitHub Project can wait for another project.",
            ))
        }
        PlanSource::File { flow_id } => write_flow(app, flow_id, &after),
        PlanSource::Github => {
            let mut updated_at: HashMap<String, String> = plan.updated_at.iter().cloned().collect();
            for step in change {
                let read = crate::delivery::github::edits::apply_edit_impl(
                    app,
                    github_edit(step, &updated_at),
                )
                .map_err(FactoryError::from_delivery)?;
                updated_at = read
                    .tracker
                    .iter()
                    .map(|t| (t.item_id.clone(), t.updated_at.clone()))
                    .collect();
            }
            Ok(())
        }
        PlanSource::None => Err(FactoryError::unknown_item()),
    }
}
