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
