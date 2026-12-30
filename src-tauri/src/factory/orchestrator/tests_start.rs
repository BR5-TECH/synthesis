//! The tests of the starts, the holds, the pull request merge, the pass, and the queue
//! changes of the orchestrator (`FOR-factory-orchestrator.md`), with a fake
//! seam.

use super::model::{Hold, ItemStatus, QueueStep, Refused};
use super::ops_control::{apply_impl, get_state_impl, pause_impl, preview_impl, set_autonomy_impl};
use super::ops_items::{approve_impl, link_task_text_impl};
use super::recompute::{end_pass, recompute_impl, request_pass, PassState};
use super::start::{restart_item_impl, send_back_item_impl, start_due, start_factory_runs_impl};
use super::store::{home, load};
use super::tests_fake::{flow_harness, FakeEffects, FLOW};
use crate::delivery::github::tests::fake::{listen, Harness};
use crate::factory::hld::TaskText;
use crate::factory::orchestrator::model::{AutonomyScope, PauseReason};
use crate::graduation::GraduationRunState as S;
use crate::logging::BUFFER;
use crate::project_settings::factory_settings::AutonomyLevel;

fn rev(h: &Harness, fx: &FakeEffects) -> String {
    get_state_impl(&h.handle(), &BUFFER, fx).unwrap().plan_revision
}

/// Approve `f1`, and link and approve `t1`, `t2`, and `d1`.
fn ready(h: &Harness, fx: &FakeEffects) {
    let app = h.handle();
    for id in ["t1", "t2", "d1"] {
        let task_text = TaskText::Openspec { change: format!("c-{id}") };
        link_task_text_impl(&app, &BUFFER, fx, id, task_text).unwrap();
    }
    for id in ["f1", "t1", "t2", "d1"] {
        approve_impl(&app, &BUFFER, fx, id, &rev(h, fx)).unwrap();
    }
}

fn status(h: &Harness, fx: &FakeEffects, id: &str) -> ItemStatus {
    let state = get_state_impl(&h.handle(), &BUFFER, fx).unwrap();
    state.items.iter().find(|i| i.item_id == id).unwrap().status
}

fn refused(id: &str, reason: &str) -> Refused {
    Refused { item_id: id.into(), reason: reason.into() }
}

// FOR-FR-OEMA, FOR-FR-EHHU, FOR-FR-GKWB, FOR-FR-EXTD, FOR-FR-XJBO, FOR-FR-BIPY: a start
// makes a task branch, writes the edits that wait for it, starts the apply run of the task on it, and records
// both; an item that is not `ready` is refused with its status.
#[test]
fn start_starts_ready_items_on_a_task_branch() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    ready(&h, &fx);
    let app = h.handle();
    let ids = vec!["t2".to_string(), "t1".to_string(), "f1".to_string(), "zz".to_string()];
    let result = start_factory_runs_impl(&app, &BUFFER, &fx, ids, vec![]).unwrap();
    assert_eq!(result.started, ["t1"]);
    assert_eq!(
        result.refused,
        [refused("t2", "waiting"), refused("f1", "waiting"), refused("zz", "unknown_item")]
    );
    assert_eq!(fx.calls(), ["branch t1", "change c-t1 on s-t1-1"]);
    assert_eq!(*fx.written.lock().unwrap(), [("t1".into(), "s-t1-1".into(), 0)], "before the run");
    assert_eq!(*fx.refreshes.lock().unwrap(), 1, "the base is read before the branch");
    let state = load(&home(&app).unwrap()).unwrap();
    let record = state.task("t1").unwrap();
    assert_eq!(record.runs, ["run-1"]);
    assert_eq!(record.branch.as_deref(), Some("factory-t1"));
    let item = get_state_impl(&app, &BUFFER, &fx).unwrap();
    let t1 = item.items.iter().find(|i| i.item_id == "t1").unwrap();
    assert_eq!(t1.status, ItemStatus::Running);
    assert_eq!(t1.task_branch.as_deref(), Some("factory-t1"));
    // FOR-FR-VCOV: a second start of a running item starts nothing.
    let again = start_factory_runs_impl(&app, &BUFFER, &fx, vec!["t1".into()], vec![]).unwrap();
    assert_eq!(again.refused, [refused("t1", "running")]);
    assert_eq!(fx.calls().len(), 2);
}

// FOR-FR-BIPY: a new start of an item whose run was discarded keeps its
// task branch and adds to the same record.
#[test]
fn a_new_start_keeps_the_task_branch() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    ready(&h, &fx);
    let app = h.handle();
    start_factory_runs_impl(&app, &BUFFER, &fx, vec!["t1".into()], vec![]).unwrap();
    fx.set_run("run-1", S::Discarded);
    assert_eq!(status(&h, &fx, "t1"), ItemStatus::Ready);
    start_factory_runs_impl(&app, &BUFFER, &fx, vec!["t1".into()], vec![]).unwrap();
    assert_eq!(fx.calls(), ["branch t1", "change c-t1 on s-t1-1", "change c-t1 on s-t1-1"]);
    let state = load(&home(&app).unwrap()).unwrap();
    assert_eq!(state.task("t1").unwrap().runs, ["run-1", "run-2"]);
}

// FOR-FR-EMCT, FOR-FR-BIPY, FOR-FR-AQZL: a restart discards the latest run and
// starts a new one on the same task branch, in the same record. The work of a
// completed run stands, so its item is refused, and a refusal discards nothing.
#[test]
fn a_restart_replaces_the_latest_run_on_the_same_branch() {
    for (state, discards) in
        [(S::Failed, true), (S::Working, true), (S::AwaitingAuthor, true), (S::Discarded, false)]
    {
        let h = flow_harness();
        let fx = FakeEffects::default();
        ready(&h, &fx);
        let app = h.handle();
        start_factory_runs_impl(&app, &BUFFER, &fx, vec!["t1".into()], vec![]).unwrap();
        fx.set_run("run-1", state);
        assert_eq!(restart_item_impl(&app, &BUFFER, &fx, "t1").unwrap(), "run-2", "{state:?}");
        let mut calls = vec!["branch t1", "change c-t1 on s-t1-1"];
        calls.extend(discards.then_some("discard run-1"));
        calls.push("change c-t1 on s-t1-1");
        assert_eq!(fx.calls(), calls, "{state:?}");
        let store = load(&home(&app).unwrap()).unwrap();
        assert_eq!(store.task("t1").unwrap().runs, ["run-1", "run-2"]);
        assert_eq!(status(&h, &fx, "t1"), ItemStatus::Running);
        assert_eq!(*fx.refreshes.lock().unwrap(), 1, "a kept branch needs no refresh");
    }

    let h = flow_harness();
    let fx = FakeEffects::default();
    ready(&h, &fx);
    let app = h.handle();
    start_factory_runs_impl(&app, &BUFFER, &fx, vec!["t1".into()], vec![]).unwrap();
    let count = fx.calls().len();
    let code = |id: &str| restart_item_impl(&app, &BUFFER, &fx, id).unwrap_err().code;
    fx.set_run("run-1", S::Completed);
    assert_eq!(code("t1"), "awaiting_merge");
    assert_eq!(code("t2"), "waiting");
    assert_eq!(code("zz"), "unknown_item");
    fx.set_run("run-1", S::Failed);
    pause_impl(&app, &BUFFER, &fx, PauseReason::Author).unwrap();
    assert_eq!(code("t1"), "paused");
    assert_eq!(fx.calls().len(), count, "a refusal discards nothing");
    crate::factory::orchestrator::ops_control::resume_impl(&app, &BUFFER, &fx).unwrap();
    *fx.refuse_start.lock().unwrap() = Some("task_locked".into());
    assert_eq!(code("t1"), "task_locked");
    assert_eq!(status(&h, &fx, "t1"), ItemStatus::Ready, "the old run stays discarded");
}

// FOR-FR-KDSM, FOR-FR-NZEI, FOR-FR-BIPY: a send back starts a correction of the
// completed run with the text, in the same record. A restart of a correction
// that failed is the same correction, and a refused one leaves the completed run
// as the latest run. Each other item, and a pause, is refused.
#[test]
fn a_send_back_corrects_the_completed_run_and_restarts_as_a_correction() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    ready(&h, &fx);
    let app = h.handle();
    let send = |id: &str| send_back_item_impl(&app, &BUFFER, &fx, id, "Wrong label");
    assert_eq!(send("t1").unwrap_err().code, "ready");
    assert_eq!(send("zz").unwrap_err().code, "unknown_item");
    start_factory_runs_impl(&app, &BUFFER, &fx, vec!["t1".into()], vec![]).unwrap();
    fx.set_run("run-1", S::Completed);
    pause_impl(&app, &BUFFER, &fx, PauseReason::Author).unwrap();
    assert_eq!(send("t1").unwrap_err().code, "paused");
    crate::factory::orchestrator::ops_control::resume_impl(&app, &BUFFER, &fx).unwrap();
    let before = fx.calls().len();

    assert_eq!(send("t1").unwrap(), "run-2");
    assert_eq!(status(&h, &fx, "t1"), ItemStatus::Running);
    assert_eq!(send("t1").unwrap_err().code, "running");
    fx.set_run("run-2", S::Failed);
    assert_eq!(restart_item_impl(&app, &BUFFER, &fx, "t1").unwrap(), "run-3");
    assert_eq!(
        fx.calls()[before..],
        ["send back run-1: Wrong label", "discard run-2", "send back again run-2 on s-t1-1"]
    );
    let store = load(&home(&app).unwrap()).unwrap();
    assert_eq!(store.task("t1").unwrap().runs, ["run-1", "run-2", "run-3"]);

    fx.set_run("run-3", S::Failed);
    *fx.refuse_start.lock().unwrap() = Some("image_unavailable".into());
    let refused = restart_item_impl(&app, &BUFFER, &fx, "t1").unwrap_err();
    assert_eq!(refused.code, "image_unavailable");
    assert_eq!(status(&h, &fx, "t1"), ItemStatus::AwaitingMerge);
}

// GRD-FR-MXTR: a run of an item goes back through the Factory, with its limits
// and its record. A run of no item is left to the caller.
#[test]
fn a_send_back_of_a_run_reaches_the_item_that_holds_it() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    ready(&h, &fx);
    let app = h.handle();
    start_factory_runs_impl(&app, &BUFFER, &fx, vec!["t1".into()], vec![]).unwrap();
    let send =
        |run: &str| crate::factory::decided::send_back_run_of_item(&app, &fx, run, "Wrong label");
    assert_eq!(send("run-x"), None);
    assert_eq!(send("run-1"), Some(Err("running".into())));
    fx.set_run("run-1", S::Completed);
    assert_eq!(send("run-1"), Some(Ok("run-2".into())));
    let store = load(&home(&app).unwrap()).unwrap();
    assert_eq!(store.task("t1").unwrap().runs, ["run-1", "run-2"]);
}

// FOR-FR-OEMA, FOR-FR-QJMR: while paused, each item is refused with `paused`.
#[test]
fn a_pause_refuses_each_start() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    ready(&h, &fx);
    let app = h.handle();
    pause_impl(&app, &BUFFER, &fx, PauseReason::Author).unwrap();
    let result =
        start_factory_runs_impl(&app, &BUFFER, &fx, vec!["t1".into(), "d1".into()], vec![])
            .unwrap();
    assert_eq!(result.refused, [refused("t1", "paused"), refused("d1", "paused")]);
    assert!(fx.calls().is_empty());
}

// FOR-FR-OEMA, SPL-FR-VSIM: an item whose milestone limit is reached is
// refused with `cost_gate`; an item outside it starts.
#[test]
fn the_cost_gate_refuses_the_items_of_its_scope() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    ready(&h, &fx);
    let app = h.handle();
    let scope = crate::factory::spend::model::SpendScope::Milestone { item_id: "m1".into() };
    let limit = crate::factory::spend::model::SpendLimit { money: None, tokens: Some(10) };
    crate::factory::spend::ops::set_limit_impl(&app, &BUFFER, scope, Some(limit)).unwrap();
    let home = home(&app).unwrap();
    crate::factory::spend::ledger::append(
        &home,
        &crate::factory::spend::model::SpendRecord {
            at: "2026-01-01T00:00:00Z".into(),
            turn: crate::factory::spend::model::TurnKind::Work,
            run_id: Some("other".into()),
            item_id: Some("t9".into()),
            conversation_id: None,
            milestone: Some("m1".into()),
            release: None,
            input: 8,
            output: 4,
            money: None,
        },
    )
    .unwrap();
    let result =
        start_factory_runs_impl(&app, &BUFFER, &fx, vec!["t1".into(), "d1".into()], vec![])
            .unwrap();
    assert_eq!(result.started, ["d1"]);
    assert_eq!(result.refused, [refused("t1", "cost_gate")]);
}

// FOR-FR-RGWB: a held item is `held` until its items are merged; then the
// orchestrator starts it as a start would.
#[test]
fn a_held_item_starts_when_its_hold_ends() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    ready(&h, &fx);
    let app = h.handle();
    let hold = vec![Hold { item_id: "d1".into(), until: vec!["t1".into()], ..Hold::default() }];
    let result =
        start_factory_runs_impl(&app, &BUFFER, &fx, vec!["t1".into(), "d1".into()], hold).unwrap();
    assert_eq!(result.started, ["t1"]);
    assert_eq!(result.held, ["d1"]);
    assert_eq!(status(&h, &fx, "d1"), ItemStatus::Held);
    assert!(start_due(&app, &BUFFER, &fx).unwrap().is_empty(), "t1 is not merged");
    fx.set_run("run-1", S::Completed);
    super::store::update(&home(&app).unwrap(), |s| {
        s.task_mut("t1").merged = true;
        Ok(())
    })
    .unwrap();
    assert_eq!(start_due(&app, &BUFFER, &fx).unwrap(), ["d1"]);
    let state = load(&home(&app).unwrap()).unwrap();
    assert!(state.holds.is_empty());
    assert_eq!(status(&h, &fx, "d1"), ItemStatus::Running);
}

// FOR-FR-RGWB: a hold for items that are already merged holds nothing.
#[test]
fn a_hold_of_finished_items_starts_at_once() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    ready(&h, &fx);
    let app = h.handle();
    let hold = vec![Hold { item_id: "d1".into(), until: vec!["gone".into()], ..Hold::default() }];
    let result = start_factory_runs_impl(&app, &BUFFER, &fx, vec!["d1".into()], hold).unwrap();
    assert_eq!(result.started, ["d1"]);
    assert!(result.held.is_empty());
}

// FOR-FR-KOML: at `next_gate` the orchestrator starts each `ready` item in
// queue order, and stops at each gate: nothing while paused.
#[test]
fn next_gate_starts_ready_items_by_itself() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    ready(&h, &fx);
    let app = h.handle();
    let scope = AutonomyScope::Item { item_id: "m1".into() };
    set_autonomy_impl(&app, &BUFFER, &fx, scope, Some(AutonomyLevel::NextGate)).unwrap();
    pause_impl(&app, &BUFFER, &fx, PauseReason::Author).unwrap();
    assert!(start_due(&app, &BUFFER, &fx).unwrap().is_empty(), "paused");
    super::ops_control::resume_impl(&app, &BUFFER, &fx).unwrap();
    assert_eq!(start_due(&app, &BUFFER, &fx).unwrap(), ["t1"], "t2 waits, d1 is at step");
    assert!(start_due(&app, &BUFFER, &fx).unwrap().is_empty(), "no item starts twice");
}

/// The pull request of a run, in `state`, as the run store holds it.
pub(super) fn pull_request_in(
    state: crate::graduation::PullRequestState,
) -> crate::graduation::RunPullRequest {
    crate::graduation::RunPullRequest {
        number: 12,
        url: "https://github.com/o/r/pull/12".into(),
        state,
        head: "synthesis-work/stream/factory-t1".into(),
        base: "main".into(),
        created_at: "2026-11-10T10:00:00Z".into(),
        state_checked_at: "2026-11-10T11:00:00Z".into(),
    }
}

// FOR-FR-FASX, FOR-FR-OANR, FOR-FR-BIPY: a completed item is `awaiting_merge`
// while its pull request is open or closed. When the pull request reads
// `merged`, the pass records the item as merged with the pull request in its
// task record, removes the task branch, and unblocks the item that waits.
#[test]
fn a_merged_pull_request_merges_the_item_and_removes_the_branch() {
    use crate::graduation::PullRequestState as P;
    let h = flow_harness();
    let fx = FakeEffects::default();
    ready(&h, &fx);
    let app = h.handle();
    start_factory_runs_impl(&app, &BUFFER, &fx, vec!["t1".into()], vec![]).unwrap();
    fx.set_run("run-1", S::Completed);
    for state in [P::Open, P::Closed] {
        fx.runs.lock().unwrap().get_mut("run-1").unwrap().pull_request =
            Some(pull_request_in(state));
        recompute_impl(&app, &BUFFER, &fx);
        assert_eq!(status(&h, &fx, "t1"), ItemStatus::AwaitingMerge, "{state:?}");
        let record = load(&home(&app).unwrap()).unwrap().task("t1").cloned().unwrap();
        assert!(!record.merged && record.branch.is_some(), "{state:?}");
    }
    fx.runs.lock().unwrap().get_mut("run-1").unwrap().pull_request =
        Some(pull_request_in(P::Merged));
    recompute_impl(&app, &BUFFER, &fx);

    assert!(fx.calls().contains(&"remove s-t1-1".to_string()), "{:?}", fx.calls());
    let record = load(&home(&app).unwrap()).unwrap().task("t1").cloned().unwrap();
    assert!(record.merged && record.branch.is_none() && record.stream_id.is_none());
    assert_eq!(record.pull_request.map(|p| p.state), Some(P::Merged));
    assert_eq!(status(&h, &fx, "t1"), ItemStatus::Merged);
    assert_eq!(status(&h, &fx, "t2"), ItemStatus::Ready, "the wait is over");
}

// FOR-FR-OANR: a run with a `pr_note` and no pull request keeps the item
// `awaiting_merge` and its task branch.
#[test]
fn a_completed_run_with_no_pull_request_keeps_the_item_waiting() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    ready(&h, &fx);
    let app = h.handle();
    start_factory_runs_impl(&app, &BUFFER, &fx, vec!["t1".into()], vec![]).unwrap();
    fx.set_run("run-1", S::Completed);
    recompute_impl(&app, &BUFFER, &fx);
    assert_eq!(status(&h, &fx, "t1"), ItemStatus::AwaitingMerge);
    let record = load(&home(&app).unwrap()).unwrap().task("t1").cloned().unwrap();
    assert!(!record.merged && record.branch.is_some());
    assert!(!fx.calls().iter().any(|c| c.starts_with("remove ")));
}

// FOR-FR-VCOV: after a restart, a run on the task branch that the record
// did not get to list belongs to it again, and the item does not start twice.
#[test]
fn a_pass_adopts_the_runs_of_a_task_branch() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    ready(&h, &fx);
    let app = h.handle();
    start_factory_runs_impl(&app, &BUFFER, &fx, vec!["t1".into()], vec![]).unwrap();
    super::store::update(&home(&app).unwrap(), |s| {
        s.task_mut("t1").runs.clear();
        Ok(())
    })
    .unwrap();
    recompute_impl(&app, &BUFFER, &fx);
    assert_eq!(load(&home(&app).unwrap()).unwrap().task("t1").unwrap().runs, ["run-1"]);
    assert_eq!(status(&h, &fx, "t1"), ItemStatus::Running);
}

// FOR-FR-DBTP, FOR-FR-NUES: a preview gives the new order and the overlaps
// that the change adds and removes, resets no approval, and writes nothing.
#[test]
fn preview_shows_the_order_and_the_overlaps() {
    let h = flow_harness();
    let mut body = super::tests_fake::plan_body();
    body["items"][2]["footprint"] = serde_json::json!(["src/"]);
    body["items"][4]["footprint"] = serde_json::json!(["src/a.rs"]);
    h.write(FLOW, &body.to_string());
    let fx = FakeEffects::default();
    ready(&h, &fx);
    let app = h.handle();
    let before = h.read(FLOW);
    let change = vec![QueueStep::AddEdge { from: "d1".into(), to: "t1".into() }];
    let preview = preview_impl(&app, &BUFFER, &fx, change).unwrap();
    assert_eq!(preview.order, ["d1", "t1", "t2"]);
    assert_eq!(preview.removed_overlaps.len(), 1, "d1 and t1 no longer run together");
    assert!(preview.added_overlaps.is_empty());
    assert!(preview.approvals_reset.is_empty());
    assert_eq!(h.read(FLOW), before);
}

// FOR-FR-BBHQ, FOR-FR-DFYJ: a change whose plan is not valid is refused
// whole with its report; a step that names no item is refused.
#[test]
fn an_invalid_change_is_refused_whole() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    let app = h.handle();
    let cycle = vec![QueueStep::AddEdge { from: "t2".into(), to: "t1".into() }];
    let err = preview_impl(&app, &BUFFER, &fx, cycle).unwrap_err();
    assert_eq!(err.code, "flow_invalid");
    assert!(err.report.is_some());
    let unknown = vec![QueueStep::Move { item_id: "zz".into(), container_id: "m1".into() }];
    assert_eq!(preview_impl(&app, &BUFFER, &fx, unknown).unwrap_err().code, "unknown_item");
}

// FOR-FR-TCQT: an apply writes all steps to the Flow file in one write, and
// keeps each approval; a stale revision writes nothing.
#[test]
fn apply_writes_the_change_to_the_flow_file() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    ready(&h, &fx);
    let app = h.handle();
    let change = vec![
        QueueStep::RemoveEdge { from: "t1".into(), to: "t2".into() },
        QueueStep::SetPriority {
            item_id: "t2".into(),
            priority: crate::flow_validation::model::Priority::High,
        },
        QueueStep::SetRelease { item_id: "d1".into(), release: Some("2.0".into()) },
    ];
    let before = h.read(FLOW);
    assert_eq!(
        apply_impl(&app, &BUFFER, &fx, change.clone(), "old").unwrap_err().code,
        "stale_plan"
    );
    assert_eq!(h.read(FLOW), before);
    let state = apply_impl(&app, &BUFFER, &fx, change, &rev(&h, &fx)).unwrap();
    assert_eq!(state.order, ["t2", "t1", "d1"]);
    let doc = crate::flow_validation::model::parse_valid(&h.read(FLOW)).unwrap();
    assert!(doc.edges.is_empty());
    assert_eq!(doc.items[4].release.as_deref(), Some("2.0"));
    assert!(state.items.iter().all(|i| i.approval == super::model::ApprovalState::Approved));
}

// FOR-FR-MDXF, PST-FR-JIVM: a change of the plan file makes a pass. A text that this
// application did not write also goes to the surfaces that show the plan.
#[test]
fn a_change_of_the_plan_file_makes_a_pass() {
    let h = flow_harness();
    let told = listen(&h.handle(), crate::watcher::ARTIFACT_CHANGED_EXTERNALLY);
    let count = || told.lock().unwrap().len();
    let before = super::recompute::scheduled_for_test();
    crate::delivery::plan_watch::changed(&h.handle(), Some("theirs"));
    assert_eq!((super::recompute::scheduled_for_test(), count()), (before + 1, 1));
    // The same text again is the one that the surfaces have.
    crate::delivery::plan_watch::changed(&h.handle(), Some("theirs"));
    assert_eq!((super::recompute::scheduled_for_test(), count()), (before + 2, 1));
}

// FOR-FR-MDXF: events that come while a pass runs make one more pass, not
// one each.
#[test]
fn passes_fold_the_events_that_come_while_one_runs() {
    let mut state = PassState::default();
    assert!(request_pass(&mut state));
    assert!(!request_pass(&mut state));
    assert!(!request_pass(&mut state));
    assert!(end_pass(&mut state), "one more pass");
    assert!(!end_pass(&mut state), "then the passes end");
    assert!(request_pass(&mut state), "a later event starts a pass");
}

// FOR-FR-EHHU, FOR-FR-BIPY: a start whose run is refused keeps the task
// branch that it made, records no run, and leaves the item `ready`; the next
// start uses the same branch.
#[test]
fn a_refused_run_keeps_the_task_branch_for_the_next_start() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    ready(&h, &fx);
    let app = h.handle();
    *fx.refuse_start.lock().unwrap() = Some("image_unavailable: x".into());
    let result = start_factory_runs_impl(&app, &BUFFER, &fx, vec!["t1".into()], vec![]).unwrap();
    assert_eq!(result.refused, [refused("t1", "image_unavailable")]);
    let record = load(&home(&app).unwrap()).unwrap().task("t1").cloned().unwrap();
    assert!(record.runs.is_empty() && record.stream_id.is_some());
    assert_eq!(status(&h, &fx, "t1"), ItemStatus::Ready);
    *fx.refuse_start.lock().unwrap() = None;
    start_factory_runs_impl(&app, &BUFFER, &fx, vec!["t1".into()], vec![]).unwrap();
    let branches = fx.calls().iter().filter(|c| c.starts_with("branch")).count();
    assert_eq!(branches, 1);
    assert_eq!(status(&h, &fx, "t1"), ItemStatus::Running);
}

// FOR-FR-XJBO, FOR-FR-VZGN: a plan item with a task starts the task run;
// a task link that the plan holds and that names no task is no task text. The plan is edited by hand, because `link_task_text`
// refuses such a link (FOR-FR-HUXS).
#[test]
fn a_task_link_that_names_no_task_is_no_task() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    let app = h.handle();
    let mut body = super::tests_fake::plan_body();
    body["items"][4]["draftId"] = "missing".into();
    h.write(FLOW, &body.to_string());
    let state = get_state_impl(&app, &BUFFER, &fx).unwrap();
    let item = state.items.iter().find(|i| i.item_id == "d1").unwrap();
    assert_eq!(item.task_text, None);
    assert_eq!(approve_impl(&app, &BUFFER, &fx, "d1", &rev(&h, &fx)).unwrap_err().code, "no_text");
}
