//! The tests of the pure status function and the queue order
//! (`FOR-factory-orchestrator.md` FOR-FR-BUXI to FOR-FR-KOML), and of the
//! scope fingerprints (FOR-FR-MKHV, FOR-FR-PGML, FOR-FR-NUES).

use std::collections::{HashMap, HashSet};

use serde_json::json;

use super::fingerprint::{feature_fingerprint, task_fingerprint};
use super::model::{ApprovalState, ExternalWait, ItemStatus};
use super::plan::OutsideWaits;
use super::status::{compute, RunFact, StatusInputs, StatusView};
use super::store::{Approval, ChangeLink, ItemWorkRecord, StateFile, UnpublishedTask};
use super::waits::{queue_order, waits_on};
use crate::flow_delivery::{delivery_state, ItemDeliveryState, ItemState, TaskRef};
use crate::flow_validation::model::{parse_valid, FlowDocument, Hierarchy};
use crate::graduation::GraduationRunState as S;
use crate::project_settings::factory_settings::{
    AutonomyLevel, ItemAutonomy, ShelfEntry, ShelfTarget,
};
use crate::tasks::TaskStatus;

fn doc(value: serde_json::Value) -> FlowDocument {
    parse_valid(&value.to_string()).expect("a valid plan")
}

/// A plan of one milestone `m1` with a feature `f1` and its tasks `t1` and
/// `t2`, and a defect `d1` at the top level.
fn plan() -> FlowDocument {
    doc(json!({ "version": 3, "items": [
        { "id": "m1", "kind": "milestone", "name": "M1", "release": "1.0" },
        { "id": "f1", "kind": "feature", "name": "F1", "parentId": "m1", "hld": ["A-1"] },
        { "id": "t1", "kind": "task", "name": "T1", "parentId": "f1" },
        { "id": "t2", "kind": "task", "name": "T2", "parentId": "f1" },
        { "id": "d1", "kind": "defect", "name": "D1" }
    ] }))
}

struct Fx {
    doc: FlowDocument,
    states: Vec<ItemDeliveryState>,
    store: StateFile,
    active_tasks: HashSet<String>,
    runs: HashMap<String, RunFact>,
    fps: HashMap<String, String>,
    level: AutonomyLevel,
    levels: Vec<ItemAutonomy>,
    outside_waits: OutsideWaits,
    shelf: Vec<ShelfEntry>,
    paused: bool,
    gated: HashSet<String>,
    done_on_tracker: HashSet<String>,
}

impl Fx {
    fn new(doc: FlowDocument) -> Self {
        let states = delivery_state(&doc, &[]).items;
        let fps = doc.items.iter().map(|i| (i.id.clone(), format!("fp-{}", i.id))).collect();
        Fx {
            doc,
            states,
            store: StateFile::default(),
            active_tasks: HashSet::new(),
            runs: HashMap::new(),
            fps,
            level: AutonomyLevel::Step,
            levels: Vec::new(),
            outside_waits: OutsideWaits::default(),
            shelf: Vec::new(),
            paused: false,
            gated: HashSet::new(),
            done_on_tracker: HashSet::new(),
        }
    }

    /// Approve the items at their current fingerprint.
    fn approve(&mut self, ids: &[&str]) {
        for id in ids {
            self.store.approvals.push(Approval {
                item_id: id.to_string(),
                fingerprint: self.fps[*id].clone(),
                hld_hashes: Default::default(),
                at: format!("2026-01-0{}T00:00:00Z", self.store.approvals.len() + 1),
            });
        }
    }

    /// Link an OpenSpec change to each item as its task.
    fn link(&mut self, ids: &[&str]) {
        for id in ids {
            self.store
                .change_links
                .push(ChangeLink { item_id: id.to_string(), change: format!("c-{id}") });
        }
    }

    /// The approved, linked plan: every item can be ready.
    fn ready() -> Self {
        let mut fx = Fx::new(plan());
        fx.approve(&["f1", "t1", "t2", "d1"]);
        fx.link(&["t1", "t2", "d1"]);
        fx
    }

    fn run(&mut self, item: &str, run_id: &str, state: S) {
        let record = self.store.task_mut(item);
        record.runs.push(run_id.to_string());
        self.runs.insert(run_id.to_string(), RunFact { state, ..RunFact::default() });
    }

    fn set_state(&mut self, id: &str, state: ItemState) {
        self.states.iter_mut().find(|s| s.item_id == id).unwrap().state = state;
    }

    fn view(&self) -> StatusView {
        compute(&StatusInputs {
            document: &self.doc,
            states: &self.states,
            store: &self.store,
            active_tasks: &self.active_tasks,
            runs: &self.runs,
            fingerprints: &self.fps,
            project_level: self.level,
            item_levels: &self.levels,
            paused: self.paused,
            gated: &self.gated,
            done_on_tracker: &self.done_on_tracker,
            outside_waits: &self.outside_waits,
            project_merge_rule: Default::default(),
            merge_rules: &[],
            shelf: &self.shelf,
        })
    }

    fn status(&self, id: &str) -> ItemStatus {
        self.view().status(id).expect("the item has a status")
    }
}

// FOR-FR-LPTX, FOR-FR-NYEM: no approval is `proposed`, an approval of the
// current fingerprint is `approved`, and an approval of another fingerprint
// is `scope_changed`.
#[test]
fn approval_state_follows_the_fingerprint() {
    let mut fx = Fx::new(plan());
    let approval = |fx: &Fx, id: &str| fx.view().item(id).unwrap().approval;
    assert_eq!(approval(&fx, "f1"), ApprovalState::Proposed);
    fx.approve(&["f1"]);
    assert_eq!(approval(&fx, "f1"), ApprovalState::Approved);
    assert!(fx.view().item("f1").unwrap().approved_at.is_some());
    fx.fps.insert("f1".into(), "fp-changed".into());
    assert_eq!(approval(&fx, "f1"), ApprovalState::ScopeChanged);
}

// FOR-FR-BUXI: milestones and epics have no status; features, tasks, and
// defects do, in plan document order.
#[test]
fn only_features_tasks_and_defects_have_a_status() {
    let fx = Fx::new(plan());
    let view = fx.view();
    let ids: Vec<&str> = view.items.iter().map(|i| i.item_id.as_str()).collect();
    assert_eq!(ids, ["f1", "t1", "t2", "d1"]);
}

// FOR-FR-BUXI: the same inputs give the same statuses.
#[test]
fn the_same_inputs_give_the_same_statuses() {
    let mut fx = Fx::ready();
    fx.run("t1", "r1", S::Working);
    assert_eq!(fx.view(), fx.view());
}

// FOR-FR-PASU: a feature is `not_approved` while not approved, `dropped`
// where its plan state is dropped, `merged` where each task under it is
// merged or dropped, and `waiting` otherwise. New work of a feature whose tasks
// are finished keeps it from `merged` until its task exists.
#[test]
fn feature_status_follows_its_approval_and_its_tasks() {
    let mut fx = Fx::new(plan());
    assert_eq!(fx.status("f1"), ItemStatus::NotApproved);
    fx = Fx::ready();
    assert_eq!(fx.status("f1"), ItemStatus::Waiting);
    fx.store.task_mut("t1").merged = true;
    assert_eq!(fx.status("f1"), ItemStatus::Waiting, "t2 is not merged");
    fx.set_state("t2", ItemState::Dropped);
    assert_eq!(fx.status("f1"), ItemStatus::Merged);
    let new = UnpublishedTask::new("f1", "d-1");
    let made = UnpublishedTask { item_id: Some("t1".into()), ..new.clone() };
    let other = UnpublishedTask::new("f2", "d-1");
    for (change, active, expected) in [
        (&new, true, ItemStatus::Waiting),
        (&new, false, ItemStatus::Merged),
        (&made, true, ItemStatus::Merged),
        (&other, true, ItemStatus::Merged),
        (&new, true, ItemStatus::Waiting),
    ] {
        fx.store.unpublished = vec![change.clone()];
        fx.active_tasks = active.then(|| "d-1".to_string()).into_iter().collect();
        assert_eq!(fx.status("f1"), expected, "{change:?}, active {active}");
    }
    // FOR-FR-OBVS: a record whose task a task has already is no new work.
    fx.store.change_links.retain(|link| link.item_id != "t1");
    fx.states.iter_mut().find(|s| s.item_id == "t1").unwrap().task =
        Some(TaskRef { id: "d-1".into(), name: "New".into(), status: TaskStatus::Active });
    assert_eq!(fx.status("f1"), ItemStatus::Merged);
    fx.set_state("f1", ItemState::Dropped);
    assert_eq!(fx.status("f1"), ItemStatus::Dropped);
}

// FOR-FR-PASU: a feature that holds no task waits; it is not merged.
#[test]
fn a_feature_with_no_task_waits() {
    let mut fx = Fx::new(doc(json!({ "version": 3, "items": [
        { "id": "f1", "kind": "feature", "name": "F1" }
    ] })));
    fx.approve(&["f1"]);
    assert_eq!(fx.status("f1"), ItemStatus::Waiting);
}

// FOR-FR-LAQQ: `dropped`, then `not_approved` (the item or its feature), then
// `no_text`, in this order.
#[test]
fn dropped_then_not_approved_then_no_task() {
    let mut fx = Fx::new(plan());
    fx.set_state("t1", ItemState::Dropped);
    assert_eq!(fx.status("t1"), ItemStatus::Dropped, "dropped before not approved");
    assert_eq!(fx.status("t2"), ItemStatus::NotApproved);
    fx.approve(&["t2"]);
    assert_eq!(fx.status("t2"), ItemStatus::NotApproved, "the feature is not approved");
    fx.approve(&["f1"]);
    assert_eq!(fx.status("t2"), ItemStatus::NoTaskText);
    fx.link(&["t2"]);
    assert_eq!(fx.status("t2"), ItemStatus::Ready);
    // FOR-FR-WGVT: with the feature's approval revoked, the task cannot start.
    fx.store.approvals.retain(|a| a.item_id != "f1");
    assert_eq!(fx.status("t2"), ItemStatus::NotApproved);
}

// FOR-FR-LAQQ: a defect with no feature needs its own approval alone.
#[test]
fn a_defect_outside_a_feature_needs_its_own_approval() {
    let mut fx = Fx::new(plan());
    fx.link(&["d1"]);
    assert_eq!(fx.status("d1"), ItemStatus::NotApproved);
    fx.approve(&["d1"]);
    assert_eq!(fx.status("d1"), ItemStatus::Ready);
}

// FOR-FR-BMDX: each run state gives its status; a run that rests on a spent
// pass budget is `failed`; a `discarded` run counts as no run.
#[test]
fn the_latest_run_gives_the_status() {
    let cases = [
        (S::Queued, ItemStatus::Running),
        (S::Working, ItemStatus::Running),
        (S::Reviewing, ItemStatus::Running),
        (S::Proving, ItemStatus::Running),
        (S::Blocked, ItemStatus::Running),
        (S::Interrupted, ItemStatus::Running),
        (S::AwaitingAuthor, ItemStatus::AwaitingAuthor),
        (S::Failed, ItemStatus::Failed),
        (S::Completed, ItemStatus::AwaitingMerge),
        (S::Discarded, ItemStatus::Ready),
    ];
    for (state, expected) in cases {
        let mut fx = Fx::ready();
        fx.run("t1", "r1", state);
        assert_eq!(fx.status("t1"), expected, "{state:?}");
    }
    let mut fx = Fx::ready();
    fx.run("t1", "r1", S::AwaitingAuthor);
    fx.runs.get_mut("r1").unwrap().budget_spent = true;
    assert_eq!(fx.status("t1"), ItemStatus::Failed);
}

// FOR-FR-BMDX, FOR-FR-BIPY: the latest run that counts decides; a run the
// run store does not hold counts as no run.
#[test]
fn a_discarded_or_missing_latest_run_falls_back_to_the_run_before() {
    let mut fx = Fx::ready();
    fx.run("t1", "r1", S::Failed);
    fx.run("t1", "r2", S::Discarded);
    assert_eq!(fx.status("t1"), ItemStatus::Failed);
    fx.store.task_mut("t1").runs.push("gone".into());
    assert_eq!(fx.status("t1"), ItemStatus::Failed);
    fx.run("t1", "r3", S::Working);
    assert_eq!(fx.status("t1"), ItemStatus::Running);
    assert_eq!(fx.view().item("t1").unwrap().runs, ["r1", "r2", "gone", "r3"]);
}

// FOR-FR-WXPU, FOR-FR-FASX: a completed run whose pull request reads `merged`
// is `merged`; with no pull request, or with one that is open or closed, it is
// `awaiting_merge`; a task record that holds `merged` is `merged`.
#[test]
fn a_merged_pull_request_makes_the_item_merged() {
    use crate::graduation::{PullRequestState, RunPullRequest};
    let pull_request = |state| RunPullRequest {
        number: 7,
        url: "https://github.com/o/r/pull/7".into(),
        state,
        head: "synthesis-work/stream/factory-t1".into(),
        base: "main".into(),
        created_at: "2026-11-10T10:00:00Z".into(),
        state_checked_at: "2026-11-10T11:00:00Z".into(),
    };
    let mut fx = Fx::ready();
    fx.run("t1", "r1", S::Completed);
    assert_eq!(fx.status("t1"), ItemStatus::AwaitingMerge);
    for state in [PullRequestState::Open, PullRequestState::Closed] {
        fx.runs.get_mut("r1").unwrap().pull_request = Some(pull_request(state));
        assert_eq!(fx.status("t1"), ItemStatus::AwaitingMerge, "{state:?}");
    }
    fx.runs.get_mut("r1").unwrap().pull_request = Some(pull_request(PullRequestState::Merged));
    assert_eq!(fx.status("t1"), ItemStatus::Merged);
    let mut fx = Fx::ready();
    fx.run("t1", "r1", S::Completed);
    fx.store.task_mut("t1").merged = true;
    assert_eq!(fx.status("t1"), ItemStatus::Merged);
}

// FOR-FR-AZFH: work that the plan reports done and that has no task record
// is merged, so it never starts again. The rule comes before the approval
// and the task: a done item that was never approved is merged.
#[test]
fn work_done_outside_the_factory_counts_as_merged() {
    let mut fx = Fx::ready();
    fx.set_state("t1", ItemState::Done);
    assert_eq!(fx.status("t1"), ItemStatus::Merged);
    let mut fx = Fx::new(plan());
    fx.set_state("d1", ItemState::Done);
    assert_eq!(fx.status("d1"), ItemStatus::Merged, "never approved, no task");
    fx.set_state("d1", ItemState::Dropped);
    assert_eq!(fx.status("d1"), ItemStatus::Dropped, "dropped comes first");
}

// FOR-FR-AZFH: the rule needs no task record. A done item whose record holds
// a discarded run is not merged by it: it follows FOR-FR-WXPU.
#[test]
fn a_done_item_with_a_task_record_is_not_merged_by_the_plan_state() {
    let mut fx = Fx::ready();
    fx.run("t1", "r1", S::Discarded);
    fx.set_state("t1", ItemState::Done);
    assert_eq!(fx.status("t1"), ItemStatus::Ready);
    let mut fx = Fx::new(plan());
    fx.run("d1", "r1", S::Discarded);
    fx.set_state("d1", ItemState::Done);
    assert_eq!(fx.status("d1"), ItemStatus::NotApproved);
}

// FOR-FR-DQWM, FOR-FR-RBYU: a feature that GitHub reports as done, and each
// task under it that has no task record, is delivered outside the Factory and
// is `merged`, also where it was never approved. No other item is.
#[test]
fn a_feature_done_on_the_tracker_is_delivered_outside_the_factory() {
    let mut fx = Fx::new(plan());
    fx.done_on_tracker.insert("f1".into());
    let view = fx.view();
    for id in ["f1", "t1", "t2"] {
        let item = view.item(id).expect("an item");
        assert!(item.delivered_outside, "{id}");
        assert_eq!(item.status, ItemStatus::Merged, "{id}");
    }
    let defect = view.item("d1").expect("an item");
    assert!(!defect.delivered_outside, "a defect under no feature is work");
    assert_eq!(defect.status, ItemStatus::NotApproved);
}

// FOR-FR-RBYU: a feature that is not done on the tracker is work, and a task
// that the tracker reports done alone does not make its feature delivered.
#[test]
fn an_open_feature_is_not_delivered_outside_the_factory() {
    let mut fx = Fx::ready();
    fx.done_on_tracker.insert("t1".into());
    let view = fx.view();
    assert!(view.items.iter().all(|i| !i.delivered_outside));
    assert_eq!(view.status("f1"), Some(ItemStatus::Waiting));
}

// FOR-FR-DQWM: a task with a task record keeps its own status, so a run that
// is in flight does not vanish when its feature is closed.
#[test]
fn a_task_with_a_record_under_a_done_feature_stays_work() {
    let mut fx = Fx::ready();
    fx.run("t1", "r1", S::Working);
    fx.done_on_tracker.insert("f1".into());
    let view = fx.view();
    assert!(view.item("f1").unwrap().delivered_outside);
    assert!(view.item("t2").unwrap().delivered_outside);
    let running = view.item("t1").unwrap();
    assert!(!running.delivered_outside);
    assert_eq!(running.status, ItemStatus::Running);
}

// FOR-FR-RBYU: an item that waits on a feature delivered outside the Factory
// does not wait, also where the feature holds no task.
#[test]
fn an_item_does_not_wait_on_a_feature_delivered_outside_the_factory() {
    let d = doc(json!({ "version": 3, "items": [
        { "id": "m1", "kind": "milestone", "name": "M1" },
        { "id": "f1", "kind": "feature", "name": "F1", "parentId": "m1" },
        { "id": "x", "kind": "task", "name": "X" }
    ], "edges": [
        { "id": "e1", "from": "f1", "to": "x", "type": "blocks" }
    ] }));
    let mut fx = Fx::new(d);
    fx.approve(&["x"]);
    fx.link(&["x"]);
    assert_eq!(fx.status("x"), ItemStatus::Waiting, "an open feature holds it back");
    fx.done_on_tracker.insert("f1".into());
    assert_eq!(fx.status("x"), ItemStatus::Ready);
}

// FOR-FR-RBYU: a done feature whose delivery state is `dropped` is `dropped`;
// a done item is never `ready`, so it is never started.
#[test]
fn a_dropped_feature_is_dropped_and_a_delivered_one_is_never_ready() {
    let mut fx = Fx::ready();
    fx.done_on_tracker.insert("f1".into());
    fx.set_state("f1", ItemState::Dropped);
    assert_eq!(fx.status("f1"), ItemStatus::Dropped);
    let mut fx = Fx::ready();
    fx.done_on_tracker.insert("f1".into());
    let view = fx.view();
    assert!(view.items.iter().all(|i| i.status != ItemStatus::Ready || !i.delivered_outside));
    assert!(view.auto_start.is_empty());
}

// FOR-FR-DQWM: the tracker facts decide: a closed issue is done, and so is a
// Status of Done in any case and with spaces around it. Nothing else is.
#[test]
fn the_tracker_facts_that_make_an_item_done() {
    use super::plan::is_done_on_tracker;
    assert!(is_done_on_tracker("closed", None));
    assert!(is_done_on_tracker("open", Some("Done")));
    assert!(is_done_on_tracker("open", Some(" done ")));
    assert!(!is_done_on_tracker("open", Some("In Progress")));
    assert!(!is_done_on_tracker("open", None));
}

// FOR-FR-LNWX: an item waits on the `from` end of each `blocks` edge into it
// or an ancestor, in edge document order; a `relates` edge makes no wait.
#[test]
fn waits_on_follows_the_blocks_edges_into_the_item_and_its_ancestors() {
    let d = doc(json!({ "version": 3, "items": [
        { "id": "m1", "kind": "milestone", "name": "M1" },
        { "id": "f1", "kind": "feature", "name": "F1", "parentId": "m1" },
        { "id": "t1", "kind": "task", "name": "T1", "parentId": "f1" },
        { "id": "x", "kind": "task", "name": "X" },
        { "id": "y", "kind": "task", "name": "Y" },
        { "id": "z", "kind": "task", "name": "Z" }
    ], "edges": [
        { "id": "e1", "from": "y", "to": "t1", "type": "blocks" },
        { "id": "e2", "from": "x", "to": "m1", "type": "blocks" },
        { "id": "e3", "from": "z", "to": "t1", "type": "relates" }
    ] }));
    let h = Hierarchy::new(&d.items);
    assert_eq!(waits_on(&d, &h, "t1"), ["y", "x"]);
    assert!(waits_on(&d, &h, "z").is_empty());
}

// FOR-FR-WXPU: an item is `waiting` while an item it waits on is not merged
// or dropped; a container it waits on is done when each task under it is.
#[test]
fn an_item_waits_until_what_it_waits_on_is_merged_or_dropped() {
    let mut fx = Fx::new(doc(json!({ "version": 3, "items": [
        { "id": "f1", "kind": "feature", "name": "F1" },
        { "id": "t1", "kind": "task", "name": "T1", "parentId": "f1" },
        { "id": "t2", "kind": "task", "name": "T2", "parentId": "f1" },
        { "id": "t3", "kind": "task", "name": "T3" }
    ], "edges": [ { "id": "e1", "from": "f1", "to": "t3", "type": "blocks" } ] })));
    fx.approve(&["f1", "t1", "t2", "t3"]);
    fx.link(&["t1", "t2", "t3"]);
    assert_eq!(fx.status("t3"), ItemStatus::Waiting);
    assert_eq!(fx.view().item("t3").unwrap().waits_on, ["f1"]);
    fx.store.task_mut("t1").merged = true;
    assert_eq!(fx.status("t3"), ItemStatus::Waiting, "t2 is open");
    fx.set_state("t2", ItemState::Dropped);
    assert_eq!(fx.status("t3"), ItemStatus::Ready);
}

// FOR-FR-RGWB: a held item is `held` until each item it is held for is
// merged or dropped; then the hold ends and the item is due to start.
#[test]
fn a_hold_lasts_until_its_items_are_merged_or_dropped() {
    let mut fx = Fx::ready();
    fx.store.holds.push(super::model::Hold {
        item_id: "t2".into(),
        until: vec!["t1".into()],
        ..Default::default()
    });
    let view = fx.view();
    assert_eq!(view.status("t2"), Some(ItemStatus::Held));
    assert_eq!(view.item("t2").unwrap().held_for, ["t1"]);
    assert!(view.holds_ended.is_empty());
    fx.store.task_mut("t1").merged = true;
    let view = fx.view();
    assert_eq!(view.status("t2"), Some(ItemStatus::Ready));
    assert_eq!(view.holds_ended, ["t2"]);
    assert!(view.item("t2").unwrap().held_for.is_empty());
}

// FOR-FR-RGWB: a wait comes before a hold.
#[test]
fn a_waiting_item_is_waiting_also_while_held() {
    let mut fx = Fx::ready();
    fx.doc.edges.push(crate::flow_validation::model::Edge {
        id: "e1".into(),
        from: "d1".into(),
        to: "t2".into(),
        edge_type: crate::flow_validation::model::EdgeType::Blocks,
    });
    fx.store.holds.push(super::model::Hold {
        item_id: "t2".into(),
        until: vec!["t1".into()],
        ..Default::default()
    });
    assert_eq!(fx.status("t2"), ItemStatus::Waiting);
}

// FOR-FR-TXHL: an item comes after each item it waits on, then the higher
// priority first, then document order.
#[test]
fn queue_order_follows_waits_then_priority_then_document_order() {
    let d = doc(json!({ "version": 3, "items": [
        { "id": "a", "kind": "task", "name": "A", "priority": "low" },
        { "id": "b", "kind": "task", "name": "B" },
        { "id": "c", "kind": "task", "name": "C", "priority": "high" },
        { "id": "d", "kind": "defect", "name": "D", "priority": "high" },
        { "id": "e", "kind": "task", "name": "E" }
    ], "edges": [ { "id": "e1", "from": "a", "to": "d", "type": "blocks" } ] }));
    assert_eq!(queue_order(&d), ["c", "b", "e", "a", "d"]);
}

// FOR-FR-TXHL: a container that is waited on puts each task under it first.
#[test]
fn queue_order_puts_a_waited_container_first() {
    let d = doc(json!({ "version": 3, "items": [
        { "id": "t3", "kind": "task", "name": "T3", "priority": "high" },
        { "id": "f1", "kind": "feature", "name": "F1" },
        { "id": "t1", "kind": "task", "name": "T1", "parentId": "f1", "priority": "low" },
        { "id": "t2", "kind": "task", "name": "T2", "parentId": "f1", "priority": "low" }
    ], "edges": [ { "id": "e1", "from": "f1", "to": "t3", "type": "blocks" } ] }));
    assert_eq!(queue_order(&d), ["t1", "t2", "t3"]);
}

// FOR-FR-PQUQ, FOR-FR-XMOT: an open issue of another project, or the Blocked
// status, on the item or on a container of it, holds an item that is ready in
// each other way. The orchestrator does not start it, and starts it when the
// wait ends.
#[test]
fn a_blocker_outside_the_plan_holds_the_start() {
    let blocker = ExternalWait { title: "API v2".into(), url: "https://x/api/issues/7".into() };
    for (name, on, status_alone) in [
        ("blocker on the task", "t1", false),
        ("blocker on its feature", "f1", false),
        ("Blocked status on the task", "t1", true),
        ("Blocked status on its feature", "f1", true),
    ] {
        let mut fx = Fx::ready();
        fx.level = AutonomyLevel::NextGate;
        if status_alone {
            fx.outside_waits.blocked_status.insert(on.into());
        } else {
            fx.outside_waits.blockers.insert(on.into(), vec![blocker.clone()]);
        }
        let view = fx.view();
        let item = view.item("t1").unwrap();
        assert_eq!(item.status, ItemStatus::Waiting, "{name}");
        assert_eq!(item.external_waits.is_empty(), status_alone, "{name}");
        assert_eq!(item.blocked_on_tracker, status_alone, "{name}");
        assert!(!view.auto_start.contains(&"t1".to_string()), "{name}");
        fx.outside_waits = OutsideWaits::default();
        assert!(fx.view().auto_start.contains(&"t1".to_string()), "{name}: the wait ended");
    }
}

// FOR-FR-RUMU, FOR-FR-LAQQ, FOR-FR-PASU: the shelf takes an item and all under
// it out of the work. It keeps the approval, a run in flight, and finished
// work, and an item that waits on a shelved one keeps waiting.
#[test]
fn the_shelf_stops_what_did_not_start() {
    let shelve = |id: &str| ShelfEntry {
        target: ShelfTarget::Item { item_id: id.into() },
        note: None,
        until: None,
        at: "2026-01-01T00:00:00Z".into(),
    };
    let mut fx = Fx::ready();
    fx.level = AutonomyLevel::NextGate;
    fx.shelf.push(shelve("m1"));
    let view = fx.view();
    for id in ["f1", "t1", "t2"] {
        assert_eq!(view.status(id), Some(ItemStatus::Shelved), "{id} is under m1");
        assert_eq!(view.item(id).unwrap().approval, ApprovalState::Approved, "{id}");
    }
    assert_eq!(view.auto_start, ["d1"], "d1 is not under m1");
    for (state, expected) in [
        (S::Working, ItemStatus::Running),
        (S::AwaitingAuthor, ItemStatus::AwaitingAuthor),
        (S::Completed, ItemStatus::AwaitingMerge),
        (S::Failed, ItemStatus::Shelved),
    ] {
        let mut fx = Fx::ready();
        fx.shelf.push(shelve("t1"));
        fx.run("t1", "r1", state);
        assert_eq!(fx.status("t1"), expected, "{state:?}");
        assert_eq!(fx.status("t2"), ItemStatus::Ready, "{state:?}: a sibling is not shelved");
    }
    let mut fx = Fx::new(doc(json!({ "version": 3, "items": [
        { "id": "a", "kind": "task", "name": "A" }, { "id": "b", "kind": "task", "name": "B" }
    ], "edges": [{ "id": "e", "from": "a", "to": "b", "type": "blocks" }] })));
    fx.approve(&["a", "b"]);
    fx.link(&["a", "b"]);
    fx.shelf.push(shelve("a"));
    assert_eq!(fx.status("b"), ItemStatus::Waiting);
}

// FOR-FR-SPOQ: an item takes its own level, else the one of its nearest
// container that has one, else the project level.
#[test]
fn the_level_comes_from_the_nearest_item_or_the_project() {
    let mut fx = Fx::ready();
    fx.level = AutonomyLevel::Batch;
    assert_eq!(fx.view().item("t1").unwrap().level, AutonomyLevel::Batch);
    fx.levels.push(ItemAutonomy { item_id: "m1".into(), level: AutonomyLevel::NextGate });
    let view = fx.view();
    assert_eq!(view.item("t1").unwrap().level, AutonomyLevel::NextGate);
    assert_eq!(view.item("f1").unwrap().level, AutonomyLevel::NextGate);
    assert_eq!(view.item("d1").unwrap().level, AutonomyLevel::Batch, "d1 is in no milestone");
    fx.levels.push(ItemAutonomy { item_id: "f1".into(), level: AutonomyLevel::Batch });
    fx.levels.push(ItemAutonomy { item_id: "t2".into(), level: AutonomyLevel::Step });
    let view = fx.view();
    assert_eq!(view.item("t1").unwrap().level, AutonomyLevel::Batch, "the feature is nearer");
    assert_eq!(view.item("t2").unwrap().level, AutonomyLevel::Step, "its own level");
}

// FOR-FR-KOML, FOR-FR-OCNE: the orchestrator starts the `ready` items of the
// level `next_gate` in queue order (priority before document order), and
// nothing at `step` or `batch`, while paused, or at the cost gate.
#[test]
fn auto_start_takes_ready_items_at_next_gate_alone() {
    let mut fx = Fx::ready();
    let t2 = fx.doc.items.iter_mut().find(|i| i.id == "t2").unwrap();
    t2.priority = Some(crate::flow_validation::model::Priority::High);
    assert!(fx.view().auto_start.is_empty(), "step starts nothing");
    fx.level = AutonomyLevel::Batch;
    assert!(fx.view().auto_start.is_empty(), "batch starts nothing");
    fx.levels.push(ItemAutonomy { item_id: "m1".into(), level: AutonomyLevel::NextGate });
    assert_eq!(fx.view().auto_start, ["t2", "t1"], "queue order: t2 has priority high");
    fx.run("t2", "r1", S::Working);
    assert_eq!(fx.view().auto_start, ["t1"], "a running item is not ready");
    fx.gated.insert("t1".into());
    assert!(fx.view().auto_start.is_empty(), "the cost gate");
    fx.gated.clear();
    fx.paused = true;
    assert!(fx.view().auto_start.is_empty(), "the pause");
}

// FOR-FR-GCCA, FOR-FR-HLXI: at `next_gate`, an item with a `discarded` run and
// no run that counts stays `ready` and does not start by itself. An accepted
// start of the author does.
#[test]
fn an_item_with_only_discarded_runs_waits_for_the_author() {
    let cases: [(&[S], ItemStatus, bool); 4] = [
        (&[], ItemStatus::Ready, false),
        (&[S::Discarded], ItemStatus::Ready, true),
        (&[S::Discarded, S::Working], ItemStatus::Running, false),
        (&[S::Completed, S::Discarded], ItemStatus::AwaitingMerge, false),
    ];
    for (states, status, waits) in cases {
        let mut fx = Fx::ready();
        fx.level = AutonomyLevel::NextGate;
        for (at, state) in states.iter().enumerate() {
            fx.run("t1", &format!("r{at}"), *state);
        }
        let view = fx.view();
        let item = view.item("t1").unwrap();
        assert_eq!((item.status, item.waits_after_discard), (status, waits), "{states:?}");
        let starts = status == ItemStatus::Ready && !waits;
        assert_eq!(view.auto_start.contains(&"t1".to_string()), starts, "{states:?}");
        assert_eq!(item.waits_for_slot, starts, "{states:?}");
        if waits {
            fx.store.accept_start("t1");
            assert!(fx.view().auto_start.contains(&"t1".to_string()), "{states:?}");
        }
    }
}

// FOR-FR-HWEL style guard: the item carries its HLD citation, own or of its
// feature, and is off the HLD where it cites none.
#[test]
fn an_item_carries_its_hld_citation() {
    let fx = Fx::ready();
    let view = fx.view();
    assert_eq!(view.item("t1").unwrap().hld, ["A-1"]);
    assert!(!view.item("t1").unwrap().off_hld);
    assert!(view.item("d1").unwrap().off_hld);
}

// FOR-FR-MKHV, FOR-FR-NUES: the fingerprint of a feature changes with its
// name, description, stories, and HLD citation, and not with its order,
// edges, priority, release, or parent.
#[test]
fn feature_fingerprint_reads_the_scope_alone() {
    let d = plan();
    let f = d.items.iter().find(|i| i.id == "f1").unwrap().clone();
    let base = feature_fingerprint(&f, "Given a story");
    let mut moved = f.clone();
    moved.parent_id = None;
    moved.priority = Some(crate::flow_validation::model::Priority::High);
    moved.release = Some("2.0".into());
    assert_eq!(feature_fingerprint(&moved, "Given a story"), base);
    assert_ne!(feature_fingerprint(&f, "Given another story"), base);
    let mut renamed = f.clone();
    renamed.name = "F1b".into();
    assert_ne!(feature_fingerprint(&renamed, "Given a story"), base);
    let mut described = f.clone();
    described.description = Some("more".into());
    assert_ne!(feature_fingerprint(&described, "Given a story"), base);
    let mut cited = f.clone();
    cited.hld = Some(vec!["A-2".into()]);
    assert_ne!(feature_fingerprint(&cited, "Given a story"), base);
}

// FOR-FR-PGML, FOR-FR-NUES: the fingerprint of a task changes with its name
// and the text of its task alone.
#[test]
fn task_fingerprint_reads_the_name_and_the_task() {
    let d = plan();
    let t = d.items.iter().find(|i| i.id == "t1").unwrap().clone();
    let base = task_fingerprint(&t, "hash-1");
    let mut moved = t.clone();
    moved.parent_id = None;
    moved.priority = Some(crate::flow_validation::model::Priority::Low);
    assert_eq!(task_fingerprint(&moved, "hash-1"), base);
    assert_ne!(task_fingerprint(&t, "hash-2"), base);
    let mut renamed = t.clone();
    renamed.name = "T1b".into();
    assert_ne!(task_fingerprint(&renamed, "hash-1"), base);
}

// FOR-FR-BIPY, FOR-FR-VCOV: a run that restart made from a run of the
// record, and a run on the task branch that the record does not list, join
// the record in instant order; a merge run does not.
#[test]
fn runs_of_a_record_are_adopted() {
    let mut store = StateFile::default();
    store.tasks.push(ItemWorkRecord {
        item_id: "t1".into(),
        stream_id: Some("s1".into()),
        runs: vec!["r1".into()],
        ..ItemWorkRecord::default()
    });
    let mut runs = HashMap::new();
    let fact = |at: &str, stream: &str, from: Option<&str>, merge: bool| RunFact {
        state: S::Queued,
        updated_at: at.into(),
        stream_id: stream.into(),
        restarted_from: from.map(str::to_string),
        is_merge: merge,
        ..RunFact::default()
    };
    runs.insert("r1".into(), fact("1", "s1", None, false));
    runs.insert("r3".into(), fact("3", "s1", None, false));
    runs.insert("r2".into(), fact("2", "other", Some("r1"), false));
    runs.insert("mr".into(), fact("4", "s1", None, true));
    runs.insert("x".into(), fact("5", "s9", None, false));
    assert!(super::snapshot::adopt_runs(&mut store, &runs));
    assert_eq!(store.tasks[0].runs, ["r1", "r2", "r3"]);
    assert!(!super::snapshot::adopt_runs(&mut store, &runs), "nothing more to adopt");
}

// HLI-FR-KMWT, FOR-FR-ZNDW: the latest hash, by approval or by review, is
// the recorded one.
#[test]
fn the_latest_recorded_hash_wins() {
    let mut store = StateFile::default();
    store.approvals.push(Approval {
        item_id: "t1".into(),
        fingerprint: "fp".into(),
        hld_hashes: [("A-1".to_string(), "old".to_string())].into(),
        at: "2026-01-01T00:00:00Z".into(),
    });
    assert_eq!(store.recorded_hash("t1", "A-1").as_deref(), Some("old"));
    store.reviews.push(super::store::HldReview {
        item_id: "t1".into(),
        hld_hashes: [("A-1".to_string(), "new".to_string())].into(),
        at: "2026-02-01T00:00:00Z".into(),
    });
    assert_eq!(store.recorded_hash("t1", "A-1").as_deref(), Some("new"));
    assert_eq!(store.recorded_hash("t1", "A-9"), None);
}
