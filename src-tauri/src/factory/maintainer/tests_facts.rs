//! MNT-FR-CEDX, MNT contract surface: the facts of a live turn, and why a run is
//! stopped.

use super::awake::Awake;
use super::facts::{of_activity, stopped_cause};
use crate::graduation::live_turn::TurnClock;
use crate::graduation::{
    ActivityRow, GraduationBlocker, GraduationEscalation, GraduationFailure,
    GraduationInterruption, GraduationInterruptionReason as Reason, GraduationRest, GraduationRun,
    GraduationRunState as S, LastStep, RunActivity,
};
use crate::statistics::time::parse_instant_ms;

fn at(minute: u32) -> String {
    format!("2026-12-25T10:{minute:02}:00.000Z")
}

fn ms(minute: u32) -> i64 {
    parse_instant_ms(&at(minute)).unwrap()
}

// MNT-FR-CEDX: the time with no step counts from the newest of the last step,
// the start of the turn, the end of a wait, and the end of a sleep.
#[test]
fn the_time_with_no_step_counts_from_what_happened_last() {
    for (name, step, started, resumed, awake, idle_minutes) in [
        ("the last step", Some(10), 1, 1, None, 40),
        ("a turn with no step yet", None, 20, 20, None, 30),
        ("a turn that started after the last step", Some(1), 45, 45, None, 5),
        ("an answer of the author", Some(10), 1, 30, None, 20),
        ("a sleep of the machine", Some(10), 1, 1, Some(48), 2),
        ("a step after all of them", Some(49), 1, 30, Some(48), 1),
    ] {
        let activity = RunActivity {
            last_step: step.map(|m| LastStep { sequence: 1, at: at(m) }),
            ..RunActivity::default()
        };
        let clock = TurnClock { started_at: at(started), resumed_at: at(resumed) };
        let live = of_activity(&activity, &clock, ms(50), awake.map(ms)).unwrap();
        assert_eq!(live.idle_ms, idle_minutes * 60_000, "{name}");
    }
}

// MNT contract surface `repeated_failure`: the failed commands of the turn that
// is live, and of no turn before it. A failed call that is no command counts
// nowhere.
#[test]
fn only_the_failed_commands_of_the_live_turn_count() {
    let row = |minute: u32, command: Option<&str>, outcome: &'static str| ActivityRow {
        phase: "working",
        sequence: u64::from(minute),
        at: at(minute),
        kind: "call",
        text: String::new(),
        tool: Some("Bash".into()),
        target: None,
        outcome: Some(outcome),
        exit_code: None,
        duration_ms: Some(1),
        command: command.map(str::to_string),
    };
    let rows = vec![
        row(1, Some("pnpm old"), "failed"),
        row(11, Some("pnpm test"), "failed"),
        row(12, None, "failed"),
        row(13, Some("pnpm lint"), "finished"),
        row(14, Some("pnpm dev"), "running"),
    ];
    let activity = RunActivity { rows, ..RunActivity::default() };
    let clock = TurnClock { started_at: at(10), resumed_at: at(10) };
    let live = of_activity(&activity, &clock, ms(20), None).unwrap();
    assert_eq!(live.failed_commands, ["pnpm test"]);
    assert_eq!(live.running, Some(("Bash".into(), 1)));
}

// MNT-FR-CEDX: a long gap between two ticks is a sleep, also for a look that
// comes before the next tick.
#[test]
fn a_long_gap_between_two_ticks_is_a_sleep() {
    let mut awake = Awake::default();
    assert_eq!(awake.since(ms(1)), None);
    awake.tick(ms(1));
    awake.tick(ms(2));
    assert_eq!(awake.since(ms(3)), None);
    assert_eq!(awake.since(ms(30)), Some(ms(30)));
    awake.tick(ms(31));
    awake.tick(ms(32));
    assert_eq!(awake.since(ms(33)), Some(ms(31)));
}

fn run() -> GraduationRun {
    serde_json::from_value(serde_json::json!({
        "id": "g1", "state": "queued", "createdAt": "", "updatedAt": "",
        "input": { "draftId": "", "draftName": "", "prompt": "", "promptChecksum": "", "capturedAt": "" }
    }))
    .expect("a run record")
}

// MNT contract surface `run_stopped`: a pause, a question, and a restart are no
// cause. The mark tells a second stop with the same cause from the first one.
#[test]
fn a_run_is_stopped_for_a_cause_that_the_author_did_not_give() {
    let interrupted = |reason| GraduationRun {
        state: S::Interrupted,
        interruption: Some(GraduationInterruption {
            reason,
            at: at(1),
            detail: String::new(),
            resume_requested_at: None,
        }),
        ..run()
    };
    let failure = GraduationFailure { code: "F".into(), message: "M".into(), retryable: false };
    let blocker = GraduationBlocker {
        code: "B".into(),
        message: "M".into(),
        clears_by: String::new(),
        attempt: 2,
        cause: None,
        detail: None,
        diagnostics: Vec::new(),
    };
    let rest: GraduationRest =
        serde_json::from_value(serde_json::json!({ "reason": "total_time_limit", "at": at(2) }))
            .expect("a rest");
    let asks: GraduationEscalation = serde_json::from_value(
        serde_json::json!({ "reason": "R", "questions": [], "origin": "work", "raisedAt": at(3) }),
    )
    .expect("an escalation");
    let of = |state| GraduationRun { state, ..run() };
    for (name, run, spent, expected) in [
        ("works", of(S::Working), false, None),
        ("paused", interrupted(Reason::AuthorPause), false, None),
        ("restarted", interrupted(Reason::MaintainerRestart), false, None),
        (
            "failed",
            GraduationRun { failure: Some(failure), ..of(S::Failed) },
            false,
            Some(("F".to_string(), String::new())),
        ),
        (
            "blocked",
            GraduationRun { blocker: Some(blocker), ..of(S::Blocked) },
            false,
            Some(("B".into(), "2".into())),
        ),
        ("budget", of(S::AwaitingAuthor), true, Some(("pass_budget_spent".into(), String::new()))),
        (
            "failed to start",
            interrupted(Reason::LaunchFailed),
            false,
            Some(("launch_failed".into(), at(1))),
        ),
        (
            "rests",
            GraduationRun { rest: Some(rest), ..of(S::AwaitingAuthor) },
            false,
            Some(("total_time_limit".into(), at(2))),
        ),
        (
            "awaits an answer",
            GraduationRun { escalation: Some(asks), ..of(S::AwaitingAuthor) },
            true,
            None,
        ),
    ] {
        let found = stopped_cause(&run, spent).map(|s| (s.cause, s.mark));
        assert_eq!(found, expected, "{name}");
    }
}
