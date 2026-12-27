//! The tool-form escalation of a live turn, through the loop
//! (`GXD-graduation-execution.md` GXD-FR-NCCQ, GXD-FR-QPXW, GXD-FR-XWPN,
//! GXD-FR-SDJY, GXD-FR-WWDL, GXD-FR-FFJU, GXD-FR-EKEU;
//! `ESU-escalate-to-user-tool.md` ESU-FR-MAWY, ESU-FR-CNON, ESU-FR-HWKC,
//! ESU-FR-08, ESU-FR-XDYC, ESU-FR-KQQR; `GOB-graduation-observability.md`
//! GOB-FR-PFRX; `RDC-read-decisions-tool.md` RDC-FR-EMIU).

use std::sync::Mutex;

use super::*;
use crate::tools::author_tools::{AuthorDesk, EscalationEnd};

/// The project setting of the question wait (PSS-FR-JFCB), in minutes.
fn set_question_wait(fx: &Fixture, minutes: i64) {
    let path = fx.root().join(".synthesis/project.toml");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, format!("graduationQuestionWaitMs = {}\n", minutes * 60_000)).unwrap();
}

fn question(text: &str) -> GraduationEscalationQuestion {
    GraduationEscalationQuestion { position: 1, question: text.to_string(), options: Vec::new() }
}

fn one_answer(text: &str) -> Vec<GraduationEscalationAnswer> {
    vec![GraduationEscalationAnswer {
        position: 1,
        answer: text.to_string(),
        summary: text.to_string(),
        note: Some("  ".to_string()),
    }]
}

fn answer(
    app: &tauri::AppHandle<Runtime>,
    run_id: &str,
    text: &str,
) -> Result<GraduationRun, String> {
    crate::graduation::answer_graduation_escalation(
        app.clone(),
        run_id.to_string(),
        one_answer(text),
        None,
        Default::default(),
    )
}

/// What the scripted agent saw while its turn ran.
#[derive(Default)]
struct Observed {
    during: Option<GraduationRun>,
    second_call: Option<String>,
    answered: Option<Result<GraduationRun, String>>,
    end: Option<EscalationEnd>,
    decisions: Option<usize>,
    clock: Option<crate::graduation::live_turn::TurnClock>,
}

// GXD-FR-NCCQ: a work turn and a review turn carry an author desk with the
// project's question wait, read before the dispatch, and 30 minutes where the
// project sets none.
#[test]
fn work_and_review_turns_carry_a_desk_with_the_question_wait() {
    let fx = Fixture::new();
    let stream = fx.stream("editor");
    let run = fx.enqueue(&stream, "Write the panel.");
    let dispatch = ScriptedDispatch::new(vec![Turn::work(), Turn::ready()]);
    fx.drive(&run, dispatch.clone());
    let waits: Vec<_> = dispatch.seen().iter().map(|seen| seen.question_wait).collect();
    assert_eq!(waits, [Some(std::time::Duration::from_secs(1800)); 2]);

    let fx = Fixture::new();
    set_question_wait(&fx, 10);
    let stream = fx.stream("editor");
    let run = fx.enqueue(&stream, "Write the panel.");
    let dispatch = ScriptedDispatch::new(vec![Turn::work(), Turn::ready()]);
    fx.drive(&run, dispatch.clone());
    assert_eq!(dispatch.seen()[0].question_wait, Some(std::time::Duration::from_secs(600)));
}

// GXD-FR-QPXW, GOB-FR-PFRX, ESU-FR-KQQR, ESU-FR-08, GXD-FR-EKEU, GXD-FR-XWPN,
// ESU-FR-CNON, RDC-FR-EMIU: a live escalation keeps the run `working`, waiting
// at its stage with `live_until`; a second call is refused; the answer is
// accepted while the run works, goes to the waiting call, and enters the
// ledger, which `read_decisions` reads at once; the turn then continues.
#[test]
fn a_live_escalation_is_answered_inside_the_turn() {
    let fx = Fixture::new();
    let stream = fx.stream("editor");
    let run = fx.enqueue(&stream, "Write the panel.");
    let observed = Arc::new(Mutex::new(Observed::default()));
    let (app, run_id, seen) = (fx.app.clone(), run.id.clone(), observed.clone());
    let asking = Turn::work().with_desk(move |desk: Arc<dyn AuthorDesk>| {
        let (app, run_id, seen) = (app.clone(), run_id.clone(), seen.clone());
        Box::pin(async move {
            let wait = desk
                .escalate("Two stores.".into(), vec![question("Which store?")])
                .expect("recorded");
            crate::graduation::live_turn::age_for_test(&run_id);
            let mut observed = Observed {
                during: crate::graduation::load_run(&app, &run_id).ok(),
                second_call: desk.escalate("Again.".into(), vec![question("Q?")]).err(),
                answered: Some(answer(&app, &run_id, "The file store")),
                ..Observed::default()
            };
            observed.end = Some(wait.await);
            observed.decisions = desk.read_decisions().map(|view| view.decisions.len());
            observed.clock = crate::graduation::live_turn::clock_of(&run_id);
            *seen.lock().unwrap() = observed;
        })
    });
    let dispatch = ScriptedDispatch::new(vec![asking, Turn::ready()]);
    let ended = fx.drive(&run, dispatch.clone());

    let observed = observed.lock().unwrap();
    // MNT-FR-CEDX: the end of the wait is an instant of the turn.
    let clock = observed.clock.as_ref().expect("the clock");
    assert_ne!(clock.resumed_at, clock.started_at);
    let during = observed.during.as_ref().expect("the run read during the turn");
    assert_eq!(during.state, GraduationRunState::Working);
    let escalation = during.escalation.as_ref().expect("the live escalation");
    assert_eq!(escalation.route, GraduationEscalationRoute::Tool);
    assert_eq!(escalation.origin, GraduationEscalationOrigin::Work);
    assert!(escalation.live_until.is_some(), "GXD-FR-QPXW: live_until while it waits");
    // DIB-FR-VRDP: the vendor of the live turn names the agent that asked.
    let vendor = during.live_turn.as_ref().and_then(|turn| match &turn.backend {
        crate::implementation_agents::AgentIdentity::Cli { vendor } => Some(vendor.clone()),
        crate::implementation_agents::AgentIdentity::Protocol { .. } => None,
    });
    assert_eq!(escalation.resume.as_ref().and_then(|r| r.vendor.clone()), vendor);
    assert_eq!(during.observability.stage_condition, GraduationStageCondition::Waiting);
    assert_eq!(
        observed.second_call.as_deref(),
        Some(crate::graduation::live_escalation::ALREADY_ESCALATED)
    );
    let answered = observed.answered.clone().expect("answered").expect("accepted");
    assert_eq!(answered.state, GraduationRunState::Working, "the run keeps its state");
    assert!(answered.escalation.is_none());
    let Some(EscalationEnd::Answered(answers)) = observed.end.clone() else {
        panic!("the waiting call got the answers: {:?}", observed.end)
    };
    assert_eq!(answers.len(), 1);
    assert_eq!((answers[0].answer.as_str(), answers[0].by), ("The file store", "author"));
    assert_eq!(answers[0].note, None, "a blank note is no note");
    assert_eq!(observed.decisions, Some(1), "RDC-FR-EMIU: the answer is in the ledger");

    assert_eq!(dispatch.turns_taken(), 2, "no turn was added for the answer");
    assert_eq!(ended.state, GraduationRunState::Completed);
    assert_eq!(ended.checkpoint.decisions.len(), 1);
    assert_eq!(ended.checkpoint.decisions[0].question, "Which store?");
    assert_eq!(ended.checkpoint.decisions[0].turn, "work");
    assert!(ended.escalation.is_none());
}

// EAC-FR-OPPF: a CLI that holds no long call shortens the wait of the desk, a
// later longer limit does not lengthen it, and the run says the shorter time.
#[test]
fn a_cli_with_a_short_call_shortens_the_wait() {
    use std::time::Duration;
    let fx = Fixture::new();
    let stream = fx.stream("editor");
    let run = fx.enqueue(&stream, "Write the panel.");
    let seen = Arc::new(Mutex::new(None));
    let (app, run_id, kept) = (fx.app.clone(), run.id.clone(), seen.clone());
    let asking = Turn::work().with_desk(move |desk: Arc<dyn AuthorDesk>| {
        let (app, run_id, kept) = (app.clone(), run_id.clone(), kept.clone());
        Box::pin(async move {
            for limit in [45, 100] {
                desk.limit_question_wait(Duration::from_secs(limit));
                assert_eq!(desk.question_wait(), Duration::from_secs(45));
            }
            let wait = desk
                .escalate("Two stores.".into(), vec![question("Which store?")])
                .expect("recorded");
            *kept.lock().unwrap() =
                crate::graduation::load_run(&app, &run_id).ok().and_then(|run| run.escalation);
            answer(&app, &run_id, "The file store").expect("accepted");
            wait.await;
        })
    });
    fx.drive(&run, ScriptedDispatch::new(vec![asking, Turn::ready()]));
    let asked = seen.lock().unwrap().clone().expect("the live escalation");
    let at = |text: &str| chrono::DateTime::parse_from_rfc3339(text).expect("a time").timestamp();
    let until = asked.live_until.expect("a live escalation has an end");
    assert_eq!(at(&until) - at(&asked.raised_at), 45);
}

// ESU-FR-MAWY, ESU-FR-HWKC, GXD-FR-WWDL, ESU-FR-XDYC, GXD-FR-XPUR: with a
// question wait of 0 the call ends at once; the turn's envelope escalation is
// folded into the tool-form one, which the run rests on with the session to
// resume; the answers then resume that session.
#[test]
fn an_open_tool_escalation_rests_the_run_when_the_turn_ends() {
    let fx = Fixture::new();
    set_question_wait(&fx, 0);
    let stream = fx.stream("editor");
    let run = fx.enqueue(&stream, "Write the panel.");
    let end = Arc::new(Mutex::new(None));
    let seen = end.clone();
    let asking = Turn::answering(Answer::Escalate(vec!["Asked in the envelope?".into()]))
        .with_session("session-7")
        .with_desk(move |desk: Arc<dyn AuthorDesk>| {
            let seen = seen.clone();
            Box::pin(async move {
                let wait = desk
                    .escalate("Two stores.".into(), vec![question("Which store?")])
                    .expect("recorded");
                *seen.lock().unwrap() = Some(wait.await);
            })
        });
    let rested = fx.drive(&run, ScriptedDispatch::new(vec![asking]));
    assert_eq!(end.lock().unwrap().clone(), Some(EscalationEnd::WaitEnded));
    assert_eq!(rested.state, GraduationRunState::AwaitingAuthor);
    let escalation = rested.escalation.as_ref().expect("the tool-form escalation");
    assert_eq!(escalation.route, GraduationEscalationRoute::Tool);
    assert_eq!(escalation.questions.len(), 1);
    assert_eq!(escalation.questions[0].question, "Which store?", "the envelope is not read");
    assert!(escalation.live_until.is_none());
    assert_eq!(escalation.resume.as_ref().and_then(|r| r.session_id.as_deref()), Some("session-7"));

    fx.app.state::<GraduationState>().set_loop_enabled(false);
    let queued = answer(&fx.app, &run.id, "The file store").expect("accepted");
    fx.app.state::<GraduationState>().set_loop_enabled(true);
    assert_eq!(queued.state, GraduationRunState::Queued);
    let dispatch = ScriptedDispatch::new(vec![Turn::work(), Turn::ready()]);
    let ended = fx.drive(&queued, dispatch.clone());
    assert_eq!(dispatch.seen()[0].resume_session.as_deref(), Some("session-7"));
    assert_eq!(ended.state, GraduationRunState::Completed);
    assert_eq!(ended.checkpoint.decisions.len(), 1);
}

// GXD-FR-SDJY, GXD-FR-EKEU: an answer given after the wait ended, while the
// turn still runs, is accepted; the run does not rest, and the phase that
// asked continues with the answers in the session of the turn.
#[test]
fn an_answer_after_the_wait_continues_the_phase_that_asked() {
    let fx = Fixture::new();
    set_question_wait(&fx, 0);
    let stream = fx.stream("editor");
    let run = fx.enqueue(&stream, "Write the panel.");
    let answered = Arc::new(Mutex::new(None));
    let (app, run_id, seen) = (fx.app.clone(), run.id.clone(), answered.clone());
    let asking =
        Turn::work().with_session("session-9").with_desk(move |desk: Arc<dyn AuthorDesk>| {
            let (app, run_id, seen) = (app.clone(), run_id.clone(), seen.clone());
            Box::pin(async move {
                let wait = desk
                    .escalate("Two stores.".into(), vec![question("Which store?")])
                    .expect("recorded");
                assert_eq!(wait.await, EscalationEnd::WaitEnded);
                *seen.lock().unwrap() = Some(answer(&app, &run_id, "The file store"));
                // The run continues; the next turn is driven by the test.
                app.state::<GraduationState>().set_loop_enabled(false);
            })
        });
    let after = fx.drive(&run, ScriptedDispatch::new(vec![asking]));
    fx.app.state::<GraduationState>().set_loop_enabled(true);
    let accepted = answered.lock().unwrap().clone().expect("answered").expect("accepted");
    assert_eq!(accepted.state, GraduationRunState::Working);
    assert_eq!(after.state, GraduationRunState::Queued, "no rest for the author");
    assert!(after.escalation.is_none());
    assert_eq!(after.checkpoint.decisions.len(), 1);
    assert_eq!(after.checkpoint.pending_escalation_answers.len(), 1);

    let dispatch = ScriptedDispatch::new(vec![Turn::work(), Turn::ready()]);
    let ended = fx.drive(&after, dispatch.clone());
    let work = &dispatch.seen()[0];
    assert_eq!(work.resume_session.as_deref(), Some("session-9"));
    assert_eq!(ended.state, GraduationRunState::Completed);
}

/// A work turn that asks through the tool, whose wait ends at once, and whose
/// container is left. `late` answers after the wait, while the turn still runs.
fn asking_with_its_container_left(fx: &Fixture, run: &GraduationRun, late: bool) -> Turn {
    let (app, run_id) = (fx.app.clone(), run.id.clone());
    Turn::work()
        .with_session("session-5")
        .with_desk(move |desk: Arc<dyn AuthorDesk>| {
            let (app, run_id) = (app.clone(), run_id.clone());
            Box::pin(async move {
                let wait = desk
                    .escalate("Two stores.".into(), vec![question("Which store?")])
                    .expect("recorded");
                assert_eq!(wait.await, EscalationEnd::WaitEnded);
                if late {
                    answer(&app, &run_id, "The file store").expect("accepted");
                }
            })
        })
        .leaving_the_container()
}

// GRD-FR-HWKB, GRD-FR-VTQS, GXD-FR-WWDL, GRD-FR-ZJHD: the open question of the
// tool form is kept with the answer of its turn, and Continue does not drop it.
#[test]
fn a_kept_answer_holds_the_open_question_of_the_tool() {
    let fx = Fixture::new();
    set_question_wait(&fx, 0);
    let stream = fx.stream("editor");
    let run = fx.enqueue(&stream, "Write the panel.");
    let asking = asking_with_its_container_left(&fx, &run, false);
    let blocked = fx.drive(&run, ScriptedDispatch::new(vec![asking]));
    assert_eq!(blocked.state, GraduationRunState::Blocked);
    assert!(blocked.escalation.is_none(), "no surface offers a question of a blocked run");
    let kept = blocked.checkpoint.kept_answer.as_ref().expect("a kept answer");
    assert_eq!(kept.escalation.as_ref().expect("kept").questions[0].question, "Which store?");

    let continued = fx.continue_run(&blocked);
    let dispatch = ScriptedDispatch::new(vec![]);
    let rested = fx.drive(&continued, dispatch.clone());
    assert_eq!(dispatch.turns_taken(), 0);
    assert_eq!(rested.state, GraduationRunState::AwaitingAuthor);
    let escalation = rested.escalation.as_ref().expect("the question");
    assert_eq!(escalation.route, GraduationEscalationRoute::Tool);
    assert_eq!(escalation.questions[0].question, "Which store?");
    assert_eq!(escalation.resume.as_ref().and_then(|r| r.session_id.as_deref()), Some("session-5"));
}

// GRD-FR-HWKB, GRD-FR-VTQS, GXD-FR-SDJY: the answers given after the wait are
// on the record while the run is blocked, and go into the phase that asked.
#[test]
fn a_kept_answer_holds_the_answers_given_after_the_wait() {
    let fx = Fixture::new();
    // The queue is offered the run again; the test drives it.
    fx.app.manage(driver::drive::SpawnTripwire::default());
    set_question_wait(&fx, 0);
    let stream = fx.stream("editor");
    let run = fx.enqueue(&stream, "Write the panel.");
    let asking = asking_with_its_container_left(&fx, &run, true);
    let blocked = fx.drive(&run, ScriptedDispatch::new(vec![asking]));
    assert_eq!(blocked.state, GraduationRunState::Blocked);
    let kept = blocked.checkpoint.kept_answer.as_ref().expect("a kept answer");
    assert_eq!(kept.late_answers.len(), 1);
    assert!(crate::graduation::live_escalation::take_late_answers(&run.id).is_empty());

    let continued = fx.continue_run(&blocked);
    let dispatch = ScriptedDispatch::new(vec![]);
    let queued = fx.drive(&continued, dispatch.clone());
    assert_eq!(dispatch.turns_taken(), 0);
    assert_eq!(queued.state, GraduationRunState::Queued, "no rest for the author");
    assert_eq!(queued.checkpoint.pending_escalation_answers.len(), 1);
    assert_eq!(queued.checkpoint.decisions.len(), 1, "the ledger takes the answer once");

    let dispatch = ScriptedDispatch::new(vec![Turn::work(), Turn::ready()]);
    let ended = fx.drive(&queued, dispatch.clone());
    assert_eq!(dispatch.seen()[0].resume_session.as_deref(), Some("session-5"));
    assert_eq!(ended.state, GraduationRunState::Completed);
}

// GXD-FR-FFJU: a turn that does not complete withdraws its open tool-form
// escalation; nothing enters the ledger, and the run rests as the outcome says.
#[test]
fn a_turn_that_does_not_complete_withdraws_its_escalation() {
    let fx = Fixture::new();
    set_question_wait(&fx, 0);
    let stream = fx.stream("editor");
    let run = fx.enqueue(&stream, "Write the panel.");
    let asking = Turn::answering(Answer::Process(ProcessOutcome::NonZeroExit)).with_desk(
        |desk: Arc<dyn AuthorDesk>| {
            Box::pin(async move {
                let wait = desk
                    .escalate("Two stores.".into(), vec![question("Which store?")])
                    .expect("recorded");
                let _ = wait.await;
            })
        },
    );
    let rested = fx.drive(&run, ScriptedDispatch::new(vec![asking]));
    assert_eq!(rested.state, GraduationRunState::Interrupted);
    assert!(rested.escalation.is_none(), "the escalation is withdrawn");
    assert!(rested.checkpoint.decisions.is_empty());
    let refused = answer(&fx.app, &run.id, "Too late");
    assert!(refused.is_err(), "nothing is left to answer");
}

// ESU-FR-08: a run that already holds an escalation refuses a tool call.
#[test]
fn a_run_that_holds_an_escalation_refuses_a_tool_call() {
    let fx = Fixture::new();
    let stream = fx.stream("editor");
    let mut run = fx.enqueue(&stream, "Write the panel.");
    run.escalation = Some(GraduationEscalation {
        reason: "Earlier.".into(),
        questions: vec![question("Earlier?")],
        origin: GraduationEscalationOrigin::Work,
        raised_at: crate::notes::now_rfc3339(),
        resume: None,
        route: GraduationEscalationRoute::Envelope,
        live_until: None,
    });
    run.state = GraduationRunState::Working;
    crate::graduation::save_run(&fx.app, &mut run).expect("saved");
    let desk = crate::graduation::live_escalation::GraduationAuthorDesk::new(
        &fx.app,
        &run,
        crate::graduation::live_turn::next_generation(),
        GraduationEscalationOrigin::Work,
        60_000,
    );
    let refused = desk.escalate("Now.".into(), vec![question("Now?")]).err();
    assert_eq!(refused.as_deref(), Some(crate::graduation::live_escalation::ALREADY_ESCALATED));
}

/// A run of `fx` saved as `working`, with no escalation.
fn working_run(fx: &Fixture) -> GraduationRun {
    let stream = fx.stream("editor");
    let mut run = fx.enqueue(&stream, "Write the panel.");
    run.state = GraduationRunState::Working;
    crate::graduation::save_run(&fx.app, &mut run).expect("saved");
    run
}

fn paused() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .start_paused(true)
        .build()
        .expect("a runtime")
}

// ESU-FR-HWKC, GXD-FR-SDJY, GOB-FR-PFRX, ESU-FR-MAWY: a wait of one minute
// ends with no answer: the call answers `answered: false`, `live_until` is
// cleared on the record, the escalation stays open, and the run no longer
// waits at its stage.
#[test]
fn a_wait_that_ends_clears_live_until_and_keeps_the_question() {
    let fx = Fixture::new();
    let run = working_run(&fx);
    let desk = crate::graduation::live_escalation::GraduationAuthorDesk::new(
        &fx.app,
        &run,
        crate::graduation::live_turn::next_generation(),
        GraduationEscalationOrigin::Work,
        60_000,
    );
    let wait = desk.escalate("Two stores.".into(), vec![question("Which store?")]).unwrap();
    let live = fx.reload(&run.id);
    let escalation = live.escalation.as_ref().expect("recorded");
    let until = escalation.live_until.clone().expect("live");
    // Both stamps come from one instant in the same RFC 3339 form, so they
    // compare as text.
    assert!(until > escalation.raised_at, "live_until is after raised_at: {until}");
    assert_eq!(live.observability.stage_condition, GraduationStageCondition::Waiting);
    let end = paused().block_on(wait);
    assert_eq!(end, EscalationEnd::WaitEnded);
    let after = fx.reload(&run.id);
    let open = after.escalation.as_ref().expect("the question stays");
    assert!(open.live_until.is_none(), "live_until is cleared");
    assert_ne!(after.observability.stage_condition, GraduationStageCondition::Waiting);
    assert!(crate::graduation::live_escalation::holds_open(&after));
}

// ESU-FR-CNON, GXD-FR-XWPN: an answer that comes at the moment the wait ends
// still reaches the call, and waits for no later phase.
#[test]
fn an_answer_at_the_end_of_the_wait_reaches_the_call() {
    let fx = Fixture::new();
    let run = working_run(&fx);
    let desk = crate::graduation::live_escalation::GraduationAuthorDesk::new(
        &fx.app,
        &run,
        crate::graduation::live_turn::next_generation(),
        GraduationEscalationOrigin::Work,
        60_000,
    );
    let wait = desk.escalate("Two stores.".into(), vec![question("Which store?")]).unwrap();
    let app = fx.app.clone();
    let run_id = run.id.clone();
    let (end, answered) = paused().block_on(async move {
        tokio::time::advance(std::time::Duration::from_secs(60)).await;
        let answered = answer(&app, &run_id, "The file store");
        (wait.await, answered)
    });
    assert!(answered.is_ok());
    let EscalationEnd::Answered(answers) = end else { panic!("answered: {end:?}") };
    assert_eq!(answers[0].answer, "The file store");
    let after = fx.reload(&run.id);
    assert!(after.checkpoint.pending_escalation_answers.is_empty());
    assert_eq!(after.checkpoint.decisions.len(), 1);
}

// GXD-FR-QPXW, GXD-FR-XPUR, ESU-FR-XDYC, ESU-FR-KQQR: a review turn that asks
// through the tool keeps the run `reviewing`; when it ends with the question
// open, the result form records nothing more, and the answers go to a fresh
// review turn that resumes no session.
#[test]
fn a_review_turn_asks_through_the_tool() {
    let fx = Fixture::new();
    set_question_wait(&fx, 0);
    let stream = fx.stream("editor");
    let run = fx.enqueue(&stream, "Write the panel.");
    let during = Arc::new(Mutex::new(None));
    let (app, run_id, seen) = (fx.app.clone(), run.id.clone(), during.clone());
    let review = Turn::answering(Answer::Escalate(vec!["Asked in the result?".into()]))
        .with_session("review-1")
        .with_desk(move |desk: Arc<dyn AuthorDesk>| {
            let (app, run_id, seen) = (app.clone(), run_id.clone(), seen.clone());
            Box::pin(async move {
                let wait = desk.escalate("Unclear.".into(), vec![question("Keep it?")]).unwrap();
                *seen.lock().unwrap() = crate::graduation::load_run(&app, &run_id).ok();
                let _ = wait.await;
            })
        });
    let rested = fx.drive(&run, ScriptedDispatch::new(vec![Turn::work(), review]));
    let during = during.lock().unwrap().clone().expect("read during the review");
    assert_eq!(during.state, GraduationRunState::Reviewing);
    assert_eq!(rested.state, GraduationRunState::AwaitingAuthor);
    let escalation = rested.escalation.as_ref().expect("the review's question");
    assert_eq!(escalation.origin, GraduationEscalationOrigin::Review);
    assert_eq!(escalation.route, GraduationEscalationRoute::Tool);
    assert_eq!(escalation.questions[0].question, "Keep it?");
    assert!(escalation.resume.is_none(), "a review resumes no session");

    fx.app.state::<GraduationState>().set_loop_enabled(false);
    let queued = answer(&fx.app, &run.id, "Yes").expect("accepted");
    fx.app.state::<GraduationState>().set_loop_enabled(true);
    let dispatch = ScriptedDispatch::new(vec![Turn::ready()]);
    let ended = fx.drive(&queued, dispatch.clone());
    let fresh = &dispatch.seen()[0];
    assert_eq!(fresh.part, driver::PART_REVIEW);
    assert!(fresh.resume_session.is_none(), "a fresh review turn");
    assert_eq!(ended.state, GraduationRunState::Completed);
    assert_eq!(ended.checkpoint.decisions[0].turn, "review");
}

// GXD-FR-SDJY, ESU-FR-13, ESU-FR-XDYC: after `answered: false` the agent ends
// its turn with `escalation_required`, as the `next` text says; an answer given
// before the turn ended makes no new escalation, and the next turn of the
// phase gets the answers in its input.
#[test]
fn the_late_answer_turn_that_ends_with_its_envelope_continues() {
    let fx = Fixture::new();
    set_question_wait(&fx, 0);
    let stream = fx.stream("editor");
    let run = fx.enqueue(&stream, "Write the panel.");
    let (app, run_id) = (fx.app.clone(), run.id.clone());
    let asking = Turn::answering(Answer::Escalate(vec!["Which store?".into()]))
        .with_session("session-4")
        .with_desk(move |desk: Arc<dyn AuthorDesk>| {
            let (app, run_id) = (app.clone(), run_id.clone());
            Box::pin(async move {
                let wait = desk.escalate("Two.".into(), vec![question("Which store?")]).unwrap();
                assert_eq!(wait.await, EscalationEnd::WaitEnded);
                answer(&app, &run_id, "The file store").expect("accepted");
                app.state::<GraduationState>().set_loop_enabled(false);
            })
        });
    let after = fx.drive(&run, ScriptedDispatch::new(vec![asking]));
    fx.app.state::<GraduationState>().set_loop_enabled(true);
    assert_eq!(after.state, GraduationRunState::Queued);
    assert!(after.escalation.is_none(), "the envelope makes no new escalation");
    let dispatch = ScriptedDispatch::new(vec![Turn::work(), Turn::ready()]);
    fx.drive(&after, dispatch.clone());
    let work = &dispatch.seen()[0];
    assert_eq!(work.resume_session.as_deref(), Some("session-4"));
    let given = work.input.get("escalation_answers").or_else(|| work.input.get("answers"));
    assert!(
        given.is_some_and(|answers| answers.to_string().contains("The file store")),
        "ESU-FR-13: the answers are in the input: {:?}",
        work.input.keys().collect::<Vec<_>>()
    );
}

// ESU-FR-KQQR: an envelope escalation records the route `envelope`, and a
// record written before the field existed reads as `envelope`.
#[test]
fn an_envelope_escalation_records_its_route() {
    let fx = Fixture::new();
    let stream = fx.stream("editor");
    let run = fx.enqueue(&stream, "Write the panel.");
    let rested = fx.drive(
        &run,
        ScriptedDispatch::new(vec![Turn::answering(Answer::Escalate(vec!["Q?".into()]))]),
    );
    let escalation = rested.escalation.as_ref().expect("recorded");
    assert_eq!(escalation.route, GraduationEscalationRoute::Envelope);
    let mut value = serde_json::to_value(escalation).unwrap();
    value.as_object_mut().unwrap().remove("route");
    let old: GraduationEscalation = serde_json::from_value(value).unwrap();
    assert_eq!(old.route, GraduationEscalationRoute::Envelope);
    assert!(old.live_until.is_none());
}
