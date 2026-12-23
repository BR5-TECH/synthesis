//! FOR-FR-JNUT to FOR-FR-MNAD, GDP-FR-FDHQ: on a GitHub plan, Ready means
//! approved. The fake tracker has the options Todo, Ready, In Progress, Done.

use super::model::{ApprovalState, AutonomyScope, PauseReason};
use super::ops_control::{get_state_impl, pause_impl, set_autonomy_impl};
use super::ops_items::link_change_request_impl;
use super::ready::{approve_and_mark, effect_impl, revoke_and_mark, ReadyEffect};
use super::tests_fake::{flow_harness, openspec_changes, FakeEffects};
use crate::delivery::github::edits::{GithubDeliveryEdit, SeenValue};
use crate::delivery::github::load_plan_impl;
use crate::delivery::github::ready::{apply_author_edit, EditAnswer};
use crate::delivery::github::tests::fake::{Harness, PROJECT};
use crate::delivery::settings::{DeliverySettings, DeliverySourceChoice};
use crate::factory::hld::ChangeRequestRef;
use crate::logging::BUFFER;
use crate::project_settings::factory_settings::AutonomyLevel;

/// The epic `issue-1`, the feature `issue-2`, and the task `issue-3` with a
/// change request, each at the status given.
fn plan(epic: Option<&str>, feature: Option<&str>, task: Option<&str>) -> Harness {
    let h = Harness::github_plan();
    h.save_delivery_settings(&DeliverySettings {
        source: DeliverySourceChoice::Github,
        ..DeliverySettings::default()
    });
    for (number, status) in [(1, epic), (2, feature), (3, task)] {
        on_github(&h, number, status);
    }
    load_plan_impl(&h.handle(), true).unwrap();
    h.fake.lock().calls.clear();
    h
}

/// The status of an issue, as a person sets it on GitHub.
fn on_github(h: &Harness, number: u64, status: Option<&str>) {
    let mut s = h.fake.lock();
    let id = format!("ITEM_{number}");
    let entry = s.board.iter_mut().find(|(item, _, _)| *item == id).unwrap();
    entry.1 = status.map(str::to_string);
}

fn status_on_github(h: &Harness, number: u64) -> Option<String> {
    let s = h.fake.lock();
    let id = format!("ITEM_{number}");
    s.board.iter().find(|(item, _, _)| *item == id).unwrap().1.clone()
}

fn link(h: &Harness, fx: &FakeEffects) {
    openspec_changes(h, &["c-3"]);
    let cr = ChangeRequestRef::Openspec { change: "c-3".into() };
    link_change_request_impl(&h.handle(), &BUFFER, fx, "issue-3", cr).unwrap();
}

fn set(h: &Harness, fx: &FakeEffects, id: &str, seen: Option<&str>, status: &str) -> EditAnswer {
    let edit = GithubDeliveryEdit::SetStatus {
        item_id: id.into(),
        status: status.into(),
        updated_at: String::new(),
    };
    let seen = Some(SeenValue { value: seen.map(str::to_string) });
    apply_author_edit(&h.handle(), fx, edit, seen).unwrap()
}

fn approval(h: &Harness, fx: &FakeEffects, id: &str) -> ApprovalState {
    let state = get_state_impl(&h.handle(), &BUFFER, fx).unwrap();
    state.items.iter().find(|i| i.item_id == id).unwrap().approval
}

fn revision(h: &Harness, fx: &FakeEffects) -> String {
    get_state_impl(&h.handle(), &BUFFER, fx).unwrap().plan_revision
}

fn error_code(error: Option<crate::factory::FactoryError>) -> Option<String> {
    error.map(|e| e.code)
}

// FOR-FR-JNUT, FOR-FR-SGCY: what a move of the author does to the approval, by
// the status before it and after it.
#[test]
fn a_status_of_the_author_gives_and_removes_the_approval() {
    use ApprovalState::{Approved, Proposed};
    // (approved before, from, to, approval after)
    let table = [
        (false, Some("Todo"), "Ready", Approved),
        (false, None, "Ready", Approved),
        (false, Some("Todo"), "In Progress", Proposed),
        (true, Some("Ready"), "Todo", Proposed),
        (true, Some("Ready"), "In Progress", Approved),
        (true, Some("In Progress"), "Ready", Approved),
        (true, Some("Todo"), "In Progress", Approved),
    ];
    for (approved, from, to, after) in table {
        let h = plan(Some("Todo"), Some("Todo"), Some("Todo"));
        let fx = FakeEffects::default();
        if approved {
            set(&h, &fx, "issue-2", Some("Todo"), "Ready");
        }
        on_github(&h, 2, from);
        load_plan_impl(&h.handle(), true).unwrap();
        let answer = set(&h, &fx, "issue-2", from, to);
        assert_eq!(answer.approval_error, None, "{from:?} to {to}");
        assert_eq!(approval(&h, &fx, "issue-2"), after, "{from:?} to {to}");
        assert_eq!(status_on_github(&h, 2).as_deref(), Some(to));
    }
}

// FOR-FR-JNUT: a Ready that a person sets on GitHub approves nothing, and an
// epic takes no approval, with no error.
#[test]
fn a_ready_status_of_github_or_of_an_epic_approves_nothing() {
    let h = plan(Some("Todo"), Some("Todo"), Some("Todo"));
    let fx = FakeEffects::default();
    on_github(&h, 2, Some("Ready"));
    load_plan_impl(&h.handle(), true).unwrap();
    assert_eq!(approval(&h, &fx, "issue-2"), ApprovalState::Proposed);
    assert_eq!(set(&h, &fx, "issue-1", Some("Todo"), "Ready").approval_error, None);
}

// FOR-FR-MQAK, GDP-FR-FDHQ: a task with no change request takes the status, and
// the answer says why it is not approved. The frontend reads `approvalError`
// beside the plan.
#[test]
fn a_refused_approval_keeps_the_status() {
    let h = plan(Some("Todo"), Some("Todo"), Some("Todo"));
    let fx = FakeEffects::default();
    let answer = set(&h, &fx, "issue-3", Some("Todo"), "Ready");
    assert_eq!(status_on_github(&h, 3).as_deref(), Some("Ready"));
    assert_eq!(approval(&h, &fx, "issue-3"), ApprovalState::Proposed);
    let json = serde_json::to_value(&answer).unwrap();
    assert_eq!(json["approvalError"]["code"], "no_change_request");
    assert!(json["tracker"].is_array(), "the plan is the answer itself");
    // The same status again approves it once the task has its change request.
    link(&h, &fx);
    assert_eq!(set(&h, &fx, "issue-3", Some("Ready"), "Ready").approval_error, None);
    assert_eq!(approval(&h, &fx, "issue-3"), ApprovalState::Approved);
}

// FOR-FR-JNUT: a status that GitHub does not take approves nothing.
#[test]
fn a_status_that_is_not_written_approves_nothing() {
    for (code, moved) in [("github_write_forbidden", false), ("changed_on_tracker", true)] {
        let h = plan(Some("Todo"), Some("Todo"), Some("Todo"));
        let fx = FakeEffects::default();
        if moved {
            on_github(&h, 2, Some("In Progress"));
        } else {
            let mut s = h.fake.lock();
            s.writes_before_failure = Some(0);
            s.failure_code = Some("github_request_failed#403".into());
        }
        let edit = GithubDeliveryEdit::SetStatus {
            item_id: "issue-2".into(),
            status: "Ready".into(),
            updated_at: String::new(),
        };
        let seen = Some(SeenValue { value: Some("Todo".into()) });
        let error = apply_author_edit(&h.handle(), &fx, edit, seen).unwrap_err();
        assert_eq!(error.code, code);
        assert_eq!(approval(&h, &fx, "issue-2"), ApprovalState::Proposed, "{code}");
    }
}

// FOR-FR-VFMY: an approval sets Ready where the issue is before it, and never
// moves an issue back.
#[test]
fn an_approval_sets_ready_and_moves_nothing_back() {
    let table = [
        (None, Some("Ready")),
        (Some("Todo"), Some("Ready")),
        (Some("Ready"), Some("Ready")),
        (Some("In Progress"), Some("In Progress")),
    ];
    for (from, after) in table {
        let h = plan(Some("Todo"), from, Some("Todo"));
        let fx = FakeEffects::default();
        let rev = revision(&h, &fx);
        let answer = approve_and_mark(&h.handle(), &BUFFER, &fx, "issue-2", &rev).unwrap();
        assert_eq!(answer.status_error, None);
        assert_eq!(answer.item.approval, ApprovalState::Approved);
        assert_eq!(status_on_github(&h, 2).as_deref(), after, "{from:?}");
    }
}

// FOR-FR-VFMY: the status is read from GitHub before the write, so an issue
// that a person moved to In Progress stays there.
#[test]
fn an_approval_reads_the_status_of_github_first() {
    let h = plan(Some("Todo"), Some("Todo"), Some("Todo"));
    let fx = FakeEffects::default();
    let rev = revision(&h, &fx);
    on_github(&h, 2, Some("In Progress"));
    let answer = approve_and_mark(&h.handle(), &BUFFER, &fx, "issue-2", &rev).unwrap();
    assert_eq!(answer.status_error, None);
    assert_eq!(status_on_github(&h, 2).as_deref(), Some("In Progress"));
}

// FOR-FR-VFMY: a revoke sets the first option only while the issue is Ready.
#[test]
fn a_revoke_leaves_the_ready_status() {
    // The status in the read cache, on GitHub, and after the revoke.
    let table = [
        ("Ready", "Ready", "Todo"),
        ("In Progress", "In Progress", "In Progress"),
        ("Todo", "Ready", "Todo"),
        ("Ready", "In Progress", "In Progress"),
    ];
    for (cache, now, after) in table {
        let h = plan(Some("Todo"), Some("Todo"), Some("Todo"));
        let fx = FakeEffects::default();
        set(&h, &fx, "issue-2", Some("Todo"), "Ready");
        on_github(&h, 2, Some(cache));
        load_plan_impl(&h.handle(), true).unwrap();
        on_github(&h, 2, Some(now));
        let answer = revoke_and_mark(&h.handle(), &BUFFER, &fx, "issue-2").unwrap();
        assert_eq!(answer.status_error, None);
        assert_eq!(answer.item.approval, ApprovalState::Proposed);
        assert_eq!(status_on_github(&h, 2).as_deref(), Some(after));
    }
}

// FOR-FR-AXWL: a status that GitHub does not take leaves the approval, and the
// answer names the error beside the item. The same approval again writes it.
#[test]
fn a_status_that_cannot_be_written_leaves_the_approval() {
    let h = plan(Some("Todo"), Some("Todo"), Some("Todo"));
    let fx = FakeEffects::default();
    let approve =
        || approve_and_mark(&h.handle(), &BUFFER, &fx, "issue-2", &revision(&h, &fx)).unwrap();
    {
        let mut s = h.fake.lock();
        s.writes_before_failure = Some(0);
        s.failure_code = Some("github_request_failed#403".into());
    }
    let json = serde_json::to_value(approve()).unwrap();
    assert_eq!(json["statusError"]["code"], "github_write_forbidden");
    assert_eq!(json["itemId"], "issue-2");
    assert_eq!(approval(&h, &fx, "issue-2"), ApprovalState::Approved);
    h.fake.lock().writes_before_failure = None;
    assert_eq!(error_code(approve().status_error), None);
    assert_eq!(status_on_github(&h, 2).as_deref(), Some("Ready"));
}

// FOR-FR-VFMY, FOR-FR-MNAD: a plan in a Flow file has no status to keep.
#[test]
fn a_flow_plan_has_no_ready_status() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    let rev = revision(&h, &fx);
    let answer = approve_and_mark(&h.handle(), &BUFFER, &fx, "f1", &rev).unwrap();
    assert_eq!(answer.status_error, None);
    let effect = effect_impl(&h.handle(), &BUFFER, &fx, "f1").unwrap();
    assert_eq!(effect, ReadyEffect::default());
}

// FOR-FR-MNAD: what Ready does now, as the orchestrator would do it.
#[test]
fn the_effect_of_ready_follows_the_orchestrator() {
    let h = plan(Some("Todo"), Some("Todo"), Some("Todo"));
    let fx = FakeEffects::default();
    let app = h.handle();
    let effect = |id: &str| {
        let e = effect_impl(&app, &BUFFER, &fx, id).unwrap();
        assert_eq!(e.status.as_deref(), Some("Ready"), "{id}");
        (e.approves, e.starts_run)
    };
    assert_eq!(effect("issue-1"), (false, false), "an epic");
    assert_eq!(effect("issue-3"), (false, false), "a task with no change request");
    link(&h, &fx);
    assert_eq!(effect("issue-3"), (true, false), "the level step");
    set_autonomy_impl(&app, &BUFFER, &fx, AutonomyScope::Project, Some(AutonomyLevel::NextGate))
        .unwrap();
    assert_eq!(effect("issue-3"), (true, false), "its feature is not approved");
    set(&h, &fx, "issue-2", Some("Todo"), "Ready");
    assert_eq!(effect("issue-2"), (false, false), "approved already");
    assert_eq!(effect("issue-3"), (true, true), "it starts at once");
    pause_impl(&app, &BUFFER, &fx, PauseReason::Author).unwrap();
    assert_eq!(effect("issue-3"), (true, false), "paused");
    assert_eq!(approval(&h, &fx, "issue-3"), ApprovalState::Proposed, "nothing is written");
    assert!(h.fake.calls().iter().any(|c| c.contains(PROJECT)));
}
