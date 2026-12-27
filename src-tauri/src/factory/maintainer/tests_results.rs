//! MNT-FR-GIMW, MNT-FR-LRLD: the result of an action, and its observation.

use super::model::*;
use super::results::{observation, settle, waits};
use super::signals::{Facts, RunFacts, Stopped};

fn action(kind: ActionKind) -> MaintainerAction {
    MaintainerAction {
        id: "ma1".into(),
        at: "2026-12-25T10:00:00Z".into(),
        kind,
        run_id: Some("g1".into()),
        item_id: Some("t-1".into()),
        cause: ActionCause::Event,
        signals: vec!["stopped:g1:blocked:x:1:2".into()],
        reason: "Run the tests\nof one crate.".into(),
        until: Vec::new(),
        outcome: ActionOutcome::Done,
        result: None,
    }
}

fn run(state: &str, open: bool, stopped: bool) -> Facts {
    let run = RunFacts {
        run_id: "g1".into(),
        item_id: "t-1".into(),
        state: state.into(),
        open,
        stopped: stopped.then(Stopped::default),
        ..RunFacts::default()
    };
    Facts { runs: vec![run], ..Facts::default() }
}

// MNT-FR-GIMW.
#[test]
fn an_action_gets_its_result_when_the_run_shows_it() {
    use ResultKind as K;
    let merged = Facts { merged: vec!["t-1".into()], ..Facts::default() };
    let (works, stopped) = (run("working", true, false), run("blocked", true, true));
    for (name, facts, at, expected) in [
        ("the item merged", &merged, "10:01", Some(K::Merged)),
        ("a stop at once can be the stop before", &stopped, "10:09", None),
        ("a stop later", &stopped, "10:10", Some(K::StoppedAgain)),
        ("it works, and it is early", &works, "10:59", None),
        ("it works after an hour", &works, "11:00", Some(K::WentOn)),
        ("the work is done", &run("completed", false, false), "10:01", Some(K::WentOn)),
        ("it was discarded", &run("discarded", false, false), "10:10", Some(K::Ended)),
        ("another run took its place", &Facts::default(), "10:10", Some(K::Ended)),
    ] {
        let now = format!("2026-12-25T{at}:00.000Z");
        let mut actions = vec![action(ActionKind::Message)];
        let settled = settle(&mut actions, facts, &now);
        assert_eq!(
            settled.first().and_then(|a| a.result.as_ref()).map(|r| r.kind),
            expected,
            "{name}"
        );
        assert!(settle(&mut actions, facts, &now).is_empty(), "{name}: one time");
    }
    let old = "2027-01-02T10:00:00Z";
    let only_stopped =
        MaintainerAction { outcome: ActionOutcome::StoppedOnly, ..action(ActionKind::Restart) };
    assert!(
        !waits(&action(ActionKind::Message), old) && !waits(&only_stopped, "2026-12-25T10:01:00Z")
    );
    assert!(!waits(&action(ActionKind::Hold), "2026-12-25T10:01:00Z"));
}

// MEM-FR-POCI: the signal, what the agent did, and how the run went on.
#[test]
fn an_observation_says_why_what_and_how_it_went_on() {
    let result = Some(ActionResult { kind: ResultKind::StoppedAgain, at: String::new() });
    let draft = observation(&MaintainerAction { result, ..action(ActionKind::Restart) }).unwrap();
    assert_eq!(draft.title, "A restart of the turn of t-1");
    assert_eq!(
        draft.body,
        "Why: the run stopped. You restarted the turn and told it: \"Run the tests of one crate.\". The run stopped again, so it did not help."
    );
    assert!(observation(&action(ActionKind::Restart)).is_none(), "no result yet");
}
