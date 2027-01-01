//! FOR-FR-UBZD, FOR-FR-URID: what a Go covers. The tasks that the Go would
//! create stand in a copy of the plan, each item of the scope counts as
//! approved there, and the status function of `status` then says what starts,
//! what waits, and what is left out. So a preview and the orchestrator never
//! disagree. It writes nothing.

use std::collections::{HashMap, HashSet};

use tauri::{AppHandle, Runtime};

use crate::flow_delivery::{ItemDeliveryState, ItemState, TaskRef};
use crate::flow_overlap::Overlap;
use crate::flow_validation::model::{Edge, EdgeType, Hierarchy, Item, Kind};
use crate::map_plan::{ModifyTaskFields, NewTaskFields, OrderRef, ParentRef, RowFields, RowState};

use crate::factory::FactoryError;
use crate::project_settings::factory_settings::{AutonomyLevel, ItemAutonomy};

use super::super::fingerprint::{sha_of_task, task_text_hash};
use super::super::model::{ApprovalState, FactoryItem, ItemStatus, TaskOrder};
use super::super::ops_create_tasks::ordered;
use super::super::plan::Plan;
use super::super::snapshot::{view_of, Snapshot};
use super::super::store::{Approval, UnpublishedTask};
use super::model::{
    Creates, GoScope, LeftOut, LeftOutReason, PackageKind, Seen, WaitKind, WaitOn, Waits,
};
use super::package::{self, Package};

/// What a Go covers now.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cover {
    /// FOR-FR-WKUE: what waits for work that has no task and is not in the scope.
    pub waits_outside: HashSet<String>,
    pub seen: Vec<Seen>,
    pub approves: Vec<String>,
    pub creates: Vec<Creates>,
    pub starts_now: Vec<String>,
    pub waits: Vec<Waits>,
    pub left_out: Vec<LeftOut>,
    pub overlaps: Vec<Overlap>,
}

/// One feature, task, defect, or task that is not in the plan, of the scope.
struct Unit {
    /// The id that the author's surface knows: an item id, a task id, or a
    /// row key.
    id: String,
    /// The id in the copy of the plan.
    at: String,
    fingerprint: String,
    /// The feature that holds it, as its id in the copy of the plan.
    feature: Option<String>,
    /// Set for a task that is not in the plan.
    creates: Option<Creates>,
}

/// The id of a row of a package in the copy of the plan. A plan item can have
/// the key of a row as its id.
fn at_row(key: &str) -> String {
    format!("row:{key}")
}

/// The first part of the id of an edge that a Go adds to the copy of the plan.
const GO_EDGE: &str = "go:";

/// The copy of the plan, while it grows.
struct Work<'a> {
    snapshot: &'a Snapshot,
    plan: Plan,
    fingerprints: HashMap<String, String>,
    features: Vec<Unit>,
    units: Vec<Unit>,
    /// The items that take the level of the Go, in the copy of the plan.
    targets: Vec<String>,
    /// The rows outside the scope that an order names and that are not in the
    /// plan yet: the row key and the name, by the id in the copy of the plan.
    outside: HashMap<String, (String, String)>,
}

/// FOR-FR-LPUN: the fingerprint of a task that is not in the plan. It is the one
/// that its task gets (FOR-FR-PGML), from the name and the text of the task.
pub fn text_fingerprint(snapshot: &Snapshot, task_id: &str) -> Option<(String, String)> {
    let name = crate::tasks::task_record(&snapshot.root, task_id).ok()?.name;
    let task_text = crate::factory::hld::TaskText::Task { task_id: task_id.to_string() };
    let hash = task_text_hash(&snapshot.root, &task_text);
    let fingerprint = sha_of_task(&name, &hash);
    Some((name, fingerprint))
}

impl<'a> Work<'a> {
    fn new(snapshot: &'a Snapshot) -> Self {
        Work {
            snapshot,
            plan: snapshot.plan.clone(),
            fingerprints: snapshot.fingerprints.clone(),
            features: Vec::new(),
            units: Vec::new(),
            targets: Vec::new(),
            outside: HashMap::new(),
        }
    }

    fn fingerprint(&self, id: &str) -> String {
        self.snapshot.fingerprints.get(id).cloned().unwrap_or_default()
    }

    /// The feature of the plan that holds the item, or `None`.
    fn feature_of(&self, id: &str) -> Option<String> {
        let hierarchy = Hierarchy::new(&self.snapshot.plan.document.items);
        let found =
            hierarchy.ancestors(id).into_iter().find(|a| hierarchy.kind(a) == Some(Kind::Feature));
        found.map(str::to_string)
    }

    fn add_feature(&mut self, id: &str) {
        if self.features.iter().any(|f| f.at == id) {
            return;
        }
        self.features.push(Unit {
            id: id.to_string(),
            at: id.to_string(),
            fingerprint: self.fingerprint(id),
            feature: None,
            creates: None,
        });
    }

    /// A task or a defect of the plan, with the feature that holds it: the
    /// orchestrator starts no item of a feature that is not approved.
    fn add_leaf(&mut self, id: &str) {
        if self.units.iter().any(|u| u.at == id) {
            return;
        }
        let feature = self.feature_of(id);
        if let Some(feature) = &feature {
            self.add_feature(feature);
        }
        self.units.push(Unit {
            id: id.to_string(),
            at: id.to_string(),
            fingerprint: self.fingerprint(id),
            feature,
            creates: None,
        });
    }

    /// The new task `at` under `feature` in the copy of the plan.
    fn put_task(&mut self, at: &str, name: &str, feature: &str) {
        self.plan.document.items.push(new_item(at, Kind::Task, name, Some(feature)));
        self.plan.states.push(state_of(at, name));
        self.fingerprints.insert(at.to_string(), String::new());
    }

    fn put_edges(&mut self, at: &str, after: &[String]) {
        for from in after {
            self.plan.document.edges.push(Edge {
                id: format!("{GO_EDGE}{from}:{at}"),
                from: from.clone(),
                to: at.to_string(),
                edge_type: EdgeType::Blocks,
            });
        }
    }

    /// The tasks of `feature_id` with no task, in their order. A task
    /// that an unfinished creation made already stands in the plan.
    fn add_unpublished(
        &mut self,
        feature_id: &str,
        order: &[TaskOrder],
    ) -> Result<(), FactoryError> {
        let set: Vec<UnpublishedTask> = self
            .snapshot
            .unpublished()
            .into_iter()
            .filter(|u| u.feature_id == feature_id)
            .collect();
        let of_set: Vec<TaskOrder> =
            order.iter().filter(|o| set.iter().any(|u| u.task_id == o.task_id)).cloned().collect();
        let set = ordered(set, &of_set, self.snapshot)?;
        let at_of: HashMap<String, String> = set
            .iter()
            .map(|u| {
                let made = u.item_id.clone().filter(|id| self.snapshot.plan.item(id).is_some());
                (u.task_id.clone(), made.unwrap_or_else(|| u.task_id.clone()))
            })
            .collect();
        // The task whose addition did not end is this task, and not one more unit.
        self.units.retain(|u| !at_of.values().any(|at| *at == u.at));
        for change in &set {
            let Some((name, fingerprint)) = text_fingerprint(self.snapshot, &change.task_id) else {
                continue;
            };
            let at = at_of[&change.task_id].clone();
            if at == change.task_id {
                self.put_task(&at, &name, feature_id);
            }
            let after: Vec<String> =
                change.after.iter().map(|id| at_of.get(id).unwrap_or(id).clone()).collect();
            self.put_edges(&at, &after);
            self.units.push(Unit {
                id: change.task_id.clone(),
                at,
                fingerprint,
                feature: Some(feature_id.to_string()),
                creates: Some(Creates {
                    id: change.task_id.clone(),
                    task_id: Some(change.task_id.clone()),
                    name,
                    feature_id: feature_id.to_string(),
                    after: change.after.clone(),
                }),
            });
        }
        Ok(())
    }

    fn add_whole_feature(&mut self, id: &str, order: &[TaskOrder]) -> Result<(), FactoryError> {
        self.add_feature(id);
        for leaf in leaves_under(&self.snapshot.plan, id) {
            self.add_leaf(&leaf);
        }
        self.add_unpublished(id, order)
    }

    /// Each feature, task, and defect under a milestone.
    fn add_milestone(&mut self, id: &str, order: &[TaskOrder]) -> Result<(), FactoryError> {
        let hierarchy = Hierarchy::new(&self.snapshot.plan.document.items);
        let under: Vec<(String, Kind)> = self
            .snapshot
            .plan
            .document
            .items
            .iter()
            .filter(|i| hierarchy.ancestors(&i.id).contains(&id))
            .map(|i| (i.id.clone(), i.kind))
            .collect();
        for (id, kind) in under {
            match kind {
                Kind::Feature => self.add_whole_feature(&id, order)?,
                Kind::Task | Kind::Defect => self.add_leaf(&id),
                Kind::Milestone | Kind::Epic => {}
            }
        }
        Ok(())
    }

    /// MPR-FR-SDHR: the rows of a package. A row that is accepted already
    /// stands for the item or the task that it made.
    fn add_package(&mut self, package: &Package, order: &[TaskOrder]) {
        let feature_row = package.head();
        // FOR-FR-FQXE: a ticket of the plan is the item of the package from the
        // start, so no second item stands for it.
        let made = crate::map_plan::made_item(&package.proposal, &feature_row.key)
            .or_else(|| package.ticket_item())
            .filter(|id| self.snapshot.plan.item(id).is_some());
        let feature_at = made.clone().unwrap_or_else(|| at_row(&feature_row.key));
        self.targets = vec![feature_at.clone()];
        let kind = match package.makes {
            PackageKind::Feature => Kind::Feature,
            PackageKind::Defect => Kind::Defect,
            PackageKind::Task => Kind::Task,
        };
        let mut holder = None;
        if made.is_none() {
            if let RowFields::CreateIssue(f) = &feature_row.fields {
                let parent = match (&f.parent, &f.milestone) {
                    (Some(ParentRef::Issue(number)), _) => Some(number.item_id()),
                    (_, Some(milestone)) => Some(milestone.number.milestone_item_id()),
                    _ => None,
                }
                .filter(|id| self.snapshot.plan.item(id).is_some());
                holder.clone_from(&parent);
                let item = new_item(&feature_at, kind, &f.title, parent.as_deref());
                self.plan.document.items.push(item);
                self.plan.states.push(state_of(&feature_at, &f.title));
                self.fingerprints.insert(feature_at.clone(), String::new());
            }
        }
        if package.makes.is_single() {
            self.add_defect(package, made, &feature_at, holder);
            return;
        }
        self.features.push(Unit {
            id: feature_row.key.clone(),
            at: feature_at.clone(),
            // FOR-FR-FQXE: the changes of a ticket that waits are part of it.
            fingerprint: match &made {
                Some(id) if feature_row.state == RowState::Accepted => self.fingerprint(id),
                _ => package.head_fingerprint(),
            },
            feature: None,
            creates: None,
        });
        let unpublished = self.snapshot.unpublished();
        // The place of each task row in the copy of the plan.
        let mut at_of: HashMap<String, String> = HashMap::new();
        for row in package.changes() {
            let task = package::made_task(row);
            let plan_item = task.as_ref().and_then(|d| {
                let waiting = unpublished.iter().find(|u| u.task_id == *d);
                waiting.and_then(|u| u.item_id.clone()).or_else(|| self.snapshot.plan_item_of(d))
            });
            let plan_item = plan_item.filter(|id| self.snapshot.plan.item(id).is_some());
            at_of.insert(row.key.clone(), plan_item.unwrap_or_else(|| at_row(&row.key)));
        }
        for row in package.changes() {
            let RowFields::NewTask(fields) = &row.fields else { continue };
            let at = at_of[&row.key].clone();
            let task = package::made_task(row).filter(|_| row.state == RowState::Accepted);
            let known = task.as_ref().and_then(|d| text_fingerprint(self.snapshot, d));
            let created = self.snapshot.plan.item(&at).is_some();
            let (name, fingerprint) =
                known.unwrap_or_else(|| (fields.name.clone(), package::row_fingerprint(row)));
            let fingerprint = if created { self.fingerprint(&at) } else { fingerprint };
            if !created {
                self.put_task(&at, &name, &feature_at);
            }
            let own = fields.after.iter().map(|r| match r {
                OrderRef::Row { row } => row.clone(),
                OrderRef::Task { task, .. } => task.clone(),
                OrderRef::Item { item, .. } => item.clone(),
            });
            let given = order.iter().find(|o| o.task_id == row.key).map(|o| o.after.clone());
            let after = given.unwrap_or_else(|| own.collect());
            let after: Vec<String> = after
                .iter()
                .filter_map(|id| match at_of.contains_key(id) {
                    true => Some(id.clone()),
                    false => self.of_other_package(package, id),
                })
                .collect();
            let edges: Vec<String> = after
                .iter()
                .map(|id| match (at_of.get(id), self.outside.get(&at_row(id))) {
                    (Some(at), _) => at.clone(),
                    (None, Some(_)) => at_row(id),
                    (None, None) => id.clone(),
                })
                .collect();
            self.put_edges(&at, &edges);
            self.units.push(Unit {
                id: row.key.clone(),
                at,
                fingerprint,
                feature: Some(feature_at.clone()),
                creates: (!created).then(|| Creates {
                    id: row.key.clone(),
                    task_id: task,
                    name,
                    feature_id: feature_row.key.clone(),
                    after,
                }),
            });
        }
    }

    /// FOR-FR-DITV: the one line of a package of a defect: the defect at `at` in
    /// the copy of the plan, with its task. `holder` is the item above
    /// a defect that is not made yet.
    fn add_defect(
        &mut self,
        package: &Package,
        made: Option<String>,
        at: &str,
        holder: Option<String>,
    ) {
        let waits = package.changes().any(|row| row.state != RowState::Accepted);
        let fingerprint = match &made {
            Some(id) if !waits => self.fingerprint(id),
            _ => package.head_fingerprint(),
        };
        // The defect is there and its task is not, so the copy of the
        // plan gives it one.
        if waits && made.is_some() {
            self.plan.states.retain(|s| s.item_id != at);
            self.plan.states.push(state_of(at, package.head().title()));
        }
        // Nothing of a feature that is not approved starts, so the Go names it.
        let feature = match (&made, holder) {
            (Some(id), _) => self.feature_of(id),
            (None, Some(above)) => match self.snapshot.plan.item(&above).map(|i| i.kind) {
                Some(Kind::Feature) => Some(above),
                _ => self.feature_of(&above),
            },
            (None, None) => None,
        };
        if let Some(feature) = &feature {
            self.add_feature(feature);
        }
        self.units.push(Unit {
            id: package.head_row.clone(),
            at: at.to_string(),
            fingerprint,
            feature,
            creates: None,
        });
    }

    /// FOR-FR-VGKX, FOR-FR-WKUE: what `id` of an order names outside the package:
    /// a row of the same proposal, a task, or a plan item. `None` where it
    /// gives no order.
    fn of_other_package(&mut self, package: &Package, id: &str) -> Option<String> {
        let task = match package.row(id) {
            None => id.to_string(),
            Some(row) => match (&row.state, &row.fields) {
                (RowState::Rejected, _) => return None,
                (RowState::Accepted, _) => package::made_task(row)?,
                (
                    _,
                    RowFields::NewTask(NewTaskFields { name, .. })
                    | RowFields::ModifyTask(ModifyTaskFields { name, .. }),
                ) => {
                    self.outside.insert(at_row(id), (id.to_string(), name.clone()));
                    return Some(id.to_string());
                }
                _ => return None,
            },
        };
        self.snapshot.resolved(&[task], &HashSet::new()).pop()
    }

    /// FOR-FR-URID: work outside the scope that is not in the plan yet stands in the copy
    /// of the plan, so that what waits for it does not look ready. The answer
    /// names each unit that waits so.
    fn put_outside(&mut self) -> HashSet<String> {
        let there: HashSet<String> =
            self.plan.document.items.iter().map(|i| i.id.clone()).collect();
        // An edge of the plan to a missing item holds nothing back, so only the
        // edges that the Go adds count.
        let edges = self.plan.document.edges.iter().filter(|e| e.id.starts_with(GO_EDGE));
        let open = edges.filter(|e| !there.contains(&e.from));
        let (froms, waiting): (HashSet<String>, HashSet<String>) =
            open.map(|e| (e.from.clone(), e.to.clone())).unzip();
        for at in froms {
            let name = self.outside.get(&at).map(|(_, name)| name.clone());
            let name = name.or_else(|| Some(text_fingerprint(self.snapshot, &at)?.0));
            let name = name.unwrap_or_else(|| at.clone());
            self.plan.document.items.push(new_item(&at, Kind::Task, &name, None));
            self.plan.states.push(state_of(&at, &name));
        }
        let of = |u: &&Unit| waiting.contains(&u.at);
        self.units.iter().filter(of).map(|u| u.id.clone()).collect()
    }

    /// The real approval of a unit. What is not in the plan yet has none.
    fn approved(&self, unit: &Unit) -> bool {
        self.snapshot.view.item(&unit.at).is_some_and(|i| i.approval == ApprovalState::Approved)
    }

    fn answer(mut self) -> Cover {
        let waits_outside = self.put_outside();
        let mut store = self.snapshot.store.clone();
        let mut fingerprints = self.fingerprints.clone();
        for unit in self.features.iter().chain(&self.units) {
            store.approvals.retain(|a| a.item_id != unit.at);
            fingerprints.entry(unit.at.clone()).or_default();
            store.approvals.push(Approval {
                item_id: unit.at.clone(),
                fingerprint: fingerprints[&unit.at].clone(),
                hld_hashes: Default::default(),
                at: String::new(),
            });
        }
        // FOR-FR-FVUV: the levels as the Go leaves them.
        let mut settings = self.snapshot.settings.clone();
        settings.item_autonomy.retain(|l| !self.targets.contains(&l.item_id));
        let next =
            |id: &String| ItemAutonomy { item_id: id.clone(), level: AutonomyLevel::NextGate };
        settings.item_autonomy.extend(self.targets.iter().map(next));
        let view = view_of(
            &self.snapshot.root,
            &self.plan,
            &store,
            &settings,
            &self.snapshot.runs,
            &fingerprints,
            &self.snapshot.gated,
        );
        let mut out = Cover { waits_outside, ..Cover::default() };
        // The surface id of each unit, by its id in the copy of the plan.
        let ids: HashMap<&str, &str> = self
            .features
            .iter()
            .chain(&self.units)
            .map(|u| (u.at.as_str(), u.id.as_str()))
            .chain(self.outside.iter().map(|(at, (id, _))| (at.as_str(), id.as_str())))
            .collect();
        let name_of = |id: &str| self.plan.item(id).map_or(id, |i| i.name.as_str()).to_string();
        let mut closed: HashSet<&str> = HashSet::new();
        for feature in &self.features {
            let Some(item) = view.item(&feature.at) else { continue };
            let has_work =
                self.units.iter().any(|u| u.feature.as_deref() == Some(feature.at.as_str()));
            let reason =
                left_out(item).or_else(|| (!has_work).then_some(LeftOutReason::NoTaskText));
            if let Some(reason) = reason {
                closed.insert(feature.at.as_str());
                out.left_out.push(LeftOut { id: feature.id.clone(), reason });
            }
        }
        let mut working: HashSet<&str> = HashSet::new();
        let mut covered: Vec<&Unit> = Vec::new();
        for unit in &self.units {
            // The line of the feature says why its work is left out.
            if unit.feature.as_deref().is_some_and(|f| closed.contains(f)) {
                continue;
            }
            let Some(item) = view.item(&unit.at) else { continue };
            if let Some(reason) = left_out(item) {
                out.left_out.push(LeftOut { id: unit.id.clone(), reason });
                continue;
            }
            match item.status {
                // FOR-FR-URID: a level of its own is nearer than the one of the Go.
                ItemStatus::Ready
                    if item.level != AutonomyLevel::NextGate
                        && self.snapshot.store.adhoc_item(&unit.at).is_none() =>
                {
                    out.waits.push(Waits { id: unit.id.clone(), on: vec![author_wait(item)] });
                }
                ItemStatus::Ready => out.starts_now.push(unit.id.clone()),
                ItemStatus::Waiting | ItemStatus::Held => {
                    let finished =
                        |id: &String| view.status(id).is_some_and(ItemStatus::is_finished);
                    let mut on: Vec<WaitOn> = item
                        .waits_on
                        .iter()
                        .chain(&item.held_for)
                        .filter(|id| !finished(id))
                        .map(|id| WaitOn {
                            kind: WaitKind::Item,
                            id: Some(ids.get(id.as_str()).unwrap_or(&id.as_str()).to_string()),
                            label: name_of(id),
                        })
                        .collect();
                    on.extend(item.external_waits.iter().map(|w| WaitOn {
                        kind: WaitKind::External,
                        id: None,
                        label: w.title.clone(),
                    }));
                    if item.blocked_on_tracker {
                        on.push(WaitOn {
                            kind: WaitKind::External,
                            id: None,
                            label: "the Blocked status on GitHub".into(),
                        });
                    }
                    // Nor does it start on its own after these waits.
                    if item.level != AutonomyLevel::NextGate {
                        on.push(author_wait(item));
                    }
                    out.waits.push(Waits { id: unit.id.clone(), on });
                }
                // A run holds it already, so the Go changes nothing of it.
                _ => continue,
            }
            covered.push(unit);
            working.extend(unit.feature.as_deref());
        }
        let features = self.features.iter().filter(|f| working.contains(f.at.as_str()));
        for unit in features.chain(covered.iter().copied()) {
            out.seen.push(Seen { id: unit.id.clone(), fingerprint: unit.fingerprint.clone() });
            if !self.approved(unit) {
                out.approves.push(unit.id.clone());
            }
            out.creates.extend(unit.creates.clone());
        }
        let in_scope: HashSet<&str> = covered.iter().map(|u| u.at.as_str()).collect();
        out.overlaps = crate::flow_overlap::overlaps(&self.plan.document)
            .into_iter()
            .filter(|o| o.items.iter().all(|id| in_scope.contains(id.as_str())))
            .map(|mut o| {
                for id in &mut o.items {
                    *id = ids[id.as_str()].to_string();
                }
                o
            })
            .collect();
        out
    }
}

/// FOR-FR-URID: the wait for the author, where a nearer level holds.
fn author_wait(item: &FactoryItem) -> WaitOn {
    WaitOn { kind: WaitKind::Author, id: None, label: item.level.as_str().to_string() }
}

/// FOR-FR-URID: why the Go leaves the item out, or `None`.
fn left_out(item: &FactoryItem) -> Option<LeftOutReason> {
    match item.status {
        _ if item.delivered_outside => Some(LeftOutReason::DeliveredOutside),
        ItemStatus::Merged | ItemStatus::Dropped => Some(LeftOutReason::Finished),
        ItemStatus::Shelved => Some(LeftOutReason::Shelved),
        ItemStatus::NoTaskText => Some(LeftOutReason::NoTaskText),
        _ => None,
    }
}

fn new_item(id: &str, kind: Kind, name: &str, parent: Option<&str>) -> Item {
    Item {
        id: id.to_string(),
        kind,
        name: name.to_string(),
        description: None,
        artifact_ids: None,
        parent_id: parent.map(str::to_string),
        task_id: None,
        footprint: None,
        due: None,
        release: None,
        priority: None,
        hld: None,
    }
}

/// The delivery state of an item that the Go makes: not started, with a task
/// text.
fn state_of(id: &str, name: &str) -> ItemDeliveryState {
    ItemDeliveryState {
        item_id: id.to_string(),
        state: ItemState::NotStarted,
        task: Some(TaskRef {
            id: id.to_string(),
            name: name.to_string(),
            status: crate::tasks::TaskStatus::Active,
        }),
        task_missing: false,
        run: None,
        blocked: false,
        blocked_by: Vec::new(),
        leaf_counts: None,
        release: None,
        priority: Default::default(),
        hld: Vec::new(),
        hld_inherited: false,
        issue: None,
    }
}

fn leaves_under(plan: &Plan, id: &str) -> Vec<String> {
    let hierarchy = Hierarchy::new(&plan.document.items);
    hierarchy
        .leaves_under(id)
        .into_iter()
        .filter(|l| plan.item(l).is_some_and(|i| matches!(i.kind, Kind::Task | Kind::Defect)))
        .map(str::to_string)
        .collect()
}

/// The milestones of a release, and the defects that name it themselves.
pub fn of_release(plan: &Plan, name: &str, kind: Kind) -> Vec<String> {
    let items = plan.document.items.iter();
    items
        .filter(|i| i.kind == kind && i.release.as_deref() == Some(name))
        .map(|i| i.id.clone())
        .collect()
}

fn require_kind(plan: &Plan, id: &str, wanted: &[Kind]) -> Result<(), FactoryError> {
    let kind = plan.item(id).map(|i| i.kind);
    if kind.is_some_and(|k| wanted.contains(&k)) {
        Ok(())
    } else {
        Err(FactoryError::unknown_item())
    }
}

/// FOR-FR-UBZD: what a Go on `scope` covers now, with the order that the author
/// set for the tasks that are not in the plan.
pub fn cover<R: Runtime>(
    app: &AppHandle<R>,
    snapshot: &Snapshot,
    scope: &GoScope,
    order: &[TaskOrder],
) -> Result<Cover, FactoryError> {
    let plan = &snapshot.plan;
    let mut work = Work::new(snapshot);
    work.targets = super::preview::level_targets(snapshot, scope, None);
    match scope {
        GoScope::Package { discussion_id, proposal_id, row_key, edits } => {
            let settings = crate::delivery::source::load_settings(&snapshot.root)
                .map_err(FactoryError::from_delivery)?;
            let proposal = package::proposal_of(app, discussion_id, proposal_id)?;
            let package = package::package_of(proposal, row_key, edits, &settings)?;
            work.add_package(&package, order);
        }
        GoScope::Feature { item_id } => {
            require_kind(plan, item_id, &[Kind::Feature])?;
            work.add_whole_feature(item_id, order)?;
        }
        GoScope::Milestone { item_id } => {
            require_kind(plan, item_id, &[Kind::Milestone])?;
            work.add_milestone(item_id, order)?;
        }
        GoScope::Release { name } => {
            for id in of_release(plan, name, Kind::Milestone) {
                work.add_milestone(&id, order)?;
            }
            for id in of_release(plan, name, Kind::Defect) {
                work.add_leaf(&id);
            }
        }
        GoScope::Items { item_ids } => {
            for id in item_ids {
                // DIB-FR-UJNE: an ad-hoc item has no plan item.
                if snapshot.store.adhoc_item(id).is_none() {
                    require_kind(plan, id, &[Kind::Task, Kind::Defect])?;
                }
                work.add_leaf(id);
            }
        }
    }
    Ok(work.answer())
}
