//! FTL-FR-HPOX, FTL-FR-LGPZ, FTL-FR-RLUN: the tools of the Maintainer over
//! their operations, which `factory/maintainer/tests_ops.rs` tests.

use super::maintainer::{HoldItemArgs, MessageRunArgs, ReadRunActivityArgs};
use super::*;
use crate::factory::maintainer::model::ActionCause;
use crate::factory::maintainer::ops::list_actions;
use crate::factory::orchestrator::tests_fake::flow_harness;
use crate::implementation_agents::SteeringMode;

// FTL-FR-RLUN: each refusal names its cause, and only a wrong argument can be
// corrected in a further call.
#[test]
fn a_refused_action_says_why_and_whether_a_further_call_can_succeed() {
    for (code, tool_code, retryable) in [
        ("unknown_run", "unknown_run", true),
        ("text_too_long", "text_too_long", true),
        ("hold_cycle", "hold_refused", true),
        ("action_not_allowed", "not_allowed", false),
        ("budget_spent", "budget_spent", false),
        ("not_a_work_turn", "not_a_work_turn", false),
        ("steering_unsupported", "run_state", false),
        ("running", "hold_refused", false),
        ("a_store_fault", "factory_unavailable", true),
    ] {
        let refusal = FactoryToolRefusal::of_action(&crate::factory::FactoryError::new(code, ""));
        assert_eq!((refusal.code, refusal.retryable), (tool_code, retryable), "{code}");
    }
}

// FTL contract surface: only a restart that did not start again is not `done`.
#[test]
fn a_restart_that_only_stopped_is_not_done() {
    use crate::factory::maintainer::{model::ActionOutcome, ops::Done};
    for (outcome, done) in [("done", true), ("stopped_only", false)] {
        let action = serde_json::json!({ "id": "m", "at": "", "kind": "restart", "cause": "event",
            "reason": "R", "outcome": outcome });
        let action: crate::factory::maintainer::model::MaintainerAction =
            serde_json::from_value(action).unwrap();
        assert_eq!(action.outcome == ActionOutcome::Done, done);
        let output = maintainer::ActionOutput::from(Done { action, actions_left: Some(1) });
        assert_eq!(output.done, done, "{outcome}");
    }
}

// FTL-FR-NQVI, FTL-FR-UOWA, FTL-FR-AUQL, RNF-FR-KEUO: the new text replaces the
// one of a follow-up that waits, and the facts of the run show it. Each other
// call changes nothing and says why.
#[test]
fn a_follow_up_that_waits_takes_a_new_text() {
    use crate::graduation::{FollowUpDecision, FollowUpInput, FollowUpKind};
    let h = flow_harness();
    let app = h.handle();
    let mut run =
        crate::graduation::GraduationRun::new_for_test("run-1", "d1", "2026-01-01T00:00:00Z");
    crate::graduation::save_run(&app, &mut run).unwrap();
    for title in ["Node", "Cache"] {
        let input = FollowUpInput {
            kind: FollowUpKind::Defect,
            title: title.into(),
            description: "Old text.".into(),
            reason: "Out of scope.".into(),
        };
        crate::graduation::record_follow_up(&app, "run-1", input, "work", 1).unwrap();
    }
    crate::graduation::decide_follow_up_in_process(
        &app,
        "run-1",
        "f2",
        FollowUpDecision::Dismiss,
        None,
    )
    .unwrap();
    let call_as = |cause: Option<ActionCause>, id: &str, deliverable: &str| {
        let args = serde_json::json!({
            "run_id": " run-1 ", "follow_up_id": id, "title": "Update the Dockerfile",
            "deliverable": deliverable, "context": "The check fails on Node 22.",
            "requirements": ["The image has Node 26."], "acceptance_checks": ["The check passes."],
        });
        ReviseFollowUpTool::new(app.clone(), cause).run(serde_json::from_value(args).unwrap())
    };
    let call = |id: &str, deliverable: &str| call_as(Some(ActionCause::Author), id, deliverable);
    let event = call_as(Some(ActionCause::Event), "f1", "A Dockerfile.").unwrap_err();
    assert_eq!((event.code, event.retryable), ("not_allowed", false));
    for (id, deliverable, code, retryable) in [
        ("f1", " ", "bad_follow_up", true),
        ("f2", "A Dockerfile.", "follow_up_decided", false),
        ("f9", "A Dockerfile.", "unknown_follow_up", true),
    ] {
        let refusal = call(id, deliverable).unwrap_err();
        assert_eq!((refusal.code, refusal.retryable), (code, retryable), "{id}");
    }
    let facts = || {
        ReadRunFactsTool::new(app.clone())
            .run(super::reads::ReadRunFactsArgs { run_id: "run-1".into() })
            .unwrap()
            .follow_ups
    };
    assert_eq!(facts()[0].text, "Old text.");
    assert!(call("f1", "A Dockerfile.").unwrap().revised);
    let first = facts().remove(0);
    assert_eq!((first.title.as_str(), first.state.as_str()), ("Update the Dockerfile", "proposed"));
    assert!(first.text.starts_with("## Deliverable\n\nA Dockerfile.\n"), "{}", first.text);
    let stored = crate::graduation::load_run(&app, "run-1").unwrap();
    assert_eq!((stored.follow_ups[0].revision, stored.follow_ups[1].revision), (1, 0));
}

// FTL-FR-LGPZ, FTL-FR-HPOX: each tool reaches its operation with the cause of
// its turn.
#[test]
fn each_tool_reaches_its_operation() {
    let h = flow_harness();
    let app = h.handle();
    let args = || MessageRunArgs {
        run_id: "g9".into(),
        text: "Stop.".into(),
        mode: SteeringMode::AfterStep,
    };
    assert_eq!(MessageRunTool::new(app.clone(), None).run(args()).unwrap_err().code, "not_allowed");
    let event = Some(ActionCause::Event);
    let sent = MessageRunTool::new(app.clone(), event).run(args());
    assert_eq!(sent.unwrap_err().code, "unknown_run");
    let hold =
        HoldItemArgs { item_id: " d1 ".into(), until: vec!["t1".into()], reason: "R".into() };
    let held = HoldItemTool::new(app.clone(), event).run(hold).unwrap_err();
    assert!(held.message.contains("not_approved"), "{}", held.message);
    let read = ReadRunActivityArgs { run_id: "g9".into(), pass: None };
    assert_eq!(ReadRunActivityTool::new(app.clone()).run(read).unwrap_err().code, "unknown_run");
    assert!(list_actions(&app, None, None).unwrap().is_empty());
}
