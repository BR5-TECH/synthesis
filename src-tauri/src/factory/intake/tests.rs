//! The tests of the intake (`FIN-factory-intake.md`) on an open project with a
//! GitHub plan. The turns are those of the test: no model runs.

use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use tauri::test::MockRuntime as Mock;
use tauri::{AppHandle, Manager as _};

use super::model::*;
use super::ops::{reply_impl, submit_impl, NewRequest};
use super::reading::{list_impl, read_impl, waiting_requests};
use super::state::{state_of, Facts};
use super::turns::{finish, recover, start_next, Turns};
use super::{load, target_of, update};
use crate::comments::{
    self, Discussion, FactorySurface, Participant, PendingQuestion, PendingQuestionSet, Stamp,
};
use crate::delivery::github::tests::fake::{listen, Harness};
use crate::delivery::settings::{DeliverySettings, DeliverySourceChoice};
use crate::factory::orchestrator::go::model::{Go, GoScope};
use crate::factory::orchestrator::go::{preview::preview_impl, run::go_impl};
use crate::factory::orchestrator::store::home;
use crate::factory::orchestrator::tests_fake::FakeEffects;
use crate::logging::BUFFER;
use crate::map_plan::{
    CreateIssueFields, MapPlanRow, NewDraftFields, ProposalComment, RowFields, RowState,
};

/// The turns of a test: which threads have one, and what was started.
#[derive(Default)]
struct FakeTurns {
    running: Mutex<HashSet<String>>,
    started: Mutex<Vec<String>>,
    refuses: Mutex<Option<String>>,
}

impl Turns<Mock> for FakeTurns {
    fn runs_in(&self, _: &AppHandle<Mock>, discussion_id: &str) -> bool {
        self.running.lock().unwrap().contains(discussion_id)
    }

    fn start(&self, _: &AppHandle<Mock>, thread: &Discussion, comment: &str) -> Result<(), String> {
        if let Some(code) = self.refuses.lock().unwrap().clone() {
            return Err(code);
        }
        assert!(thread.comments.iter().any(|c| c.id == comment), "the comment is in the thread");
        self.running.lock().unwrap().insert(thread.id.clone());
        self.started.lock().unwrap().push(comment.to_string());
        Ok(())
    }
}

struct World {
    h: Harness,
    turns: FakeTurns,
}

fn source() -> RequestSource {
    RequestSource::ExternalAgent { connection_id: "c1".into(), name: "claude".into() }
}

fn wish(title: &str) -> NewRequest {
    NewRequest {
        title: title.into(),
        text: "An alert comes two times.".into(),
        links: vec!["https://example.com/1".into()],
    }
}

impl World {
    fn new() -> World {
        let h = Harness::github_plan();
        h.save_delivery_settings(&DeliverySettings {
            source: DeliverySourceChoice::Github,
            ..DeliverySettings::default()
        });
        crate::delivery::github::load_plan_impl(&h.handle(), true).unwrap();
        h.app.manage(crate::map_plan::DispatchSeam(Arc::new(|_| Ok(()))));
        World { h, turns: FakeTurns::default() }
    }

    fn submit(&self, title: &str) -> String {
        self.try_submit(wish(title)).expect("a request").request_id
    }

    fn try_submit(
        &self,
        sent: NewRequest,
    ) -> Result<super::ops::Accepted, crate::factory::FactoryError> {
        submit_impl(&self.h.handle(), &self.turns, source(), sent)
    }

    fn reply(&self, id: &str, reply: Reply) -> Result<RequestState, String> {
        reply_impl(&self.h.handle(), &self.turns, &source(), id, reply)
            .map(|accepted| accepted.state)
            .map_err(|e| e.code)
    }

    fn view(&self, id: &str) -> RequestView {
        read_impl(&self.h.handle(), &self.turns, id).expect("the request")
    }

    fn started(&self) -> usize {
        self.turns.started.lock().unwrap().len()
    }

    fn thread(&self, id: &str) -> Discussion {
        let found = comments::fold_factory_discussions(
            &self.h.machine_store(),
            FactorySurface::Intake,
            Some(id),
        );
        found.into_iter().next().expect("the thread")
    }

    /// The turn in the thread of the request ends, and the next one can start.
    fn end_turn(&self, id: &str, failure: Option<&str>) {
        let app = self.h.handle();
        self.turns.running.lock().unwrap().remove(&self.thread(id).id);
        finish(&app, &home(&app).unwrap(), id, failure.map(str::to_string), "ended");
        start_next(&app, &self.turns);
    }

    fn say(&self, id: &str, by: &Participant, text: &str) {
        let thread = self.thread(id);
        comments::append_agent_comment_with(
            &self.h.machine_store(),
            thread.log_ref(),
            &thread.id,
            crate::notes::new_note_id(),
            text.into(),
            Vec::new(),
            Stamp { by, at: &crate::notes::now_rfc3339() },
        )
        .expect("a comment");
    }

    /// The agent asks two questions in the thread.
    fn ask(&self, id: &str) -> PendingQuestionSet {
        let thread = self.thread(id);
        let option = |position: usize, value: &str| comments::QuestionOption {
            position,
            value: value.into(),
            description: Some("It costs less.".into()),
        };
        let question = |position: usize, text: &str| PendingQuestion {
            position,
            text: text.into(),
            options: vec![option(1, "Yes"), option(2, "No")],
        };
        let set = PendingQuestionSet {
            set_id: crate::notes::new_note_id(),
            discussion_id: thread.id.clone(),
            asked_by: gerald(),
            asked_at: "2026-01-02T00:00:00Z".into(),
            questions: vec![question(1, "Only for email?"), question(2, "Also in the log?")],
            tool_calls: Vec::new(),
            advisors: None,
            topic_id: None,
        };
        let root = self.h.root();
        comments::reserve_question_set_record(&self.h.machine_store(), &root, &thread.id, &set)
            .expect("the set");
        set
    }

    /// The agent proposes a defect with its change request.
    fn propose_fix(&self, id: &str) -> GoScope {
        let row = |key: &str, fields| MapPlanRow {
            key: key.into(),
            fields,
            state: RowState::Waiting,
            blocked_by: None,
            error: None,
            result: None,
            progress: None,
        };
        let defect = CreateIssueFields {
            title: "Alerts come twice".into(),
            body: Some("One event, two emails.".into()),
            issue_type: Some("Bug".into()),
            milestone: None,
            milestone_row: None,
            parent: None,
            labels: Vec::new(),
            release: None,
            priority: None,
            hld: None,
        };
        let fix = NewDraftFields {
            name: "Send one alert".into(),
            body: "Each event sends one alert.\n".into(),
            parent_row: Some("d".into()),
            ..Default::default()
        };
        let rows =
            vec![row("d", RowFields::CreateIssue(defect)), row("c", RowFields::NewDraft(fix))];
        let thread = self.thread(id);
        let origin = crate::agent_conversations::ConversationOrigin::of(&thread);
        let comment =
            ProposalComment { body: "One fix.".into(), author: gerald(), spoken_original: None };
        let proposal =
            crate::map_plan::record_map_plan_proposal(&self.h.handle(), &origin, rows, comment)
                .expect("a proposal");
        GoScope::Package {
            discussion_id: thread.id,
            proposal_id: proposal.id,
            row_key: "d".into(),
            edits: Vec::new(),
        }
    }

    fn go(&self, scope: &GoScope) {
        let (app, fx) = (self.h.handle(), FakeEffects::default());
        let shown = preview_impl(&app, &BUFFER, &fx, scope, &[]).expect("a preview");
        let go = Go {
            scope: scope.clone(),
            plan_revision: shown.plan_revision,
            seen: shown.seen,
            order: Vec::new(),
            hold: Vec::new(),
            merge_rule: None,
        };
        let done = go_impl(&app, &BUFFER, &fx, go, false).expect("a Go");
        assert!(done.complete, "{:?}", done.error);
    }
}

fn gerald() -> Participant {
    Participant::Agent {
        agent_id: "gerald".into(),
        handle: "Gerald".into(),
        model: None,
        title: None,
    }
}

fn octo() -> Participant {
    Participant::Human { login: "octo".into(), display_name: None, email: None }
}

fn choose(question: usize, option: usize) -> Answer {
    Answer { question, option: Some(option), own_words: None, note: None }
}

fn own(question: usize, words: &str) -> Answer {
    Answer { question, option: None, own_words: Some(words.into()), note: None }
}

// FIN-FR-VEAF: each row of the state table, and which one wins.
#[test]
fn the_state_is_the_first_row_that_applies() {
    let work = |needs_go: bool, finished: bool| Work {
        kind: WorkKind::Task,
        id: "t".into(),
        title: "T".into(),
        status: "ready",
        pull_request: None,
        needs_go,
        finished,
    };
    let (no_go, going, done) = ([work(true, false)], [work(false, false)], [work(false, true)]);
    let none: &[Work] = &[];
    let base = Facts { work: Some(none), ..Facts::default() };
    let all = Facts {
        in_work: true,
        failed: true,
        questions: true,
        open_rows: true,
        accepted: 1,
        rejected: 1,
        resolved: false,
        work: Some(&no_go),
    };
    for (name, facts, expected) in [
        ("a turn wins over each other fact", all.clone(), RequestState::InWork),
        ("a failure", Facts { in_work: false, ..all.clone() }, RequestState::Failed),
        (
            "questions",
            Facts { in_work: false, failed: false, ..all.clone() },
            RequestState::NeedsAnswers,
        ),
        ("a row", Facts { open_rows: true, rejected: 1, ..base.clone() }, RequestState::WaitsForGo),
        (
            "work with no Go",
            Facts { accepted: 1, work: Some(&no_go), ..base.clone() },
            RequestState::WaitsForGo,
        ),
        ("work", Facts { accepted: 1, work: Some(&going), ..base.clone() }, RequestState::Planned),
        (
            "no plan to read",
            Facts { accepted: 1, work: None, ..base.clone() },
            RequestState::Planned,
        ),
        ("finished", Facts { accepted: 1, work: Some(&done), ..base.clone() }, RequestState::Done),
        ("an edit alone", Facts { accepted: 1, ..base.clone() }, RequestState::Done),
        ("rejected", Facts { rejected: 2, ..base.clone() }, RequestState::Declined),
        (
            "resolved with a row and a question",
            Facts {
                open_rows: true,
                questions: true,
                failed: true,
                resolved: true,
                ..base.clone()
            },
            RequestState::Declined,
        ),
        (
            "resolved with work",
            Facts { accepted: 1, resolved: true, work: Some(&going), ..base.clone() },
            RequestState::Planned,
        ),
        ("an answer", base, RequestState::Answered),
    ] {
        assert_eq!(state_of(&facts), expected, "{name}");
    }
}

// FIN-FR-AHHH, FIN-FR-VKYQ: a request outside the limits, and a project with no
// plan, store nothing and start nothing.
#[test]
fn a_bad_request_stores_nothing() {
    let w = World::new();
    let long = |n: usize| "x".repeat(n);
    let with = |change: fn(&mut NewRequest, String), text: String| {
        let mut sent = wish("Fix the alerts");
        change(&mut sent, text);
        sent
    };
    for (name, sent) in [
        ("blank title", with(|s, t| s.title = t, "  ".into())),
        ("long title", with(|s, t| s.title = t, long(201))),
        ("two lines", with(|s, t| s.title = t, "a\nb".into())),
        ("blank text", with(|s, t| s.text = t, "\n".into())),
        ("long text", with(|s, t| s.text = t, long(20_001))),
        ("long link", with(|s, t| s.links = vec![t], long(501))),
        ("many links", with(|s, t| s.links = vec![t; 11], "a".into())),
    ] {
        assert_eq!(w.try_submit(sent).unwrap_err().code, "invalid_request", "{name}");
    }
    let nowhere = DeliverySourceChoice::File { flow_id: "plans/none.flow.json".into() };
    let settings = DeliverySettings { source: nowhere, ..DeliverySettings::default() };
    w.h.save_delivery_settings(&settings);
    assert_eq!(w.try_submit(wish("Fix")).unwrap_err().code, "no_plan");
    assert_eq!(w.started(), 0);
    assert!(list_impl(&w.h.handle(), &w.turns).unwrap().is_empty());
}

// FIN-FR-AKQF, FIN-FR-BOER, FIN-FR-MZXT, FIN-FR-LYWI, FIN-FR-ULRB, FDS-FR-KEHY,
// FDS-FR-EDZY: a request opens its thread in the name of its source and starts
// one turn, which reads it. The same call again gives the same request. After an
// answer it is a new wish.
#[test]
fn a_request_opens_its_thread_and_starts_one_turn() {
    let w = World::new();
    let told = listen(&w.h.handle(), super::INTAKE_CHANGED);
    let id = w.submit("  Fix the alerts ");
    let thread = w.thread(&id);
    assert_eq!(thread.target, target_of(&id));
    assert_eq!(
        thread.comments[0].body,
        "**Fix the alerts**\n\nAn alert comes two times.\n\nLinks:\n\n- https://example.com/1"
    );
    assert_eq!(thread.comments[0].author, crate::external_agents::participant("c1", "claude"));
    assert_eq!(*w.turns.started.lock().unwrap(), [thread.comments[0].id.clone()]);
    assert_eq!(w.view(&id).state, RequestState::InWork);
    assert!(told.lock().unwrap()[0].contains(&id));

    assert_eq!(w.submit("Fix the alerts"), id);
    assert_eq!((w.started(), w.thread(&id).comments.len()), (1, 1));

    let sees = crate::factory::discussions::sees::assemble(
        &crate::factory::discussions::sees::Reader::new(&w.h.handle(), &FakeEffects::default()),
        FactorySurface::Intake,
        Some(&id),
        &Default::default(),
    );
    assert_eq!(sees[0].entry.kind, "request");
    assert!(sees[0].text.contains("external agent `claude`"), "{}", sees[0].text);
    assert!(sees[0].text.contains("no decision of the author"));

    w.say(&id, &gerald(), "It exists: see `A-1`.");
    w.end_turn(&id, None);
    let view = w.view(&id);
    assert_eq!((view.state, view.messages.len()), (RequestState::Answered, 1));
    assert_eq!(view.messages[0].text, "It exists: see `A-1`.");
    assert_ne!(w.submit("Fix the alerts"), id);
}

// FIN-FR-QNVK, FIN-FR-JCPG: one input works at a time in a project, the oldest
// first. An input also waits for a turn that the author started in its thread.
#[test]
fn the_inputs_work_one_after_the_other() {
    let w = World::new();
    let ids: Vec<String> = ["One", "Two", "Three"].iter().map(|t| w.submit(t)).collect();
    assert_eq!(w.started(), 1);
    // The author writes in the second thread before its own turn comes.
    let second = w.thread(&ids[1]).id;
    w.turns.running.lock().unwrap().insert(second.clone());
    w.end_turn(&ids[0], None);
    let third = w.thread(&ids[2]).comments[0].id.clone();
    assert_eq!(w.turns.started.lock().unwrap().last(), Some(&third), "the second one waits");
    w.end_turn(&ids[2], None);
    assert_eq!(w.started(), 2);
    assert_eq!(w.view(&ids[1]).state, RequestState::InWork);
    w.turns.running.lock().unwrap().remove(&second);
    start_next(&w.h.handle(), &w.turns);
    assert_eq!(w.started(), 3);
}

// FIN-FR-BFRX: a turn that does not start or that fails gives the cause. The next
// message tries again, and a good turn ends the state.
#[test]
fn a_failed_turn_shows_its_cause_until_the_next_one() {
    let w = World::new();
    *w.turns.refuses.lock().unwrap() = Some("slot_agent_unavailable".into());
    let id = w.submit("Fix");
    let view = w.view(&id);
    assert_eq!(view.state, RequestState::Failed);
    assert_eq!(view.failure.as_deref(), Some("slot_agent_unavailable"));
    *w.turns.refuses.lock().unwrap() = None;
    let again = || w.reply(&id, Reply::Message("Try again.".into()));
    assert_eq!(again(), Ok(RequestState::InWork));
    w.end_turn(&id, Some("rate_limited"));
    assert_eq!(w.view(&id).failure.as_deref(), Some("rate_limited"));
    again().unwrap();
    assert_eq!(w.view(&id).failure, None);
    w.end_turn(&id, None);
    assert_eq!(w.view(&id).state, RequestState::Answered);
}

// FIN-FR-DIMN: a restart starts a lost turn again one time. The second loss ends
// it. An input that did not start is not lost.
#[test]
fn a_lost_turn_starts_again_one_time() {
    let w = World::new();
    let (first, second) = (w.submit("One"), w.submit("Two"));
    let restart = || {
        w.turns.running.lock().unwrap().clear();
        recover(&w.h.handle(), &w.turns);
    };
    restart();
    assert_eq!(w.started(), 2);
    let started = w.turns.started.lock().unwrap().clone();
    assert_eq!(started[0], started[1], "the same input");
    // The project opens again while the turn runs: nothing is lost.
    recover(&w.h.handle(), &w.turns);
    assert_eq!(w.started(), 2);
    restart();
    let view = w.view(&first);
    assert_eq!((view.state, view.failure.as_deref()), (RequestState::Failed, Some("turn_lost")));
    assert_eq!(w.view(&second).state, RequestState::InWork);
    assert_eq!(w.started(), 3);
}

// FIN-FR-DWBO, FIN-FR-OEDH, FIN-FR-FBIO, FIN-FR-RPLJ, FIN-FR-GFYT, ITL-FR-XRVQ: the source
// reads the questions, and answers all of them. Its answers carry its name. An
// incomplete answer records nothing and names each question.
#[test]
fn a_source_answers_the_questions_of_the_agent() {
    let w = World::new();
    let id = w.submit("Fix");
    assert_eq!(w.reply(&id, Reply::Answers(vec![choose(1, 1)])), Err("no_open_questions".into()));
    w.ask(&id);
    w.end_turn(&id, None);
    let view = w.view(&id);
    assert_eq!(view.state, RequestState::NeedsAnswers);
    assert_eq!(view.questions[1].question, "Also in the log?");
    assert_eq!(view.questions[1].options[0].label, "Yes");
    let waiting = waiting_requests(&w.h.handle()).unwrap();
    assert_eq!((waiting.len(), waiting[0].questions), (1, 2));
    assert_eq!((waiting[0].id.as_str(), waiting[0].from.as_str()), (id.as_str(), "claude"));

    assert_eq!(w.reply(&id, Reply::Message("Hello".into())), Err("questions_open".into()));
    let with_note = |answer: Answer| Answer { note: Some("Soon.".into()), ..answer };
    let both = Answer { own_words: Some("x".into()), ..choose(1, 1) };
    let before = w.thread(&id).comments.len();
    for (name, answers, says) in [
        ("one is missing", vec![choose(1, 1)], "Question 2 has no answer."),
        ("two for one", vec![choose(1, 1), choose(1, 2), choose(2, 1)], "more than one"),
        ("unknown option", vec![choose(1, 3), choose(2, 1)], "no option with this position"),
        ("both forms", vec![both, choose(2, 1)], "and not both"),
        ("blank words", vec![own(1, " "), choose(2, 1)], "needs an option or own words"),
        ("a note on own words", vec![with_note(own(1, "x")), choose(2, 1)], "a note goes with"),
        ("unknown question", vec![choose(1, 1), choose(2, 1), choose(3, 1)], "Question 3 does not"),
    ] {
        let refused = reply_impl(&w.h.handle(), &w.turns, &source(), &id, Reply::Answers(answers))
            .unwrap_err();
        assert_eq!(refused.code, "answers_incomplete", "{name}");
        assert!(refused.message.contains(says), "{name}: {}", refused.message);
    }
    assert_eq!(w.thread(&id).comments.len(), before);

    let good = vec![own(2, "Only errors"), with_note(choose(1, 2))];
    assert_eq!(w.reply(&id, Reply::Answers(good)), Ok(RequestState::InWork));
    let thread = w.thread(&id);
    let bodies: Vec<&str> = thread.comments[before..].iter().map(|c| c.body.as_str()).collect();
    assert_eq!(bodies[1], "**Selected option:** No\n\n**Note:** Soon.");
    assert_eq!(bodies[3], "**Own answer:** Only errors");
    for at in [before + 1, before + 3] {
        assert!(crate::external_agents::is_external(&thread.comments[at].author));
    }
    assert_eq!(w.turns.started.lock().unwrap().last(), Some(&thread.comments[before + 3].id));
    assert!(waiting_requests(&w.h.handle()).unwrap().is_empty());
}

// FIN-FR-DWBO: the author answers in the application first. The source then gets
// `no_open_questions`, and reads what was answered.
#[test]
fn the_first_full_answer_counts() {
    let w = World::new();
    let id = w.submit("Fix");
    let set = w.ask(&id);
    w.end_turn(&id, None);
    let answer = |position: usize| comments::QuestionAnswer {
        question_position: position,
        option_position: Some(1),
        option_value: Some("Yes".into()),
        own_answer: None,
        note: None,
    };
    comments::commit_question_answers(
        &w.h.machine_store(),
        &w.h.root(),
        &w.thread(&id).id,
        &set.set_id,
        &[answer(1), answer(2)],
        &octo(),
    )
    .unwrap();
    let late = Reply::Answers(vec![choose(1, 2), choose(2, 2)]);
    assert_eq!(w.reply(&id, late), Err("no_open_questions".into()));
    let read: Vec<(String, &str)> =
        w.view(&id).messages.into_iter().map(|m| (m.text, m.author_kind)).collect();
    assert_eq!(read[1], ("**Selected option:** Yes".to_string(), "person"));
}

// FIN-FR-NPHH, FIN-FR-UFOZ, FIN-FR-JKBY, FIN-FR-RPLJ, FOR-FR-DITV: a request for a
// fix goes from the proposal through one Go to the finished work.
#[test]
fn a_request_follows_its_work_to_the_end() {
    let w = World::new();
    let id = w.submit("Fix the alerts");
    let scope = w.propose_fix(&id);
    w.end_turn(&id, None);
    let view = w.view(&id);
    assert_eq!(view.state, RequestState::WaitsForGo);
    let shown: Vec<_> = view.proposed.iter().map(|p| (p.kind, p.title.as_str())).collect();
    let expected =
        [(ProposedKind::Defect, "Alerts come twice"), (ProposedKind::Change, "Send one alert")];
    assert_eq!(shown, expected);
    assert_eq!(view.proposed[1].text, "Each event sends one alert.\n");
    assert!(view.work.is_empty());

    w.go(&scope);
    let view = w.view(&id);
    assert_eq!(view.state, RequestState::Planned);
    assert_eq!(view.work.len(), 1, "the change request counts as its defect");
    assert_eq!((view.work[0].kind, view.work[0].status), (WorkKind::Defect, "ready"));

    let number: u64 = view.work[0].id.trim_start_matches("issue-").parse().unwrap();
    w.h.fake.lock().issues.iter_mut().find(|i| i.number == number).unwrap().state = "closed".into();
    crate::delivery::github::load_plan_impl(&w.h.handle(), true).unwrap();
    assert_eq!(w.view(&id).state, RequestState::Done);
    assert_eq!(w.reply(&id, Reply::Message("More".into())), Err("request_closed".into()));
}

// FIN-FR-VEAF, FIN-FR-RPLJ, FIN-FR-IVAI: an author who rejects each row, or who
// resolves the thread, declines the request. The list holds each open request and
// ten others.
#[test]
fn the_author_declines_and_the_list_stays_short() {
    let w = World::new();
    let id = w.submit("Fix");
    let GoScope::Package { discussion_id, proposal_id, .. } = w.propose_fix(&id) else {
        unreachable!()
    };
    w.end_turn(&id, None);
    for key in ["c", "d"] {
        crate::map_plan::reject_row(&w.h.handle(), &discussion_id, &proposal_id, key).unwrap();
    }
    assert_eq!(w.view(&id).state, RequestState::Declined);
    assert!(w.view(&id).proposed.is_empty());

    let resolved = w.submit("Another");
    w.end_turn(&resolved, None);
    let thread = w.thread(&resolved);
    comments::set_resolution_to(
        &w.h.machine_store(),
        thread.log_ref(),
        &thread.id,
        true,
        &octo(),
        "2026-01-03T00:00:00Z",
    )
    .unwrap();
    assert_eq!(w.view(&resolved).state, RequestState::Declined);
    assert_eq!(w.reply(&resolved, Reply::Message("?".into())), Err("request_closed".into()));

    let app = w.h.handle();
    update(&home(&app).unwrap(), |file| {
        let old = file.requests[0].clone();
        file.requests.extend((0..12).map(|n| StoredRequest { id: format!("r{n}"), ..old.clone() }));
        Ok(())
    })
    .unwrap();
    let open = w.submit("Open");
    let listed = list_impl(&app, &w.turns).unwrap();
    assert_eq!((listed.len(), listed[0].id.as_str()), (11, open.as_str()));
    assert_eq!(listed[1].id, "r11", "the newest first");
    assert_eq!(load(&home(&app).unwrap()).unwrap().requests.len(), 15);
}

// FIN-FR-WHXM: no record holds a text or a name.
#[test]
fn the_log_holds_no_content() {
    let w = World::new();
    let id = w.submit("A private title");
    w.reply(&id, Reply::Message("A private message".into())).unwrap();
    let page = BUFFER
        .query(&crate::logging::LogFilter::default(), None, crate::logging::BUFFER_CAPACITY)
        .unwrap();
    let log: String = page
        .records
        .iter()
        .map(|r| format!("{} {}\n", r.message, serde_json::json!(r.fields)))
        .collect();
    assert!(log.contains("submit_request") && log.contains(&id));
    for private in ["private", "comes two times", "example.com", "claude"] {
        assert!(!log.contains(private), "{private}");
    }
}
