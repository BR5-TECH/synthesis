//! A request from outside through the turns of the application
//! (`FIN-factory-intake.md` FIN-FR-LYWI, FIN-FR-DIMN; `FDS-factory-discussions.md`
//! FDS-FR-KEHY). The rules of the intake have their tests in `factory::intake`,
//! with turns that the test makes.

use super::plan_chaining::plan_project;
use super::question_set_turns::{asks_questions, two_questions};
use super::*;
use crate::factory::intake::model::{Answer, Reply, RequestSource, RequestState, RequestView};
use crate::factory::intake::turns::LiveTurns;
use crate::factory::intake::{ops, reading};

fn view(h: &Harness, id: &str) -> RequestView {
    deliver_queued_events(h);
    reading::read_impl(h.app.handle(), &LiveTurns, id).expect("the request")
}

// FIN-FR-LYWI, FIN-FR-DIMN, FDS-FR-KEHY, FDS-FR-FEAD: the request starts a turn of
// the slot agent, whose question set ends it. The answers start the next turn,
// and its end ends the work. A turn that the author cancels gives the cause.
#[test]
fn a_request_goes_through_the_turns_of_the_slot_agent() {
    let h = plan_project(vec![
        Ok(asks_questions(two_questions())),
        Ok(ScriptedReply::answer(said("It exists already."))),
        Err("rejected"),
    ])
    .with_default_agent();
    let app = h.app.handle().clone();
    let source = RequestSource::ExternalAgent { connection_id: "c1".into(), name: "claude".into() };
    let sent = ops::NewRequest {
        title: "Send one alert".into(),
        text: "An alert comes two times.".into(),
        links: Vec::new(),
    };
    let id = ops::submit_impl(&app, &LiveTurns, source.clone(), sent).expect("sent").request_id;
    let asked = view(&h, &id);
    assert_eq!((asked.state, asked.questions.len()), (RequestState::NeedsAnswers, 2));
    let request = &h.seam.requests()[0].0;
    assert!(request.instructions.contains("You are in the thread of one **request**"));

    let reply = |reply| ops::reply_impl(&app, &LiveTurns, &source, &id, reply).expect("a reply");
    let answer = |question| Answer { question, option: Some(1), own_words: None, note: None };
    reply(Reply::Answers(vec![answer(1), answer(2)]));
    let answered = view(&h, &id);
    assert_eq!(answered.state, RequestState::Answered);
    assert!(answered.messages[0].text.starts_with("It exists already."));

    reply(Reply::Message("Look again.".into()));
    let failed = view(&h, &id);
    assert_eq!((failed.state, failed.failure.as_deref()), (RequestState::Failed, Some("rejected")));
}
