//! The texts of the plan for a drift check of the area `design` (DRF-FR-JSID), and what
//! the plan says about the work of an item (DRF-FR-GPXI). A GitHub plan and a Flow plan
//! give the same.

use std::collections::BTreeMap;

use super::model::{Gap, Level, Side};
use super::text::Normalized;
use crate::factory::orchestrator::model::ItemStatus;
use crate::factory::orchestrator::plan::PlanSource;
use crate::factory::orchestrator::snapshot::Snapshot;
use crate::flow_validation::model::{Hierarchy, Item, Kind};

/// What the plan says about the work of an item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Work {
    /// The item is closed, or each of its tasks is.
    Closed,
    /// An open task or defect.
    OpenTask,
    /// An open item that holds other work.
    Open,
    /// The author does not want it, or not now.
    SetAside,
}

/// One item of the plan.
pub struct PlanItem {
    text: Normalized,
    pub work: Work,
}

impl PlanItem {
    /// DRF-FR-ZHQV: on the terms of a quote of a file.
    pub fn holds(&self, quote: &str) -> bool {
        self.text.holds(quote)
    }
}

/// The items of the plan, by their ids.
#[derive(Default)]
pub struct PlanItems(BTreeMap<String, PlanItem>);

impl PlanItems {
    /// `None` where the project has no plan.
    pub fn of(snapshot: &Snapshot) -> Option<Self> {
        if snapshot.plan.source == PlanSource::None {
            return None;
        }
        let items = &snapshot.plan.document.items;
        let hierarchy = Hierarchy::new(items);
        // A task that is not in the plan yet is open work of its feature.
        let unpublished = snapshot.unpublished();
        let has_more = |id: &str| unpublished.iter().any(|task| task.feature_id == id);
        let one = |item: &Item| {
            let text = format!("{}\n\n{}", item.name, item.description.as_deref().unwrap_or(""));
            let work = work_of(snapshot, &hierarchy, item, has_more(&item.id));
            (item.id.clone(), PlanItem { text: Normalized::of(&text), work })
        };
        let asked = items.iter().filter(|item| item.kind != Kind::Milestone);
        Some(Self(asked.map(one).collect()))
    }

    /// The item that an agent names: by its id, or by the number of its issue, as
    /// `read_plan_issue` gives it.
    pub fn find(&self, given: &str) -> Option<(&str, &PlanItem)> {
        let given = given.trim();
        let number = given.trim_start_matches('#').parse().ok();
        let by_number = || self.0.get_key_value(&crate::delivery::github::plan::issue_id(number?));
        let found = self.0.get_key_value(given).or_else(by_number);
        found.map(|(id, item)| (id.as_str(), item))
    }

    /// DRF-FR-GPXI: the gap of missing work whose sides are `sides`. A side that quotes an
    /// open task says that this task holds the promise.
    pub fn gap_of(&self, sides: &[Side]) -> Option<Gap> {
        let features = sides.iter().filter(|side| side.level == Level::Feature && side.speaks());
        let named: Vec<Work> = features
            .filter_map(|side| Some(self.0.get(side.reference.as_deref()?)?.work))
            .collect();
        let has = |work| named.contains(&work);
        if has(Work::Closed) {
            Some(Gap::Closed)
        } else if has(Work::Open) && !has(Work::OpenTask) {
            Some(Gap::NoTask)
        } else {
            None
        }
    }
}

fn work_of(snapshot: &Snapshot, hierarchy: &Hierarchy<'_>, item: &Item, has_more: bool) -> Work {
    let status = |id: &str| snapshot.view.status(id);
    let is_task = matches!(item.kind, Kind::Task | Kind::Defect);
    if snapshot.plan.not_planned.contains(&item.id) {
        return Work::SetAside;
    }
    match status(&item.id) {
        Some(ItemStatus::Merged) => return Work::Closed,
        Some(ItemStatus::Dropped | ItemStatus::Shelved) => return Work::SetAside,
        _ if is_task => return Work::OpenTask,
        _ => {}
    }
    // An item that the author never approved in the Factory has no status that says it.
    let leaves = hierarchy.leaves_under(&item.id);
    let finished = |id: &&str| status(id).is_some_and(ItemStatus::is_finished);
    let merged = |id: &&str| status(id) == Some(ItemStatus::Merged);
    let closed = !has_more && leaves.iter().any(merged) && leaves.iter().all(finished);
    if closed {
        Work::Closed
    } else {
        Work::Open
    }
}
