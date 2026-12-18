//! Executable-level tests of the `acp-http` mode: each test starts the real
//! binary and drives it over loopback HTTP/1.1 the way the application's
//! streamable HTTP client does (EAP-FR-ZHNE, EAP-FR-CYPO).

mod common;

use common::{body_json, empty, json_body, record, request, send, Events, Mock};
use hyper::{Method, StatusCode};
use serde_json::{json, Value};

/// One client connection: its id and its cookie.
struct Client {
    address: String,
    connection: String,
    cookie: String,
    bearer: Option<String>,
}

fn rpc(id: u64, method: &str, params: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })
}

/// `initialize`: a POST answered 200 with the connection id, a cookie and
/// the answer in the body.
async fn open(mock: &Mock, bearer: Option<&str>) -> (Client, Value) {
    let mut builder = request(Method::POST, &mock.address, "/")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream");
    if let Some(secret) = bearer {
        builder = builder.header("authorization", format!("Bearer {secret}"));
    }
    let body = rpc(1, "initialize", json!({ "protocolVersion": 1 }));
    let response = send(&mock.address, builder.body(json_body(&body)).unwrap()).await;
    assert_eq!(response.status(), StatusCode::OK);
    let connection = response.headers()["acp-connection-id"].to_str().unwrap().to_string();
    let set_cookie = response.headers()["set-cookie"].to_str().unwrap().to_string();
    let cookie = set_cookie.split(';').next().unwrap().to_string();
    let answer = body_json(response).await;
    let client = Client {
        address: mock.address.clone(),
        connection,
        cookie,
        bearer: bearer.map(Into::into),
    };
    (client, answer)
}

impl Client {
    fn builder(&self, method: Method, session: Option<&str>) -> hyper::http::request::Builder {
        let mut builder = request(method, &self.address, "/")
            .header("acp-connection-id", &self.connection)
            .header("cookie", &self.cookie);
        if let Some(session) = session {
            builder = builder.header("acp-session-id", session);
        }
        if let Some(secret) = &self.bearer {
            builder = builder.header("authorization", format!("Bearer {secret}"));
        }
        builder
    }

    /// A later POST. The mock answers 202.
    async fn post(&self, message: Value) -> StatusCode {
        let session = message["params"]["sessionId"].as_str().map(str::to_string);
        let builder = self
            .builder(Method::POST, session.as_deref())
            .header("content-type", "application/json");
        send(&self.address, builder.body(json_body(&message)).unwrap()).await.status()
    }

    /// The GET event stream of the connection, or of `session`.
    async fn stream(&self, session: Option<&str>) -> Events {
        let builder = self.builder(Method::GET, session).header("accept", "text/event-stream");
        let response = send(&self.address, builder.body(empty()).unwrap()).await;
        assert_eq!(response.status(), StatusCode::OK);
        Events::new(response)
    }

    async fn delete(&self) -> StatusCode {
        let builder = self.builder(Method::DELETE, None);
        send(&self.address, builder.body(empty()).unwrap()).await.status()
    }
}

/// `session/new` on the connection stream. Returns the session id.
async fn new_session(client: &Client) -> String {
    let mut connection_stream = client.stream(None).await;
    let new = rpc(2, "session/new", json!({ "cwd": "/w", "mcpServers": [] }));
    assert_eq!(client.post(new).await, StatusCode::ACCEPTED);
    let answer = connection_stream.next().await.expect("session/new answer");
    assert_eq!(answer["id"], json!(2));
    answer["result"]["sessionId"].as_str().expect("session id").to_string()
}

// ACM-FR-PHBX, ACM-FR-TKDQ, ACM-FR-29: the shipped example over streamable
// HTTP: initialize in the body, session/new on the connection stream, the
// prompt's messages on the session stream, the client's answer as a POST, and
// DELETE at the end.
#[tokio::test]
async fn the_shipped_example_plays_over_streamable_http() {
    let mock = Mock::start("acp-http", &common::example_json("acp-http.json"));
    let (client, init) = open(&mock, None).await;
    assert_eq!(init["id"], json!(1));
    assert_eq!(init["result"]["protocolVersion"], json!(1));
    assert!(client.cookie.starts_with("acp_mock="), "{}", client.cookie);
    let session = new_session(&client).await;
    assert_eq!(session, "http-session");

    // EAP-FR-CYPO: the client posts the prompt, then opens the session stream.
    let prompt = rpc(3, "session/prompt", json!({ "sessionId": session, "prompt": [] }));
    assert_eq!(client.post(prompt).await, StatusCode::ACCEPTED);
    let mut events = client.stream(Some(&session)).await;
    let say = events.next().await.expect("update");
    assert_eq!(say["params"]["update"]["content"]["text"], json!("Reading the task."));
    let read = events.next().await.expect("fs request");
    assert_eq!(read["method"], json!("fs/read_text_file"));
    assert_eq!(read["params"]["sessionId"], json!("http-session"));
    let reply = json!({ "jsonrpc": "2.0", "id": read["id"], "result": { "content": "readme" } });
    assert_eq!(client.post(reply).await, StatusCode::ACCEPTED);
    let plan = events.next().await.expect("plan");
    assert_eq!(plan["params"]["update"]["sessionUpdate"], json!("plan"));
    events.next().await.expect("last update");
    let done = events.next().await.expect("prompt answer");
    assert_eq!(done["id"], json!(3));
    assert_eq!(done["result"]["stopReason"], json!("end_turn"));
    assert_eq!(client.delete().await, StatusCode::OK);
    assert_eq!(client.post(rpc(4, "session/close", json!({}))).await, StatusCode::NOT_FOUND);
    assert_eq!(mock.finish(), (0, String::new()));
}

// ACM-FR-ISWY: a POST that does not match an `expect` step gets a JSON-RPC
// error on the stream, and the run ends with one failure record and 65.
#[tokio::test]
async fn a_post_that_does_not_match_an_expect_step_is_a_mismatch() {
    let scenario = json!({
        "version": 1,
        "prompts": [{ "steps": [{ "expect": { "method": "session/steer", "holds": "use tabs" } }] }],
    });
    let mock = Mock::start("acp-http", &scenario);
    let (client, _) = open(&mock, None).await;
    let session = new_session(&client).await;
    let mut events = client.stream(Some(&session)).await;
    let prompt = rpc(3, "session/prompt", json!({ "sessionId": session, "prompt": [] }));
    assert_eq!(client.post(prompt).await, StatusCode::ACCEPTED);
    let steer = rpc(4, "session/steer", json!({ "sessionId": session, "text": "use spaces" }));
    assert_eq!(client.post(steer).await, StatusCode::ACCEPTED);
    let refused = events.next().await.expect("error");
    assert_eq!(refused["id"], json!(4));
    assert_eq!(refused["error"]["code"], json!(-32600));
    let (code, stderr) = mock.finish();
    assert_eq!(code, 65);
    let record = record(&stderr);
    assert_eq!(record["index"], json!(0));
    assert_eq!(record["mismatch_type"], json!("unexpected_request"));
}

// ACM-FR-UOIL, ACM-FR-TKDQ: stdin that closes while a request waits for the
// client's answer ends the server with one failure record and 65.
#[tokio::test]
async fn stdin_that_closes_while_a_request_waits_is_a_failure() {
    let mock = Mock::start("acp-http", &common::example_json("acp-http.json"));
    let (client, _) = open(&mock, None).await;
    let session = new_session(&client).await;
    let mut events = client.stream(Some(&session)).await;
    let prompt = rpc(3, "session/prompt", json!({ "sessionId": session, "prompt": [] }));
    assert_eq!(client.post(prompt).await, StatusCode::ACCEPTED);
    events.next().await.expect("update");
    assert_eq!(events.next().await.expect("request")["method"], json!("fs/read_text_file"));
    let (code, stderr) = mock.finish();
    assert_eq!(code, 65);
    let record = record(&stderr);
    assert_eq!(record["index"], json!(1));
    assert_eq!(record["mismatch_type"], json!("client_closed"));
}

// EAP-FR-CYPO, ACM-FR-ISWY: a later request without the connection's cookie
// is refused with 400 and is an expectation mismatch.
#[tokio::test]
async fn a_request_without_the_cookie_is_refused() {
    let mock = Mock::start("acp-http", &common::example_json("acp-http.json"));
    let (mut client, _) = open(&mock, None).await;
    client.cookie = "acp_mock=forged".to_string();
    let new = rpc(2, "session/new", json!({ "cwd": "/w", "mcpServers": [] }));
    assert_eq!(client.post(new).await, StatusCode::BAD_REQUEST);
    let (code, stderr) = mock.finish();
    assert_eq!(code, 65);
    let record = record(&stderr);
    assert_eq!(record["check"], json!("protocol"));
    assert!(record.get("index").is_none(), "{record}");
    assert_eq!(record["mismatch_type"], json!("unexpected_request"));
}

// ACM-FR-TKDQ: with a `bearer`, a request without it gets 401; an unknown
// connection gets 404, and a first POST that is not `initialize` gets 400.
#[tokio::test]
async fn transport_refusals_have_their_status() {
    let mut scenario = common::example_json("acp-http.json");
    scenario["bearer"] = json!("s3cret");
    let mock = Mock::start("acp-http", &scenario);
    let body = rpc(1, "initialize", json!({}));
    let bare = request(Method::POST, &mock.address, "/").body(json_body(&body)).unwrap();
    assert_eq!(send(&mock.address, bare).await.status(), StatusCode::UNAUTHORIZED);

    let (client, _) = open(&mock, Some("s3cret")).await;
    let stranger = Client {
        address: mock.address.clone(),
        connection: "connection-404".into(),
        cookie: client.cookie.clone(),
        bearer: Some("s3cret".into()),
    };
    assert_eq!(stranger.post(rpc(2, "session/new", json!({}))).await, StatusCode::NOT_FOUND);
    let not_first = rpc(2, "session/new", json!({}));
    let unbound = request(Method::POST, &mock.address, "/")
        .header("authorization", "Bearer s3cret")
        .body(json_body(&not_first))
        .unwrap();
    assert_eq!(send(&mock.address, unbound).await.status(), StatusCode::BAD_REQUEST);
    assert_eq!(client.delete().await, StatusCode::OK);
    assert_eq!(mock.finish(), (0, String::new()));
}

fn waiting_scenario() -> Value {
    json!({
        "version": 1,
        "prompts": [{ "steps": [{ "say": "working" }, { "expect": { "method": "session/cancel" } }] }],
    })
}

fn cancel(session: &str) -> Value {
    json!({ "jsonrpc": "2.0", "method": "session/cancel", "params": { "sessionId": session } })
}

// ACM-FR-PHBX, EAP-FR-CYPO: a `session/cancel` posted while a step waits ends
// the prompt with `cancelled` on the session stream.
#[tokio::test]
async fn a_cancel_over_http_ends_the_prompt() {
    let mock = Mock::start("acp-http", &waiting_scenario());
    let (client, _) = open(&mock, None).await;
    let session = new_session(&client).await;
    let prompt = rpc(3, "session/prompt", json!({ "sessionId": session, "prompt": [] }));
    assert_eq!(client.post(prompt).await, StatusCode::ACCEPTED);
    let mut events = client.stream(Some(&session)).await;
    let update = events.next().await.expect("update");
    assert_eq!(update["params"]["update"]["content"]["text"], json!("working"));
    assert_eq!(client.post(cancel(&session)).await, StatusCode::ACCEPTED);
    let done = events.next().await.expect("prompt answer");
    assert_eq!(done["id"], json!(3));
    assert_eq!(done["result"]["stopReason"], json!("cancelled"));
    assert_eq!(client.delete().await, StatusCode::OK);
    assert_eq!(mock.finish(), (0, String::new()));
}

// ACM-FR-UOIL: a DELETE while a step waits ends the connection, and the run
// ends with one failure record and 65.
#[tokio::test]
async fn a_delete_while_a_step_waits_is_a_failure() {
    let mock = Mock::start("acp-http", &waiting_scenario());
    let (client, _) = open(&mock, None).await;
    let session = new_session(&client).await;
    let prompt = rpc(3, "session/prompt", json!({ "sessionId": session, "prompt": [] }));
    assert_eq!(client.post(prompt).await, StatusCode::ACCEPTED);
    let mut events = client.stream(Some(&session)).await;
    events.next().await.expect("update");
    assert_eq!(client.delete().await, StatusCode::OK);
    let (code, stderr) = mock.finish();
    assert_eq!(code, 65);
    let record = record(&stderr);
    assert_eq!(record["index"], json!(1));
    assert_eq!(record["mismatch_type"], json!("client_closed"));
}

// ACM-FR-UOIL: after a failed step, the prompt gets a JSON-RPC error on its
// stream, every stream of the connection ends, and a later POST gets 410.
#[tokio::test]
async fn a_failed_step_answers_the_prompt_and_ends_the_streams() {
    let scenario = json!({
        "version": 1,
        "prompts": [{ "steps": [{ "expect": { "method": "session/prompt", "holds": "STEER" } }] }],
    });
    let mock = Mock::start("acp-http", &scenario);
    let (client, _) = open(&mock, None).await;
    let session = new_session(&client).await;
    let mut events = client.stream(Some(&session)).await;
    let prompt = rpc(3, "session/prompt", json!({ "sessionId": session, "prompt": [] }));
    assert_eq!(client.post(prompt).await, StatusCode::ACCEPTED);
    let refused = events.next().await.expect("error");
    assert_eq!(refused["id"], json!(3));
    assert_eq!(refused["error"]["code"], json!(-32600));
    assert!(events.next().await.is_none(), "the session stream ends");
    assert!(client.stream(None).await.next().await.is_none(), "a new stream ends at once");
    assert_eq!(client.post(rpc(4, "session/close", json!({}))).await, StatusCode::GONE);
    let (code, stderr) = mock.finish();
    assert_eq!(code, 65);
    assert_eq!(record(&stderr)["mismatch_type"], json!("unexpected_request"));
}
