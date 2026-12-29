//! DIB-FR-OSKZ, DIB-FR-UJNE, DIB-FR-WLAM, DIB-FR-HNCP, DIB-FR-FSBB: the adapter
//! `approvals`. One feature is one item, from its approval to its start. Its
//! source is the packages of the plan proposals, the approval states and the
//! statuses of the Factory items, and the unpublished tasks.

use crate::factory::hld::TaskText;
use crate::factory::orchestrator::go::model::{GoScope, PackageKind};
use crate::factory::orchestrator::model::{
    ApprovalState, FactoryItem, FactoryItemKind, ItemStatus,
};
use crate::flow_validation::model::{Hierarchy, Kind};
use crate::project_settings::factory_settings::AutonomyLevel;

use super::{name_of, AdapterInputs, InboundItem};
use crate::factory::inbox::model::{GoEntry, InboxInputs, InboxKind, ProposalRef};

/// DIB-FR-HNCP: work that is on the shelf, done, or dropped waits for no Go.
fn is_open(item: &FactoryItem) -> bool {
    !item.delivered_outside
        && !matches!(item.status, ItemStatus::Shelved | ItemStatus::Merged | ItemStatus::Dropped)
}

/// A task that waits for the approval of the author.
fn to_approve(item: &FactoryItem) -> bool {
    item.task_text.is_some() && item.approval != ApprovalState::Approved
}

/// An item that only the author starts.
fn to_start(item: &FactoryItem) -> bool {
    item.status == ItemStatus::Ready
        && item.level != AutonomyLevel::NextGate
        && !item.start_accepted
}

/// DIB-FR-FSBB: the newest instant of the approvals and of the tasks,
/// or the instant of the call.
fn since_of(base: &InboxInputs<'_>, items: &[&FactoryItem], tasks: &[&str]) -> String {
    let approvals = items.iter().filter_map(|i| base.store.approval(&i.item_id)).map(|a| &a.at);
    let linked = items.iter().filter_map(|i| match &i.task_text {
        Some(TaskText::Task { task_id }) => base.task_instants.get(task_id),
        _ => None,
    });
    let unpublished = tasks.iter().filter_map(|id| base.task_instants.get(*id));
    approvals.chain(linked).chain(unpublished).max().cloned().unwrap_or_else(|| base.now.into())
}

/// The items of the adapter `approvals`.
pub fn items(inputs: &AdapterInputs<'_>) -> Vec<InboundItem> {
    let base = inputs.base;
    let mut out = of_proposals(base);
    let hierarchy = Hierarchy::new(&base.document.items);
    let feature_of = |id: &str| {
        hierarchy.ancestors(id).into_iter().find(|a| hierarchy.kind(a) == Some(Kind::Feature))
    };
    let leaves: Vec<(&FactoryItem, Option<&str>)> = base
        .items
        .iter()
        .filter(|i| i.kind != FactoryItemKind::Feature)
        .map(|i| (i, feature_of(&i.item_id)))
        .collect();
    for feature in base.items.iter().filter(|i| i.kind == FactoryItemKind::Feature) {
        if !is_open(feature) {
            continue;
        }
        let id = feature.item_id.as_str();
        // A task whose task exists waits for its approval, not for a
        // task.
        let tasks: Vec<&str> = base
            .unpublished
            .iter()
            .filter(|u| u.feature_id == id && u.item_id.is_none())
            .map(|u| u.task_id.as_str())
            .collect();
        let under: Vec<&FactoryItem> = leaves
            .iter()
            .filter(|(item, of)| *of == Some(id) && is_open(item))
            .map(|(item, _)| *item)
            .collect();
        out.extend(entry(base, Some(feature), &under, &tasks));
    }
    // DIB-FR-UJNE: what has no feature is its own item.
    for (item, _) in leaves.iter().filter(|(item, of)| of.is_none() && is_open(item)) {
        out.extend(entry(base, None, &[item], &[]));
    }
    out
}

/// DIB-FR-WLAM: the item of one feature, or of one item with no feature, or
/// `None` where nothing waits for a Go.
fn entry(
    base: &InboxInputs<'_>,
    feature: Option<&FactoryItem>,
    under: &[&FactoryItem],
    tasks: &[&str],
) -> Option<InboundItem> {
    let mut approves: Vec<&FactoryItem> = under.iter().copied().filter(|i| to_approve(i)).collect();
    let starts: Vec<&FactoryItem> = under.iter().copied().filter(|i| to_start(i)).collect();
    if approves.is_empty() && starts.is_empty() && tasks.is_empty() {
        return None;
    }
    // Nothing of a feature that is not approved starts.
    if let Some(feature) = feature.filter(|f| f.approval != ApprovalState::Approved) {
        approves.insert(0, feature);
    }
    let subject = feature.or_else(|| under.first().copied())?;
    let id = subject.item_id.clone();
    let title = subject.name.clone().unwrap_or_else(|| name_of(base.document, &subject.item_id));
    let named: Vec<&FactoryItem> = approves.iter().chain(&starts).copied().collect();
    let mut out =
        InboundItem::new(InboxKind::Go, Some(id.clone()), title, since_of(base, &named, tasks));
    let ids = |items: &[&FactoryItem]| -> Vec<String> {
        items.iter().map(|i| i.item_id.clone()).collect()
    };
    out.item_ids = ids(&named);
    if !out.item_ids.contains(&id) {
        out.item_ids.insert(0, id.clone());
    }
    out.feature_ids = subject.hld.clone();
    out.go = Some(GoEntry {
        scope: match feature {
            Some(_) => GoScope::Feature { item_id: id.clone() },
            None => GoScope::Items { item_ids: vec![id.clone()] },
        },
        approves: ids(&approves),
        starts: ids(&starts),
        without_task: tasks.len(),
        makes: None,
    });
    out.item_id = Some(id);
    Some(out)
}

/// DIB-FR-OSKZ, DIB-FR-UJNE: one item for each package of a plan proposal, and
/// one for its waiting rows outside each package.
fn of_proposals(base: &InboxInputs<'_>) -> Vec<InboundItem> {
    let mut out = Vec::new();
    for p in base.plan_proposals {
        let reference = Some(ProposalRef {
            discussion_id: Some(p.discussion_id.clone()),
            ..ProposalRef::new("plan", &p.id)
        });
        for package in &p.packages {
            let mut item = InboundItem::new(
                InboxKind::Go,
                Some(format!("package:{}:{}", p.id, package.row_key)),
                package.title.clone(),
                p.created_at.clone(),
            );
            item.proposal_ref = reference.clone();
            item.from = p.from.clone();
            item.feature_ids = package.feature_ids.clone();
            item.go = Some(GoEntry {
                scope: GoScope::Package {
                    discussion_id: p.discussion_id.clone(),
                    proposal_id: p.id.clone(),
                    row_key: package.row_key.clone(),
                    edits: Vec::new(),
                },
                approves: Vec::new(),
                starts: Vec::new(),
                // FOR-FR-DITV: the task of a defect gets no task.
                without_task: match package.makes {
                    Some(PackageKind::Defect) => 0,
                    _ => package.changes,
                },
                makes: package.makes,
            });
            out.push(item);
        }
        if let Some(title) = &p.loose {
            let mut item = InboundItem::new(
                InboxKind::Go,
                Some(format!("plan:{}", p.id)),
                title.clone(),
                p.created_at.clone(),
            );
            item.proposal_ref = reference;
            item.from = p.from.clone();
            out.push(item);
        }
    }
    out
}
