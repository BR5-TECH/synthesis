//! AME-agent-mcp-endpoint.md: the rules of one request, through the real
//! listener of the process.

use std::io::{Read, Write};
use std::sync::Arc;

use serde_json::{json, Value};

use super::*;

/// A tool set of one tool, `echo`, which answers its arguments, and refuses a
/// call whose arguments hold `refuse`.
struct Echo;

impl ServedTools for Echo {
    fn definitions(&self) -> Vec<Value> {
        vec![json!({ "name": "echo", "description": "Echo.", "inputSchema": { "type": "object" } })]
    }

    fn call(&self, name: &str, arguments: Value) -> Option<ToolCall> {
        (name == "echo").then(|| {
            if arguments.get("refuse").is_some() {
                ToolAnswer::Refused("No.".into()).into()
            } else {
                ToolAnswer::Data(arguments).into()
            }
        })
    }
}

/// A tool set of `echo` and `wait`. A `wait` call waits until the test sends
/// its answer through the sender that the call leaves in `senders`.
#[derive(Default)]
struct Waiter {
    senders: Mutex<Vec<tokio::sync::oneshot::Sender<ToolAnswer>>>,
}

impl ServedTools for Waiter {
    fn definitions(&self) -> Vec<Value> {
        vec![json!({ "name": "wait" }), json!({ "name": "echo" })]
    }

    fn call(&self, name: &str, arguments: Value) -> Option<ToolCall> {
        match name {
            "echo" => Some(ToolAnswer::Data(arguments).into()),
            "wait" => {
                let (sender, receiver) = tokio::sync::oneshot::channel();
                lock(&self.senders).push(sender);
                Some(ToolCall::Waiting(Box::pin(async move {
                    receiver.await.unwrap_or_else(|_| ToolAnswer::Refused(TURN_ENDED.into()))
                })))
            }
            _ => None,
        }
    }
}

fn call_body(tool: &str) -> Vec<u8> {
    json!({
        "jsonrpc": "2.0", "id": 7, "method": "tools/call",
        "params": { "name": tool, "arguments": { "n": 1 } }
    })
    .to_string()
    .into_bytes()
}

/// Wait, a bounded number of times, until `waiter` holds a sender.
fn sender_of(waiter: &Waiter) -> tokio::sync::oneshot::Sender<ToolAnswer> {
    for _ in 0..2000 {
        if let Some(sender) = lock(&waiter.senders).pop() {
            return sender;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("the waiting call did not reach the tool");
}

// AME-FR-WAOV, AME-FR-CEML: a waiting call is answered when the tool answers,
// and while it waits, the next request of the same grant is applied.
#[test]
fn a_waiting_call_is_answered_later_and_holds_no_order() {
    let endpoint = agent_mcp_endpoint().expect("the endpoint starts");
    let waiter = Arc::new(Waiter::default());
    let grant = endpoint.grant(waiter.clone()).unwrap();
    let auth = bearer(&grant);
    let port = endpoint.port();
    let waiting = {
        let auth = auth.clone();
        std::thread::spawn(move || post(port, Some(&auth), &call_body("wait")))
    };
    let sender = sender_of(&waiter);
    let (status, text) = post(port, Some(&auth), &call_body("echo"));
    assert_eq!(status, 200, "the grant answers while a call waits: {text}");
    assert!(!waiting.is_finished(), "the call still waits");
    assert!(sender.send(ToolAnswer::Data(json!({ "answered": true }))).is_ok(), "the call waits");
    let (status, text) = waiting.join().expect("the waiting call returns");
    assert_eq!(status, 200);
    let reply: Value = serde_json::from_str(&text).expect("JSON");
    assert_eq!(reply["id"], 7);
    assert_eq!(reply["result"]["structuredContent"]["answered"], true);
    assert_eq!(reply["result"]["isError"], false);
}

// AME-FR-GMVJ: a waiting call whose cause of the wait is dropped, as at the
// end of its grant, is answered with an error result that says so.
#[test]
fn a_waiting_call_whose_grant_ends_is_answered_with_an_error() {
    let endpoint = agent_mcp_endpoint().expect("the endpoint starts");
    let waiter = Arc::new(Waiter::default());
    let grant = endpoint.grant(waiter.clone()).unwrap();
    let auth = bearer(&grant);
    let port = endpoint.port();
    let waiting = std::thread::spawn(move || post(port, Some(&auth), &call_body("wait")));
    // The tool still holds the cause of the wait: the endpoint itself ends
    // the call when the grant ends.
    let sender = sender_of(&waiter);
    drop(grant);
    let (status, text) = waiting.join().expect("the waiting call returns");
    assert_eq!(status, 200);
    let reply: Value = serde_json::from_str(&text).expect("JSON");
    assert_eq!(reply["result"]["isError"], true);
    assert_eq!(reply["result"]["content"][0]["text"], TURN_ENDED);
    drop(sender);
}

fn bearer(grant: &LaunchGrant) -> String {
    format!("Bearer {}", grant.token().expose())
}

/// One message of a client of an earlier revision, answered.
fn rpc(grant: &LaunchGrant, body: Value) -> (u16, Value) {
    let port = agent_mcp_endpoint().expect("the endpoint starts").port();
    let (status, text) = post(port, Some(&bearer(grant)), body.to_string().as_bytes());
    (status, serde_json::from_str(&text).unwrap_or(Value::Null))
}

fn grant_of(tools: impl ServedTools + 'static) -> LaunchGrant {
    agent_mcp_endpoint().expect("the endpoint starts").grant(Arc::new(tools)).expect("a grant")
}

/// One POST to a live endpoint on this machine, as an agent sends it. Test-only.
pub(crate) fn post(port: u16, authorization: Option<&str>, body: &[u8]) -> (u16, String) {
    let auth = authorization.map(|a| format!("Authorization: {a}\r\n")).unwrap_or_default();
    send(port, "POST /mcp", "127.0.0.1", &auth, body)
}

/// One request with the given request line, `Host`, and further headers.
fn send(port: u16, line: &str, host: &str, headers: &str, body: &[u8]) -> (u16, String) {
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).expect("connects");
    // A hang fails the test in seconds, not at the runner's limit.
    stream.set_read_timeout(Some(std::time::Duration::from_secs(20))).expect("a timeout");
    stream.set_write_timeout(Some(std::time::Duration::from_secs(20))).expect("a timeout");
    let head = format!(
        "{line} HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/json\r\nAccept: application/json, text/event-stream\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes()).expect("writes the head");
    // A server that refuses a body early may close before all of it is sent.
    let _ = stream.write_all(body);
    let mut reply = String::new();
    let _ = stream.read_to_string(&mut reply);
    let status = reply.split_whitespace().nth(1).and_then(|s| s.parse().ok()).unwrap_or(0);
    let text = reply.split_once("\r\n\r\n").map(|(_, b)| b.to_string()).unwrap_or_default();
    (status, text)
}

const LIST: &[u8] = br#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#;

// AME-FR-DTWY, AME-FR-PHOG: one path, `POST` alone, from a known host and from
// no browser page.
#[test]
fn the_endpoint_serves_post_at_one_path_from_a_known_host() {
    let grant = grant_of(Echo);
    let port = agent_mcp_endpoint().unwrap().port();
    let auth = format!("Authorization: {}\r\n", bearer(&grant));
    let origin = format!("{auth}Origin: http://127.0.0.1\r\n");
    let named = format!("host.docker.internal:{port}");
    for (line, host, headers, expected) in [
        ("POST /mcp", "127.0.0.1", &auth, 200),
        ("POST /mcp", "localhost", &auth, 200),
        ("POST /mcp", named.as_str(), &auth, 200),
        ("POST /mcp", "host.microsandbox.internal", &auth, 200),
        ("POST /mcp", "attacker.example", &auth, 403),
        ("POST /mcp", "127.0.0.1", &origin, 403),
        ("GET /mcp", "127.0.0.1", &auth, 405),
        ("DELETE /mcp", "127.0.0.1", &auth, 404),
        ("POST /other", "127.0.0.1", &auth, 404),
        ("GET /", "127.0.0.1", &auth, 404),
    ] {
        assert_eq!(send(port, line, host, headers, LIST).0, expected, "{line} {host} {headers}");
    }
}

// AME-FR-HYVI: a request with no live token gets 401 with no body.
#[test]
fn a_request_without_a_live_token_is_unauthorized() {
    let grant = grant_of(Echo);
    let port = agent_mcp_endpoint().unwrap().port();
    let token = grant.token().expose().to_string();
    for authorization in [
        None,
        Some(String::new()),
        Some("Bearer ".to_string()),
        Some("Bearer wrong".to_string()),
        Some(token.clone()),
        Some(format!("Basic {token}")),
    ] {
        let reply = post(port, authorization.as_deref(), LIST);
        assert_eq!(reply, (401, String::new()), "{authorization:?}");
    }
}

// AME-FR-XLJK, AME-FR-BYBK: each grant has its own token, bound to its own tools,
// and a token gets 401 once its grant ends.
#[test]
fn a_grant_serves_until_it_ends_and_never_another_grant() {
    let port = agent_mcp_endpoint().expect("the endpoint starts").port();
    let first = grant_of(Echo);
    let second = grant_of(Echo);
    assert_ne!(first.token().expose(), second.token().expose());
    assert_eq!(first.token().expose().len(), 64, "32 random bytes as hex");
    let ended = bearer(&first);
    assert_eq!(post(port, Some(&ended), LIST).0, 200);
    drop(first);
    assert_eq!(post(port, Some(&ended), LIST).0, 401);
    assert_eq!(post(port, Some(&bearer(&second)), LIST).0, 200);
}

// AME-FR-ERCC, AME-FR-RQPI, AME-FR-WIPR, AME-FR-ZOQN: a client of an earlier
// revision gets `initialize`, `ping`, and `tools/list`, with no session.
#[test]
fn initialize_ping_and_list_answer_an_earlier_client() {
    let grant = grant_of(Echo);
    for version in ["2025-06-18", "2025-11-25"] {
        let (status, init) = rpc(
            &grant,
            json!({ "jsonrpc": "2.0", "id": 7, "method": "initialize",
                    "params": { "protocolVersion": version, "capabilities": {},
                                "clientInfo": { "name": "test", "version": "1" } } }),
        );
        assert_eq!(status, 200, "{init}");
        assert_eq!(init["id"], 7);
        assert_eq!(init["result"]["serverInfo"]["name"], "synthesis");
        assert_eq!(init["result"]["protocolVersion"], version);
        assert!(init["result"]["capabilities"]["tools"].is_object());
        assert!(init["result"]["capabilities"]["resources"].is_null(), "AME-FR-OLKK");
    }
    // RTK-FR-PZOX, LUI-FR-KVQD: the two ticket reads are declared read-only.
    for (name, read_only) in [
        ("read_milestones", true),
        ("read_decisions", true),
        ("update_milestones", false),
        ("read_ticket", true),
        ("list_unplanned_issues", true),
    ] {
        let named = json!({ "name": name, "inputSchema": { "type": "object" } });
        let tool = handler::annotated(serde_json::from_value(named).unwrap());
        assert_eq!(tool.annotations.unwrap().read_only_hint, Some(read_only), "{name}");
    }
    let (_, ping) = rpc(&grant, json!({ "jsonrpc": "2.0", "id": "p", "method": "ping" }));
    assert_eq!(ping["result"], json!({}));
    let (_, list) = rpc(&grant, json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }));
    let tool = &list["result"]["tools"][0];
    assert_eq!(tool["name"], "echo");
    assert_eq!(tool["annotations"], json!({ "readOnlyHint": false, "destructiveHint": false }));
    // AME-FR-DTWY: a notification gets 202 and no body.
    let note = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
    assert_eq!(rpc(&grant, note), (202, Value::Null));
}

// AME-FR-RQPI, AME-FR-VCVJ, TLC-FR-YXTG: a call answers the tool's data or its refusal, and a
// tool the grant does not serve, or a method outside the set, is an error.
#[test]
fn a_tool_call_answers_data_a_refusal_or_an_error() {
    let grant = grant_of(Echo);
    let call = |name: &str, arguments: Value| {
        rpc(
            &grant,
            json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call",
                    "params": { "name": name, "arguments": arguments } }),
        )
        .1
    };
    let accepted = call("echo", json!({ "say": "hi" }));
    assert_eq!(accepted["result"]["isError"], false);
    assert_eq!(accepted["result"]["structuredContent"], json!({ "say": "hi" }));
    assert_eq!(accepted["result"]["content"][0]["type"], "text");

    let refused = call("echo", json!({ "refuse": true }));
    assert_eq!(refused["result"]["isError"], true);
    assert_eq!(refused["result"]["content"][0]["text"], "No.");

    assert_eq!(call("other", json!({}))["error"]["code"], -32602);
    for method in ["resources/read", "skills/list", "nothing/here"] {
        let params = json!({ "uri": "skill://builtin/a/SKILL.md" });
        let (_, unknown) =
            rpc(&grant, json!({ "jsonrpc": "2.0", "id": 4, "method": method, "params": params }));
        assert_eq!(unknown["error"]["code"], -32601, "{method}");
    }
    // AME-FR-VCVJ: no refusal ends the grant.
    assert_eq!(call("echo", json!({}))["result"]["isError"], false);
}

// AME-FR-QVGE: a body that is not one JSON-RPC message is an error.
#[test]
fn a_malformed_body_is_refused() {
    let grant = grant_of(Echo);
    let port = agent_mcp_endpoint().unwrap().port();
    for (body, code) in [
        (&b"not json"[..], -32700),
        (br#"[{"jsonrpc":"2.0","id":1,"method":"ping"}]"#, -32600),
        (br#"{"jsonrpc":"1.0","id":1,"method":"ping"}"#, -32600),
    ] {
        let (_, text) = post(port, Some(&bearer(&grant)), body);
        let reply: Value = serde_json::from_str(&text).expect("a JSON body");
        assert_eq!(reply["error"]["code"], code);
    }
}

// AME-FR-UAKL, AME-FR-UQMD, AME-FR-DTWY, AME-FR-QVGE: the process endpoint
// listens on 127.0.0.1, keeps its port, and answers over HTTP.
#[test]
fn the_process_endpoint_answers_over_http_on_loopback() {
    let endpoint = agent_mcp_endpoint().expect("the endpoint starts");
    assert_ne!(endpoint.port(), 0);
    assert_eq!(agent_mcp_endpoint().unwrap().port(), endpoint.port(), "one endpoint");
    let grant = endpoint.grant(Arc::new(Echo)).unwrap();
    let auth = bearer(&grant);

    let (status, body) = post(
        endpoint.port(),
        Some(&auth),
        br#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"echo","arguments":{"a":1}}}"#,
    );
    assert_eq!(status, 200);
    let body: Value = serde_json::from_str(&body).expect("a JSON body");
    assert_eq!(body["result"]["structuredContent"], json!({ "a": 1 }));

    let (status, _) = post(endpoint.port(), None, br#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#);
    assert_eq!(status, 401);
    let large = vec![b' '; LAUNCH_BODY_LIMIT + 1];
    assert_eq!(post(endpoint.port(), Some(&auth), &large).0, 413);
}

// AME-FR-HYVI, AME-FR-QVGE, AME-FR-JQSB: over HTTP, a request without a live token is
// refused before its body is read, so a large body without a token is 401.
#[test]
fn an_unauthorized_body_is_never_read() {
    let endpoint = agent_mcp_endpoint().expect("the endpoint starts");
    let large = vec![b' '; LAUNCH_BODY_LIMIT + 1];
    assert_eq!(post(endpoint.port(), Some("Bearer nobody"), &large).0, 401);
    assert_eq!(post(endpoint.port(), None, &large).0, 401);
}

/// The tools of a connection whose call removes the connection.
struct RemovedDuringCall(Arc<std::sync::atomic::AtomicBool>);

impl AgentTools for RemovedDuringCall {
    fn kind(&self) -> &'static str {
        "connection"
    }

    fn project_id(&self) -> &str {
        ""
    }

    fn definitions(&self) -> Vec<rig::completion::ToolDefinition> {
        Vec::new()
    }

    fn call(&self, _name: &str, _arguments: Value) -> Option<AgentCall> {
        let connected = Arc::clone(&self.0);
        Some(Box::pin(async move {
            connected.store(false, std::sync::atomic::Ordering::SeqCst);
            Ok(rig::tool::ToolOutput::text("private"))
        }))
    }
}

// EXA-FR-QSHG: a connection that is removed during its call gets no result.
#[test]
fn a_connection_removed_during_a_call_gets_no_result() {
    let connected = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let there = Arc::clone(&connected);
    install_connections(Box::new(move |key| {
        let live = there.load(std::sync::atomic::Ordering::SeqCst) && *key == token_key("t");
        live.then(|| Arc::new(RemovedDuringCall(Arc::clone(&there))) as Arc<dyn AgentTools>)
    }));
    let port = agent_mcp_endpoint().unwrap().port();
    assert_eq!(post(port, Some("Bearer t"), LIST).0, 200);
    assert_eq!(post(port, Some("Bearer t"), &call_body("any")), (401, String::new()));
    assert!(!connected.load(std::sync::atomic::Ordering::SeqCst), "the call ran");
}

mod turn_grants;
