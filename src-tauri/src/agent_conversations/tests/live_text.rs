//! The live text of a turn (`LVT-live-text.md`), from a turn to its events, and from
//! the bytes of a provider to the sink.

use std::io::{Read, Write};
use std::net::TcpListener;

use serde_json::{json, Value};

use super::*;
use crate::agent_conversations::live_text::stream::{with_text_sink, Said, TextSink};
use crate::agent_conversations::live_text::LIVE_TEXT;

/// Each batch that the windows get from now on.
fn follow(h: &Harness) -> Arc<Mutex<Vec<Value>>> {
    let batches = Arc::<Mutex<Vec<Value>>>::default();
    let kept = Arc::clone(&batches);
    h.app.listen(LIVE_TEXT, move |event| {
        kept.lock().unwrap().push(serde_json::from_str(event.payload()).unwrap());
    });
    batches
}

/// The events of `batches`, and the text of all of them together.
fn events_of(batches: &Mutex<Vec<Value>>) -> (Vec<Value>, String) {
    let batches = batches.lock().unwrap();
    let events: Vec<Value> =
        batches.iter().flat_map(|b| b["events"].as_array().unwrap().clone()).collect();
    let text = events.iter().filter_map(|e| e["delta"].as_str()).collect();
    (events, text)
}

// LVT-FR-ZHLL: a reply that is held for the end of a speech is not shown.
#[test]
fn a_reply_that_an_open_speech_holds_is_not_shown() {
    use super::speech_turns::{end, gated, post, speak, wait_for_event};
    let (h, gate) =
        gated(vec![Ok(ScriptedReply::answer("Too early.")), Ok(ScriptedReply::answer("Final."))]);
    let batches = follow(&h);
    let (task_id, thread) = seed_discussion(&h, &["@arch what now?"]);
    let turn = speak(&h, &ConversationOrigin::of(&thread), "s-1", "Please look").unwrap();
    gate.wait_entered(1);
    gate.release();
    wait_for_event(&h, &turn.id, |t| t.reply_held);
    let comment_id = post(&h, &task_id, &thread, "Please look at it.");
    end(&h, "s-1", Some(&comment_id));
    gate.wait_entered(2);
    gate.release();
    assert_eq!(wait_for_terminal(&h, &turn.id).state, AgentTurnState::Delivered);
    deliver_queued_events(&h);
    assert_eq!(events_of(&batches).1, "Final.");
}

// LVT-FR-ZHLL: a summary of the older history is no answer.
#[test]
fn a_compaction_is_not_shown() {
    use super::compaction::{big_tool_reply, sized_harness};
    let script = vec![
        Ok(big_tool_reply(400_000)),
        Ok(big_tool_reply(400_001)),
        Ok(ScriptedReply::unspoken("SUMMARY")),
        Ok(ScriptedReply::answer("Final.")),
    ];
    let h = sized_harness(script, Some(200_000), None);
    let batches = follow(&h);
    assert_eq!(run_one(&h, "arch").0.state, AgentTurnState::Delivered);
    deliver_queued_events(&h);
    let (_, text) = events_of(&batches);
    assert_eq!(h.seam.call_count(), 4);
    assert!(text.ends_with("Final.") && !text.contains("SUMMARY"));
}

// LVT-FR-ORKF: a turn that fails after it showed something says so, with no text of the
// provider.
#[test]
fn a_turn_that_fails_ends_its_run_with_the_class_of_the_failure() {
    let h = Harness::scripted(vec![
        Ok(ScriptedReply::calls("search_notes", json!({ "query": "x" })).with_text("I look.")),
        Err(FAIL_REJECTED),
    ]);
    h.mount();
    h.create_agent("arch", "");
    let batches = follow(&h);
    assert_eq!(run_one(&h, "arch").0.state, AgentTurnState::Failed);
    deliver_queued_events(&h);
    let last = events_of(&batches).0.pop().unwrap();
    assert_eq!((&last["type"], &last["code"]), (&json!("RUN_ERROR"), &json!(FAIL_REJECTED)));
}

// LVT-FR-QDEJ, LVT-FR-EYUC, LVT-FR-STNQ, LVT-FR-ORKF: a reader follows the turn, sees
// the text of the work go, and ends with what the comment shows.
#[test]
fn a_reader_sees_the_answer_grow_and_the_text_of_the_work_go() {
    let h = Harness::scripted(vec![
        Ok(ScriptedReply::calls("search_notes", json!({ "query": "x" }))
            .with_text("Let me look at the notes first.")),
        Ok(ScriptedReply::unspoken(
            "<topic>{\"title\":\"Days\",\"state\":\"open\"}</topic>Sixty days, as before. <spoken>Sixty.</spoken>",
        )),
    ]);
    h.create_agent("arch", "");
    let batches = follow(&h);
    let thread = h.seed_artifact_thread("spec.md", "Some artifact source here.");
    let origin = ConversationOrigin::of(&thread);
    let turn = h.dispatch("arch", origin, &thread.comments[0].id).unwrap();
    assert_eq!(wait_for_terminal(&h, &turn.id).state, AgentTurnState::Delivered);
    h.settle();
    deliver_queued_events(&h);

    let batches = batches.lock().unwrap();
    let mut shown = Vec::new();
    let mut names = Vec::new();
    for (at, batch) in batches.iter().enumerate() {
        assert_eq!(batch["number"], at);
        assert_eq!(
            (&batch["turnId"], &batch["discussionId"]),
            (&json!(turn.id), &json!(thread.id))
        );
        for event in batch["events"].as_array().unwrap() {
            let name = event["type"].as_str().unwrap();
            match name {
                "TEXT_MESSAGE_START" => shown.push(String::new()),
                "TEXT_MESSAGE_CONTENT" => {
                    shown.last_mut().unwrap().push_str(event["delta"].as_str().unwrap())
                }
                _ => {}
            }
            names.push(name.to_string());
        }
    }
    assert_eq!(shown, ["Let me look at the notes first.", "Sixty days, as before."]);
    let place = |name: &str| names.iter().position(|n| n == name).unwrap();
    assert_eq!((place("RUN_STARTED"), place("RUN_FINISHED")), (0, names.len() - 1));
    assert!(place("MESSAGES_SNAPSHOT") < place("TOOL_CALL_START"), "{names:?}");
    assert_eq!(names.iter().filter(|n| *n == "MESSAGES_SNAPSHOT").count(), 1, "{names:?}");
    // LVT-FR-XXBK
    let end = place("TOOL_CALL_END");
    assert_eq!(names[end + 1], "TOOL_CALL_RESULT", "{names:?}");
}

/// The JSON body of the request that comes on `stream`.
fn read_body(stream: &mut std::net::TcpStream) -> Value {
    stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    let (mut received, mut buffer) = (Vec::new(), [0u8; 4096]);
    loop {
        let n = stream.read(&mut buffer).unwrap_or(0);
        received.extend_from_slice(&buffer[..n]);
        let end = received.windows(4).position(|w| w == b"\r\n\r\n");
        let whole = end.and_then(|end| serde_json::from_slice(&received[end + 4..]).ok());
        if let Some(whole) = whole {
            return whole;
        }
        assert!(n > 0, "the request ended early");
    }
}

/// Serve one request with `body` as a stream of events. Answers the body that came.
fn stream_once(body: String) -> (String, std::thread::JoinHandle<Value>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let served = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let sent = read_body(&mut stream);
        let head =
            "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\n";
        stream.write_all(head.as_bytes()).unwrap();
        stream.write_all(body.as_bytes()).unwrap();
        sent
    });
    (address, served)
}

// LVT-FR-ZZDH: a gateway that does not know `stream` answers in one piece. The turn gets
// that answer with its tokens, and the gateway makes it one time.
// Reason: `CallFailure` is the error of the whole completion seam; a box would change about 26 signatures.
#[allow(clippy::result_large_err)]
#[test]
fn a_gateway_that_does_not_stream_still_answers() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base_url = format!("http://{}", listener.local_addr().unwrap());
    let whole = json!({
        "id": "c1", "object": "chat.completion", "created": 1, "model": "m",
        "choices": [{ "index": 0, "finish_reason": "tool_calls",
            "message": { "role": "assistant", "content": "Sixty days.", "tool_calls": [
                { "id": "c1", "type": "function",
                    "function": { "name": "recall", "arguments": "{\"query\":\"x\"}" } },
                { "id": "c2", "type": "function",
                    "function": { "name": "recall", "arguments": "{\"query\":\"y\"}" } },
            ] } }],
        "usage": { "prompt_tokens": 10, "completion_tokens": 3, "total_tokens": 13 },
    })
    .to_string();
    let served = std::thread::spawn(move || {
        let mut streams = Vec::new();
        for _ in 0..2 {
            let (mut stream, _) = listener.accept().unwrap();
            let sent = read_body(&mut stream);
            streams.push(sent["stream"] == true);
            let head = "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\nconnection: close";
            write!(stream, "{head}\r\ncontent-length: {}\r\n\r\n{whole}", whole.len()).unwrap();
        }
        streams
    });
    let endpoint = AiApiCall {
        max_output_tokens: None,
        context_size: crate::ai_api::DEFAULT_CONTEXT_SIZE,
        turn_timeout_ms: None,
        provider: "custom".into(),
        base_url,
        api_key: None,
        model_id: Some("m".into()),
        reasoning: None,
        accepts_image_input: false,
        model_mode: Some(crate::ai_shared::ModelMode::Chat),
    };
    let request = wire_request();
    let exchange = opening_exchange(&request, false);
    let heard = Arc::<Mutex<String>>::default();
    let kept = Arc::clone(&heard);
    let sink: TextSink = Arc::new(move |said| match said {
        Said::Text(text) => kept.lock().unwrap().push_str(text),
        Said::Again => panic!("no second call"),
        Said::Reasoning(_) | Said::Activity(_) => {}
    });
    with_text_sink(Some(sink), || {
        for _ in 0..2 {
            let limit = Duration::from_secs(20);
            let reply = RigCompletion.complete(&request, &exchange, &endpoint, limit);
            let reply = reply.expect("an answer");
            assert_eq!(reply.text, "Sixty days.");
            let asked: Vec<_> =
                reply.tool_calls.iter().map(|c| c.function.arguments_value()).collect();
            assert_eq!(asked, [json!({ "query": "x" }), json!({ "query": "y" })]);
            assert_eq!((reply.prompt_tokens, reply.output_tokens), (Some(10), Some(3)));
            assert_eq!(std::mem::take(&mut *heard.lock().unwrap()), "Sixty days.");
        }
    });
    assert_eq!(served.join().unwrap(), [true, true]);
}

fn anthropic_events() -> String {
    let events = [
        json!({ "type": "message_start", "message": {
            "id": "msg_1", "type": "message", "role": "assistant", "model": "m", "content": [],
            "stop_reason": null, "stop_sequence": null,
            "usage": { "input_tokens": 10, "cache_read_input_tokens": 90, "cache_creation_input_tokens": 0, "output_tokens": 1 },
        }}),
        json!({ "type": "content_block_start", "index": 0, "content_block": { "type": "text", "text": "" } }),
        json!({ "type": "content_block_delta", "index": 0, "delta": { "type": "text_delta", "text": "Sixty " } }),
        json!({ "type": "content_block_delta", "index": 0, "delta": { "type": "text_delta", "text": "days." } }),
        json!({ "type": "content_block_stop", "index": 0 }),
        json!({ "type": "content_block_start", "index": 1, "content_block": { "type": "tool_use", "id": "toolu_1", "name": "recall", "input": {} } }),
        json!({ "type": "content_block_delta", "index": 1, "delta": { "type": "input_json_delta", "partial_json": "{\"query\":" } }),
        json!({ "type": "content_block_delta", "index": 1, "delta": { "type": "input_json_delta", "partial_json": "\"x\"}" } }),
        json!({ "type": "content_block_stop", "index": 1 }),
        json!({ "type": "message_delta", "delta": { "stop_reason": "tool_use", "stop_sequence": null }, "usage": { "output_tokens": 7 } }),
        json!({ "type": "message_stop" }),
    ];
    let line = |e: &Value| format!("event: {}\ndata: {e}\n\n", e["type"].as_str().unwrap());
    events.iter().map(line).collect()
}

fn chat_events() -> String {
    let part = |choices: Value, usage: Value| json!({ "id": "c1", "object": "chat.completion.chunk", "created": 1, "model": "m", "choices": choices, "usage": usage });
    let delta =
        |delta: Value, end: Value| json!([{ "index": 0, "delta": delta, "finish_reason": end }]);
    let call = |id: Value, name: Value, arguments: &str| json!({ "tool_calls": [{ "index": 0, "id": id, "type": "function", "function": { "name": name, "arguments": arguments } }] });
    let events = [
        part(delta(json!({ "role": "assistant", "content": "Sixty " }), Value::Null), Value::Null),
        part(delta(json!({ "content": "days." }), Value::Null), Value::Null),
        part(
            delta(call(json!("toolu_1"), json!("recall"), "{\"query\":"), Value::Null),
            Value::Null,
        ),
        part(delta(call(Value::Null, Value::Null, "\"x\"}"), Value::Null), Value::Null),
        part(delta(json!({}), json!("tool_calls")), Value::Null),
        part(
            json!([]),
            json!({
                "prompt_tokens": 100, "completion_tokens": 7, "total_tokens": 107,
                "prompt_tokens_details": { "cached_tokens": 90 },
            }),
        ),
    ];
    let lines: String = events.iter().map(|e| format!("data: {e}\n\n")).collect();
    format!("{lines}data: [DONE]\n\n")
}

// LVT-FR-NVWR: the reply of a stream is the reply of a whole answer, and its text comes
// in parts. The marks of the cache stand in the streamed request too.
// Reason: `CallFailure` is the error of the whole completion seam; a box would change about 26 signatures.
#[allow(clippy::result_large_err)]
#[test]
fn a_stream_gives_its_text_in_parts_and_the_same_reply() {
    for (provider, mode, one_off, body) in [
        ("anthropic", None, false, anthropic_events()),
        ("anthropic", None, true, anthropic_events()),
        ("custom", Some(crate::ai_shared::ModelMode::Chat), false, chat_events()),
        ("openrouter", None, false, chat_events()),
    ] {
        let (address, served) = stream_once(body);
        let base_url = if provider == "custom" { address } else { format!("{address}/v1") };
        let endpoint = AiApiCall {
            max_output_tokens: None,
            context_size: crate::ai_api::DEFAULT_CONTEXT_SIZE,
            turn_timeout_ms: None,
            provider: provider.into(),
            base_url,
            api_key: Some("not-a-real-key".into()),
            model_id: Some("m".into()),
            reasoning: None,
            accepts_image_input: false,
            model_mode: mode,
        };
        let request = AgentRequest {
            instructions: "Answer.".into(),
            input: vec![InputSection {
                tag: "current_comment".into(),
                attributes: Vec::new(),
                body: "How long?".into(),
                truncated: false,
                parts: Vec::new(),
            }],
            one_off,
            ..Default::default()
        };
        let exchange = opening_exchange(&request, false);
        let parts = Arc::<Mutex<Vec<String>>>::default();
        let kept = Arc::clone(&parts);
        let sink: TextSink = Arc::new(move |said| match said {
            Said::Text(text) => kept.lock().unwrap().push(text.into()),
            Said::Again => kept.lock().unwrap().clear(),
            Said::Reasoning(_) | Said::Activity(_) => {}
        });
        let reply = with_text_sink(Some(sink), || {
            RigCompletion.complete(&request, &exchange, &endpoint, Duration::from_secs(20))
        })
        .unwrap_or_else(|failure| panic!("{provider}: {failure:?}"));
        let sent = served.join().unwrap();
        assert_eq!(sent["stream"], true, "{provider}");
        assert_eq!(*parts.lock().unwrap(), ["Sixty ", "days."], "{provider}");
        assert_eq!(reply.text, "Sixty days.", "{provider}");
        assert_eq!(reply.tool_calls.len(), 1, "{provider}");
        let call = &reply.tool_calls[0];
        assert_eq!(call.function.arguments_value(), json!({ "query": "x" }), "{provider}");
        assert_eq!(
            reply.input_tokens,
            Some(InputTokens { cached: 90, uncached: 10 }),
            "{provider}"
        );
        assert_eq!(reply.output_tokens, Some(7), "{provider}");
        assert_eq!(reply.turn.is_some(), provider != "openrouter", "CVL-FR-ETAH: {provider}");
        // CVL-FR-TUBB: the framework marks the prompt by itself, and not the messages.
        let marked = |part: &Value| part.to_string().contains("cache_control");
        let caches = provider != "custom" && !one_off;
        assert_eq!(marked(&sent["messages"]), caches, "{provider}, {one_off}: {sent}");
        assert_eq!(marked(&sent), caches, "{provider}, {one_off}");
    }
}
