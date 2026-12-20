//! The tests of the scope fingerprint of a task through the operations, and
//! of a revoke while a run is in flight (`FOR-factory-orchestrator.md`), on
//! the Flow plan of the tests with the fake seam.

use super::model::{ApprovalState, ItemStatus, QueueStep, Refused};
use super::ops_control::{apply_impl, get_state_impl};
use super::ops_items::{approve_impl, link_change_request_impl, revoke_impl};
use super::start::start_factory_runs_impl;
use super::tests_fake::{flow_harness, FakeEffects};
use crate::delivery::github::tests::fake::Harness;
use crate::factory::hld::ChangeRequestRef;
use crate::flow_validation::model::Priority;
use crate::graduation::GraduationRunState;
use crate::logging::BUFFER;

const PROPOSAL: &str = "openspec/changes/c-t1/proposal.md";

fn revision(h: &Harness, fx: &FakeEffects) -> String {
    get_state_impl(&h.handle(), &BUFFER, fx).unwrap().plan_revision
}

fn item(h: &Harness, fx: &FakeEffects, id: &str) -> super::model::FactoryItem {
    let state = get_state_impl(&h.handle(), &BUFFER, fx).unwrap();
    state.items.into_iter().find(|i| i.item_id == id).unwrap()
}

fn approve(h: &Harness, fx: &FakeEffects, id: &str) {
    approve_impl(&h.handle(), &BUFFER, fx, id, &revision(h, fx)).unwrap();
}

/// The Flow plan of the tests with the OpenSpec change `c-t1` on disk,
/// linked to `t1`, and `f1` and `t1` approved.
fn approved_task() -> (Harness, FakeEffects) {
    let h = flow_harness();
    let fx = FakeEffects::default();
    h.write(PROPOSAL, "## Why\nA reason.\n");
    let cr = ChangeRequestRef::Openspec { change: "c-t1".into() };
    link_change_request_impl(&h.handle(), &BUFFER, &fx, "t1", cr).unwrap();
    approve(&h, &fx, "f1");
    approve(&h, &fx, "t1");
    assert_eq!(item(&h, &fx, "t1").approval, ApprovalState::Approved);
    (h, fx)
}

// FOR-FR-PGML, FOR-FR-LPTX: an edit of a file of the OpenSpec change of an
// approved task changes its scope, and so does a new file deep in the
// change. A file of another change does not.
#[test]
fn an_edit_of_the_openspec_change_changes_the_scope_of_a_task() {
    let (h, fx) = approved_task();
    h.write("openspec/changes/c-t2/proposal.md", "## Why\nOther.\n");
    assert_eq!(item(&h, &fx, "t1").approval, ApprovalState::Approved, "another change");
    h.write(PROPOSAL, "## Why\nAnother reason.\n");
    let t1 = item(&h, &fx, "t1");
    assert_eq!(t1.approval, ApprovalState::ScopeChanged);
    assert_eq!(t1.status, ItemStatus::NotApproved);
    approve(&h, &fx, "t1");
    assert_eq!(item(&h, &fx, "t1").approval, ApprovalState::Approved);
    h.write("openspec/changes/c-t1/specs/a/spec.md", "### Requirement: A\n");
    assert_eq!(item(&h, &fx, "t1").approval, ApprovalState::ScopeChanged, "a new file");
}

// FOR-FR-NUES, FOR-FR-TCQT: a queue change that moves an approved task and
// sets its priority keeps its approval and its fingerprint; a later edit of
// its change still changes the scope.
#[test]
fn a_queue_move_keeps_the_approval_of_a_task() {
    let (h, fx) = approved_task();
    let change = vec![
        QueueStep::Move { item_id: "t1".into(), container_id: "m1".into() },
        QueueStep::SetPriority { item_id: "t1".into(), priority: Priority::High },
    ];
    let state = apply_impl(&h.handle(), &BUFFER, &fx, change, &revision(&h, &fx)).unwrap();
    let t1 = state.items.iter().find(|i| i.item_id == "t1").unwrap();
    assert_eq!(t1.approval, ApprovalState::Approved);
    let doc = crate::flow_validation::model::parse_valid(&h.read(super::tests_fake::FLOW)).unwrap();
    let moved = doc.items.iter().find(|i| i.id == "t1").unwrap();
    assert_eq!(moved.parent_id.as_deref(), Some("m1"), "the move was written");
    h.write(PROPOSAL, "## Why\nAnother reason.\n");
    assert_eq!(item(&h, &fx, "t1").approval, ApprovalState::ScopeChanged);
}

// FOR-FR-WGVT: a revoke of the approval of a feature while its task runs
// makes no effect call, so the run goes on; a new start of the task is
// refused with `not_approved`.
#[test]
fn a_revoke_of_the_feature_keeps_the_run_and_refuses_a_new_start() {
    let (h, fx) = approved_task();
    let app = h.handle();
    let result = start_factory_runs_impl(&app, &BUFFER, &fx, vec!["t1".into()], vec![]).unwrap();
    assert_eq!(result.started, ["t1"]);
    fx.set_run("run-1", GraduationRunState::Working);
    let calls = fx.calls();
    assert_eq!(calls, ["branch t1", "change c-t1 on s-t1-1"]);
    revoke_impl(&app, &BUFFER, &fx, "f1").unwrap();
    assert_eq!(fx.calls(), calls, "the running run is not stopped");
    assert_eq!(fx.runs.lock().unwrap()["run-1"].state, GraduationRunState::Working);
    let t1 = item(&h, &fx, "t1");
    assert_eq!(t1.approval, ApprovalState::Approved, "the task keeps its own approval");
    assert_eq!(t1.status, ItemStatus::NotApproved);
    let again = start_factory_runs_impl(&app, &BUFFER, &fx, vec!["t1".into()], vec![]).unwrap();
    assert!(again.started.is_empty());
    assert_eq!(again.refused, [Refused { item_id: "t1".into(), reason: "not_approved".into() }]);
    assert_eq!(fx.calls(), calls, "no new run");
    // The run ends: the task still cannot start a new run.
    fx.set_run("run-1", GraduationRunState::Failed);
    let again = start_factory_runs_impl(&app, &BUFFER, &fx, vec!["t1".into()], vec![]).unwrap();
    assert_eq!(again.refused, [Refused { item_id: "t1".into(), reason: "not_approved".into() }]);
    assert_eq!(fx.calls(), calls);
}
