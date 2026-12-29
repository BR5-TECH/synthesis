//! The tests of the holds (FOR-FR-RGWB, FOR-FR-OEMA), of the starts that the
//! orchestrator makes by itself (FOR-FR-KOML), of a task start
//! (FOR-FR-XJBO), and of done work outside the Factory (FOR-FR-AZFH), with a
//! fake seam (`FOR-factory-orchestrator.md`).

use super::model::{AutonomyScope, Hold, ItemStatus, PauseReason, Refused};
use super::ops_control::{get_state_impl, pause_impl, set_autonomy_impl};
use super::ops_items::{approve_impl, link_task_text_impl};
use super::recompute::recompute_impl;
use super::start::{start_due, start_factory_runs_impl};
use super::store::{home, load, update};
use super::tests_fake::{flow_harness, FakeEffects};
use crate::delivery::github::tests::fake::{issue, Harness};
use crate::factory::hld::TaskText;
use crate::factory::spend::model::{SpendLimit, SpendScope};
use crate::graduation::GraduationRunState as S;
use crate::logging::BUFFER;
use crate::project_settings::factory_settings::AutonomyLevel;

fn rev(h: &Harness, fx: &FakeEffects) -> String {
    get_state_impl(&h.handle(), &BUFFER, fx).unwrap().plan_revision
}

/// Approve `f1`, and link and approve `t1`, `t2`, and `d1`.
pub(crate) fn ready(h: &Harness, fx: &FakeEffects) {
    let app = h.handle();
    for id in ["t1", "t2", "d1"] {
        let task_text = TaskText::Openspec { change: format!("c-{id}") };
        link_task_text_impl(&app, &BUFFER, fx, id, task_text).unwrap();
    }
    for id in ["f1", "t1", "t2", "d1"] {
        approve_impl(&app, &BUFFER, fx, id, &rev(h, fx)).unwrap();
    }
}

pub(crate) fn status(h: &Harness, fx: &FakeEffects, id: &str) -> ItemStatus {
    let state = get_state_impl(&h.handle(), &BUFFER, fx).unwrap();
    state.items.iter().find(|i| i.item_id == id).unwrap().status
}

fn refused(id: &str, reason: &str) -> Refused {
    Refused { item_id: id.into(), reason: reason.into() }
}

fn holds(h: &Harness) -> Vec<String> {
    let state = load(&home(&h.handle()).unwrap()).unwrap();
    state.holds.iter().map(|h| h.item_id.clone()).collect()
}

fn hold(item: &str, until: &str) -> Vec<Hold> {
    vec![Hold { item_id: item.into(), until: vec![until.into()], ..Hold::default() }]
}

/// Record `t1` as merged, with a completed run.
fn merge_t1(h: &Harness, fx: &FakeEffects) {
    fx.set_run("run-1", S::Completed);
    update(&home(&h.handle()).unwrap(), |s| {
        s.task_mut("t1").merged = true;
        Ok(())
    })
    .unwrap();
}

// FOR-FR-RGWB: a hold goes only with the start of its item. Where the start
// of a held item whose hold ended is refused, the hold stays and the next
// pass tries the item again.
#[test]
fn a_refused_start_keeps_the_hold_for_the_next_pass() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    ready(&h, &fx);
    let app = h.handle();
    let result =
        start_factory_runs_impl(&app, &BUFFER, &fx, vec!["t1".into()], hold("d1", "t1")).unwrap();
    assert_eq!(result.held, ["d1"]);
    merge_t1(&h, &fx);
    *fx.refuse_start.lock().unwrap() = Some("image_unavailable: x".into());
    assert!(start_due(&app, &BUFFER, &fx).unwrap().is_empty());
    assert_eq!(holds(&h), ["d1"], "the refused item keeps its hold");
    *fx.refuse_start.lock().unwrap() = None;
    assert_eq!(start_due(&app, &BUFFER, &fx).unwrap(), ["d1"], "the next pass starts it");
    assert!(holds(&h).is_empty());
    assert_eq!(status(&h, &fx, "d1"), ItemStatus::Running);
}

// FOR-FR-OEMA, FOR-FR-RGWB: while paused, a hold is refused with `paused`
// and is not stored.
#[test]
fn a_hold_while_paused_is_refused_and_not_stored() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    ready(&h, &fx);
    let app = h.handle();
    pause_impl(&app, &BUFFER, &fx, PauseReason::Author).unwrap();
    let result =
        start_factory_runs_impl(&app, &BUFFER, &fx, vec!["t1".into()], hold("d1", "t1")).unwrap();
    assert_eq!(result.refused, [refused("d1", "paused"), refused("t1", "paused")]);
    assert!(result.held.is_empty());
    assert!(holds(&h).is_empty());
    assert!(fx.calls().is_empty());
}

// FOR-FR-RGWB: a hold is recorded only for an item that can be held. A hold
// of an item that is `not_approved` or `running` is refused with its status.
#[test]
fn a_hold_of_an_item_that_cannot_be_held_is_refused_with_its_status() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    let app = h.handle();
    let task_text = TaskText::Openspec { change: "c-d1".into() };
    link_task_text_impl(&app, &BUFFER, &fx, "d1", task_text).unwrap();
    let result = start_factory_runs_impl(&app, &BUFFER, &fx, vec![], hold("d1", "t1")).unwrap();
    assert_eq!(result.refused, [refused("d1", "not_approved")]);
    ready(&h, &fx);
    start_factory_runs_impl(&app, &BUFFER, &fx, vec!["d1".into()], vec![]).unwrap();
    let result = start_factory_runs_impl(&app, &BUFFER, &fx, vec![], hold("d1", "t1")).unwrap();
    assert_eq!(result.refused, [refused("d1", "running")]);
    assert!(holds(&h).is_empty());
}

// FOR-FR-RGWB, SPL-FR-VSIM: a held item whose hold ended does not start while
// the cost gate holds its milestone, and its hold stays. When the limit goes,
// the next pass starts it.
#[test]
fn a_gated_held_item_keeps_its_hold() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    ready(&h, &fx);
    let app = h.handle();
    let result = start_factory_runs_impl(&app, &BUFFER, &fx, vec![], hold("t1", "d1")).unwrap();
    assert_eq!(result.held, ["t1"]);
    let scope = SpendScope::Milestone { item_id: "m1".into() };
    let limit = SpendLimit { money: None, tokens: Some(1) };
    crate::factory::spend::ops::set_limit_impl(&app, &BUFFER, scope.clone(), Some(limit)).unwrap();
    let record = crate::factory::spend::model::SpendRecord {
        at: "2026-01-01T00:00:00Z".into(),
        turn: crate::factory::spend::model::TurnKind::Work,
        run_id: Some("other".into()),
        item_id: Some("t9".into()),
        conversation_id: None,
        milestone: Some("m1".into()),
        release: None,
        input: 1,
        output: 1,
        money: None,
    };
    crate::factory::spend::ledger::append(&home(&app).unwrap(), &record).unwrap();
    start_factory_runs_impl(&app, &BUFFER, &fx, vec!["d1".into()], vec![]).unwrap();
    fx.set_run("run-1", S::Completed);
    update(&home(&app).unwrap(), |s| {
        s.task_mut("d1").merged = true;
        Ok(())
    })
    .unwrap();
    assert!(start_due(&app, &BUFFER, &fx).unwrap().is_empty(), "the cost gate");
    assert_eq!(holds(&h), ["t1"]);
    crate::factory::spend::ops::set_limit_impl(&app, &BUFFER, scope, None).unwrap();
    assert_eq!(start_due(&app, &BUFFER, &fx).unwrap(), ["t1"]);
    assert!(holds(&h).is_empty());
}

// FOR-FR-KOML: one pass starts each `ready` item of the level `next_gate`, in
// queue order, and not one item alone.
#[test]
fn one_pass_starts_each_ready_item() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    ready(&h, &fx);
    let app = h.handle();
    set_autonomy_impl(&app, &BUFFER, &fx, AutonomyScope::Project, Some(AutonomyLevel::NextGate))
        .unwrap();
    assert_eq!(start_due(&app, &BUFFER, &fx).unwrap(), ["t1", "d1"]);
    assert_eq!(
        fx.calls(),
        ["branch t1", "change c-t1 on s-t1-1", "branch d1", "change c-d1 on s-d1-2"]
    );
}

// FOR-FR-GCCA, DIB-FR-RRRB: a pass after a discard does not start the item again
// at `next_gate`. The item waits in the inbox, and a start of the author starts
// it.
#[test]
fn a_discarded_item_starts_again_only_by_the_author() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    ready(&h, &fx);
    let app = h.handle();
    let scope = AutonomyScope::Item { item_id: "m1".into() };
    set_autonomy_impl(&app, &BUFFER, &fx, scope, Some(AutonomyLevel::NextGate)).unwrap();
    recompute_impl(&app, &BUFFER, &fx);
    fx.set_run("run-1", S::Discarded);
    recompute_impl(&app, &BUFFER, &fx);
    assert_eq!(fx.calls(), ["branch t1", "change c-t1 on s-t1-1"], "no second run");
    assert_eq!(status(&h, &fx, "t1"), ItemStatus::Ready);
    // The inbox reads the mark from the same state.
    let inbox = crate::factory::inbox::ops::list_impl(&app, &BUFFER, &fx).unwrap();
    let starts = |i: &crate::factory::inbox::model::InboxItem| {
        i.go.as_ref().is_some_and(|go| go.starts == ["t1"])
    };
    assert!(inbox.iter().any(starts), "{inbox:?}");
    let result = start_factory_runs_impl(&app, &BUFFER, &fx, vec!["t1".into()], vec![]).unwrap();
    assert_eq!(result.started, ["t1"]);
}

// FOR-FR-RGWB, FOR-FR-GCCA: the author started an item whose hold had ended
// before a pass started it. The run removes the hold, so the hold does not
// start the item again after a discard. A hold that the author sets after the
// discard does start it.
#[test]
fn an_ended_hold_does_not_start_a_discarded_item() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    ready(&h, &fx);
    let app = h.handle();
    start_factory_runs_impl(&app, &BUFFER, &fx, vec!["t1".into()], hold("d1", "t1")).unwrap();
    merge_t1(&h, &fx);
    let result = start_factory_runs_impl(&app, &BUFFER, &fx, vec!["d1".into()], vec![]).unwrap();
    assert_eq!(result.started, ["d1"]);
    assert!(holds(&h).is_empty());
    fx.set_run("run-2", S::Discarded);
    assert!(start_due(&app, &BUFFER, &fx).unwrap().is_empty());
    start_factory_runs_impl(&app, &BUFFER, &fx, vec![], hold("d1", "t2")).unwrap();
    update(&home(&app).unwrap(), |s| {
        s.task_mut("t2").merged = true;
        Ok(())
    })
    .unwrap();
    assert_eq!(start_due(&app, &BUFFER, &fx).unwrap(), ["d1"]);
}

// FOR-FR-RGWB, FOR-FR-VCOV: a run that the author started outside the Factory,
// on the branch of a held item, removes the hold too.
#[test]
fn a_run_from_outside_the_factory_removes_the_hold() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    ready(&h, &fx);
    let app = h.handle();
    start_factory_runs_impl(&app, &BUFFER, &fx, vec!["d1".into()], vec![]).unwrap();
    fx.set_run("run-1", S::Discarded);
    start_factory_runs_impl(&app, &BUFFER, &fx, vec![], hold("d1", "t1")).unwrap();
    assert_eq!(holds(&h), ["d1"]);
    let mut outside = fx.runs.lock().unwrap()["run-1"].clone();
    outside.state = S::Working;
    fx.runs.lock().unwrap().insert("outside".into(), outside);
    start_due(&app, &BUFFER, &fx).unwrap();
    assert!(holds(&h).is_empty());
}

// FOR-FR-KOML: at `next_gate` the orchestrator stops at the merge: a
// completed run makes no merge. After the author merges, the next pass starts
// the item that waited on the merged one.
#[test]
fn next_gate_stops_at_the_pull_request_and_goes_on_after_its_merge() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    ready(&h, &fx);
    let app = h.handle();
    let scope = AutonomyScope::Item { item_id: "m1".into() };
    set_autonomy_impl(&app, &BUFFER, &fx, scope, Some(AutonomyLevel::NextGate)).unwrap();
    recompute_impl(&app, &BUFFER, &fx);
    assert_eq!(status(&h, &fx, "t1"), ItemStatus::Running);
    fx.set_run("run-1", S::Completed);
    recompute_impl(&app, &BUFFER, &fx);
    assert!(!fx.calls().iter().any(|c| c.starts_with("remove ")), "nothing merged by itself");
    assert_eq!(status(&h, &fx, "t1"), ItemStatus::AwaitingMerge);
    assert_eq!(status(&h, &fx, "t2"), ItemStatus::Waiting);
    fx.runs.lock().unwrap().get_mut("run-1").unwrap().pull_request =
        Some(super::tests_start::pull_request_in(crate::graduation::PullRequestState::Merged));
    recompute_impl(&app, &BUFFER, &fx);
    assert!(fx.calls().iter().any(|c| c.starts_with("change c-t2 on")), "{:?}", fx.calls());
    assert_eq!(status(&h, &fx, "t2"), ItemStatus::Running);
}

// FOR-FR-XJBO: an item whose text is a task starts the task run
// of that task on the task branch.
#[test]
fn a_task_task_starts_the_task_run() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    let app = h.handle();
    let task = crate::tasks::create_task_impl(&h.root(), Some("Work"), None).unwrap();
    let id = task.task.id.clone();
    let task_text = TaskText::Task { task_id: id.clone() };
    let item = link_task_text_impl(&app, &BUFFER, &fx, "d1", task_text.clone()).unwrap();
    assert_eq!(item.task_text, Some(task_text));
    approve_impl(&app, &BUFFER, &fx, "d1", &rev(&h, &fx)).unwrap();
    let result = start_factory_runs_impl(&app, &BUFFER, &fx, vec!["d1".into()], vec![]).unwrap();
    assert_eq!(result.started, ["d1"]);
    assert_eq!(fx.calls(), ["branch d1".to_string(), format!("task {id} on s-d1-1")]);
}

// FOR-FR-AZFH: a defect that the plan reports done and that has no task
// record is `merged`, also where it was never approved. A start of it is
// refused with `merged`, and the inbox does not list it.
#[test]
fn done_work_with_no_task_record_is_merged_and_never_starts() {
    let h = Harness::github_plan();
    let mut bug = issue(4, Some("Bug"));
    bug.state = "closed".into();
    h.fake.board_issue(bug, Some("Done"));
    let fx = FakeEffects::default();
    let app = h.handle();
    let state = get_state_impl(&app, &BUFFER, &fx).unwrap();
    let item = state.items.iter().find(|i| i.status == ItemStatus::Merged).expect("a merged item");
    let id = item.item_id.clone();
    let result = start_factory_runs_impl(&app, &BUFFER, &fx, vec![id.clone()], vec![]).unwrap();
    assert_eq!(result.refused, [refused(&id, "merged")]);
    assert!(fx.calls().is_empty());
    let inbox = crate::factory::inbox::ops::list_impl(&app, &BUFFER, &fx).unwrap();
    assert!(!inbox.iter().any(|i| i.item_id.as_deref() == Some(id.as_str())), "{inbox:?}");
}
