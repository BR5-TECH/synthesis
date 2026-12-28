//! The parts of the brief that follow from the statuses alone. Pure: the same
//! inputs always give the same parts (FBR-FR-JZNK).

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::factory::inbox::model::{InboxGroup, InboxItem};
use crate::factory::orchestrator::model::{
    ApprovalState, FactoryItem, FactoryItemKind, ItemStatus,
};
use crate::factory::orchestrator::store::UnpublishedChangeRequest;
use crate::flow_validation::model::{FlowDocument, Hierarchy};
use crate::project_settings::factory_settings::{AutonomyLevel, Focus};

use super::journal::JournalRecord;
use super::model::{
    Changed, FocusItem, FocusView, Next, NextReason, RootBlocker, Running, Stuck, WaitCounts, Waits,
};

/// FBR-FR-KPHD: how many inbox items the brief shows.
const FIRST_WAITS: usize = 3;
/// FBR-FR-PBHB: how many next items the brief shows.
const MAX_NEXT: usize = 3;

/// FBR-FR-DFDH: the net change of each item after `since`, the newest first.
pub fn changed(journal: &[JournalRecord], since: &str) -> Vec<Changed> {
    let mut net: BTreeMap<&str, Changed> = BTreeMap::new();
    for record in journal.iter().filter(|r| r.at.as_str() > since) {
        net.entry(&record.item_id)
            .and_modify(|c| {
                c.after = record.after;
                c.at.clone_from(&record.at);
            })
            .or_insert_with(|| Changed {
                item_id: record.item_id.clone(),
                before: record.before,
                after: record.after,
                at: record.at.clone(),
            });
    }
    let mut out: Vec<Changed> = net.into_values().filter(|c| c.before != Some(c.after)).collect();
    out.sort_by(|a, b| b.at.cmp(&a.at).then(a.item_id.cmp(&b.item_id)));
    out
}

/// FBR-FR-YVOR.
pub fn running(items: &[FactoryItem]) -> Vec<Running> {
    items
        .iter()
        .filter(|i| i.status == ItemStatus::Running)
        .map(|i| Running { item_id: i.item_id.clone(), latest_run: i.latest_run.clone() })
        .collect()
}

/// FBR-FR-KPHD.
pub fn waits(inbox: &[InboxItem]) -> Waits {
    let count = |group: InboxGroup| inbox.iter().filter(|i| i.group == group).count();
    Waits {
        counts: WaitCounts {
            blocks_work: count(InboxGroup::BlocksWork),
            approvals: count(InboxGroup::Approvals),
            merges: count(InboxGroup::Merges),
        },
        first: inbox.iter().take(FIRST_WAITS).cloned().collect(),
    }
}

/// FBR-FR-UPPV: whether an item with this status needs the author, or another
/// person, before it moves.
fn does_not_move(status: ItemStatus) -> bool {
    use ItemStatus as S;
    matches!(
        status,
        S::Failed
            | S::AwaitingAuthor
            | S::AwaitingMerge
            | S::NotApproved
            | S::NoChangeRequest
            | S::Shelved
    )
}

struct Finder<'a> {
    items: HashMap<&'a str, &'a FactoryItem>,
    hierarchy: &'a Hierarchy<'a>,
}

impl<'a> Finder<'a> {
    /// FBR-FR-UPPV: the root blocker of `item`, or `None` where each thing that
    /// it waits for moves on its own.
    fn root(&self, item: &'a FactoryItem, seen: &mut HashSet<&'a str>) -> Option<RootBlocker> {
        if !seen.insert(&item.item_id) {
            return None;
        }
        if let Some(wait) = item.external_waits.first() {
            return Some(RootBlocker::External(wait.clone()));
        }
        if item.blocked_on_tracker {
            return Some(RootBlocker::TrackerStatus { item_id: item.item_id.clone() });
        }
        item.waits_on.iter().find_map(|id| self.blocker(id, seen))
    }

    /// The root blocker behind the plan item `id`. A container waits for the
    /// tasks and the defects under it.
    fn blocker(&self, id: &'a str, seen: &mut HashSet<&'a str>) -> Option<RootBlocker> {
        let under = self.hierarchy.leaves_under(id);
        let leaves: Vec<&&FactoryItem> = under
            .iter()
            .filter_map(|leaf| self.items.get(leaf))
            .filter(|i| i.kind != FactoryItemKind::Feature)
            .collect();
        let named = self.items.get(id);
        // A feature with no task of its own has a status that says why.
        let candidates = if leaves.is_empty() { named.into_iter().collect() } else { leaves };
        candidates.into_iter().find_map(|item| match item.status {
            status if does_not_move(status) => {
                Some(RootBlocker::Item { item_id: item.item_id.clone(), status })
            }
            ItemStatus::Waiting => self.root(item, seen),
            _ => None,
        })
    }
}

/// FBR-FR-UPPV: each approved task, defect, or ad-hoc item that waits for
/// something that does not move on its own, in plan order.
pub fn stuck(document: &FlowDocument, items: &[FactoryItem]) -> Vec<Stuck> {
    let hierarchy = Hierarchy::new(&document.items);
    let finder = Finder {
        items: items.iter().map(|i| (i.item_id.as_str(), i)).collect(),
        hierarchy: &hierarchy,
    };
    items
        .iter()
        .filter(|i| i.kind != FactoryItemKind::Feature && i.status == ItemStatus::Waiting)
        .filter_map(|i| {
            let root = finder.root(i, &mut HashSet::new())?;
            Some(Stuck { item_id: i.item_id.clone(), root })
        })
        .collect()
}

/// FBR-FR-PBHB, FBR-FR-YKKP: what the author can do next.
pub fn next(
    document: &FlowDocument,
    items: &[FactoryItem],
    order: &[String],
    unpublished: &[UnpublishedChangeRequest],
    focus: &[String],
    waits: &Waits,
) -> Vec<Next> {
    let hierarchy = Hierarchy::new(&document.items);
    let shown: HashSet<&str> = waits
        .first
        .iter()
        .flat_map(|i| i.item_ids.iter().chain(i.item_id.iter()))
        .map(String::as_str)
        .collect();
    let by_id: HashMap<&str, &FactoryItem> =
        items.iter().map(|i| (i.item_id.as_str(), i)).collect();
    let place = |id: &str| order.iter().position(|o| o == id);
    let in_focus = |id: &str| {
        let up = hierarchy.ancestors(id);
        focus.iter().any(|f| f == id || up.contains(&f.as_str()))
    };
    let mut found: Vec<((bool, usize, usize), Next)> = Vec::new();
    for (at, item) in items.iter().enumerate() {
        let id = item.item_id.as_str();
        let closed =
            matches!(item.status, ItemStatus::Shelved | ItemStatus::Merged | ItemStatus::Dropped);
        if closed || item.delivered_outside || shown.contains(id) {
            continue;
        }
        let under = hierarchy.leaves_under(id);
        let (reason, rank) = if item.kind == FactoryItemKind::Feature {
            let plan_items: Vec<&&FactoryItem> =
                under.iter().filter(|l| **l != id).filter_map(|l| by_id.get(l)).collect();
            let drafts = unpublished.iter().any(|u| u.feature_id == id);
            let to_approve = plan_items
                .iter()
                .any(|t| t.approval != ApprovalState::Approved && t.change_request.is_some());
            let reason = if drafts || to_approve {
                NextReason::Go
            } else if plan_items.is_empty() {
                NextReason::Plan
            } else {
                continue;
            };
            (reason, plan_items.iter().filter_map(|t| place(&t.item_id)).min())
        } else if item.status == ItemStatus::Ready
            && item.level != AutonomyLevel::NextGate
            && !item.start_accepted
        {
            (NextReason::Start, place(id))
        } else {
            continue;
        };
        let in_focus = in_focus(id);
        let key = (!in_focus, rank.unwrap_or(order.len()), at);
        found.push((key, Next { item_id: item.item_id.clone(), reason, in_focus }));
    }
    found.sort_by_key(|(key, _)| *key);
    found.into_iter().take(MAX_NEXT).map(|(_, next)| next).collect()
}

/// FBR-FR-PBDD: the focus, with no item that the plan does not hold.
pub fn focus_view(focus: &Focus, document: &FlowDocument, items: &[FactoryItem]) -> FocusView {
    let finished = |id: &str| {
        let hierarchy = Hierarchy::new(&document.items);
        let done = |id: &str| {
            items.iter().find(|i| i.item_id == id).is_some_and(|i| i.status.is_finished())
        };
        let leaves = hierarchy.leaves_under(id);
        done(id) || (!leaves.is_empty() && leaves.iter().all(|l| done(l)))
    };
    FocusView {
        text: focus.text.clone(),
        items: focus
            .item_ids
            .iter()
            .filter(|id| document.items.iter().any(|i| i.id == **id))
            .map(|id| FocusItem { item_id: id.clone(), finished: finished(id) })
            .collect(),
    }
}
