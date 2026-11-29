//! GDP-FR-SMOP, GDP-FR-DTMT: the state edit of a milestone, and the check of a
//! milestone title, against a fake tracker adapter in a mock application.

use super::super::edits::{apply_edit_impl, GithubDeliveryEdit as E, MilestoneState};
use super::super::*;
use super::fake::*;
use crate::flow_validation::model::Kind;

fn loaded() -> (Harness, GithubDeliveryPlan) {
    let h = Harness::github_plan();
    let plan = load_plan_impl(&h.handle(), true).unwrap();
    h.fake.lock().calls.clear();
    (h, plan)
}

fn stamp(plan: &GithubDeliveryPlan, id: &str) -> String {
    plan.tracker.iter().find(|t| t.item_id == id).unwrap().updated_at.clone()
}

fn set_state(
    h: &Harness,
    number: u64,
    state: MilestoneState,
    at: &str,
) -> Result<(), DeliveryError> {
    apply_edit_impl(&h.handle(), E::SetMilestoneState { number, state, updated_at: at.to_string() })
        .map(|_| ())
}

// GDP-FR-SMOP: a close of a milestone with an open plan issue refuses with
// `milestone_has_open_issues`, names the issue, and writes nothing. It closes
// no issue and removes none from the milestone.
#[test]
fn a_close_with_an_open_plan_issue_refuses_and_writes_nothing() {
    let (h, plan) = loaded();
    let refused =
        set_state(&h, 1, MilestoneState::Closed, &stamp(&plan, "milestone-1")).unwrap_err();
    assert_eq!(refused.code, "milestone_has_open_issues");
    assert!(refused.message.contains("#3"), "{}", refused.message);
    assert!(h.fake.writes().is_empty());
    assert!(h.fake.calls().contains(&"read_milestone_open_issues 1".to_string()));
}

// GDP-FR-SMOP: an open issue that is no plan issue does not stop a close.
#[test]
fn an_open_issue_outside_the_plan_does_not_stop_a_close() {
    let (h, plan) = loaded();
    let mut outside = issue(40, Some("Task"));
    outside.milestone = Some(1);
    h.fake.lock().issues.push(outside);
    let mut closed = h.fake.lock().issues.iter().find(|i| i.number == 3).cloned().unwrap();
    closed.state = "closed".into();
    h.fake.lock().issues.retain(|i| i.number != 3);
    h.fake.lock().issues.push(closed);
    set_state(&h, 1, MilestoneState::Closed, &stamp(&plan, "milestone-1")).unwrap();
    assert_eq!(h.fake.writes(), ["close_milestone 1"]);
}

// GDP-FR-SMOP: a reopen needs no check of the issues, and a state that the
// milestone has already is `no_change`.
#[test]
fn a_reopen_writes_and_the_same_state_is_no_change() {
    let (h, _) = loaded();
    h.fake.lock().milestones[0].state = "closed".into();
    let fresh = h.fake.lock().milestones[0].updated_at.clone();
    assert_eq!(set_state(&h, 1, MilestoneState::Closed, &fresh).unwrap_err().code, "no_change");
    set_state(&h, 1, MilestoneState::Open, &fresh).unwrap();
    assert_eq!(h.fake.writes(), ["reopen_milestone 1"]);
    assert!(!h.fake.calls().iter().any(|c| c.starts_with("read_milestone_open_issues")));
}

// GDP-FR-SMOP, GDP-FR-GBDF: a milestone that changed refuses the edit with
// `changed_on_tracker`.
#[test]
fn a_changed_milestone_refuses_the_state_edit() {
    let (h, _) = loaded();
    let refused = set_state(&h, 1, MilestoneState::Open, "2020-01-01T00:00:00Z").unwrap_err();
    assert_eq!(refused.code, "changed_on_tracker");
    assert!(h.fake.writes().is_empty());
}

// GDP-FR-DTMT: a new milestone, and a rename of a milestone, refuse a title
// that another milestone has, open or closed, and write nothing.
#[test]
fn a_duplicate_milestone_title_is_refused() {
    let (h, plan) = loaded();
    let mut closed = milestone(2, None, "closed");
    closed.title = "Old plan".into();
    h.fake.lock().milestones.push(closed);
    let create = |name: &str| {
        apply_edit_impl(
            &h.handle(),
            E::CreateItem {
                item_kind: Kind::Milestone,
                name: name.into(),
                container_id: None,
                description: None,
                due: None,
                parent_id: None,
                milestone_id: None,
                labels: Vec::new(),
            },
        )
    };
    for name in ["old plan", " MILESTONE 1 "] {
        assert_eq!(create(name).unwrap_err().code, "milestone_title_taken", "{name}");
    }
    let rename = apply_edit_impl(
        &h.handle(),
        E::Rename {
            item_id: "milestone-1".into(),
            name: "OLD PLAN".into(),
            updated_at: stamp(&plan, "milestone-1"),
        },
    );
    assert_eq!(rename.unwrap_err().code, "milestone_title_taken");
    assert!(h.fake.writes().is_empty());
    // A rename to its own title in another case is no duplicate.
    apply_edit_impl(
        &h.handle(),
        E::Rename {
            item_id: "milestone-1".into(),
            name: "MILESTONE 1".into(),
            updated_at: stamp(&plan, "milestone-1"),
        },
    )
    .unwrap();
    create("Fresh").unwrap();
}
