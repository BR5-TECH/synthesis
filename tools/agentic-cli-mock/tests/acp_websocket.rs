//! Executable-level tests of the `acp-websocket` mode: each test starts the
//! real binary and drives it over a loopback WebSocket.

mod common;

use common::{record, Mock};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::{Error as WsError, Message};
use tokio_tungstenite::WebSocketStream;

type Socket = WebSocketStream<TcpStream>;

/// Open a WebSocket to the mock, with `bearer` in the handshake.
async fn connect(mock: &Mock, bearer: Option<&str>) -> Result<Socket, WsError> {
    let mut request = format!("ws://{}/", mock.address).into_client_request()?;
    if let Some(secret) = bearer {
        request.headers_mut().insert("authorization", format!("Bearer {secret}").parse().unwrap());
    }
    let stream = TcpStream::connect(&mock.address).await.expect("connect");
    let (socket, _) = tokio_tungstenite::client_async(request, stream).await?;
    Ok(socket)
}

async fn write(socket: &mut Socket, message: Value) {
    socket.send(Message::text(message.to_string())).await.expect("send");
}

/// The next JSON-RPC message of the agent. `None` when the socket closed.
async fn read(socket: &mut Socket) -> Option<Value> {
    loop {
        match socket.next().await? {
            Ok(Message::Text(text)) => return Some(serde_json::from_str(text.as_str()).unwrap()),
            Ok(Message::Close(_)) | Err(_) => return None,
            Ok(_) => continue,
        }
    }
}

fn request(id: u64, method: &str, params: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })
}

fn answer(id: &Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

/// `initialize` and `session/new`. Returns the session id.
async fn handshake(socket: &mut Socket) -> String {
    write(socket, request(1, "initialize", json!({ "protocolVersion": 1 }))).await;
    let init = read(socket).await.expect("initialize answer");
    assert_eq!(init["id"], json!(1));
    assert_eq!(init["result"]["protocolVersion"], json!(1));
    write(socket, request(2, "session/new", json!({ "cwd": "/w", "mcpServers": [] }))).await;
    let session = read(socket).await.expect("session/new answer");
    session["result"]["sessionId"].as_str().expect("session id").to_string()
}

// ACM-FR-PHBX, ACM-FR-TKDQ, ACM-FR-29: the shipped example plays its prompt
// over one WebSocket: updates and the permission request in order, then the
// stop reason. The handshake carries the bearer.
#[tokio::test]
async fn the_shipped_example_plays_its_prompt() {
    let mock = Mock::start("acp-websocket", &common::example_json("acp-websocket.json"));
    let mut socket = connect(&mock, Some("mock-secret")).await.expect("handshake");
    let session = handshake(&mut socket).await;
    assert_eq!(session, "ws-session");
    let prompt = json!({ "sessionId": session, "prompt": [{ "type": "text", "text": "go" }] });
    write(&mut socket, request(3, "session/prompt", prompt)).await;

    let first = read(&mut socket).await.expect("update");
    assert_eq!(first["method"], json!("session/update"));
    assert_eq!(first["params"]["update"]["content"]["text"], json!("Reading the task."));
    let permission = read(&mut socket).await.expect("permission request");
    assert_eq!(permission["method"], json!("session/request_permission"));
    assert_eq!(permission["params"]["sessionId"], json!("ws-session"));
    let selected = json!({ "outcome": { "outcome": "selected", "optionId": "allow-once" } });
    write(&mut socket, answer(&permission["id"], selected)).await;
    let last = read(&mut socket).await.expect("update");
    assert_eq!(last["params"]["update"]["content"]["text"], json!("{\"status\":\"done\"}"));
    let done = read(&mut socket).await.expect("prompt answer");
    assert_eq!(done["id"], json!(3));
    assert_eq!(done["result"]["stopReason"], json!("end_turn"));
    socket.close(None).await.expect("close");
    assert_eq!(mock.finish(), (0, String::new()));
}

// ACM-FR-TKDQ: with a `bearer`, a handshake without it gets HTTP 401.
#[tokio::test]
async fn a_handshake_without_the_bearer_is_refused() {
    let mock = Mock::start("acp-websocket", &common::example_json("acp-websocket.json"));
    for bearer in [None, Some("other")] {
        match connect(&mock, bearer).await {
            Err(WsError::Http(response)) => assert_eq!(response.status().as_u16(), 401),
            other => panic!("expected 401, got {:?}", other.map(|_| ())),
        }
    }
    assert_eq!(mock.finish(), (0, String::new()));
}

// ACM-FR-ISWY: a client message that does not match an `expect` step gets a
// JSON-RPC error, and the run ends with one failure record and 65.
#[tokio::test]
async fn a_message_that_does_not_match_an_expect_step_is_a_mismatch() {
    let scenario = json!({
        "version": 1,
        "prompts": [{ "steps": [
            { "say": "waiting" },
            { "expect": { "method": "session/steer", "holds": "use tabs" } },
        ] }],
    });
    let mock = Mock::start("acp-websocket", &scenario);
    let mut socket = connect(&mock, None).await.expect("handshake");
    let session = handshake(&mut socket).await;
    write(&mut socket, request(3, "session/prompt", json!({ "sessionId": session, "prompt": [] })))
        .await;
    assert_eq!(read(&mut socket).await.expect("update")["method"], json!("session/update"));
    write(&mut socket, request(4, "session/steer", json!({ "text": "use spaces" }))).await;
    let refused = read(&mut socket).await.expect("error");
    assert_eq!(refused["id"], json!(4));
    assert_eq!(refused["error"]["code"], json!(-32600));
    let (code, stderr) = mock.finish();
    assert_eq!(code, 65);
    let record = record(&stderr);
    assert_eq!(record["check"], json!("protocol"));
    assert_eq!(record["index"], json!(1));
    assert_eq!(record["mismatch_type"], json!("unexpected_request"));
}

// ACM-FR-UOIL, ACM-FR-TKDQ: stdin that closes while a request waits for the
// client's answer ends the server with one failure record and 65.
#[tokio::test]
async fn stdin_that_closes_while_a_request_waits_is_a_failure() {
    let mock = Mock::start("acp-websocket", &common::example_json("acp-websocket.json"));
    let mut socket = connect(&mock, Some("mock-secret")).await.expect("handshake");
    let session = handshake(&mut socket).await;
    write(&mut socket, request(3, "session/prompt", json!({ "sessionId": session, "prompt": [] })))
        .await;
    read(&mut socket).await.expect("update");
    let permission = read(&mut socket).await.expect("permission request");
    assert_eq!(permission["method"], json!("session/request_permission"));
    let (code, stderr) = mock.finish();
    assert_eq!(code, 65);
    let record = record(&stderr);
    assert_eq!(record["index"], json!(1));
    assert_eq!(record["mismatch_type"], json!("client_closed"));
}

// ACM-FR-PHBX: the prompts play in order across connections, so a client
// that opens a connection for each turn gets the next prompt each time.
#[tokio::test]
async fn prompts_continue_across_connections() {
    let scenario = json!({
        "version": 1,
        "prompts": [
            { "steps": [{ "say": "one" }] },
            { "steps": [{ "say": "two" }], "stop_reason": "max_tokens" },
        ],
    });
    let mock = Mock::start("acp-websocket", &scenario);
    for (text, reason) in [("one", "end_turn"), ("two", "max_tokens")] {
        let mut socket = connect(&mock, None).await.expect("handshake");
        let session = handshake(&mut socket).await;
        let prompt = json!({ "sessionId": session, "prompt": [] });
        write(&mut socket, request(3, "session/prompt", prompt)).await;
        let update = read(&mut socket).await.expect("update");
        assert_eq!(update["params"]["update"]["content"]["text"], json!(text));
        let done = read(&mut socket).await.expect("answer");
        assert_eq!(done["result"]["stopReason"], json!(reason));
        socket.close(None).await.expect("close");
    }
    assert_eq!(mock.finish(), (0, String::new()));
}

fn steering_scenario() -> Value {
    json!({
        "version": 1,
        "prompts": [
            { "steps": [{ "say": "working" }, { "expect": { "method": "session/cancel" } }] },
            { "steps": [
                { "expect": { "method": "session/prompt", "holds": "STEER" } },
                { "say": "done" },
            ] },
        ],
    })
}

fn prompt(id: u64, session: &str, text: &str) -> Value {
    request(
        id,
        "session/prompt",
        json!({ "sessionId": session, "prompt": [{ "type": "text", "text": text }] }),
    )
}

// ACM-FR-PHBX, ACM-FR-ISWY: an interrupt over a WebSocket: the cancel ends
// the live prompt with `cancelled`, and the next prompt must hold the
// steering text.
#[tokio::test]
async fn an_interrupt_ends_the_prompt_and_the_next_prompt_holds_the_text() {
    let mock = Mock::start("acp-websocket", &steering_scenario());
    let mut socket = connect(&mock, None).await.expect("handshake");
    let session = handshake(&mut socket).await;
    write(&mut socket, prompt(3, &session, "the task")).await;
    let update = read(&mut socket).await.expect("update");
    assert_eq!(update["params"]["update"]["content"]["text"], json!("working"));
    let cancel =
        json!({ "jsonrpc": "2.0", "method": "session/cancel", "params": { "sessionId": session } });
    write(&mut socket, cancel).await;
    let cancelled = read(&mut socket).await.expect("answer");
    assert_eq!(cancelled["id"], json!(3));
    assert_eq!(cancelled["result"]["stopReason"], json!("cancelled"));
    write(&mut socket, prompt(4, &session, "STEER: cover the empty case")).await;
    let update = read(&mut socket).await.expect("update");
    assert_eq!(update["params"]["update"]["content"]["text"], json!("done"));
    assert_eq!(read(&mut socket).await.expect("answer")["result"]["stopReason"], json!("end_turn"));
    socket.close(None).await.expect("close");
    assert_eq!(mock.finish(), (0, String::new()));
}

// ACM-FR-ISWY, ACM-FR-UOIL: a prompt that does not hold the steering text
// gets -32600, and the failed engine closes the WebSocket.
#[tokio::test]
async fn a_prompt_without_the_steering_text_is_a_mismatch() {
    let mut scenario = steering_scenario();
    scenario["prompts"].as_array_mut().unwrap().remove(0);
    let mock = Mock::start("acp-websocket", &scenario);
    let mut socket = connect(&mock, None).await.expect("handshake");
    let session = handshake(&mut socket).await;
    write(&mut socket, prompt(3, &session, "no steering")).await;
    let refused = read(&mut socket).await.expect("error");
    assert_eq!(refused["id"], json!(3));
    assert_eq!(refused["error"]["code"], json!(-32600));
    assert!(read(&mut socket).await.is_none(), "the socket closes");
    let (code, stderr) = mock.finish();
    assert_eq!(code, 65);
    let record = record(&stderr);
    assert_eq!(record["index"], json!(0));
    assert_eq!(record["mismatch_type"], json!("unexpected_request"));
}

// ACM-FR-ISWY: an `expect` step that a request with an id matches answers it
// with an empty result, and the prompt goes on.
#[tokio::test]
async fn an_expect_step_answers_a_matching_request() {
    let scenario = json!({
        "version": 1,
        "prompts": [{ "steps": [
            { "expect": { "method": "x/steer", "holds": "use tabs" } },
            { "say": "after" },
        ] }],
    });
    let mock = Mock::start("acp-websocket", &scenario);
    let mut socket = connect(&mock, None).await.expect("handshake");
    let session = handshake(&mut socket).await;
    write(&mut socket, prompt(3, &session, "go")).await;
    write(&mut socket, request(4, "x/steer", json!({ "text": "please use tabs" }))).await;
    let answered = read(&mut socket).await.expect("answer");
    assert_eq!((answered["id"].clone(), answered["result"].clone()), (json!(4), json!({})));
    let update = read(&mut socket).await.expect("update");
    assert_eq!(update["params"]["update"]["content"]["text"], json!("after"));
    assert_eq!(read(&mut socket).await.expect("answer")["result"]["stopReason"], json!("end_turn"));
    socket.close(None).await.expect("close");
    assert_eq!(mock.finish(), (0, String::new()));
}

// ACM-FR-UOIL: a WebSocket that closes while a step waits ends the run with
// one failure record and 65.
#[tokio::test]
async fn a_websocket_that_closes_while_a_step_waits_is_a_failure() {
    let mock = Mock::start("acp-websocket", &steering_scenario());
    let mut socket = connect(&mock, None).await.expect("handshake");
    let session = handshake(&mut socket).await;
    write(&mut socket, prompt(3, &session, "the task")).await;
    read(&mut socket).await.expect("update");
    socket.close(None).await.expect("close");
    let (code, stderr) = mock.finish();
    assert_eq!(code, 65);
    let record = record(&stderr);
    assert_eq!(record["index"], json!(1));
    assert_eq!(record["mismatch_type"], json!("client_closed"));
}
