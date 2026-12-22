//! DIB-FR-OSKZ, DIB-FR-UJNE, DIB-FR-WLAM, DIB-FR-FSBB: the adapter
//! `approvals`. Its source is the plan proposals that hold a waiting row, the
//! approval states of the Factory items, and the items that are `ready`.

use crate::factory::orchestrator::model::{
    ApprovalState, FactoryItem, FactoryItemKind, ItemStatus,
};
use crate::factory::orchestrator::store::StateFile;
use crate::flow_validation::model::{FlowDocument, Hierarchy, Kind};
use crate::project_settings::factory_settings::AutonomyLevel;

use super::{name_of, AdapterInputs, InboundItem};
use crate::factory::inbox::model::{InboxKind, ProposalRef};

/// The nearest ancestor of `kind`, or `None`.
fn ancestor_of(hierarchy: &Hierarchy<'_>, id: &str, kind: Kind) -> Option<String> {
    hierarchy
        .ancestors(id)
        .into_iter()
        .find(|a| hierarchy.kind(a) == Some(kind))
        .map(str::to_string)
}

/// The HLD features that the items cite, with no repeat.
fn features_of(items: &[&FactoryItem]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for item in items {
        for f in &item.hld {
            if !out.contains(f) {
                out.push(f.clone());
            }
        }
    }
    out
}

/// One item per group key (a milestone or a feature, or none), in the order
/// the keys first appear.
fn grouped<'a>(
    items: impl Iterator<Item = &'a FactoryItem>,
    key: impl Fn(&FactoryItem) -> Option<String>,
) -> Vec<(Option<String>, Vec<&'a FactoryItem>)> {
    let mut out: Vec<(Option<String>, Vec<&FactoryItem>)> = Vec::new();
    for item in items {
        let k = key(item);
        match out.iter_mut().find(|(x, _)| *x == k) {
            Some((_, list)) => list.push(item),
            None => out.push((k, vec![item])),
        }
    }
    out
}

/// DIB-FR-FSBB: the earliest approval instant of the items, or the instant of
/// the call where no item has one.
fn since_of(store: &StateFile, items: &[&FactoryItem], now: &str) -> String {
    items
        .iter()
        .filter_map(|i| store.approval(&i.item_id).map(|a| a.at.clone()))
        .min()
        .unwrap_or_else(|| now.to_string())
}

fn group_item(
    kind: InboxKind,
    doc: &FlowDocument,
    key: Option<String>,
    members: &[&FactoryItem],
    since: String,
) -> InboundItem {
    let source = key.as_deref().unwrap_or("-").to_string();
    let title = key.as_deref().map(|k| name_of(doc, k)).unwrap_or_default();
    let mut item = InboundItem::new(kind, Some(source), title, since);
    item.item_id = key;
    item.item_ids = members.iter().map(|i| i.item_id.clone()).collect();
    item.feature_ids = features_of(members);
    item
}

/// The items of the adapter `approvals`.
pub fn items(inputs: &AdapterInputs<'_>) -> Vec<InboundItem> {
    let base = inputs.base;
    let doc = base.document;
    let hierarchy = Hierarchy::new(&doc.items);
    let mut out: Vec<InboundItem> = Vec::new();

    // DIB-FR-OSKZ: the plan proposals, then the features that wait for an
    // approval, by milestone. DIB-FR-FSBB: a plan proposal item has an empty
    // title.
    for p in base.plan_proposals {
        let mut entry = InboundItem::new(
            InboxKind::Feature,
            Some(format!("plan:{}", p.id)),
            String::new(),
            p.created_at.clone(),
        );
        entry.proposal_ref = Some(ProposalRef { kind: "plan", id: p.id.clone() });
        out.push(entry);
    }
    // DIB-FR-HNCP: work that GitHub reports as done waits for no approval.
    let waiting_approval =
        |i: &&FactoryItem| i.approval != ApprovalState::Approved && !i.delivered_outside;
    let features =
        base.items.iter().filter(|i| i.kind == FactoryItemKind::Feature).filter(waiting_approval);
    for (key, members) in
        grouped(features, |i| ancestor_of(&hierarchy, &i.item_id, Kind::Milestone))
    {
        let since = since_of(base.store, &members, base.now);
        out.push(group_item(InboxKind::Feature, doc, key, &members, since));
    }

    // DIB-FR-UJNE: the change requests that wait for an approval, by feature.
    let requests = base
        .items
        .iter()
        // DIB-FR-UJNE: an ad-hoc item makes no change request item.
        .filter(|i| {
            !matches!(i.kind, FactoryItemKind::Feature | FactoryItemKind::Adhoc)
                && i.change_request.is_some()
        })
        .filter(waiting_approval);
    for (key, members) in grouped(requests, |i| ancestor_of(&hierarchy, &i.item_id, Kind::Feature))
    {
        let since = since_of(base.store, &members, base.now);
        out.push(group_item(InboxKind::ChangeRequest, doc, key, &members, since));
    }

    // DIB-FR-WLAM: the ready items that the author starts, by milestone.
    let ready = base.items.iter().filter(|i| {
        i.status == ItemStatus::Ready && i.level != AutonomyLevel::NextGate && !i.delivered_outside
    });
    for (key, members) in grouped(ready, |i| ancestor_of(&hierarchy, &i.item_id, Kind::Milestone)) {
        let since = since_of(base.store, &members, base.now);
        out.push(group_item(InboxKind::BatchStart, doc, key, &members, since));
    }
    out
}
