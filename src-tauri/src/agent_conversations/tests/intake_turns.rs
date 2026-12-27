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
// and its end ends the work. A turn that fails gives its cause.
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

// CVL-FR-LQDW, FDS-FR-ZKHB, FDS-FR-VUAD: a request gets its package first. The
// text of the HLD follows in the same turn, which then ends. An edit in the reply
// of the package waits for a reply of its own.
#[test]
fn the_text_of_the_hld_follows_the_package() {
    const PLAN: &str = crate::tools::propose_plan_changes::NAME;
    const EDIT: &str = crate::tools::propose_prompt_changes::NAME;
    let rationale = said("A new capability.");
    let edit = serde_json::json!({
        "path": "docs/HLD.md", "rationale": rationale,
        "hunks": [{ "after": "\n- **Reports.** <!-- id: A-2 --> A report.\n", "after_text": "One alert." }],
    });
    let row = serde_json::json!({
        "key": "f", "op": "create_issue", "title": "Reports", "body": "A report.", "type": "Feature",
    });
    let package = serde_json::json!({ "rationale": rationale, "rows": [row] });
    let h = plan_project(vec![
        Ok(ScriptedReply::calls(EDIT, edit.clone())),
        Ok(ScriptedReply::calls(EDIT, edit.clone())
            .and_calls(PLAN, package)
            .and_calls(crate::tools::ask_discussion_questions::NAME, serde_json::json!({}))),
        Ok(ScriptedReply::calls(EDIT, edit)),
    ])
    .with_default_agent();
    let file = h.root().path().join("docs/HLD.md");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, "# Alerts\n\n- **Alert.** <!-- id: A-1 --> One alert.\n").unwrap();
    let settings = crate::project_settings::factory_settings::FactorySettingsRecord {
        hld_paths: Some(vec!["docs/HLD.md".into()]),
        ..Default::default()
    };
    crate::project_settings::factory_settings::save_factory_settings_to(&h.root(), &settings)
        .unwrap();
    let source = RequestSource::ExternalAgent { connection_id: "c1".into(), name: "claude".into() };
    let sent = ops::NewRequest { title: "Reports".into(), text: "R".into(), links: Vec::new() };
    let id = ops::submit_impl(h.app.handle(), &LiveTurns, source, sent).expect("sent").request_id;
    let view = view(&h, &id);

    assert_eq!((view.state, view.proposed.len()), (RequestState::WaitsForGo, 1));
    assert!(crate::prompt_proposals::pending_for(&h.root(), "docs/HLD.md").is_some());
    let exchanges = h.seam.exchanges();
    assert_eq!(exchanges.len(), 3, "the turn ends on the text of the HLD");
    let told =
        |n: usize, words: &str| tool_results(&exchanges[n]).iter().any(|r| r.contains(words));
    assert!(told(1, "has no plan proposal yet"), "{:?}", tool_results(&exchanges[1]));
    // No other call of that reply ends the turn either.
    let first = crate::agent_conversations::plan_card::PLAN_FIRST;
    let refused = tool_results(&exchanges[2]).iter().filter(|r| r.contains(first)).count();
    assert_eq!(refused, 2);
}

// CVL-FR-15, CVL-FR-WJKS, CVL-FR-LQDW: which call of a reply goes first.
#[test]
fn the_call_that_ends_the_turn_goes_first() {
    use crate::tools::*;
    let (plan, edit, ask, read) = (
        propose_plan_changes::NAME,
        propose_prompt_changes::NAME,
        ask_discussion_questions::NAME,
        plan_issue_read::READ_NAME,
    );
    for (tools, card, first) in [
        (&[read, edit][..], false, Some(1)),
        (&[edit, plan], false, None),
        (&[plan, propose_diagram_changes::NAME], false, None),
        (&[ask, plan], false, Some(0)),
        (&[read, plan], false, None),
        (&[ask, edit], true, Some(1)),
        (&[ask], true, None),
    ] {
        let got = crate::agent_conversations::plan_card::ending_first(tools, card);
        assert_eq!(got, first, "{tools:?} {card}");
    }
}

// FIN-FR-BFRX, FIN-FR-QNVK, FIN-FR-DIMN, AGC-FR-20: when the author stops the turn
// of a request, the request says so and the next request starts. The close of the
// project stops a turn too, and that request keeps its work for the next open.
#[test]
fn a_stopped_turn_lets_the_next_request_start() {
    use super::prompt_cancel::{hanging_tool, HANGING_TOOL};
    let hangs = || Ok(ScriptedReply::calls(HANGING_TOOL, serde_json::json!({})));
    let h = plan_project(vec![hangs(), hangs()]).with_default_agent();
    let entered = Arc::new(Entered::default());
    let (tx, _rx) = std::sync::mpsc::channel();
    h.app.manage(TestTools(vec![hanging_tool(Arc::clone(&entered), tx)]));
    let app = h.app.handle().clone();
    let submit = |title: &str| {
        let source =
            RequestSource::ExternalAgent { connection_id: "c1".into(), name: "claude".into() };
        let sent = ops::NewRequest { title: title.into(), text: "T".into(), links: Vec::new() };
        ops::submit_impl(&app, &LiveTurns, source, sent).expect("sent").request_id
    };
    let state = |id: &str| {
        let view = reading::read_impl(&app, &LiveTurns, id).expect("the request");
        (view.state, view.failure)
    };
    let (first, second) = (submit("One"), submit("Two"));
    entered.wait_for(1);

    let running = h.turns().in_flight(None).remove(0);
    cancel_impl(&app, &h.turns(), &h.progress(), &running.id).expect("cancel");
    assert_eq!(state(&first), (RequestState::Failed, Some("cancelled".into())));
    entered.wait_for(2);
    assert_eq!(state(&second), (RequestState::InWork, None));

    cancel_all_turns(&app, &h.turns(), &h.progress());
    assert!(h.turns().in_flight(None).is_empty());
    assert_eq!(state(&second), (RequestState::InWork, None));
}
