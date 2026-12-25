//! The texts of the Maintainer to a live turn (`RST-run-steering.md`
//! RST-FR-GQSE, RST-FR-SDEN) and the refusals of a restart
//! (`GRD-graduation.md` GRD-FR-JSKF). The restart through the loop is in
//! `e2e/loop_overlap.rs`.

use super::*;
use crate::graduation::live_turn::{self, SteeringDelivery};
use crate::graduation::steering::steer_from_maintainer;
use crate::graduation::{restart_live_turn, LiveTurn};
use crate::implementation_agents::{
    PermissionAsk, PermissionDesk as _, PermissionToolCall, SteeringMode, SteeringSender,
};

fn live_turn_of(kind: &str) -> LiveTurn {
    LiveTurn {
        turn_kind: kind.into(),
        backend: crate::implementation_agents::AgentIdentity::Cli { vendor: "claude_code".into() },
        steerable: true,
        delivery: SteeringDelivery::OnRead,
    }
}

/// A working run with one live, steerable turn of `kind`.
fn live_run(fx: &Fixture, kind: &str) -> GraduationRun {
    let stream = fx.stream(&format!("s-{kind}"));
    let mut run = fx.enqueue(&stream, "Write the panel.");
    run.state = GraduationRunState::Working;
    crate::graduation::save_run(&fx.app, &mut run).expect("saved");
    let _inbox = crate::graduation::steering::inbox_for(&fx.app, &run);
    live_turn::begin(&run.id, live_turn::next_generation(), live_turn_of(kind));
    run
}

// RST-FR-GQSE: a text of the Maintainer names its sender on the record, and
// only a turn that does the work takes one.
#[test]
fn only_a_work_turn_takes_a_text_of_the_maintainer() {
    let fx = Fixture::new();
    for (kind, accepted) in [
        ("work", true),
        ("merge_work", true),
        ("review", false),
        ("merge_review", false),
        ("proof", false),
    ] {
        let run = live_run(&fx, kind);
        let sent = steer_from_maintainer(&fx.app, &run.id, "Stop it.", SteeringMode::AfterStep);
        let stored = fx.reload(&run.id).steering;
        if accepted {
            assert_eq!(sent.expect("accepted").by, SteeringSender::Maintainer, "{kind}");
            assert_eq!(stored[0].by, SteeringSender::Maintainer, "{kind}");
        } else {
            assert_eq!(sent.unwrap_err(), "not_a_work_turn", "{kind}");
            assert!(stored.is_empty(), "{kind}");
        }
    }
}

// RST-FR-GQSE: an entry of an earlier version names no sender. The author wrote
// it.
#[test]
fn a_stored_entry_with_no_sender_is_of_the_author() {
    let entry: crate::graduation::live_turn::SteeringEntry = serde_json::from_value(
        serde_json::json!({ "id": "s1", "text": "T", "mode": "interrupt", "state": "queued",
            "turnKind": "work", "pass": 1, "submittedAt": "2026-12-18T10:00:00Z" }),
    )
    .expect("an older entry reads");
    assert_eq!(entry.by, SteeringSender::Author);
}

// GRD-FR-JSKF, MNT-FR-ZDRT: a run with no live turn, and one that waits for a
// permission of the author, take no restart and no message, and nothing is
// recorded.
#[test]
fn an_action_is_refused_where_no_turn_is_live_or_the_author_must_answer() {
    let fx = Fixture::new();
    let stream = fx.stream("idle");
    let mut idle = fx.enqueue(&stream, "Write the panel.");
    idle.state = GraduationRunState::Working;
    crate::graduation::save_run(&fx.app, &mut idle).expect("saved");
    let asks = live_run(&fx, "work");
    let desk = live_turn::GraduationPermissionDesk {
        app: fx.app.clone(),
        run_id: asks.id.clone(),
        generation: live_turn::next_generation(),
    };
    live_turn::begin(&asks.id, desk.generation, live_turn_of("work"));
    let _answer = desk.ask(PermissionAsk {
        request_id: "p1".into(),
        tool_call: PermissionToolCall {
            title: "Run it".into(),
            kind: "execute".into(),
            paths: Vec::new(),
            command: None,
        },
        options: Vec::new(),
    });
    for run in [&idle, &asks] {
        let refused = restart_live_turn(&fx.app, &run.id, "It hangs.").unwrap_err();
        assert!(refused.starts_with("run_state_not_permitted"), "{refused}");
        let sent = steer_from_maintainer(&fx.app, &run.id, "Stop it.", SteeringMode::AfterStep);
        assert_eq!(sent.unwrap_err(), "run_state_not_permitted");
        let stored = fx.reload(&run.id);
        assert_eq!(stored.state, GraduationRunState::Working);
        assert!(stored.steering.is_empty() && stored.interruption.is_none());
    }
    assert_eq!(restart_live_turn(&fx.app, &asks.id, "  ").unwrap_err(), "text_empty");
}

// MNT-FR-BBBF, MNT-FR-CBNC, MNT-FR-NAIU, MNT-FR-AZLW: a message and a restart
// that no author asked for take the two places of the budget and are kept. The
// author can still act.
#[test]
fn two_actions_spend_the_budget_of_a_run() {
    use crate::factory::maintainer::model::{ActionCause, ActionKind, ActionOutcome};
    use crate::factory::maintainer::ops::{
        list_actions, message_factory_run, restart_factory_run_turn,
    };
    use crate::factory::orchestrator::store::{home, update};
    let fx = Fixture::new();
    let run = live_run(&fx, "work");
    update(&home(&fx.app).unwrap(), |s| {
        s.task_mut("t1").runs.push(run.id.clone());
        Ok(())
    })
    .unwrap();
    let send =
        |cause| message_factory_run(&fx.app, &run.id, "Stop.", SteeringMode::AfterStep, cause);
    let event = Some(ActionCause::Event);
    assert_eq!(send(event).unwrap().actions_left, Some(1));
    assert_eq!(send(Some(ActionCause::Author)).unwrap().actions_left, None);
    let restarted = restart_factory_run_turn(&fx.app, &run.id, "It hangs.", event).unwrap();
    assert_eq!(restarted.actions_left, Some(0));
    assert_eq!(restarted.action.outcome, ActionOutcome::Done);
    live_turn::begin(&run.id, live_turn::next_generation(), live_turn_of("work"));
    assert_eq!(send(event).unwrap_err().code, "budget_spent");
    assert_eq!(send(Some(ActionCause::External)).unwrap_err().code, "budget_spent");
    let kept = list_actions(&fx.app, Some(&run.id), None).unwrap();
    let kinds: Vec<_> = kept.iter().map(|a| a.kind).collect();
    assert_eq!(kinds, [ActionKind::Restart, ActionKind::Message, ActionKind::Message]);
    let generation = live_turn::next_generation();
    live_turn::begin(&run.id, generation, live_turn_of("work"));
    live_turn::end(&run.id, generation);
}
