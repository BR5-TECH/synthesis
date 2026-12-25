//! MNT-FR-CKVS to MNT-FR-QFKW: the causes, the budget, the record, and the
//! refusals of the actions. The effect of a message and of a restart on a live
//! turn is in `graduation/tests/maintainer_text.rs`.

use super::model::{
    ActionCause, ActionKind, ActionOutcome, EventTurn, MaintainerAction, MaintainerFile,
};
use super::ops::{
    cause_of, hold_factory_item, list_actions, message_factory_run, record_maintainer_pause,
    restart_factory_run_turn,
};
use super::update;
use crate::comments::Participant;
use crate::delivery::github::tests::fake::Harness;
use crate::factory::orchestrator::store::{home, update as update_factory};
use crate::factory::orchestrator::tests_fake::{flow_harness, FakeEffects};
use crate::factory::orchestrator::tests_start_due::ready;
use crate::implementation_agents::SteeringMode;

fn human() -> Participant {
    Participant::Human { login: "ada".into(), display_name: None, email: None }
}

fn event_turn(h: &Harness, comment_id: &str) {
    update(&home(&h.handle()).unwrap(), |s| {
        s.turn = Some(EventTurn {
            turn_id: Some("turn-1".into()),
            comment_id: comment_id.into(),
            started_at: "2026-12-25T10:00:00Z".into(),
            signals: vec!["stall:g1".into()],
        });
        Ok(())
    })
    .unwrap();
}

fn acted(kind: ActionKind, run_id: &str, cause: ActionCause) -> MaintainerAction {
    MaintainerAction {
        id: "ma1".into(),
        at: "2026-12-25T10:00:00Z".into(),
        kind,
        run_id: Some(run_id.into()),
        item_id: Some("t1".into()),
        cause,
        signals: vec![],
        reason: "R".into(),
        until: vec![],
        outcome: ActionOutcome::Done,
    }
}

// MNT-FR-CKVS, MNT-FR-YJOJ: a comment of the author and the comment of the
// running event turn give a cause. Every other comment gives none.
#[test]
fn only_the_author_and_a_running_event_give_a_cause() {
    let h = flow_harness();
    let app = h.handle();
    let synthesis = Participant::synthesis();
    assert_eq!(cause_of(&app, "c1", &human()), Some(ActionCause::Author));
    assert_eq!(cause_of(&app, "c1", &synthesis), None, "no event turn runs");
    event_turn(&h, "c1");
    assert_eq!(cause_of(&app, "c1", &synthesis), Some(ActionCause::Event));
    assert_eq!(cause_of(&app, "c2", &synthesis), None, "another comment");
}

// MNT-FR-NAIU, MNT-FR-AZLW: the budget counts the messages and the restarts of
// one run that the author did not ask for, and nothing else.
#[test]
fn the_budget_counts_the_actions_of_events_on_one_run() {
    use ActionCause as C;
    use ActionKind as K;
    let mut file = MaintainerFile::default();
    assert_eq!(file.budget_left("g1"), 2);
    for (kind, run, cause, left) in [
        (K::Message, "g1", C::Author, 2),
        (K::Message, "g2", C::Event, 2),
        (K::Hold, "g1", C::Event, 2),
        (K::Message, "g1", C::Event, 1),
        (K::Restart, "g1", C::External, 0),
    ] {
        file.record(acted(kind, run, cause));
        assert_eq!(file.budget_left("g1"), left, "{kind:?} {run} {cause:?}");
    }
    for _ in 0..300 {
        file.record(acted(K::Hold, "g3", C::Event));
    }
    assert_eq!(file.actions.len(), 200, "the newest ones stay");
}

// MNT-FR-YJOJ, MNT-FR-NAIU, MNT-FR-ZDRT: each refusal comes before the run is
// touched, and no refused call is an action.
#[test]
fn a_refused_action_is_no_action() {
    let h = flow_harness();
    let app = h.handle();
    let event = Some(ActionCause::Event);
    update_factory(&home(&app).unwrap(), |s| {
        s.task_mut("t1").runs.push("g1".into());
        Ok(())
    })
    .unwrap();
    let send = |run: &str, text: &str, cause| {
        message_factory_run(&app, run, text, SteeringMode::AfterStep, cause).unwrap_err().code
    };
    assert_eq!(send("g1", "Stop.", None), "action_not_allowed");
    assert_eq!(send("g1", "  ", event), "blank_reason");
    assert_eq!(send("g1", &"x".repeat(2001), event), "text_too_long");
    assert_eq!(send("g9", "Stop.", event), "unknown_run", "no run of a Factory item");
    let restart = restart_factory_run_turn(&app, "g9", "Stop.", event).unwrap_err();
    assert_eq!(restart.code, "unknown_run");
    assert!(list_actions(&app, None, None).unwrap().is_empty());
    update(&home(&app).unwrap(), |s| {
        s.record(acted(ActionKind::Message, "g1", ActionCause::Event));
        s.record(acted(ActionKind::Restart, "g1", ActionCause::Event));
        Ok(())
    })
    .unwrap();
    assert_eq!(send("g1", "Stop.", event), "budget_spent");
    // The author has no budget, so the call goes on to the run, which is unknown
    // to the run store of this project.
    assert_ne!(send("g1", "Stop.", Some(ActionCause::Author)), "budget_spent");
}

// MNT-FR-QFKW, MNT-FR-AZLW, MNT-FR-HXMV, FTL-FR-SZNE: a hold and a pause are
// kept with their cause and the signals of the event turn, and the list answers
// the newest first.
#[test]
fn a_hold_and_a_pause_are_kept_with_the_signals_that_caused_them() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    ready(&h, &fx);
    let app = h.handle();
    event_turn(&h, "c1");
    let until = vec!["t1".to_string()];
    let event = Some(ActionCause::Event);
    let done = hold_factory_item(&app, &fx, "d1", &until, "Both change the API.", event).unwrap();
    assert_eq!(done.actions_left, None, "a hold has no budget");
    record_maintainer_pause(&app, None, "of another agent");
    record_maintainer_pause(&app, Some(ActionCause::Author), "Two runs failed.");
    let found = list_actions(&app, None, None).unwrap();
    let kinds: Vec<_> = found.iter().map(|a| (a.kind, a.cause)).collect();
    assert_eq!(
        kinds,
        [(ActionKind::Pause, ActionCause::Author), (ActionKind::Hold, ActionCause::Event)]
    );
    assert_eq!(found[1].signals, ["stall:g1"]);
    assert_eq!((found[1].until.clone(), found[1].reason.as_str()), (until, "Both change the API."));
    assert!(found[0].signals.is_empty());
    assert!(list_actions(&app, Some("g1"), None).unwrap().is_empty());
    assert!(list_actions(&app, None, Some("2999-01-01T00:00:00Z")).unwrap().is_empty());
}
