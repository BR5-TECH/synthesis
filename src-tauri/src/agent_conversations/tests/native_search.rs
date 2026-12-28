//! The web search of Anthropic on its wire and in the loop (`CVL-conversation-loop.md`
//! CVL-FR-XQOY to CVL-FR-AZQE, CVL-FR-36; `WST-web-search-tool.md` WST-FR-IZIW to
//! WST-FR-NXTU).

use serde_json::json;

use super::agent_groups::{text_reply, RoutedSeam};
use super::responses_repair::{answer_each, call};
use super::wire_replies::{anthropic_wire, body_of};
use super::*;

fn body_with(content: serde_json::Value, stop: &str) -> String {
    json!({
        "id": "msg_1", "type": "message", "role": "assistant", "model": "claude-sonnet-5-5",
        "content": content, "stop_reason": stop, "stop_sequence": null,
        "usage": { "input_tokens": 10, "output_tokens": 5 }
    })
    .to_string()
}

/// The reply that one Anthropic call through the production seam gives for `content`.
fn answered_with(content: serde_json::Value, stop: &str) -> ModelReply {
    let (_, outcome) = call("anthropic", None, "http://{addr}/v1", body_with(content, stop));
    outcome.expect("the reply is read")
}

/// The Messages API body of the next call after `exchange`.
fn next_body(exchange: &[rig::completion::Message]) -> serde_json::Value {
    use rig::wire::Wire;
    let request =
        AgentRequest { native_tools: conversation_native_tools("anthropic"), ..wire_request() };
    let endpoint = AiApiCall { provider: "anthropic".into(), ..any_endpoint() };
    let built = rig_seam::build_completion_request(&request, exchange, &endpoint);
    let wire = anthropic_wire("claude-sonnet-5-5");
    body_of(wire.encode(built, rig::wire::Mode::Unary).expect("the Messages route builds it"))
}

fn search(id: &str) -> serde_json::Value {
    json!({ "type": "server_tool_use", "id": id, "name": "web_search", "input": { "query": "q" } })
}

fn found(id: &str) -> serde_json::Value {
    json!({
        "type": "web_search_tool_result", "tool_use_id": id,
        "content": [{
            "type": "web_search_result", "url": "https://a.example/push", "title": "Push",
            "encrypted_content": "SEALED", "page_age": null
        }]
    })
}

/// The end of a search and an answer that cites its page.
fn cited_answer() -> serde_json::Value {
    let cited = json!({
        "type": "text", "text": "4 KB",
        "citations": [{
            "type": "web_search_result_location", "url": "https://a.example/push",
            "title": "Push", "encrypted_index": "x", "cited_text": "4 KB"
        }]
    });
    let spoken = json!({ "type": "text", "text": ". <spoken>4 KB.</spoken>" });
    json!([found("s1"), { "type": "text", "text": "The limit is " }, cited, spoken])
}

// WST-FR-IZIW, CVL-FR-30, CVL-FR-XQOY, CVL-FR-ETAH, CVL-FR-AZQE: the entry reaches the
// Messages API, the reply tells its search, and the search goes back unchanged with its
// sealed result. A search that has none does not go before a message of the author.
#[test]
fn a_search_of_anthropic_is_offered_and_read() {
    let mut content = cited_answer();
    content.as_array_mut().unwrap().insert(0, search("s1"));
    let reply = answered_with(content, "end_turn");
    assert_eq!((reply.native_calls.len(), reply.paused), (1, false));
    assert!(reply.text.starts_with("The limit is 4 KB."), "{}", reply.text);
    assert!(reply.native_calls[0].result.contains("a.example"));

    let look = || json!({ "type": "text", "text": "I look." });
    let noted = json!([look(), search("s1"), found("s1"), { "type": "text", "text": "Yes." }]);
    assert_eq!(answered_with(noted, "end_turn").text, "I look.\n\nYes.");
    assert!(!answered_with(json!([search("s1")]), "max_tokens").paused, "CVL-FR-RLOV");
    let open = answered_with(json!([look(), search("s2")]), "pause_turn");
    let input = || rig::completion::Message::user("Why?");
    let exchange = [input(), assistant_message(&reply), input(), assistant_message(&open), input()];
    let body = next_body(&exchange);
    let entry = &body["tools"][0];
    assert_eq!(entry["type"], "web_search_20250305", "{body}");
    assert_eq!(entry["name"], "web_search", "{body}");
    let sent = &body["messages"][1]["content"];
    assert_eq!((&sent[0], &sent[1]), (&search("s1"), &found("s1")));
    assert_eq!(body["messages"][3]["content"].as_array().map(Vec::len), Some(1), "{body}");
}

// CVL-FR-KMMA, WST-FR-NXTU, WST-FR-DXCI, ERP-FR-GARD: a reply that stopped in a search is no
// failure and no placeholder. It goes back as it is, the next call goes on, and the author
// gets the answer with its page. A later turn gets the answer and no search.
#[test]
fn a_reply_that_stopped_in_a_search_goes_on() {
    let paused = answered_with(json!([search("s1")]), "pause_turn");
    assert!(paused.paused && !is_placeholder(&paused, &[]));
    let answer = answered_with(cited_answer(), "end_turn");
    let script = Mutex::new(vec![text_reply(said("Yes.")), answer, paused]);
    let seam = RoutedSeam::replying(move |_, _| {
        Ok(script.lock().unwrap_or_else(|e| e.into_inner()).pop().expect("a reply"))
    });
    let h = Harness::with_patient_seam(Box::new(seam.clone()));
    h.app.manage(crate::agent_conversations::replay::ReplayMemory::default());
    h.mount();
    h.create_agent("arch", "");
    h.seed_verified("anthropic", "https://provider.example/v1");
    let (turn, _) = run_one(&h, "arch");
    assert_eq!(turn.state, AgentTurnState::Delivered);
    assert!(seam.exchanges()[1].contains("server_tool_use"), "{}", seam.exchanges()[1]);
    let body = h.threads("spec.md")[0].comments[1].body.clone();
    assert!(body.ends_with("Sources: [Push](https://a.example/push)"), "{body}");

    super::replay_turns::next_turn(&h, &h.threads("spec.md")[0], "@arch sure?", 5);
    let later = seam.exchanges().pop().expect("the later turn");
    assert!(later.contains("The limit is 4 KB."), "{later}");
    assert!(!later.contains("server_tool_use") && !later.contains("SEALED"), "{later}");
}

// CVL-FR-KMMA, CVL-FR-13: a turn whose replies all stop in a search ends at its bound with
// the text of the last one.
#[test]
fn a_search_without_end_stops_at_the_bound() {
    let mut paused = answered_with(json!([search("s1")]), "pause_turn");
    paused.text = said("Half.");
    let seam = RoutedSeam::replying(move |_, _| Ok(paused.clone()));
    let h = Harness::with_patient_seam(Box::new(seam.clone()));
    h.mount();
    h.create_agent("arch", "");
    let (turn, _) = run_one(&h, "arch");
    assert_eq!(turn.state, AgentTurnState::Delivered);
    assert_eq!(seam.requests().len(), MAX_MODEL_CALLS);
    assert_eq!(h.threads("spec.md")[0].comments[1].body, said("Half."));
}

// CVL-FR-36: where the provider refuses the entry, the call is made again without it, and a
// later call of the same model does not offer it.
#[test]
fn a_refused_search_is_given_up_for_the_model() {
    let refusal = json!({ "type": "error", "error": {
        "type": "invalid_request_error", "message": "The following tools are not allowed: web_search."
    }});
    let ok = || ("200 OK", body_with(json!([{ "type": "text", "text": "Yes." }]), "end_turn"));
    let (addr, served) = answer_each(vec![("400 Bad Request", refusal.to_string()), ok(), ok()]);
    let endpoint = AiApiCall {
        provider: "anthropic".into(),
        base_url: format!("http://{addr}/v1"),
        api_key: Some("not-a-real-key".into()),
        model_id: Some("claude-with-no-search".into()),
        ..any_endpoint()
    };
    let request =
        AgentRequest { native_tools: conversation_native_tools("anthropic"), ..wire_request() };
    let exchange = opening_exchange(&request, false);
    for _ in 0..2 {
        let reply = RigCompletion.complete(&request, &exchange, &endpoint, Duration::from_secs(20));
        assert_eq!(reply.expect("an answer").native_entries_dropped, 1);
    }
    let offered: Vec<bool> =
        served.join().unwrap().iter().map(|body| body.contains("web_search_20250305")).collect();
    assert_eq!(offered, [true, false, false]);
}
