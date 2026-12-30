//! What a turn does with its work when its time is over, or when the model has
//! nothing more to say (`CVL-conversation-loop.md` CVL-FR-OOOL, CVL-FR-YLCI,
//! CVL-FR-NMGL). The model of a test ends the time of the turn itself, so no test
//! waits.

use std::sync::OnceLock;

use serde_json::json;

use super::agent_groups::{text_reply, tool_reply, tool_reply_with_text, RoutedSeam};
use super::replay_turns::next_turn;
use super::*;
use crate::agent_conversations::replay::ReplayMemory;

type Reply = Result<ModelReply, &'static str>;

/// The application, which the model of a test gets after it is made.
pub(super) type LateApp = Arc<OnceLock<tauri::AppHandle<tauri::test::MockRuntime>>>;

/// End the time of each running turn of `nickname`, a sub-agent included.
pub(super) fn end_time_of(app: &LateApp, nickname: &str) {
    let app = app.get().expect("the application");
    let turns = app.state::<TurnRegistry>();
    let running: Vec<String> = turns
        .lock()
        .live
        .values()
        .filter(|live| live.turn.nickname == nickname)
        .map(|live| live.turn.id.clone())
        .collect();
    assert!(!running.is_empty(), "no turn of {nickname} runs");
    for id in running {
        turns.start_deadline(app, &id, Duration::ZERO);
    }
}

/// A turn of `arch` on the replies of `script`, one for each call. The time of the
/// turn ends while the call `over_at` runs.
fn turn_on(script: Vec<Reply>, over_at: Option<usize>) -> (Harness, Arc<RoutedSeam>, AgentTurn) {
    let app = LateApp::default();
    let late = Arc::clone(&app);
    let script = Mutex::new(script.into_iter().enumerate());
    let seam = RoutedSeam::replying(move |_, _| {
        let next = script.lock().unwrap_or_else(|e| e.into_inner()).next();
        let (at, reply) = next.expect("a reply for each call");
        if over_at == Some(at) {
            end_time_of(&late, "arch");
        }
        reply
    });
    let h = Harness::with_patient_seam(Box::new(seam.clone()));
    app.set(h.app.handle().clone()).expect("one application");
    h.app.manage(ReplayMemory::default());
    h.mount();
    h.create_agent("arch", "");
    let (terminal, _) = run_one(&h, "arch");
    (h, seam, terminal)
}

fn search() -> Reply {
    Ok(tool_reply("search_notes", json!({ "query": "relay" })))
}

fn answer(text: &str) -> Reply {
    Ok(text_reply(said(text)))
}

/// The body of the comment of the agent, where there is one.
fn delivered(h: &Harness) -> Option<String> {
    let threads = h.threads("spec.md");
    threads[0].comments.get(1).map(|comment| comment.body.clone())
}

// CVL-FR-OOOL, CVL-FR-17: a call of a turn that gathered something can use the closing time,
// so the answer that is on its way when the time ends is delivered.
#[test]
fn an_answer_in_flight_can_finish_after_the_time_of_the_turn() {
    let (h, _, turn) = turn_on(vec![search(), answer("Two relays.")], Some(1));
    assert_eq!(turn.state, AgentTurnState::Delivered);
    assert_eq!(delivered(&h), Some(said("Two relays.")));
    let given: Vec<u64> = records_where("turnId", &turn.id)
        .iter()
        .filter(|record| record.message == "calling model")
        .map(|record| field(record, "timeoutMs").parse().expect("a timeout"))
        .collect();
    assert!(
        matches!(given[..], [first, second] if first <= 30_000 && second > 30_000),
        "{given:?}"
    );
}

// CVL-FR-OOOL, CVL-FR-YLCI, CVL-FR-19: a reply that asks for more work after the time gets
// none, and one last call gives the answer, also after a retry. ERP-FR-GWPG: a later turn
// reads the rest of the exchange, and not the line of that call.
#[test]
fn a_turn_whose_time_is_over_answers_with_what_it_has() {
    let lost = Err("server_error");
    let script = vec![search(), search(), lost, answer("One relay."), answer("Still one.")];
    let (h, seam, turn) = turn_on(script, Some(1));
    assert_eq!(turn.state, AgentTurnState::Delivered);
    assert_eq!(delivered(&h), Some(said("One relay.")));
    let exchanges = seam.exchanges();
    assert_eq!(exchanges.len(), 4);
    assert!(!exchanges[1].contains(TIME_OVER_LINE));
    assert!(exchanges[3].contains(TIME_OVER_NOT_RUN) && exchanges[3].contains(TIME_OVER_LINE));

    next_turn(&h, &h.threads("spec.md")[0], "@arch and now?", 5);
    let later = seam.exchanges().pop().expect("the later turn");
    assert!(later.contains(TIME_OVER_NOT_RUN) && !later.contains(TIME_OVER_LINE), "{later}");
}

// CVL-FR-YLCI, CVL-FR-CMKS, CVL-FR-YHZB: after the time of the turn, a question still
// reaches the author, also where the tool refused the first one.
#[test]
fn a_turn_whose_time_is_over_can_still_ask() {
    let ask = |question: String| {
        Ok(tool_reply(crate::tools::ask_user_comment::NAME, json!({ "question": question })))
    };
    let script = vec![search(), search(), ask("No spoken part?".into()), ask(said("One relay?"))];
    let (h, seam, turn) = turn_on(script, Some(1));
    assert_eq!(turn.state, AgentTurnState::AwaitingReply, "{:?}", turn.failure);
    assert_eq!(delivered(&h), Some(said("One relay?")));
    let exchanges = seam.exchanges();
    assert_eq!(exchanges.len(), 4);
    let told = exchanges[3].matches(TIME_OVER_LINE).count();
    assert_eq!(told, 2, "the call after the refusal is told so too");
}

// CVL-FR-NMGL: a model that wrote its answer beside a tool call, and then says nothing, has
// answered. The empty reply is not asked for again.
#[test]
fn an_answer_beside_a_tool_call_is_not_lost() {
    let beside = tool_reply_with_text("search_notes", json!({ "query": "x" }), said("Yes."));
    let (h, seam, turn) = turn_on(vec![Ok(beside), Ok(text_reply(String::new()))], None);
    assert_eq!(turn.state, AgentTurnState::Delivered);
    assert_eq!(delivered(&h), Some(said("Yes.")));
    assert_eq!(seam.requests().len(), 2);
}
