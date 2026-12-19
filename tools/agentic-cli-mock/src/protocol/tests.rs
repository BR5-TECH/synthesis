use std::ffi::OsString;
use std::io::{Cursor, Write};
use std::time::Duration;

use serde_json::{json, Value};

use super::*;
use crate::Environment;

fn scenario(value: Value) -> ProtocolScenario {
    parse_scenario(&value.to_string()).expect("scenario")
}

/// Serve `lines` as the client's stdin. Return the exit status, the agent's
/// messages and the stderr text.
fn serve(document: Value, lines: &[Value]) -> (u8, Vec<Value>, String) {
    let scenario = scenario(document);
    let mut text = String::new();
    for line in lines {
        text.push_str(&line.to_string());
        text.push('\n');
    }
    let mut input = Cursor::new(text.into_bytes());
    let mut output = Vec::new();
    let mut stderr = Vec::new();
    let code = serve_acp(&scenario, &mut input, &mut output, &mut stderr);
    let messages = String::from_utf8(output)
        .expect("utf-8")
        .lines()
        .map(|line| serde_json::from_str(line).expect("json line"))
        .collect();
    (code, messages, String::from_utf8(stderr).expect("utf-8"))
}

fn request(id: u64, method: &str, params: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })
}

fn answer(id: &str, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn handshake() -> Vec<Value> {
    vec![
        request(1, "initialize", json!({ "protocolVersion": 1 })),
        request(2, "session/new", json!({ "cwd": "/workspace", "mcpServers": [] })),
    ]
}

fn result_of(messages: &[Value], id: u64) -> Value {
    messages
        .iter()
        .find(|m| m["id"] == json!(id) && m.get("method").is_none())
        .map(|m| m["result"].clone())
        .unwrap_or(Value::Null)
}

fn run_argv(args: &[&str], stdin: &str) -> (u8, String, String) {
    let argv: Vec<OsString> = args.iter().map(OsString::from).collect();
    let mut input = Cursor::new(stdin.as_bytes().to_vec());
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let sleep = |_: Duration| {};
    let mut env =
        Environment { stdin: &mut input, stdout: &mut stdout, stderr: &mut stderr, sleep: &sleep };
    let code = run(&argv, &mut env).expect("protocol mode");
    (code, String::from_utf8(stdout).unwrap(), String::from_utf8(stderr).unwrap())
}

fn scenario_file(value: &Value) -> tempfile::NamedTempFile {
    let mut file = tempfile::NamedTempFile::new().expect("temp file");
    file.write_all(value.to_string().as_bytes()).expect("write");
    file
}

// ACM-FR-TWVM: an invocation without `--protocol` is the CLI mode.
#[test]
fn an_invocation_without_protocol_is_not_a_protocol_mode() {
    let argv: Vec<OsString> =
        ["--tool", "claude", "--", "--protocol"].iter().map(OsString::from).collect();
    let mut input = Cursor::new(Vec::new());
    let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
    let sleep = |_: Duration| {};
    let mut env =
        Environment { stdin: &mut input, stdout: &mut stdout, stderr: &mut stderr, sleep: &sleep };
    assert_eq!(run(&argv, &mut env), None);
}

// ACM-FR-TWVM: both mode options, an unknown protocol and a missing scenario
// are configuration errors.
#[test]
fn protocol_invocation_errors_are_configuration_errors() {
    let (code, _, stderr) = run_argv(&["--protocol", "acp-stdio", "--tool", "claude"], "");
    assert_eq!(code, 64);
    assert!(stderr.contains("both_mode_options"), "{stderr}");
    let (code, _, stderr) = run_argv(&["--protocol", "smtp", "--scenario", "x"], "");
    assert_eq!(code, 64);
    assert!(stderr.contains("unknown_protocol"), "{stderr}");
    let (code, _, stderr) = run_argv(&["--protocol", "acp-stdio"], "");
    assert_eq!(code, 64);
    assert!(stderr.contains("missing_scenario_option"), "{stderr}");
}

// ACM-FR-TKDQ: each server mode writes one `listening` line with a loopback
// address and ends with exit 0 when stdin closes with nothing waiting.
#[test]
fn a_server_mode_listens_and_ends_when_stdin_closes() {
    let file = scenario_file(&json!({ "version": 1 }));
    let path = file.path().to_str().unwrap();
    for mode in ["a2a", "acp-websocket", "acp-http"] {
        let (code, stdout, stderr) = run_argv(&["--protocol", mode, "--scenario", path], "");
        assert_eq!(code, 0, "{mode}: {stderr}");
        assert!(stderr.is_empty(), "{mode}: {stderr}");
        let address = stdout.strip_prefix("listening 127.0.0.1:").expect("listening line");
        assert!(address.ends_with('\n') && address.lines().count() == 1, "{stdout}");
        assert!(address.trim_end().parse::<u16>().is_ok_and(|port| port > 0), "{stdout}");
    }
}

// ACM-FR-TKDQ: `acp-stdio` speaks JSON-RPC on stdin and stdout.
#[test]
fn acp_stdio_serves_on_its_own_streams() {
    let file = scenario_file(&json!({ "version": 1 }));
    let path = file.path().to_str().unwrap();
    let stdin = format!("{}\n", request(1, "initialize", json!({})));
    let (code, stdout, stderr) = run_argv(&["--protocol", "acp-stdio", "--scenario", path], &stdin);
    assert_eq!(code, 0, "{stderr}");
    let line: Value = serde_json::from_str(stdout.lines().next().unwrap()).unwrap();
    assert_eq!(line["result"]["protocolVersion"], json!(1));
}

// ACM-FR-PHBX: the mock answers the session methods and declares the
// scripted capabilities.
#[test]
fn the_session_methods_are_answered() {
    let mut lines = handshake();
    lines.push(request(
        3,
        "session/resume",
        json!({ "sessionId": "old", "cwd": "/w", "mcpServers": [] }),
    ));
    lines.push(
        json!({ "jsonrpc": "2.0", "method": "session/cancel", "params": { "sessionId": "old" } }),
    );
    lines.push(request(4, "session/close", json!({ "sessionId": "old" })));
    lines.push(request(5, "unknown/method", json!({})));
    let document = json!({
        "version": 1,
        "agent": { "load_session": true, "resume": true, "close": true },
        "session_id": "s-1",
    });
    let (code, messages, _) = serve(document, &lines);
    assert_eq!(code, 0);
    let init = result_of(&messages, 1);
    assert_eq!(init["agentCapabilities"]["loadSession"], json!(true));
    assert!(init["agentCapabilities"]["sessionCapabilities"]["resume"].is_object());
    assert!(init["agentCapabilities"]["sessionCapabilities"]["close"].is_object());
    assert_eq!(result_of(&messages, 2)["sessionId"], json!("s-1"));
    assert_eq!(result_of(&messages, 3), json!({}));
    assert_eq!(result_of(&messages, 4), json!({}));
    let unknown = messages.iter().find(|m| m["id"] == json!(5)).unwrap();
    assert_eq!(unknown["error"]["code"], json!(-32601));
}

// ACM-FR-PHBX, ACM-FR-UOIL: a prompt sends its updates and requests in
// order, waits for each answer, and returns the scripted stop reason.
#[test]
fn a_prompt_plays_its_steps_in_order() {
    let document = json!({
        "version": 1,
        "prompts": [{
            "steps": [
                { "say": "working" },
                { "update": { "sessionUpdate": "plan", "entries": [] } },
                { "request": { "method": "fs/read_text_file", "params": { "path": "/w/a.txt" } } },
                { "request": {
                    "method": "session/request_permission",
                    "params": { "toolCall": { "toolCallId": "t" }, "options": [] },
                    "holds": "allow-1",
                } },
            ],
            "stop_reason": "max_tokens",
        }],
    });
    let mut lines = handshake();
    lines.push(request(3, "session/prompt", json!({ "sessionId": "mock-session", "prompt": [] })));
    lines.push(answer("mock-1", json!({ "content": "text" })));
    lines.push(answer(
        "mock-2",
        json!({ "outcome": { "outcome": "selected", "optionId": "allow-1" } }),
    ));
    let (code, messages, stderr) = serve(document, &lines);
    assert_eq!(code, 0, "{stderr}");
    let order: Vec<String> = messages[2..]
        .iter()
        .map(|m| m["method"].as_str().map(str::to_string).unwrap_or_else(|| "result".into()))
        .collect();
    assert_eq!(
        order,
        [
            "session/update",
            "session/update",
            "fs/read_text_file",
            "session/request_permission",
            "result"
        ]
    );
    assert_eq!(messages[2]["params"]["update"]["content"]["text"], json!("working"));
    assert_eq!(messages[4]["params"]["sessionId"], json!("mock-session"));
    assert_eq!(result_of(&messages, 3)["stopReason"], json!("max_tokens"));
}

// ACM-FR-UOIL: an answer that does not hold the text is a mismatch, and
// stdin that closes while a step waits is a failure with exit 65.
#[test]
fn a_waiting_step_fails_on_a_wrong_answer_or_a_closed_stdin() {
    let document = json!({
        "version": 1,
        "prompts": [{ "steps": [{ "request": {
            "method": "session/request_permission", "params": {}, "holds": "allow-1",
        } }] }],
    });
    let mut lines = handshake();
    lines.push(request(3, "session/prompt", json!({ "prompt": [] })));
    let mut wrong = lines.clone();
    wrong.push(answer("mock-1", json!({ "outcome": { "outcome": "cancelled" } })));
    let (code, _, stderr) = serve(document.clone(), &wrong);
    assert_eq!(code, 65);
    assert!(stderr.contains("answer_content"), "{stderr}");
    assert_eq!(stderr.lines().count(), 1);
    let (code, _, stderr) = serve(document, &lines);
    assert_eq!(code, 65);
    assert!(stderr.contains("client_closed"), "{stderr}");
}

// ACM-FR-ISWY: an expect step waits for the client's request; a request
// that does not match gets a JSON-RPC error and one failure record.
#[test]
fn an_expect_step_matches_the_client_request() {
    let document = json!({
        "version": 1,
        "prompts": [{ "steps": [{ "expect": { "method": "session/cancel", "holds": "mock-session" } }] }],
    });
    let mut lines = handshake();
    lines.push(request(3, "session/prompt", json!({ "prompt": [] })));
    let mut good = lines.clone();
    good.push(json!({ "jsonrpc": "2.0", "method": "session/cancel", "params": { "sessionId": "mock-session" } }));
    let (code, messages, _) = serve(document.clone(), &good);
    assert_eq!(code, 0);
    assert_eq!(result_of(&messages, 3)["stopReason"], json!("cancelled"));

    let mut bad = lines.clone();
    bad.push(request(9, "session/steer", json!({ "text": "other" })));
    let (code, messages, stderr) = serve(document.clone(), &bad);
    assert_eq!(code, 65);
    let refused = messages.iter().find(|m| m["id"] == json!(9)).unwrap();
    assert!(refused["error"].is_object());
    assert!(stderr.contains("unexpected_request"), "{stderr}");
    assert_eq!(stderr.lines().count(), 1);

    let (code, _, stderr) = serve(document, &lines);
    assert_eq!(code, 65);
    assert!(stderr.contains("client_closed"), "{stderr}");
}

// ACM-FR-PHBX: a `session/cancel` while a request waits ends the prompt with
// `cancelled`.
#[test]
fn a_cancel_during_a_request_ends_the_prompt() {
    let document = json!({
        "version": 1,
        "prompts": [{ "steps": [
            { "request": { "method": "session/request_permission", "params": {} } },
            { "say": "never" },
        ] }],
    });
    let mut lines = handshake();
    lines.push(request(3, "session/prompt", json!({ "prompt": [] })));
    lines.push(json!({ "jsonrpc": "2.0", "method": "session/cancel", "params": {} }));
    let (code, messages, _) = serve(document, &lines);
    assert_eq!(code, 0);
    assert_eq!(result_of(&messages, 3)["stopReason"], json!("cancelled"));
    assert!(!messages.iter().any(|m| m.to_string().contains("never")));
}

// ACM-FR-TWVM: a protocol scenario with an unknown field or another version
// is a configuration error.
#[test]
fn a_bad_protocol_scenario_is_refused() {
    assert!(matches!(
        parse_scenario(r#"{"version":1,"extra":true}"#),
        Err(MismatchType::UnknownField)
    ));
    assert!(matches!(parse_scenario(r#"{"version":2}"#), Err(MismatchType::BadVersion)));
    assert!(matches!(parse_scenario("{"), Err(MismatchType::MalformedJson)));
}

// ACM-FR-PHBX: the shipped protocol example is valid and runs to its end.
#[test]
fn the_shipped_protocol_example_runs() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("scenarios/protocol/acp-permission.json");
    let text = std::fs::read_to_string(path).expect("example");
    let document: Value = serde_json::from_str(&text).expect("json");
    let mut lines = handshake();
    lines.push(request(3, "session/prompt", json!({ "prompt": [] })));
    lines.push(answer("mock-1", json!({ "content": "readme" })));
    lines.push(answer(
        "mock-2",
        json!({ "outcome": { "outcome": "selected", "optionId": "allow-once" } }),
    ));
    let (code, messages, stderr) = serve(document, &lines);
    assert_eq!(code, 0, "{stderr}");
    assert_eq!(result_of(&messages, 3)["stopReason"], json!("end_turn"));
}

// ACM-FR-YPFX: an `a2a` turn with an unknown event, an unknown field, or a
// state outside the A2A set is a configuration error.
#[test]
fn a_bad_a2a_turn_is_refused() {
    let good = r#"{"version":1,"turns":[{"holds":"x","events":[
        {"task":{"state":"TASK_STATE_SUBMITTED"}},
        {"status":{"state":"TASK_STATE_AUTH_REQUIRED","text":"t","data":{}}},
        {"artifact":{"name":"n","text":"t","append":true,"last_chunk":true}},
        {"message":{"text":"m"}},{"raw":{"message":{}}},"close","hold"]}]}"#;
    assert!(parse_scenario(good).is_ok());
    let bad_state = r#"{"version":1,"turns":[{"events":[{"status":{"state":"DONE"}}]}]}"#;
    assert!(matches!(parse_scenario(bad_state), Err(MismatchType::BadType)));
    let bad_event = r#"{"version":1,"turns":[{"events":[{"sleep":{}}]}]}"#;
    assert!(parse_scenario(bad_event).is_err());
    let extra = r#"{"version":1,"turns":[{"events":[{"message":{"text":"m","extra":1}}]}]}"#;
    assert!(matches!(parse_scenario(extra), Err(MismatchType::UnknownField)));
    let extra_turn = r#"{"version":1,"turns":[{"wait":1}]}"#;
    assert!(matches!(parse_scenario(extra_turn), Err(MismatchType::UnknownField)));
}

// ACM-FR-29: every shipped protocol example is a valid protocol scenario.
#[test]
fn every_shipped_protocol_example_parses() {
    let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/protocol");
    let mut count = 0;
    for entry in std::fs::read_dir(directory).expect("examples") {
        let path = entry.expect("entry").path();
        let text = std::fs::read_to_string(&path).expect("example");
        assert!(parse_scenario(&text).is_ok(), "{}", path.display());
        count += 1;
    }
    assert!(count >= 4);
}

fn prompt_request(id: u64, text: &str) -> Value {
    request(
        id,
        "session/prompt",
        json!({ "sessionId": "mock-session", "prompt": [{ "type": "text", "text": text }] }),
    )
}

fn cancel() -> Value {
    json!({ "jsonrpc": "2.0", "method": "session/cancel", "params": { "sessionId": "mock-session" } })
}

fn says(messages: &[Value]) -> Vec<String> {
    messages
        .iter()
        .filter_map(|m| m["params"]["update"]["content"]["text"].as_str())
        .map(str::to_string)
        .collect()
}

// ACM-FR-PHBX: a `session/cancel` that is already here while the prompt plays
// steps that do not wait ends the steps, and the prompt returns `cancelled`.
// A cancel that comes after the next `session/prompt` belongs to that prompt.
#[test]
fn a_queued_cancel_ends_the_steps_that_do_not_wait() {
    let document = json!({
        "version": 1,
        "prompts": [
            { "steps": [{ "say": "one" }, { "say": "two" }] },
            { "steps": [{ "say": "three" }] },
        ],
    });
    let mut lines = handshake();
    lines.push(prompt_request(3, "go"));
    lines.push(cancel());
    let (code, messages, stderr) = serve(document.clone(), &lines);
    assert_eq!(code, 0, "{stderr}");
    assert_eq!(result_of(&messages, 3)["stopReason"], json!("cancelled"));
    assert!(says(&messages).is_empty(), "{messages:?}");

    let mut lines = handshake();
    lines.push(prompt_request(3, "go"));
    lines.push(prompt_request(4, "again"));
    lines.push(cancel());
    let (code, messages, stderr) = serve(document, &lines);
    assert_eq!(code, 0, "{stderr}");
    assert_eq!(result_of(&messages, 3)["stopReason"], json!("end_turn"));
    assert_eq!(says(&messages), ["one", "two"]);
    assert_eq!(result_of(&messages, 4)["stopReason"], json!("cancelled"));
}

// ACM-FR-ISWY: an `expect` step that a request with an id matches answers the
// request with an empty result, and the prompt goes on.
#[test]
fn an_expect_step_answers_a_matching_request() {
    let document = json!({
        "version": 1,
        "prompts": [{ "steps": [
            { "expect": { "method": "x/steer", "holds": "use tabs" } },
            { "say": "after" },
        ] }],
    });
    let mut lines = handshake();
    lines.push(prompt_request(3, "go"));
    lines.push(request(4, "x/steer", json!({ "text": "please use tabs" })));
    let (code, messages, stderr) = serve(document, &lines);
    assert_eq!(code, 0, "{stderr}");
    assert_eq!(result_of(&messages, 4), json!({}));
    assert_eq!(says(&messages), ["after"]);
    assert_eq!(result_of(&messages, 3)["stopReason"], json!("end_turn"));
}

// ACM-FR-ISWY: a first `expect` step of `session/prompt` checks the prompt
// that began the prompt script: its text blocks must hold the text. A prompt
// that does not hold it gets -32600, and the run fails at step 0.
#[test]
fn a_first_expect_step_checks_the_prompt_text() {
    let document = json!({
        "version": 1,
        "prompts": [
            { "steps": [{ "say": "working" }, { "expect": { "method": "session/cancel" } }] },
            { "steps": [
                { "expect": { "method": "session/prompt", "holds": "STEER" } },
                { "say": "done" },
            ] },
        ],
    });
    let mut lines = handshake();
    lines.push(prompt_request(3, "the task"));
    lines.push(cancel());
    lines.push(prompt_request(4, "Author: STEER the work"));
    let (code, messages, stderr) = serve(document.clone(), &lines);
    assert_eq!(code, 0, "{stderr}");
    assert_eq!(result_of(&messages, 3)["stopReason"], json!("cancelled"));
    assert_eq!(result_of(&messages, 4)["stopReason"], json!("end_turn"));
    assert_eq!(says(&messages), ["done"]);

    let mut lines = handshake();
    lines.push(prompt_request(3, "the task"));
    lines.push(cancel());
    lines.push(prompt_request(4, "something else"));
    let (code, messages, stderr) = serve(document, &lines);
    assert_eq!(code, 65);
    let refused = messages.iter().find(|m| m["id"] == json!(4)).expect("answer");
    assert_eq!(refused["error"]["code"], json!(-32600));
    assert_eq!(messages.iter().filter(|m| m["id"] == json!(4)).count(), 1);
    assert!(stderr.contains("unexpected_request") && stderr.contains("\"index\":0"), "{stderr}");
}

// ACM-FR-ISWY, ACM-FR-UOIL: `holds` matches the text values of the client's
// message, never a key or the JSON syntax around them.
#[test]
fn holds_matches_the_text_content_only() {
    assert_eq!(engine::text_content(&prompt_request(3, "fix the parser")), "fix the parser");
    let selected =
        answer("mock-1", json!({ "outcome": { "outcome": "selected", "optionId": "a1" } }));
    let content = engine::text_content(&selected);
    assert!(content.contains("selected") && content.contains("a1"), "{content}");
    assert!(!content.contains("optionId") && !content.contains('{'), "{content}");

    let document = json!({
        "version": 1,
        "prompts": [{ "steps": [{ "request": {
            "method": "session/request_permission", "params": {}, "holds": "optionId",
        } }] }],
    });
    let mut lines = handshake();
    lines.push(prompt_request(3, "go"));
    lines.push(selected.clone());
    let (code, _, stderr) = serve(document, &lines);
    assert_eq!(code, 65);
    assert!(stderr.contains("answer_content"), "{stderr}");

    let document = json!({
        "version": 1,
        "prompts": [{ "steps": [{ "expect": { "method": "x/steer", "holds": "text" } }] }],
    });
    let mut lines = handshake();
    lines.push(prompt_request(3, "go"));
    lines.push(request(4, "x/steer", json!({ "text": "other" })));
    let (code, _, stderr) = serve(document, &lines);
    assert_eq!(code, 65);
    assert!(stderr.contains("unexpected_request"), "{stderr}");
}

// ACM-FR-UOIL: after a failed step, the prompt and every request that is
// already here get a JSON-RPC error, so no client waits for an answer.
#[test]
fn a_failed_step_answers_the_waiting_requests_with_an_error() {
    let document = json!({
        "version": 1,
        "prompts": [{ "steps": [{ "request": {
            "method": "session/request_permission", "params": {}, "holds": "allow",
        } }] }],
    });
    let mut lines = handshake();
    lines.push(prompt_request(3, "go"));
    lines.push(answer("mock-1", json!({ "outcome": { "outcome": "cancelled" } })));
    lines.push(request(5, "session/close", json!({})));
    let (code, messages, stderr) = serve(document, &lines);
    assert_eq!(code, 65);
    assert!(stderr.contains("answer_content"), "{stderr}");
    for id in [3, 5] {
        let answer = messages.iter().find(|m| m["id"] == json!(id)).expect("answer");
        assert_eq!(answer["error"]["code"], json!(-32603), "{id}");
    }
}

// ACM-FR-PHBX, ACM-FR-ISWY: an after-step message is the next prompt after
// `end_turn`, and a permission request takes the client's chosen option.
#[test]
fn an_after_step_prompt_and_a_permission_answer_play() {
    let document = json!({
        "version": 1,
        "prompts": [
            { "steps": [
                { "request": {
                    "method": "session/request_permission",
                    "params": { "toolCall": { "toolCallId": "t1" }, "options": [
                        { "optionId": "allow-once", "name": "Allow", "kind": "allow_once" },
                    ] },
                    "holds": "allow-once",
                } },
                { "say": "first" },
            ] },
            { "steps": [
                { "expect": { "method": "session/prompt", "holds": "AFTER" } },
                { "say": "second" },
            ] },
        ],
    });
    let mut lines = handshake();
    lines.push(prompt_request(3, "the task"));
    lines.push(answer(
        "mock-1",
        json!({ "outcome": { "outcome": "selected", "optionId": "allow-once" } }),
    ));
    lines.push(prompt_request(4, "AFTER the step"));
    let (code, messages, stderr) = serve(document, &lines);
    assert_eq!(code, 0, "{stderr}");
    assert_eq!(says(&messages), ["first", "second"]);
    assert_eq!(result_of(&messages, 3)["stopReason"], json!("end_turn"));
    assert_eq!(result_of(&messages, 4)["stopReason"], json!("end_turn"));
}
