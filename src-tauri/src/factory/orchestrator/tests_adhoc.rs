//! The tests of the ad-hoc items of the orchestrator
//! (`FOR-factory-orchestrator.md` FOR-FR-VSBY to FOR-FR-AIUJ), with a fake
//! seam.

use super::model::{ApprovalState, FactoryItem, FactoryItemKind, Hold, ItemStatus, QueueStep};
use super::ops_adhoc::add_adhoc_impl;
use super::ops_control::{get_state_impl, pause_impl, preview_impl, set_autonomy_impl};
use super::ops_items::{approve_impl, link_task_text_impl, revoke_impl, set_profile_impl};
use super::start::{start_due, start_factory_runs_impl};
use super::store::{home, load, StateFile};
use super::tests_fake::{flow_harness, openspec_changes, FakeEffects};
use crate::delivery::github::tests::fake::Harness;
use crate::factory::hld::TaskText;
use crate::factory::orchestrator::model::{AutonomyScope, PauseReason, ProfileRole};
use crate::factory::FactoryError;
use crate::graduation::GraduationRunState as S;
use crate::logging::BUFFER;
use crate::project_settings::factory_settings::AutonomyLevel;

fn new_draft(h: &Harness, name: &str) -> String {
    crate::tasks::create_task_impl(&h.root(), Some(name), None).unwrap().task.id
}

fn add(h: &Harness, fx: &FakeEffects, task: &str, name: &str) -> Result<FactoryItem, FactoryError> {
    add_adhoc_impl(&h.handle(), &BUFFER, fx, task, name, None)
}

fn state_of(h: &Harness, fx: &FakeEffects) -> super::model::FactoryState {
    get_state_impl(&h.handle(), &BUFFER, fx).unwrap()
}

fn item(h: &Harness, fx: &FakeEffects, id: &str) -> FactoryItem {
    state_of(h, fx).items.into_iter().find(|i| i.item_id == id).unwrap()
}

fn stored(h: &Harness) -> StateFile {
    load(&home(&h.handle()).unwrap()).unwrap()
}

// FOR-FR-VSBY, FOR-FR-DQKL, FOR-FR-JZSS, FOR-FR-HYDQ, FOR-FR-SJGA: a new
// ad-hoc item is `AH-1`, approved in the same write, `ready`, off the HLD,
// at the project level, and it waits on nothing. The next one is `AH-2`.
#[test]
fn creation_approves_the_item() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    let task = new_draft(&h, "Work");
    let created = add(&h, &fx, &task, "  Fix the logo  ").unwrap();
    assert_eq!(created.item_id, "AH-1");
    assert_eq!(created.kind, FactoryItemKind::Adhoc);
    assert_eq!(created.name.as_deref(), Some("Fix the logo"));
    assert_eq!(created.approval, ApprovalState::Approved);
    assert!(created.approved_at.is_some());
    assert_eq!(created.status, ItemStatus::Ready);
    assert_eq!(created.task_text, Some(TaskText::Task { task_id: task.clone() }));
    assert!(created.off_hld && created.hld.is_empty() && created.waits_on.is_empty());
    assert!(!created.delivered_outside);
    assert_eq!(created.level, AutonomyLevel::Step);
    assert!(created.runs.is_empty() && created.latest_run.is_none());
    let record = stored(&h);
    assert_eq!(record.adhoc.len(), 1);
    assert_eq!(record.adhoc[0].task_id, task);
    assert_eq!(record.approval("AH-1").map(|a| a.hld_hashes.len()), Some(0));
    let second = add(&h, &fx, &new_draft(&h, "Other"), "Second").unwrap();
    assert_eq!(second.item_id, "AH-2");
    let state = state_of(&h, &fx);
    let ids: Vec<&str> = state.items.iter().map(|i| i.item_id.as_str()).collect();
    assert_eq!(ids, ["f1", "t1", "t2", "d1", "AH-1", "AH-2"]);
}

// FOR-FR-VSBY, FOR-FR-JZSS: the wire shape of an ad-hoc item, as the work
// queue and the factory floor read it.
#[test]
fn the_wire_shape_of_an_adhoc_item() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    let task = new_draft(&h, "Work");
    add(&h, &fx, &task, "Fix").unwrap();
    let wire = serde_json::to_value(item(&h, &fx, "AH-1")).unwrap();
    assert_eq!(wire["itemId"], "AH-1");
    assert_eq!(wire["kind"], "adhoc");
    assert_eq!(wire["name"], "Fix");
    assert_eq!(wire["approval"], "approved");
    assert_eq!(wire["status"], "ready");
    assert_eq!(wire["taskText"], serde_json::json!({ "kind": "task", "taskId": task }));
    assert_eq!(wire["offHld"], true);
    assert_eq!(wire["deliveredOutside"], false);
    assert_eq!(wire["waitsOn"], serde_json::json!([]));
    assert!(wire["taskBranch"].is_null() && wire["latestRun"].is_null());
    // A plan item has the field `name` with no value.
    let plan_wire = serde_json::to_value(item(&h, &fx, "t1")).unwrap();
    assert!(plan_wire["name"].is_null());
    let home = home(&h.handle()).unwrap();
    let text = home.dir.read_text(home.state_path()).unwrap();
    let file: serde_json::Value = serde_json::from_str(&text).expect("the state file is JSON");
    assert_eq!(file["adhoc"][0]["id"], "AH-1");
    assert_eq!(file["adhoc"][0]["draftId"], task);
    assert!(file["adhoc"][0]["openspecChange"].is_null());
    assert!(file["adhoc"][0]["createdAt"].is_string());
}

// FOR-FR-JZSS: a state file with no `adhoc` list reads as an empty list, and
// a state with ad-hoc items survives a write and a read.
#[test]
fn the_store_reads_an_old_file_and_round_trips() {
    let old: StateFile = serde_json::from_str(r#"{ "version": 1, "approvals": [] }"#).unwrap();
    assert!(old.adhoc.is_empty());
    let h = flow_harness();
    let fx = FakeEffects::default();
    // An old file on disk, written before the list existed.
    let home = home(&h.handle()).unwrap();
    home.dir.write_text_atomic(home.state_path(), r#"{ "version": 1, "tasks": [] }"#).unwrap();
    assert!(state_of(&h, &fx).items.iter().all(|i| i.kind != FactoryItemKind::Adhoc));
    let task = new_draft(&h, "Work");
    add_adhoc_impl(&h.handle(), &BUFFER, &fx, &task, "Fix", Some("fix-logo".into())).unwrap();
    let again = stored(&h);
    assert_eq!(again.adhoc[0].openspec_change.as_deref(), Some("fix-logo"));
    assert_eq!(
        serde_json::from_str::<StateFile>(&serde_json::to_string(&again).unwrap()).unwrap(),
        again
    );
    assert_eq!(again.next_adhoc_id(), "AH-2");
}

// FOR-FR-YOFQ: an unknown task, a blank name, and a change name that is not
// valid are refused, and a refused call writes nothing. A task that is an
// ad-hoc item already, and a task that a run holds, are refused too.
#[test]
fn refusals_write_nothing() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    let task = new_draft(&h, "Work");
    let code = |r: Result<FactoryItem, FactoryError>| r.unwrap_err().code;
    assert_eq!(code(add(&h, &fx, "task-none", "Name")), "unknown_task");
    assert_eq!(code(add(&h, &fx, &task, "   ")), "blank_name");
    let bad = add_adhoc_impl(&h.handle(), &BUFFER, &fx, &task, "Name", Some("Not Valid".into()));
    assert_eq!(code(bad), "invalid_change_name");
    assert!(stored(&h).adhoc.is_empty() && stored(&h).approvals.is_empty());
    add(&h, &fx, &task, "Name").unwrap();
    let before = stored(&h);
    assert_eq!(code(add(&h, &fx, &task, "Again")), "task_already_adhoc");
    assert_eq!(stored(&h), before);

    let held = new_draft(&h, "Held");
    let app = h.handle();
    let mut run =
        crate::graduation::GraduationRun::new_for_test("g1", &held, "2026-12-01T09:00:00Z");
    run.project_key = super::store::home(&app).unwrap().project_key;
    crate::graduation::save_run(&app, &mut run).unwrap();
    assert_eq!(code(add(&h, &fx, &held, "Held")), "task_locked_by_graduation");
    assert_eq!(stored(&h), before);
}

// FOR-FR-HYDQ, FOR-FR-LPTX, FOR-FR-QIHM, FOR-FR-WGVT: a change of the task
// text makes the item `scope_changed` and `not_approved`; an approval with the
// current revision approves it again; a revoke removes the approval.
#[test]
fn the_task_text_decides_the_approval() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    let created = crate::tasks::create_task_impl(&h.root(), Some("Work"), None).unwrap();
    add(&h, &fx, &created.task.id, "Fix").unwrap();
    crate::tasks::save_task_file_impl(&h.root(), &created.task.id, &created.file, "New text\n")
        .unwrap();
    let changed = item(&h, &fx, "AH-1");
    assert_eq!(changed.approval, ApprovalState::ScopeChanged);
    assert_eq!(changed.status, ItemStatus::NotApproved);
    let revision = state_of(&h, &fx).plan_revision;
    let again = approve_impl(&h.handle(), &BUFFER, &fx, "AH-1", &revision).unwrap();
    assert_eq!((again.approval, again.status), (ApprovalState::Approved, ItemStatus::Ready));
    let revoked = revoke_impl(&h.handle(), &BUFFER, &fx, "AH-1").unwrap();
    assert_eq!(
        (revoked.approval, revoked.status),
        (ApprovalState::Proposed, ItemStatus::NotApproved)
    );
    let stale = approve_impl(&h.handle(), &BUFFER, &fx, "AH-1", "stale").unwrap_err();
    assert_eq!(stale.code, "stale_plan");
}

// FOR-FR-SDXP, FOR-FR-KNKB, FOR-FR-TFKN: a link on an ad-hoc item is refused
// with `not_approvable`; a profile is stored and keeps the approval.
#[test]
fn a_link_is_refused_and_a_profile_is_kept() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    add(&h, &fx, &new_draft(&h, "Work"), "Fix").unwrap();
    let task_text = TaskText::Openspec { change: "c-t1".into() };
    let err = link_task_text_impl(&h.handle(), &BUFFER, &fx, "AH-1", task_text).unwrap_err();
    assert_eq!(err.code, "not_approvable");
    let set = set_profile_impl(
        &h.handle(),
        &BUFFER,
        &fx,
        "AH-1",
        ProfileRole::Review,
        Some("strict".into()),
    )
    .unwrap();
    assert_eq!(set.profiles.review.as_deref(), Some("strict"));
    assert_eq!(set.approval, ApprovalState::Approved);
}

// FOR-FR-AIUJ, FOR-FR-EHHU, FOR-FR-XJBO, FOR-FR-BIPY: `start_factory_runs`
// starts the item as a task of the plan: a task branch, a task run with the change
// name, and the run in the task record.
#[test]
fn start_starts_an_adhoc_item_as_a_task() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    openspec_changes(&h, &["fix-logo"]);
    let task = new_draft(&h, "Work");
    let app = h.handle();
    add_adhoc_impl(&app, &BUFFER, &fx, &task, "Fix", Some("fix-logo".into())).unwrap();
    let result = start_factory_runs_impl(&app, &BUFFER, &fx, vec!["AH-1".into()], vec![]).unwrap();
    assert_eq!(result.started, ["AH-1"]);
    assert_eq!(
        fx.calls(),
        ["branch AH-1".to_string(), format!("task {task} on s-AH-1-1 as fix-logo")]
    );
    let started = item(&h, &fx, "AH-1");
    assert_eq!(started.status, ItemStatus::Running);
    assert_eq!(started.runs, ["run-1"]);
    assert_eq!(started.task_branch.as_deref(), Some("factory-AH-1"));
    assert_eq!(started.latest_run.as_ref().map(|r| r.run_id.as_str()), Some("run-1"));
    // FOR-FR-VCOV: a second start starts nothing.
    let again = start_factory_runs_impl(&app, &BUFFER, &fx, vec!["AH-1".into()], vec![]).unwrap();
    assert_eq!(again.refused[0].reason, "running");
    fx.set_run("run-1", S::Completed);
    assert_eq!(item(&h, &fx, "AH-1").status, ItemStatus::AwaitingMerge);
    fx.set_run("run-1", S::Failed);
    assert_eq!(item(&h, &fx, "AH-1").status, ItemStatus::Failed);
}

// FOR-FR-AIUJ: an item with no change name starts a plain task run.
#[test]
fn start_with_no_change_name_starts_a_plain_task_run() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    let task = new_draft(&h, "Work");
    add(&h, &fx, &task, "Fix").unwrap();
    start_factory_runs_impl(&h.handle(), &BUFFER, &fx, vec!["AH-1".into()], vec![]).unwrap();
    assert_eq!(fx.calls()[1], format!("task {task} on s-AH-1-1"));
}

// FOR-FR-AIUJ, FOR-FR-QJMR, FOR-FR-OEMA: the pause stops the start of an
// ad-hoc item as it stops a task.
#[test]
fn the_pause_stops_an_adhoc_start() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    add(&h, &fx, &new_draft(&h, "Work"), "Fix").unwrap();
    let app = h.handle();
    pause_impl(&app, &BUFFER, &fx, PauseReason::Author).unwrap();
    let result = start_factory_runs_impl(&app, &BUFFER, &fx, vec!["AH-1".into()], vec![]).unwrap();
    assert!(result.started.is_empty());
    assert_eq!(result.refused[0].reason, "paused");
    assert!(fx.calls().is_empty());
}

// FOR-FR-RGWB, FOR-FR-OEMA: an ad-hoc item that is held for a task is `held`
// until the task is merged; a plan item that is held for an ad-hoc item is
// `held` until the ad-hoc item is merged.
#[test]
fn holds_apply_to_adhoc_items() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    let app = h.handle();
    add(&h, &fx, &new_draft(&h, "Work"), "Fix").unwrap();
    let hold = Hold { item_id: "AH-1".into(), until: vec!["t1".into()], ..Hold::default() };
    let result =
        start_factory_runs_impl(&app, &BUFFER, &fx, vec!["AH-1".into()], vec![hold]).unwrap();
    assert_eq!(result.held, ["AH-1"]);
    let held = item(&h, &fx, "AH-1");
    assert_eq!((held.status, held.held_for.clone()), (ItemStatus::Held, vec!["t1".to_string()]));
    assert!(fx.calls().is_empty());
    // The merge of the task ends the hold: the item is ready again.
    let task_text = TaskText::Openspec { change: "c-t1".into() };
    link_task_text_impl(&app, &BUFFER, &fx, "t1", task_text).unwrap();
    for id in ["f1", "t1"] {
        approve_impl(&app, &BUFFER, &fx, id, &state_of(&h, &fx).plan_revision).unwrap();
    }
    super::store::update(&home(&app).unwrap(), |state| {
        state.task_mut("t1").merged = true;
        Ok(())
    })
    .unwrap();
    assert_eq!(item(&h, &fx, "t1").status, ItemStatus::Merged);
    assert_eq!(item(&h, &fx, "AH-1").status, ItemStatus::Ready);
    // A plan item that is held for the ad-hoc item is held until it is merged.
    let hold = Hold { item_id: "d1".into(), until: vec!["AH-1".into()], ..Hold::default() };
    let task_text = TaskText::Openspec { change: "c-d1".into() };
    link_task_text_impl(&app, &BUFFER, &fx, "d1", task_text).unwrap();
    approve_impl(&app, &BUFFER, &fx, "d1", &state_of(&h, &fx).plan_revision).unwrap();
    let result =
        start_factory_runs_impl(&app, &BUFFER, &fx, vec!["d1".into()], vec![hold]).unwrap();
    assert_eq!(result.held, ["d1"]);
    assert_eq!(item(&h, &fx, "d1").status, ItemStatus::Held);
}

// FOR-FR-HYDQ, FOR-FR-SPOQ, FOR-FR-KOML: the level of an ad-hoc item is the
// project level. At `next_gate` the orchestrator starts it; at `step` it does
// not.
#[test]
fn the_autonomy_of_the_project_decides_the_auto_start() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    let app = h.handle();
    add(&h, &fx, &new_draft(&h, "Work"), "Fix").unwrap();
    assert!(start_due(&app, &BUFFER, &fx).unwrap().is_empty());
    set_autonomy_impl(&app, &BUFFER, &fx, AutonomyScope::Project, Some(AutonomyLevel::NextGate))
        .unwrap();
    assert_eq!(item(&h, &fx, "AH-1").level, AutonomyLevel::NextGate);
    assert_eq!(start_due(&app, &BUFFER, &fx).unwrap(), ["AH-1"]);
    assert_eq!(item(&h, &fx, "AH-1").status, ItemStatus::Running);
    // FOR-FR-GCCA: after a discard it waits for the author.
    fx.set_run("run-1", S::Discarded);
    assert!(start_due(&app, &BUFFER, &fx).unwrap().is_empty());
    assert_eq!(item(&h, &fx, "AH-1").status, ItemStatus::Ready);
}

// FOR-FR-SJGA, FOR-FR-TXHL: an ad-hoc item has the priority `normal`: it
// follows the plan items of that priority, in creation order, and comes
// before a plan item of the priority `low`. A queue change that names it is
// refused with `unknown_item`, and a preview lists it in its order.
#[test]
fn the_queue_order_places_adhoc_items_after_normal_items() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    let app = h.handle();
    add(&h, &fx, &new_draft(&h, "One"), "One").unwrap();
    add(&h, &fx, &new_draft(&h, "Two"), "Two").unwrap();
    assert_eq!(state_of(&h, &fx).order, ["t1", "t2", "d1", "AH-1", "AH-2"]);
    let low = vec![QueueStep::SetPriority {
        item_id: "d1".into(),
        priority: crate::flow_validation::model::Priority::Low,
    }];
    assert_eq!(
        preview_impl(&app, &BUFFER, &fx, low).unwrap().order,
        ["t1", "t2", "AH-1", "AH-2", "d1"]
    );
    let high = vec![QueueStep::SetPriority {
        item_id: "d1".into(),
        priority: crate::flow_validation::model::Priority::High,
    }];
    assert_eq!(
        preview_impl(&app, &BUFFER, &fx, high).unwrap().order,
        ["d1", "t1", "t2", "AH-1", "AH-2"]
    );
    for step in [
        QueueStep::SetPriority {
            item_id: "AH-1".into(),
            priority: crate::flow_validation::model::Priority::High,
        },
        QueueStep::AddEdge { from: "AH-1".into(), to: "t1".into() },
        QueueStep::AddEdge { from: "t1".into(), to: "AH-2".into() },
        QueueStep::Move { item_id: "AH-1".into(), container_id: "m1".into() },
    ] {
        let err = preview_impl(&app, &BUFFER, &fx, vec![step]).unwrap_err();
        assert_eq!(err.code, "unknown_item");
    }
    // A change of the plan resets no ad-hoc approval.
    let none = preview_impl(&app, &BUFFER, &fx, Vec::new()).unwrap();
    assert!(none.approvals_reset.is_empty());
}

// FOR-FR-AIUJ, SPL-FR-VSIM: no milestone limit or release limit gates an
// ad-hoc item, because it has no milestone.
#[test]
fn no_limit_of_a_milestone_gates_an_adhoc_item() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    add(&h, &fx, &new_draft(&h, "Work"), "Fix").unwrap();
    let snapshot = super::snapshot::Snapshot::take(&h.handle(), &fx).unwrap();
    assert!(!snapshot.gated.contains("AH-1"));
}
