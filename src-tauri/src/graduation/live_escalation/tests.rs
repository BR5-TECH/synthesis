//! Tests of the tool-form escalation of a live turn, without a loop.

use super::*;

fn decision(question: &str) -> GraduationDecision {
    GraduationDecision {
        question: question.into(),
        answer: "A".into(),
        summary: "S".into(),
        note: None,
        turn: "work".into(),
        pass: 1,
    }
}

fn steering(id: &str, state: &str, seq: Option<u64>) -> SteeringEntry {
    SteeringEntry {
        id: id.into(),
        text: format!("text {id}"),
        mode: "after_step".into(),
        by: Default::default(),
        state: state.into(),
        turn_kind: "work".into(),
        pass: 1,
        submitted_at: "2026-12-21T10:00:00Z".into(),
        delivered_at: seq.map(|_| "2026-12-21T10:01:00Z".to_string()),
        delivery_seq: seq,
    }
}

fn open_escalation() -> GraduationEscalation {
    GraduationEscalation {
        reason: "R".into(),
        questions: vec![GraduationEscalationQuestion {
            position: 1,
            question: "Q?".into(),
            options: Vec::new(),
        }],
        origin: GraduationEscalationOrigin::Work,
        raised_at: "2026-12-21T10:00:00Z".into(),
        resume: None,
        route: GraduationEscalationRoute::Tool,
        live_until: Some("2026-12-21T10:30:00Z".into()),
    }
}

fn working(id: &str) -> GraduationRun {
    let mut run = GraduationRun::new_for_test(id, "d1", "2026-12-21T09:00:00Z");
    run.state = GraduationRunState::Working;
    run
}

fn hold(run_id: &str, ask: Ask) {
    asks().insert(run_id.to_string(), ask);
}

fn ask(generation: u64) -> Ask {
    Ask {
        generation,
        open: Some(open_escalation()),
        waiting: None,
        ledger_base: None,
        added: Vec::new(),
        pending: Vec::new(),
    }
}

// RDC-FR-EMIU, RDC-FR-GDBT: the view holds the ledger in ledger order and the
// delivered steering entries alone, in delivery order.
#[test]
fn the_decisions_view_holds_the_ledger_and_the_delivered_steering_in_order() {
    let mut run = working("le-view");
    run.checkpoint.decisions = vec![decision("First?"), decision("Second?")];
    run.steering = vec![
        steering("s3", steering::STATE_DELIVERED, Some(2)),
        steering("s1", "queued", None),
        steering("s2", steering::STATE_DELIVERED, Some(1)),
        steering("s4", "withdrawn", None),
    ];
    run.steering[2].by = crate::implementation_agents::SteeringSender::Maintainer;
    let view = decisions_view(&run, "work");
    let questions: Vec<_> = view.decisions.iter().map(|d| d.question.as_str()).collect();
    assert_eq!(questions, ["First?", "Second?"]);
    let texts: Vec<_> = view.author_steering.iter().map(|s| s.text.as_str()).collect();
    assert_eq!(texts, ["text s2", "text s3"]);
    let from: Vec<_> = view.author_steering.iter().map(|s| s.from).collect();
    assert_eq!(from, ["maintainer", "author"]);
    // RST-FR-ADRQ: a review reads no text of the Maintainer.
    for kind in ["review", "merge_review"] {
        let view = decisions_view(&run, kind);
        let texts: Vec<_> = view.author_steering.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(texts, ["text s3"], "{kind}");
    }
}

// GXD-FR-QPXW, GOB-FR-PFRX: an overlay gives a working run the live
// escalation and the condition `waiting`; a run that does no agent work gets
// nothing.
#[test]
fn an_overlay_gives_a_working_run_its_live_escalation() {
    hold("le-overlay", ask(1));
    let mut run = working("le-overlay");
    overlay(&mut run);
    assert_eq!(run.escalation.as_ref().map(|e| e.route), Some(GraduationEscalationRoute::Tool));
    assert_eq!(run.observability.stage_condition, GraduationStageCondition::Waiting);
    let mut resting = working("le-overlay");
    resting.state = GraduationRunState::AwaitingAuthor;
    overlay(&mut resting);
    assert!(resting.escalation.is_none());
    asks().remove("le-overlay");
}

// GXD-FR-XWPN: the ledger entries of an answer are added once, however many
// copies of the run are written, and an answered tool escalation is not
// brought back by an older copy.
#[test]
fn an_answer_reaches_every_copy_of_the_run_once() {
    hold("le-answer", ask(2));
    let mut command_copy = working("le-answer");
    overlay(&mut command_copy);
    let escalation = command_copy.escalation.clone().expect("open");
    let answers = vec![GraduationEscalationAnswer {
        position: 1,
        answer: "A".into(),
        summary: "S".into(),
        note: None,
    }];
    assert_eq!(
        answer(&mut command_copy, &escalation, &answers, vec![decision("Q?")]),
        Some(Delivery::ToThePhaseThatAsked),
        "no call waits"
    );
    assert_eq!(command_copy.checkpoint.decisions.len(), 1);
    assert_eq!(command_copy.checkpoint.pending_escalation_answers.len(), 1, "no call waits");
    overlay(&mut command_copy);
    assert_eq!(command_copy.checkpoint.decisions.len(), 1, "added once");

    let mut loop_copy = working("le-answer");
    loop_copy.escalation = Some(escalation.clone());
    overlay(&mut loop_copy);
    assert!(loop_copy.escalation.is_none(), "an older copy does not bring it back");
    assert_eq!(loop_copy.checkpoint.decisions.len(), 1);

    assert!(!holds_open(&loop_copy), "nothing is left to answer");
    let left = end_turn(&mut loop_copy, 2);
    assert!(left.open.is_none());
    assert_eq!(loop_copy.checkpoint.decisions.len(), 1);
    assert_eq!(take_late_answers("le-answer").len(), 1, "GXD-FR-SDJY: kept for the loop");
    assert!(take_late_answers("le-answer").is_empty(), "taken once");
}

// GXD-FR-WWDL, GXD-FR-FFJU: the end of a turn takes its open escalation out
// of this process, without `live_until`, and the end of another dispatch
// changes nothing.
#[test]
fn the_end_of_a_turn_takes_its_open_escalation() {
    hold("le-end", ask(3));
    let mut run = working("le-end");
    assert!(holds_open(&run));
    assert!(end_turn(&mut run, 4).open.is_none(), "another dispatch takes nothing");
    let left = end_turn(&mut run, 3);
    let open = left.open.expect("the open escalation");
    assert!(open.live_until.is_none());
    assert!(!holds_open(&run));
    run.escalation = Some(open);
    overlay(&mut run);
    assert!(run.escalation.is_some(), "with no live turn, the loop's copy stands");
}

// GXD-FR-NCCQ: a new dispatch lets go of what an earlier dispatch left.
#[test]
fn a_new_dispatch_lets_go_of_an_earlier_escalation() {
    hold("le-begin", ask(5));
    begin_turn("le-begin");
    let mut run = working("le-begin");
    overlay(&mut run);
    assert!(run.escalation.is_none());
    assert!(!holds_open(&run));
}

// GXD-FR-XWPN: a copy of the run read between two answers of one turn gets
// the entry of the second answer alone, so no entry is lost or doubled.
#[test]
fn a_copy_read_between_two_answers_gets_the_second_entry_alone() {
    let mut first = ask(6);
    first.ledger_base = Some(1);
    first.added = vec![decision("First?"), decision("Second?")];
    let mut between = working("le-between");
    between.checkpoint.decisions = vec![decision("Earlier?"), decision("First?")];
    extend_ledger(&mut between, &first);
    let questions: Vec<_> =
        between.checkpoint.decisions.iter().map(|d| d.question.as_str()).collect();
    assert_eq!(questions, ["Earlier?", "First?", "Second?"]);
    extend_ledger(&mut between, &first);
    assert_eq!(between.checkpoint.decisions.len(), 3, "a full copy gets nothing");
}

// GXD-FR-XWPN: an answer reaches a call that waits.
#[test]
fn an_answer_reaches_the_waiting_call() {
    let (sender, mut receiver) = oneshot::channel();
    let mut waiting = ask(7);
    waiting.waiting = Some(sender);
    hold("le-waiting", waiting);
    let mut run = working("le-waiting");
    overlay(&mut run);
    let escalation = run.escalation.clone().expect("open");
    let answers = vec![GraduationEscalationAnswer {
        position: 1,
        answer: "A".into(),
        summary: "S".into(),
        note: None,
    }];
    let delivery = answer(&mut run, &escalation, &answers, vec![decision("Q?")]);
    assert_eq!(delivery, Some(Delivery::ToTheWaitingCall));
    assert!(run.checkpoint.pending_escalation_answers.is_empty());
    let given = receiver.try_recv().expect("the call got the answers");
    assert_eq!(given[0].by, "author");
    asks().remove("le-waiting");
}
