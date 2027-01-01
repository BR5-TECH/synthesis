//! FOR-FR-BUXI: the status of each item, computed by a pure function of the
//! plan, the delivery states, the Factory state, the run states, the autonomy
//! levels, the pause, and the cost gate. It reads no file and contacts no
//! network, so the same inputs always give the same statuses.

use std::collections::{HashMap, HashSet};

use crate::factory::hld::TaskText;
use crate::factory::merge_rule::model::MergeState;
use crate::flow_delivery::{ItemDeliveryState, ItemState};
use crate::flow_validation::model::{FlowDocument, Hierarchy, Item, Kind};
use crate::graduation::GraduationRunState;
use crate::project_settings::factory_settings::{
    AutonomyLevel, FeatureMergeRule, ItemAutonomy, MergeRule, ShelfEntry, ShelfTarget,
};

use super::model::{
    ApprovalState, ExternalWait, FactoryItem, FactoryItemKind, HeldBy, ItemStatus, LatestRun,
    ProofMark, RunPhase,
};
use super::plan::OutsideWaits;
use super::store::{AdhocRecord, StateFile};
use super::waits::{queue_order_with, waits_on};

/// What the status function reads of one run (`GRD-graduation.md`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RunFact {
    pub state: GraduationRunState,
    /// GRL-FR-XBUE: the run rests on a spent pass budget.
    pub budget_spent: bool,
    pub updated_at: String,
    /// GRD-FR-ZAMI: the discarded run this one was restarted from.
    pub restarted_from: Option<String>,
    /// GRD-FR-VKEN: a send-back run.
    pub sent_back: bool,
    /// GRD-FR-PZAK: the stream the run runs in.
    pub stream_id: String,
    /// GRD-FR-MRNQ: a merge run.
    pub is_merge: bool,
    /// RPR-FR-AWLL: the pull request this run ended in, as last read.
    pub pull_request: Option<crate::graduation::RunPullRequest>,
    /// GXD-FR-HGSU: the agent that asked, where the run asks a question.
    pub asked_by: Option<String>,
    /// GXD-FR-HGSU: when the question was raised.
    pub asked_at: Option<String>,
    /// DIB-FR-OVFP: the verdict of the last review, `ready` or `revise`.
    pub review_verdict: Option<String>,
    /// DIB-FR-OVFP: how many review verdicts the run recorded.
    pub review_count: u32,
    /// DIB-FR-OVFP / POD-FR-IRCO: whether the proof of delivery is saved.
    pub proof_saved: bool,
    /// FOR-FR-YIZH: the pass the run stands at, counted from one.
    pub pass: u32,
    /// FOR-FR-YIZH: the phase the run is in.
    pub phase: RunPhase,
    /// FOR-FR-YIZH: the proof state, `None` while there is no page and no
    /// missing page.
    pub proof: Option<ProofMark>,
    /// FMR-FR-FWGM: what keeps its pull request from a merge.
    pub merge: crate::factory::merge_rule::model::MergeFinding,
}

/// The inputs of the status function.
pub struct StatusInputs<'a> {
    pub document: &'a FlowDocument,
    pub states: &'a [ItemDeliveryState],
    pub store: &'a StateFile,
    /// FOR-FR-OBVS: the tasks of the unpublished tasks that exist
    /// and are `active`.
    pub active_tasks: &'a HashSet<String>,
    /// The run states, by run id.
    pub runs: &'a HashMap<String, RunFact>,
    /// FOR-FR-MKHV, FOR-FR-PGML: the current scope fingerprint of each
    /// feature, task, and defect.
    pub fingerprints: &'a HashMap<String, String>,
    pub project_level: AutonomyLevel,
    pub item_levels: &'a [ItemAutonomy],
    /// FOR-FR-QJMR.
    pub paused: bool,
    /// SPL-FR-VSIM: the items whose milestone or release limit is reached.
    pub gated: &'a HashSet<String>,
    /// FOR-FR-DQWM: the ids of the items whose issue is closed or whose Project
    /// `Status` is `Done`.
    pub done_on_tracker: &'a HashSet<String>,
    /// FOR-FR-PQUQ.
    pub outside_waits: &'a OutsideWaits,
    /// FOR-FR-YVJQ.
    pub shelf: &'a [ShelfEntry],
    /// FMR-FR-LXII.
    pub project_merge_rule: MergeRule,
    pub merge_rules: &'a [FeatureMergeRule],
}

/// The answer of the status function.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StatusView {
    /// Each feature, task, and defect, in plan document order.
    pub items: Vec<FactoryItem>,
    /// FOR-FR-TXHL: the task and defect ids in queue order.
    pub order: Vec<String>,
    /// FOR-FR-KOML, FOR-FR-FJZW: the `ready` items at the level `next_gate`, and
    /// the accepted starts, in queue order. The orchestrator starts them while a
    /// slot is free. An item that waits after a discard is in it only as an
    /// accepted start (FOR-FR-GCCA). Empty while paused.
    pub auto_start: Vec<String>,
    /// FOR-FR-RGWB: the items whose hold of the author ended, in queue order.
    pub holds_ended: Vec<String>,
    /// The items whose hold still waits for an item that is not finished.
    pub holds_standing: HashSet<String>,
}

impl StatusView {
    pub fn item(&self, id: &str) -> Option<&FactoryItem> {
        self.items.iter().find(|i| i.item_id == id)
    }

    pub fn status(&self, id: &str) -> Option<ItemStatus> {
        self.item(id).map(|i| i.status)
    }
}

/// FOR-FR-VZGN: the text of a task or a defect. The OpenSpec change
/// that the Factory state links takes the place of the plan's task link.
pub fn task_text_of(
    item: &Item,
    state: Option<&ItemDeliveryState>,
    store: &StateFile,
) -> Option<TaskText> {
    if !matches!(item.kind, Kind::Task | Kind::Defect) {
        return None;
    }
    if let Some(change) = store.change_link(&item.id) {
        return Some(TaskText::Openspec { change: change.to_string() });
    }
    let state = state?;
    if state.task_missing {
        return None;
    }
    state.task.as_ref().map(|d| TaskText::Task { task_id: d.id.clone() })
}

/// FOR-FR-PASU: whether an unpublished task of the feature is not in
/// the plan yet. A record that a plan item links already is none (FOR-FR-OBVS).
fn waits_for_a_task(inputs: &StatusInputs<'_>, linked: &HashSet<String>, feature: &str) -> bool {
    inputs.store.unpublished.iter().any(|change| {
        change.feature_id == feature
            && change.item_id.is_none()
            && inputs.active_tasks.contains(&change.task_id)
            && !linked.contains(&change.task_id)
    })
}

/// FOR-FR-LPTX: the approval state of an item.
pub fn approval_state(
    store: &StateFile,
    item_id: &str,
    fingerprint: Option<&str>,
) -> ApprovalState {
    match store.approval(item_id) {
        None => ApprovalState::Proposed,
        Some(a) if Some(a.fingerprint.as_str()) == fingerprint => ApprovalState::Approved,
        Some(_) => ApprovalState::ScopeChanged,
    }
}

fn factory_kind(kind: Kind) -> Option<FactoryItemKind> {
    match kind {
        Kind::Feature => Some(FactoryItemKind::Feature),
        Kind::Task => Some(FactoryItemKind::Task),
        Kind::Defect => Some(FactoryItemKind::Defect),
        Kind::Milestone | Kind::Epic => None,
    }
}

/// The item and its containers, the nearest one first.
fn with_ancestors<'a>(hierarchy: &Hierarchy<'a>, item_id: &'a str) -> Vec<&'a str> {
    let mut line = vec![item_id];
    line.extend(hierarchy.ancestors(item_id));
    line
}

/// FOR-FR-RUMU: whether the item, or a container of it, is on the shelf.
pub fn is_shelved(hierarchy: &Hierarchy<'_>, item_id: &str, shelf: &[ShelfEntry]) -> bool {
    let on = |id: &str| {
        shelf.iter().any(|e| matches!(&e.target, ShelfTarget::Item { item_id } if item_id == id))
    };
    on(item_id) || hierarchy.ancestors(item_id).into_iter().any(on)
}

/// FOR-FR-PQUQ: what holds the item from outside the plan, on the item or on a
/// container of it. Each blocker is listed one time.
fn outside_waits_of(
    hierarchy: &Hierarchy<'_>,
    item_id: &str,
    waits: &OutsideWaits,
) -> (Vec<ExternalWait>, bool) {
    let mut found: Vec<ExternalWait> = Vec::new();
    let line = with_ancestors(hierarchy, item_id);
    for wait in line.iter().filter_map(|id| waits.blockers.get(*id)).flatten() {
        if !found.contains(wait) {
            found.push(wait.clone());
        }
    }
    (found, line.iter().any(|id| waits.blocked_status.contains(*id)))
}

/// FOR-FR-SPOQ: the own level of the item, else the level of its nearest
/// container that has one, else the project level.
pub fn level_of(
    hierarchy: &Hierarchy<'_>,
    item_id: &str,
    project: AutonomyLevel,
    levels: &[ItemAutonomy],
) -> AutonomyLevel {
    let own = |id: &str| levels.iter().find(|x| x.item_id == id).map(|x| x.level);
    own(item_id)
        .or_else(|| hierarchy.ancestors(item_id).into_iter().find_map(own))
        .unwrap_or(project)
}

/// FOR-FR-BMDX: the latest run of a task record that counts. A `discarded`
/// run counts as no run, and so does a run that the run store does not hold.
pub fn latest_run<'a>(
    store: &StateFile,
    item_id: &str,
    runs: &'a HashMap<String, RunFact>,
) -> Option<(String, &'a RunFact)> {
    let record = store.task(item_id)?;
    record.runs.iter().rev().find_map(|id| {
        runs.get(id).filter(|r| r.state != GraduationRunState::Discarded).map(|r| (id.clone(), r))
    })
}

/// FOR-FR-GCCA: whether the item waits after a discard: its record names a
/// `discarded` run and no run that counts.
fn waits_after_discard(inputs: &StatusInputs<'_>, item_id: &str) -> bool {
    let discarded = |id: &String| {
        inputs.runs.get(id).is_some_and(|run| run.state == GraduationRunState::Discarded)
    };
    inputs.store.task(item_id).is_some_and(|record| record.runs.iter().any(discarded))
        && latest_run(inputs.store, item_id, inputs.runs).is_none()
}

/// FOR-FR-YIZH: the latest run of a task, a defect, or an ad-hoc item, on the
/// terms of FOR-FR-BMDX. An item with no run that counts has none.
fn latest_run_of(inputs: &StatusInputs<'_>, item_id: &str) -> Option<LatestRun> {
    let (run_id, run) = latest_run(inputs.store, item_id, inputs.runs)?;
    Some(LatestRun {
        run_id,
        state: run.state,
        pass: run.pass.max(1),
        phase: run.phase,
        proof: run.proof,
        pull_request: run.pull_request.as_ref().map(|pull_request| pull_request.state),
    })
}

/// FOR-FR-FASX: the pull request of `run` reads `merged`.
pub fn pull_request_merged(run: &RunFact) -> bool {
    run.pull_request.as_ref().is_some_and(|pull_request| {
        pull_request.state == crate::graduation::PullRequestState::Merged
    })
}

/// FOR-FR-BMDX: the status a run gives its item.
fn status_of_run(run: &RunFact) -> Option<ItemStatus> {
    use GraduationRunState as S;
    Some(match run.state {
        S::Queued | S::Working | S::Reviewing | S::Proving | S::Blocked | S::Interrupted => {
            ItemStatus::Running
        }
        S::AwaitingAuthor if run.budget_spent => ItemStatus::Failed,
        S::AwaitingAuthor => ItemStatus::AwaitingAuthor,
        S::Failed => ItemStatus::Failed,
        // FOR-FR-WXPU, FOR-FR-FASX: a completed run is `merged` where its pull
        // request reads `merged`, and `awaiting_merge` in every other case.
        S::Completed | S::Waiting if pull_request_merged(run) => ItemStatus::Merged,
        S::Completed | S::Waiting => ItemStatus::AwaitingMerge,
        S::Discarded => return None,
    })
}

/// The status of a task or a defect before its waits and its hold are read:
/// `None` where it is approved, has a task, has no run that counts,
/// and is not merged.
fn base_status(
    inputs: &StatusInputs<'_>,
    item: &Item,
    state: Option<&ItemDeliveryState>,
    approvals: &HashMap<&str, ApprovalState>,
    feature: Option<&str>,
    outside: &HashSet<&str>,
    shelved: bool,
) -> Option<ItemStatus> {
    // FOR-FR-LAQQ: these take precedence, in this order.
    if state.is_some_and(|s| s.state == ItemState::Dropped) {
        return Some(ItemStatus::Dropped);
    }
    // FOR-FR-RBYU: work delivered outside the Factory is merged.
    if outside.contains(item.id.as_str()) {
        return Some(ItemStatus::Merged);
    }
    // FOR-FR-AZFH: a task that the plan reports done and that has no task
    // record is done outside the Factory. It is merged, also where it was
    // never approved, and the orchestrator never starts it.
    let record = inputs.store.task(&item.id);
    if record.is_none() && state.is_some_and(|s| s.state == ItemState::Done) {
        return Some(ItemStatus::Merged);
    }
    // FOR-FR-RUMU: the shelf stops what did not start. A run in flight and
    // finished work keep their status.
    if shelved {
        let run = latest_run(inputs.store, &item.id, inputs.runs)
            .and_then(|(_, run)| status_of_run(run))
            .filter(|s| *s != ItemStatus::Failed);
        let merged = record.is_some_and(|r| r.merged).then_some(ItemStatus::Merged);
        return merged.or(run).or(Some(ItemStatus::Shelved));
    }
    let approved = |id: &str| approvals.get(id) == Some(&ApprovalState::Approved);
    if !approved(&item.id) || feature.is_some_and(|f| !approved(f)) {
        return Some(ItemStatus::NotApproved);
    }
    if task_text_of(item, state, inputs.store).is_none() {
        return Some(ItemStatus::NoTaskText);
    }
    // FOR-FR-WXPU: a merged branch is merged.
    if record.is_some_and(|r| r.merged) {
        return Some(ItemStatus::Merged);
    }
    latest_run(inputs.store, &item.id, inputs.runs).and_then(|(_, run)| status_of_run(run))
}

/// FOR-FR-HYDQ, FOR-FR-WXPU: the status of an ad-hoc item before its hold is
/// read. It has no delivery state, no feature, and no outside delivery, and
/// its text is its task, so only its approval, its merge, and its
/// run decide.
fn adhoc_base_status(
    inputs: &StatusInputs<'_>,
    adhoc: &AdhocRecord,
    approvals: &HashMap<&str, ApprovalState>,
) -> Option<ItemStatus> {
    if approvals.get(adhoc.id.as_str()) != Some(&ApprovalState::Approved) {
        return Some(ItemStatus::NotApproved);
    }
    let record = inputs.store.task(&adhoc.id);
    if record.is_some_and(|r| r.merged) {
        return Some(ItemStatus::Merged);
    }
    latest_run(inputs.store, &adhoc.id, inputs.runs).and_then(|(_, run)| status_of_run(run))
}

/// FOR-FR-VSBY: the ad-hoc item as a Factory item. It links no HLD part,
/// so it is `off_hld`, and it is never delivered outside the Factory.
fn adhoc_item(
    inputs: &StatusInputs<'_>,
    adhoc: &AdhocRecord,
    approval: ApprovalState,
    status: ItemStatus,
    held_for: Vec<String>,
) -> FactoryItem {
    let record = inputs.store.task(&adhoc.id);
    FactoryItem {
        item_id: adhoc.id.clone(),
        kind: FactoryItemKind::Adhoc,
        name: Some(adhoc.name.clone()),
        approval,
        approved_at: inputs.store.approval(&adhoc.id).map(|a| a.at.clone()),
        task_text: Some(TaskText::Task { task_id: adhoc.task_id.clone() }),
        task_branch: record.and_then(|r| r.branch.clone()),
        runs: record.map(|r| r.runs.clone()).unwrap_or_default(),
        status,
        waits_on: Vec::new(),
        external_waits: Vec::new(),
        blocked_on_tracker: false,
        held_for,
        held_by: held_by(inputs, &adhoc.id, status),
        waits_for_slot: false,
        start_accepted: inputs.store.start_accepted(&adhoc.id),
        waits_after_discard: waits_after_discard(inputs, &adhoc.id),
        hld: Vec::new(),
        linked: Vec::new(),
        off_hld: true,
        delivered_outside: false,
        // FOR-FR-HYDQ: the level of an ad-hoc item is the project level.
        level: inputs.project_level,
        profiles: inputs.store.profiles_of(&adhoc.id),
        latest_run: latest_run_of(inputs, &adhoc.id),
        merge: merge_of(inputs, &adhoc.id, status, None),
        merged_by: record.and_then(|r| r.merged_by.as_ref()).map(|m| m.by),
    }
}

/// FOR-FR-SDCO: who holds a `held` item.
fn held_by(inputs: &StatusInputs<'_>, item_id: &str, status: ItemStatus) -> Option<HeldBy> {
    (status == ItemStatus::Held).then(|| inputs.store.hold(item_id).map(|h| h.by)).flatten()
}

/// FMR-FR-FWGM, FMR-FR-LXII: the merge state of an item that awaits its merge,
/// with the rule of its feature or of the project.
fn merge_of(
    inputs: &StatusInputs<'_>,
    item_id: &str,
    status: ItemStatus,
    feature: Option<&str>,
) -> Option<MergeState> {
    if status != ItemStatus::AwaitingMerge {
        return None;
    }
    let (_, run) = latest_run(inputs.store, item_id, inputs.runs)?;
    let own = |id: &str| inputs.merge_rules.iter().find(|r| r.item_id == id).map(|r| r.rule);
    let rule = feature.and_then(own).unwrap_or(inputs.project_merge_rule);
    let refusal = inputs.store.task(item_id).and_then(|r| r.merge_refusal.as_ref());
    Some(run.merge.state(rule, refusal))
}

/// FOR-FR-BUXI to FOR-FR-RGWB, FOR-FR-SPOQ, FOR-FR-KOML: the statuses of the
/// plan and of the ad-hoc items.
pub fn compute(inputs: &StatusInputs<'_>) -> StatusView {
    let doc = inputs.document;
    let hierarchy = Hierarchy::new(&doc.items);
    let states: HashMap<&str, &ItemDeliveryState> =
        inputs.states.iter().map(|s| (s.item_id.as_str(), s)).collect();
    let feature_of = |id: &str| {
        hierarchy.ancestors(id).into_iter().find(|a| hierarchy.kind(a) == Some(Kind::Feature))
    };

    // FOR-FR-DQWM: the features that GitHub reports as done, and the tasks and
    // defects under them that have no task record.
    let outside: HashSet<&str> = doc
        .items
        .iter()
        .filter(|i| match i.kind {
            Kind::Feature => inputs.done_on_tracker.contains(&i.id),
            Kind::Task | Kind::Defect => {
                inputs.store.task(&i.id).is_none()
                    && feature_of(&i.id).is_some_and(|f| inputs.done_on_tracker.contains(f))
            }
            Kind::Milestone | Kind::Epic => false,
        })
        .map(|i| i.id.as_str())
        .collect();

    let approvals: HashMap<&str, ApprovalState> = doc
        .items
        .iter()
        .filter(|i| factory_kind(i.kind).is_some())
        .map(|i| {
            let fp = inputs.fingerprints.get(&i.id).map(String::as_str);
            (i.id.as_str(), approval_state(inputs.store, &i.id, fp))
        })
        .chain(inputs.store.adhoc.iter().map(|a| {
            let fp = inputs.fingerprints.get(&a.id).map(String::as_str);
            (a.id.as_str(), approval_state(inputs.store, &a.id, fp))
        }))
        .collect();

    // Phase one: the status of each task and defect that its waits and its
    // hold do not decide.
    let leaves: Vec<&Item> =
        doc.items.iter().filter(|i| matches!(i.kind, Kind::Task | Kind::Defect)).collect();
    let base: HashMap<&str, Option<ItemStatus>> = leaves
        .iter()
        .map(|i| {
            let state = states.get(i.id.as_str()).copied();
            let shelved = is_shelved(&hierarchy, &i.id, inputs.shelf);
            let feature = feature_of(&i.id);
            (i.id.as_str(), base_status(inputs, i, state, &approvals, feature, &outside, shelved))
        })
        .chain(
            inputs
                .store
                .adhoc
                .iter()
                .map(|a| (a.id.as_str(), adhoc_base_status(inputs, a, &approvals))),
        )
        .collect();

    // FOR-FR-WXPU, FOR-FR-RGWB: whether an item that is waited on or held for
    // is merged or dropped. A container is when each task and defect under it
    // is; a container with none is when the plan reports it done or dropped.
    let finished = |id: &str| -> bool {
        // FOR-FR-RBYU: work that GitHub reports as done is finished, also where
        // the item holds no task or defect that says so.
        if outside.contains(id) {
            return true;
        }
        match hierarchy.kind(id) {
            // An ad-hoc item is finished where it is merged; an id that the
            // plan and the ad-hoc items do not hold ends the wait.
            None => base.get(id).is_none_or(|b| b.is_some_and(ItemStatus::is_finished)),
            Some(Kind::Task | Kind::Defect) => {
                base.get(id).copied().flatten().is_some_and(ItemStatus::is_finished)
            }
            Some(_) => {
                let under = hierarchy.leaves_under(id);
                if under.is_empty() {
                    return states
                        .get(id)
                        .is_some_and(|s| matches!(s.state, ItemState::Done | ItemState::Dropped));
                }
                under
                    .iter()
                    .all(|l| base.get(l).copied().flatten().is_some_and(ItemStatus::is_finished))
            }
        }
    };

    let mut statuses: HashMap<&str, ItemStatus> = HashMap::new();
    let mut held_for: HashMap<&str, Vec<String>> = HashMap::new();
    let mut holds_ended: HashSet<&str> = HashSet::new();
    let mut waits: HashMap<&str, Vec<String>> = HashMap::new();
    // FOR-FR-SJGA: an ad-hoc item waits on nothing.
    let queued: Vec<(&str, bool)> = leaves
        .iter()
        .map(|l| (l.id.as_str(), false))
        .chain(inputs.store.adhoc.iter().map(|a| (a.id.as_str(), true)))
        .collect();
    for (id, is_adhoc) in queued {
        let waited = if is_adhoc { Vec::new() } else { waits_on(doc, &hierarchy, id) };
        let status = match base[id] {
            Some(s) => s,
            None => {
                let hold = inputs.store.hold(id).filter(|h| !h.until.iter().all(|u| finished(u)));
                let (external, blocked) = outside_waits_of(&hierarchy, id, inputs.outside_waits);
                let held_outside = !external.is_empty() || blocked;
                if held_outside || waited.iter().any(|w| !finished(w)) {
                    ItemStatus::Waiting
                } else if let Some(h) = hold {
                    held_for.insert(id, h.until.clone());
                    ItemStatus::Held
                } else {
                    // FOR-FR-VTAO: a hold by the Maintainer starts nothing.
                    if inputs.store.hold(id).is_some_and(|h| h.by == HeldBy::Author) {
                        holds_ended.insert(id);
                    }
                    ItemStatus::Ready
                }
            }
        };
        statuses.insert(id, status);
        waits.insert(id, waited);
    }

    // FOR-FR-PASU: the status of each feature.
    let linked: HashSet<String> = doc
        .items
        .iter()
        .filter_map(|i| task_text_of(i, states.get(i.id.as_str()).copied(), inputs.store))
        .filter_map(|change| match change {
            TaskText::Task { task_id } => Some(task_id),
            TaskText::Openspec { .. } => None,
        })
        .collect();
    for feature in doc.items.iter().filter(|i| i.kind == Kind::Feature) {
        let id = feature.id.as_str();
        let under: Vec<&str> = hierarchy.leaves_under(id);
        let dropped = states.get(id).is_some_and(|s| s.state == ItemState::Dropped);
        let status = if outside.contains(id) {
            // FOR-FR-RBYU: a feature delivered outside the Factory is not work.
            if dropped {
                ItemStatus::Dropped
            } else {
                ItemStatus::Merged
            }
        } else if dropped {
            ItemStatus::Dropped
        } else if is_shelved(&hierarchy, id, inputs.shelf) {
            ItemStatus::Shelved
        } else if approvals.get(id) != Some(&ApprovalState::Approved) {
            ItemStatus::NotApproved
        } else if !under.is_empty()
            && !waits_for_a_task(inputs, &linked, id)
            && under.iter().all(|l| statuses.get(l).is_some_and(|s| s.is_finished()))
        {
            ItemStatus::Merged
        } else {
            ItemStatus::Waiting
        };
        statuses.insert(id, status);
        waits.insert(id, waits_on(doc, &hierarchy, id));
    }

    let mut items: Vec<FactoryItem> = doc
        .items
        .iter()
        .filter_map(|item| {
            let kind = factory_kind(item.kind)?;
            let id = item.id.as_str();
            let state = states.get(id).copied();
            let record = inputs.store.task(id);
            let approval = approvals[id];
            let hld = state.map(|s| s.hld.clone()).unwrap_or_default();
            let (external_waits, blocked_on_tracker) =
                outside_waits_of(&hierarchy, id, inputs.outside_waits);
            Some(FactoryItem {
                item_id: item.id.clone(),
                kind,
                name: None,
                approval,
                approved_at: inputs.store.approval(id).map(|a| a.at.clone()),
                task_text: task_text_of(item, state, inputs.store),
                task_branch: record.and_then(|r| r.branch.clone()),
                runs: record.map(|r| r.runs.clone()).unwrap_or_default(),
                status: statuses[id],
                waits_on: waits.remove(id).unwrap_or_default(),
                external_waits,
                blocked_on_tracker,
                held_for: held_for.remove(id).unwrap_or_default(),
                held_by: held_by(inputs, id, statuses[id]),
                waits_for_slot: false,
                start_accepted: inputs.store.start_accepted(id),
                waits_after_discard: waits_after_discard(inputs, id),
                off_hld: hld.is_empty(),
                delivered_outside: outside.contains(id),
                hld,
                linked: Vec::new(),
                level: level_of(&hierarchy, id, inputs.project_level, inputs.item_levels),
                profiles: inputs.store.profiles_of(id),
                latest_run: matches!(item.kind, Kind::Task | Kind::Defect)
                    .then(|| latest_run_of(inputs, id))
                    .flatten(),
                merge: merge_of(inputs, id, statuses[id], feature_of(id)),
                merged_by: record.and_then(|r| r.merged_by.as_ref()).map(|m| m.by),
            })
        })
        .collect();
    // FOR-FR-VSBY: the ad-hoc items follow the plan items, in creation order.
    for adhoc in &inputs.store.adhoc {
        let id = adhoc.id.as_str();
        items.push(adhoc_item(
            inputs,
            adhoc,
            approvals[id],
            statuses[id],
            held_for.remove(id).unwrap_or_default(),
        ));
    }

    // FOR-FR-TXHL, FOR-FR-SJGA: the queue order holds the ad-hoc items.
    let adhoc_ids: Vec<String> = inputs.store.adhoc.iter().map(|a| a.id.clone()).collect();
    let order = queue_order_with(doc, &adhoc_ids);
    // FOR-FR-GCCA: an item that waits after a discard is none of them.
    let ready_at_gate = |id: &String| {
        items
            .iter()
            .any(|i| i.item_id == *id && i.status == ItemStatus::Ready && i.starts_by_itself())
    };
    // FOR-FR-KOML: nothing starts while paused or at the cost gate.
    let auto_start: Vec<String> = if inputs.paused {
        Vec::new()
    } else {
        order
            .iter()
            .filter(|id| ready_at_gate(id) && !inputs.gated.contains(*id))
            .cloned()
            .collect()
    };
    let holds_ended: Vec<String> =
        order.iter().filter(|id| holds_ended.contains(id.as_str())).cloned().collect();
    // FOR-FR-HLXI: what starts by itself and did not start waits for a slot.
    if !inputs.paused {
        for item in items.iter_mut().filter(|i| i.status == ItemStatus::Ready) {
            let id = &item.item_id;
            item.waits_for_slot =
                !inputs.gated.contains(id) && (auto_start.contains(id) || holds_ended.contains(id));
        }
    }
    let holds_standing = inputs
        .store
        .holds
        .iter()
        .filter(|h| !h.until.iter().all(|u| finished(u)))
        .map(|h| h.item_id.clone())
        .collect();
    StatusView { items, order, auto_start, holds_ended, holds_standing }
}
