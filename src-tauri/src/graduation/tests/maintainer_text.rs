//! The texts of the Maintainer to a live turn (`RST-run-steering.md`
//! RST-FR-GQSE, RST-FR-SDEN) and the refusals of a restart
//! (`GRD-graduation.md` GRD-FR-JSKF). The restart through the loop is in
//! `e2e/loop_overlap.rs`.

use super::*;
use crate::graduation::live_turn::{self, SteeringDelivery};
use crate::graduation::steering::steer_from_maintainer;
use crate::graduation::{restart_live_turn, LiveTurn};
use crate::implementation_agents::{
    PermissionAsk, PermissionDesk as _, PermissionOption, PermissionToolCall, SteeringMode,
    SteeringSender,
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

/// The run is the latest run of the item `t1`.
fn of_factory(fx: &Fixture, run: &GraduationRun) {
    use crate::factory::orchestrator::store::{home, update};
    update(&home(&fx.app).unwrap(), |s| {
        s.task_mut("t1").runs.push(run.id.clone());
        Ok(())
    })
    .unwrap();
}

// MNT-FR-BBBF, MNT-FR-CBNC, MNT-FR-NAIU, MNT-FR-AZLW: an event and an external
// agent share the two places of the budget. After that the author can still act.
#[test]
fn two_actions_spend_the_budget_of_a_run() {
    use crate::factory::maintainer::model::{ActionCause, ActionKind as K, ActionOutcome};
    use crate::factory::maintainer::ops::{
        list_actions, message_factory_run, restart_factory_run_turn,
    };
    let fx = Fixture::new();
    let run = live_run(&fx, "work");
    of_factory(&fx, &run);
    let send =
        |cause| message_factory_run(&fx.app, &run.id, "Stop.", SteeringMode::AfterStep, cause);
    let (event, external) = (Some(ActionCause::Event), Some(ActionCause::External));
    let author = Some(ActionCause::Author);
    assert_eq!(send(event).unwrap().actions_left, Some(1));
    assert_eq!(send(external).unwrap().actions_left, Some(0));
    assert_eq!(send(event).unwrap_err().code, "budget_spent");
    assert_eq!(send(external).unwrap_err().code, "budget_spent");
    assert_eq!(send(author).unwrap().actions_left, None);
    let restarted = restart_factory_run_turn(&fx.app, &run.id, "It hangs.", author).unwrap();
    assert_eq!(restarted.action.outcome, ActionOutcome::Done);
    let kept = list_actions(&fx.app, Some(&run.id), None).unwrap();
    let kinds: Vec<_> = kept.iter().map(|a| a.kind).collect();
    assert_eq!(kinds, [K::Restart, K::Message, K::Message, K::Message]);
}

// GRD-FR-IYYT, MNT-FR-QYJC: the log of the run cannot be written, so the turn
// stops and does not start again. The action is kept with that outcome.
#[test]
fn a_restart_that_cannot_go_on_is_kept_as_stopped_only() {
    use crate::factory::maintainer::model::{ActionCause, ActionOutcome};
    use crate::factory::maintainer::ops::{list_actions, restart_factory_run_turn};
    use crate::graduation::logs::{paths_for, GraduationLogFailure, GraduationLogStream};
    let fx = Fixture::new();
    let mut run = live_run(&fx, "work");
    of_factory(&fx, &run);
    let failure = GraduationLogFailure {
        kind: "write".into(),
        code: "log_persistence_failed".into(),
        stream: GraduationLogStream::Activity,
        message: String::new(),
        at: "2026-12-25T10:00:00Z".into(),
        stopped_sequence: None,
        byte_offset: None,
        pending_record_ids: Vec::new(),
    };
    run.logs.note_failed(failure, 1);
    crate::graduation::save_run(&fx.app, &mut run).expect("saved");
    // A folder in the place of the queue cannot be read as a queue.
    std::fs::create_dir_all(paths_for(&fx.app, &run.id).unwrap().pending()).unwrap();
    let event = Some(ActionCause::Event);
    let done = restart_factory_run_turn(&fx.app, &run.id, "It hangs.", event).expect("stopped");
    assert_eq!((done.action.outcome, done.actions_left), (ActionOutcome::StoppedOnly, Some(1)));
    let stored = fx.reload(&run.id);
    assert_eq!(stored.state, GraduationRunState::Interrupted);
    let reason = stored.interruption.expect("an interruption").reason;
    assert_eq!(reason, GraduationInterruptionReason::MaintainerRestart);
    let kept = list_actions(&fx.app, None, None).unwrap();
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].outcome, ActionOutcome::StoppedOnly);
}

// MNT-FR-CEDX: an answer and a withdrawn request each end a wait of the turn.
#[test]
fn the_end_of_a_permission_wait_is_an_instant_of_the_turn() {
    let fx = Fixture::new();
    let run = live_run(&fx, "work");
    let generation = live_turn::next_generation();
    live_turn::begin(&run.id, generation, live_turn_of("work"));
    let desk = live_turn::GraduationPermissionDesk {
        app: fx.app.clone(),
        run_id: run.id.clone(),
        generation,
    };
    for answers in [true, false] {
        let _wait = desk.ask(PermissionAsk {
            request_id: "p1".into(),
            tool_call: PermissionToolCall {
                title: "Run it".into(),
                kind: "execute".into(),
                paths: Vec::new(),
                command: None,
            },
            options: vec![PermissionOption {
                option_id: "allow".into(),
                name: "Allow".into(),
                kind: "allow_once".into(),
            }],
        });
        live_turn::age_for_test(&run.id);
        match answers {
            true => live_turn::answer(&run.id, "p1", "allow").expect("answered"),
            false => desk.withdraw("p1"),
        }
        let clock = live_turn::clock_of(&run.id).expect("the clock");
        assert_ne!(clock.resumed_at, clock.started_at, "{answers}");
    }
}
