//! AME-agent-mcp-endpoint.md: the rules of one request, without a socket, and
//! one round trip through the real listener.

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

/// [`super::answer`] for a request that does not wait.
fn answer(
    shared: &Shared,
    method: &str,
    path: &str,
    authorization: Option<&str>,
    body: Option<&[u8]>,
) -> Reply {
    super::answer(shared, method, path, authorization, body).now().expect("answered now")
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

// AME-FR-WAOV: the request layer gives a waiting call to the HTTP layer and
// does not answer it itself.
#[test]
fn the_request_layer_hands_a_waiting_call_on() {
    let endpoint = endpoint();
    let grant = endpoint.grant(Arc::new(Waiter::default())).unwrap();
    let auth = bearer(&grant);
    let answered =
        super::answer(&endpoint.shared, "POST", MCP_PATH, Some(&auth), Some(&call_body("wait")));
    assert!(matches!(answered, Answered::Later { ref tool, .. } if tool == "wait"));
}

fn endpoint() -> EndpointHandle {
    EndpointHandle { port: 0, shared: Arc::new(Shared::default()) }
}

fn bearer(grant: &LaunchGrant) -> String {
    format!("Bearer {}", grant.token().expose())
}

fn rpc(endpoint: &EndpointHandle, grant: &LaunchGrant, body: Value) -> Reply {
    let body = body.to_string();
    answer(&endpoint.shared, "POST", MCP_PATH, Some(&bearer(grant)), Some(body.as_bytes()))
}

/// One POST to a live endpoint on this machine, as an agent sends it. Test-only.
pub(crate) fn post(port: u16, authorization: Option<&str>, body: &[u8]) -> (u16, String) {
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).expect("connects");
    // A hang fails the test in seconds, not at the runner's limit.
    stream.set_read_timeout(Some(std::time::Duration::from_secs(20))).expect("a timeout");
    stream.set_write_timeout(Some(std::time::Duration::from_secs(20))).expect("a timeout");
    let auth = authorization.map(|a| format!("Authorization: {a}\r\n")).unwrap_or_default();
    let head = format!(
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\n{auth}Content-Length: {}\r\nConnection: close\r\n\r\n",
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

// AME-FR-DTWY: one path, `POST` alone; `GET` is 405 and any other path 404.
#[test]
fn the_endpoint_serves_post_at_one_path() {
    let endpoint = endpoint();
    let grant = endpoint.grant(Arc::new(Echo)).unwrap();
    let auth = bearer(&grant);
    let body = br#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;
    let status = |method: &str, path: &str| {
        answer(&endpoint.shared, method, path, Some(&auth), Some(body)).status
    };
    assert_eq!(status("POST", "/mcp"), 200);
    assert_eq!(status("GET", "/mcp"), 405);
    assert_eq!(status("DELETE", "/mcp"), 404);
    assert_eq!(status("POST", "/other"), 404);
    assert_eq!(status("GET", "/"), 404);
}

// AME-FR-HYVI: a request with no live token gets 401 and reaches no tool.
#[test]
fn a_request_without_a_live_token_is_unauthorized() {
    let endpoint = endpoint();
    let grant = endpoint.grant(Arc::new(Echo)).unwrap();
    let body = br#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#;
    let token = grant.token().expose().to_string();
    for authorization in [
        None,
        Some(String::new()),
        Some("Bearer ".to_string()),
        Some("Bearer wrong".to_string()),
        Some(token.clone()),
        Some(format!("Basic {token}")),
    ] {
        let reply =
            answer(&endpoint.shared, "POST", MCP_PATH, authorization.as_deref(), Some(body));
        assert_eq!(reply, Reply::status(401), "{authorization:?}");
    }
}

// AME-FR-XLJK, AME-FR-BYBK: each grant has its own token, bound to its own tools,
// and a token gets 401 once its grant ends.
#[test]
fn a_grant_serves_until_it_ends_and_never_another_grant() {
    let endpoint = endpoint();
    let first = endpoint.grant(Arc::new(Echo)).unwrap();
    let second = endpoint.grant(Arc::new(Echo)).unwrap();
    assert_ne!(first.token().expose(), second.token().expose());
    assert_eq!(first.token().expose().len(), 64, "32 random bytes as hex");
    let list = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" });
    assert_eq!(rpc(&endpoint, &first, list.clone()).status, 200);
    let ended = bearer(&first);
    drop(first);
    let body = list.to_string();
    let reply = answer(&endpoint.shared, "POST", MCP_PATH, Some(&ended), Some(body.as_bytes()));
    assert_eq!(reply, Reply::status(401));
    assert_eq!(rpc(&endpoint, &second, list).status, 200);
}

// AME-FR-RQPI, AME-FR-WIPR: `initialize`, `ping`, and `tools/list`.
#[test]
fn initialize_ping_and_list_answer_the_grant() {
    let endpoint = endpoint();
    let grant = endpoint.grant(Arc::new(Echo)).unwrap();
    let init = rpc(
        &endpoint,
        &grant,
        json!({ "jsonrpc": "2.0", "id": 7, "method": "initialize",
                "params": { "protocolVersion": "2025-11-25", "capabilities": {} } }),
    );
    let body = init.body.expect("a JSON body");
    assert_eq!(body["id"], 7);
    assert_eq!(body["result"]["serverInfo"]["name"], "synthesis");
    assert_eq!(body["result"]["protocolVersion"], "2025-11-25");
    assert!(body["result"]["capabilities"]["tools"].is_object());

    let ping = rpc(&endpoint, &grant, json!({ "jsonrpc": "2.0", "id": "p", "method": "ping" }));
    assert_eq!(ping.body.unwrap()["result"], json!({}));

    let list = rpc(&endpoint, &grant, json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }));
    assert_eq!(list.body.unwrap()["result"]["tools"][0]["name"], "echo");
}

// AME-FR-DTWY: a notification gets 202 and no body.
#[test]
fn a_notification_gets_202() {
    let endpoint = endpoint();
    let grant = endpoint.grant(Arc::new(Echo)).unwrap();
    let reply =
        rpc(&endpoint, &grant, json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }));
    assert_eq!(reply, Reply::status(202));
}

// AME-FR-RQPI, AME-FR-VCVJ, TLC-FR-YXTG: a call answers the tool's data or its refusal, and a
// tool the grant does not serve, or a method outside the set, is an error.
#[test]
fn a_tool_call_answers_data_a_refusal_or_an_error() {
    let endpoint = endpoint();
    let grant = endpoint.grant(Arc::new(Echo)).unwrap();
    let call = |name: &str, arguments: Value| {
        rpc(
            &endpoint,
            &grant,
            json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call",
                    "params": { "name": name, "arguments": arguments } }),
        )
        .body
        .expect("a JSON body")
    };
    let accepted = call("echo", json!({ "say": "hi" }));
    assert_eq!(accepted["result"]["isError"], false);
    assert_eq!(accepted["result"]["structuredContent"], json!({ "say": "hi" }));
    assert_eq!(accepted["result"]["content"][0]["type"], "text");

    let refused = call("echo", json!({ "refuse": true }));
    assert_eq!(refused["result"]["isError"], true);
    assert_eq!(refused["result"]["content"][0]["text"], "No.");

    assert_eq!(call("other", json!({}))["error"]["code"], -32602);
    let unknown =
        rpc(&endpoint, &grant, json!({ "jsonrpc": "2.0", "id": 4, "method": "resources/list" }));
    assert_eq!(unknown.body.unwrap()["error"]["code"], -32601);
    // AME-FR-VCVJ: no refusal ends the grant.
    assert_eq!(call("echo", json!({}))["result"]["isError"], false);
}

// AME-FR-QVGE: a body that is not one JSON-RPC message is an error, and a body
// over the limit is 413.
#[test]
fn a_malformed_or_large_body_is_refused() {
    let endpoint = endpoint();
    let grant = endpoint.grant(Arc::new(Echo)).unwrap();
    let auth = bearer(&grant);
    let code = |body: &[u8]| {
        let reply = answer(&endpoint.shared, "POST", MCP_PATH, Some(&auth), Some(body));
        reply.body.expect("a JSON body")["error"]["code"].clone()
    };
    assert_eq!(code(b"not json"), -32700);
    assert_eq!(code(br#"[{"jsonrpc":"2.0","id":1,"method":"ping"}]"#), -32600);
    assert_eq!(code(br#"{"jsonrpc":"1.0","id":1,"method":"ping"}"#), -32600);
    let too_large = answer(&endpoint.shared, "POST", MCP_PATH, Some(&auth), None);
    assert_eq!(too_large, Reply::status(413));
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
    let large = vec![b' '; BODY_LIMIT + 1];
    assert_eq!(post(endpoint.port(), Some(&auth), &large).0, 413);
}

// AME-FR-HYVI, AME-FR-QVGE, AME-FR-JQSB: over HTTP, a request without a live token is
// refused before its body is read, so a large body without a token is 401.
#[test]
fn an_unauthorized_body_is_never_read() {
    let endpoint = agent_mcp_endpoint().expect("the endpoint starts");
    let large = vec![b' '; BODY_LIMIT + 1];
    assert_eq!(post(endpoint.port(), Some("Bearer nobody"), &large).0, 401);
    assert_eq!(post(endpoint.port(), None, &large).0, 401);
}

// AME-FR-JQSB, AME-FR-VQKD: the limits of the listener are the stated ones.
#[test]
fn the_listener_limits_are_the_stated_ones() {
    assert_eq!(http::MAX_CONNECTIONS, 64);
    assert_eq!(http::READ_TIMEOUT, std::time::Duration::from_secs(10));
}
