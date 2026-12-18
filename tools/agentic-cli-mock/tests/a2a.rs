//! Executable-level tests of the `a2a` mode: each test starts the real
//! binary and drives it over loopback.

mod common;

use common::{body_json, json_body, record, request, send, Events, Mock};
use hyper::{Method, StatusCode};
use serde_json::{json, Value};

/// One JSON-RPC call to the mock, with `A2A-Version: 1.0`.
fn call(
    mock: &Mock,
    method: &str,
    params: Value,
) -> hyper::Request<http_body_util::Full<bytes::Bytes>> {
    let body = json!({ "jsonrpc": "2.0", "id": 7, "method": method, "params": params });
    request(Method::POST, &mock.address, "/")
        .header("content-type", "application/json")
        .header("a2a-version", "1.0")
        .body(json_body(&body))
        .expect("request")
}

fn user_message(text: &str, task: Option<&str>, context: Option<&str>) -> Value {
    let mut message = json!({
        "messageId": "user-1",
        "role": "ROLE_USER",
        "parts": [{ "text": text }, { "data": { "task": "document" } }],
    });
    if let Some(task) = task {
        message["taskId"] = json!(task);
    }
    if let Some(context) = context {
        message["contextId"] = json!(context);
    }
    json!({ "message": message })
}

/// Send `SendStreamingMessage` and read the whole stream.
async fn stream_turn(mock: &Mock, params: Value) -> Vec<Value> {
    let response = send(&mock.address, call(mock, "SendStreamingMessage", params)).await;
    assert_eq!(response.status(), StatusCode::OK);
    Events::new(response).rest().await
}

/// The kind of each stream result, with its state where it has one.
fn kinds(events: &[Value]) -> Vec<String> {
    events
        .iter()
        .map(|event| {
            assert_eq!(event["jsonrpc"], json!("2.0"));
            assert_eq!(event["id"], json!(7));
            let result = event["result"].as_object().expect("result");
            assert_eq!(result.len(), 1, "exactly one member: {event}");
            let (kind, body) = result.iter().next().unwrap();
            let state = body["status"]["state"].as_str().unwrap_or_default();
            format!("{kind} {state}").trim_end().to_string()
        })
        .collect()
}

// ACM-FR-YPFX: the Agent Card is served with `{base_url}` replaced by the
// mock's own address.
#[tokio::test]
async fn the_agent_card_names_the_mock_address() {
    let mock = Mock::start("a2a", &common::example_json("a2a-input-required.json"));
    let get = request(Method::GET, &mock.address, "/.well-known/agent-card.json")
        .body(common::empty())
        .expect("request");
    let card = body_json(send(&mock.address, get).await).await;
    assert_eq!(card["supportedInterfaces"][0]["url"], json!(format!("{}/", mock.url())));
    assert_eq!(card["supportedInterfaces"][0]["protocolBinding"], json!("JSONRPC"));
    assert_eq!(mock.finish(), (0, String::new()));
}

// ACM-FR-YPFX, ACM-FR-ISWY, ACM-FR-29: the shipped example streams its first
// turn up to TASK_STATE_INPUT_REQUIRED, and the answer continues the same task
// to TASK_STATE_COMPLETED. GetTask gives the settled task.
#[tokio::test]
async fn an_input_required_task_continues_with_the_answer() {
    let mock = Mock::start("a2a", &common::example_json("a2a-input-required.json"));
    let first = stream_turn(&mock, user_message("Build it.", None, Some("ctx-a"))).await;
    assert_eq!(
        kinds(&first),
        [
            "task TASK_STATE_SUBMITTED",
            "statusUpdate TASK_STATE_WORKING",
            "statusUpdate TASK_STATE_INPUT_REQUIRED"
        ]
    );
    let task_id = first[0]["result"]["task"]["id"].as_str().expect("task id").to_string();
    for event in &first[1..] {
        assert_eq!(event["result"]["statusUpdate"]["taskId"], json!(task_id));
        assert_eq!(event["result"]["statusUpdate"]["contextId"], json!("ctx-a"));
    }
    let question = &first[2]["result"]["statusUpdate"]["status"]["message"];
    assert_eq!(question["role"], json!("ROLE_AGENT"));
    assert_eq!(question["parts"][0]["text"], json!("Which database do I use?"));
    assert!(question["parts"][1]["data"]["questions"].is_array());

    let answer = user_message("Use PostgreSQL.", Some(&task_id), Some("ctx-a"));
    let second = stream_turn(&mock, answer).await;
    assert_eq!(
        kinds(&second),
        ["statusUpdate TASK_STATE_WORKING", "artifactUpdate", "statusUpdate TASK_STATE_COMPLETED"]
    );
    let artifact = &second[1]["result"]["artifactUpdate"];
    assert_eq!(artifact["taskId"], json!(task_id));
    assert_eq!(artifact["lastChunk"], json!(true));
    assert_eq!(artifact["artifact"]["parts"][0]["data"]["outcome"], json!("completed"));

    let task =
        body_json(send(&mock.address, call(&mock, "GetTask", json!({ "id": task_id }))).await)
            .await;
    assert_eq!(task["result"]["status"]["state"], json!("TASK_STATE_COMPLETED"));
    assert_eq!(task["result"]["artifacts"].as_array().map(Vec::len), Some(1));
    let cancel = call(&mock, "CancelTask", json!({ "id": task_id }));
    let refused = body_json(send(&mock.address, cancel).await).await;
    assert_eq!(refused["error"]["code"], json!(-32002));
    assert_eq!(mock.finish(), (0, String::new()));
}

// ACM-FR-ISWY, ACM-FR-UOIL: an answer that does not hold the awaited text
// gets a JSON-RPC error, and the run ends with one failure record and 65.
#[tokio::test]
async fn an_answer_without_the_awaited_text_is_a_mismatch() {
    let mock = Mock::start("a2a", &common::example_json("a2a-input-required.json"));
    let first = stream_turn(&mock, user_message("Build it.", None, None)).await;
    let task_id = first[0]["result"]["task"]["id"].as_str().unwrap().to_string();
    assert!(first[0]["result"]["task"]["contextId"].is_string());
    let wrong = call(&mock, "SendStreamingMessage", user_message("SQLite", Some(&task_id), None));
    let refused = body_json(send(&mock.address, wrong).await).await;
    assert_eq!(refused["error"]["code"], json!(-32600));
    let (code, stderr) = mock.finish();
    assert_eq!(code, 65);
    let record = record(&stderr);
    assert_eq!(record["check"], json!("protocol"));
    assert_eq!(record["index"], json!(1));
    assert_eq!(record["mismatch_type"], json!("unexpected_request"));
}

// ACM-FR-UOIL, ACM-FR-TKDQ: stdin that closes before the awaited answer
// arrived ends the server with one failure record and 65.
#[tokio::test]
async fn stdin_that_closes_before_the_answer_is_a_failure() {
    let mock = Mock::start("a2a", &common::example_json("a2a-input-required.json"));
    stream_turn(&mock, user_message("Build it.", None, None)).await;
    let (code, stderr) = mock.finish();
    assert_eq!(code, 65);
    assert_eq!(record(&stderr)["mismatch_type"], json!("client_closed"));
}

fn held_scenario() -> Value {
    json!({
        "version": 1,
        "turns": [{ "events": [
            { "task": { "state": "TASK_STATE_SUBMITTED" } },
            { "status": { "state": "TASK_STATE_WORKING" } },
            "hold",
        ] }],
    })
}

// ACM-FR-YPFX: CancelTask ends a held task with TASK_STATE_CANCELED, which the
// live stream gets before it ends.
#[tokio::test]
async fn cancel_task_ends_the_live_task() {
    let mock = Mock::start("a2a", &held_scenario());
    let response = send(
        &mock.address,
        call(&mock, "SendStreamingMessage", user_message("Build it.", None, None)),
    )
    .await;
    let mut events = Events::new(response);
    let task = events.next().await.expect("task event");
    let task_id = task["result"]["task"]["id"].as_str().unwrap().to_string();
    let working = events.next().await.expect("working event");
    assert_eq!(kinds(&[working]), ["statusUpdate TASK_STATE_WORKING"]);

    let cancel = call(&mock, "CancelTask", json!({ "id": task_id }));
    let cancelled = body_json(send(&mock.address, cancel).await).await;
    assert_eq!(cancelled["result"]["id"], json!(task_id));
    assert_eq!(cancelled["result"]["status"]["state"], json!("TASK_STATE_CANCELED"));
    assert_eq!(kinds(&events.rest().await), ["statusUpdate TASK_STATE_CANCELED"]);
    assert_eq!(mock.finish(), (0, String::new()));
}

// ACM-FR-UOIL: stdin that closes while a stream waits for CancelTask is a
// failure.
#[tokio::test]
async fn a_held_stream_at_the_end_is_a_failure() {
    let mock = Mock::start("a2a", &held_scenario());
    let response = send(
        &mock.address,
        call(&mock, "SendStreamingMessage", user_message("Build it.", None, None)),
    )
    .await;
    let mut events = Events::new(response);
    events.next().await.expect("task event");
    let (code, stderr) = mock.finish();
    assert_eq!(code, 65);
    let record = record(&stderr);
    assert_eq!(record["index"], json!(0));
    assert_eq!(record["mismatch_type"], json!("client_closed"));
}

// ACM-FR-YPFX: a stream that closes early can be resumed with
// SubscribeToTask, which gives the task as it is and then the rest of the
// turn.
#[tokio::test]
async fn subscribe_to_task_resumes_an_early_closed_stream() {
    let scenario = json!({
        "version": 1,
        "turns": [{ "events": [
            { "task": { "state": "TASK_STATE_SUBMITTED" } },
            { "status": { "state": "TASK_STATE_WORKING" } },
            "close",
            { "artifact": { "artifact_id": "a-1", "name": "result", "text": "part 1" } },
            { "artifact": { "artifact_id": "a-1", "text": "part 2", "append": true, "last_chunk": true } },
            { "status": { "state": "TASK_STATE_COMPLETED", "text": "done" } },
        ] }],
    });
    let mock = Mock::start("a2a", &scenario);
    let first = stream_turn(&mock, user_message("Build it.", None, None)).await;
    assert_eq!(kinds(&first), ["task TASK_STATE_SUBMITTED", "statusUpdate TASK_STATE_WORKING"]);
    let task_id = first[0]["result"]["task"]["id"].as_str().unwrap().to_string();

    let subscribe = call(&mock, "SubscribeToTask", json!({ "id": task_id }));
    let resumed = Events::new(send(&mock.address, subscribe).await).rest().await;
    assert_eq!(
        kinds(&resumed),
        [
            "task TASK_STATE_WORKING",
            "artifactUpdate",
            "artifactUpdate",
            "statusUpdate TASK_STATE_COMPLETED"
        ]
    );
    assert_eq!(resumed[2]["result"]["artifactUpdate"]["append"], json!(true));

    let task =
        body_json(send(&mock.address, call(&mock, "GetTask", json!({ "id": task_id }))).await)
            .await;
    assert_eq!(task["result"]["status"]["state"], json!("TASK_STATE_COMPLETED"));
    let parts = &task["result"]["artifacts"][0]["parts"];
    assert_eq!(parts, &json!([{ "text": "part 1" }, { "text": "part 2" }]));

    // A settled task gives its snapshot and nothing more.
    let again = call(&mock, "SubscribeToTask", json!({ "id": task_id }));
    let settled = Events::new(send(&mock.address, again).await).rest().await;
    assert_eq!(kinds(&settled), ["task TASK_STATE_COMPLETED"]);
    assert_eq!(mock.finish(), (0, String::new()));
}

// ACM-FR-YPFX: a request without `A2A-Version` gets -32009, an unknown method
// -32601, and an unknown task -32001.
#[tokio::test]
async fn protocol_errors_have_their_codes() {
    let mock = Mock::start("a2a", &held_scenario());
    let body = json!({ "jsonrpc": "2.0", "id": 3, "method": "GetTask", "params": { "id": "x" } });
    let unversioned = request(Method::POST, &mock.address, "/")
        .header("content-type", "application/json")
        .body(json_body(&body))
        .expect("request");
    let refused = body_json(send(&mock.address, unversioned).await).await;
    assert_eq!(refused["id"], json!(3));
    assert_eq!(refused["error"]["code"], json!(-32009));

    let unknown = body_json(send(&mock.address, call(&mock, "Translate", json!({}))).await).await;
    assert_eq!(unknown["error"]["code"], json!(-32601));
    for method in ["GetTask", "CancelTask", "SubscribeToTask"] {
        let missing = call(&mock, method, json!({ "id": "task-404" }));
        let answer = body_json(send(&mock.address, missing).await).await;
        assert_eq!(answer["error"]["code"], json!(-32001), "{method}");
    }
    let stray = call(&mock, "SendStreamingMessage", user_message("x", Some("task-404"), None));
    let answer = body_json(send(&mock.address, stray).await).await;
    assert_eq!(answer["error"]["code"], json!(-32001));
    // No turn was played, so nothing waits.
    assert_eq!(mock.finish(), (0, String::new()));
}

// ACM-FR-YPFX: with a `bearer`, a call without it gets HTTP 401; the Agent
// Card stays public.
#[tokio::test]
async fn a_call_without_the_bearer_is_refused() {
    let mut scenario = common::example_json("a2a-input-required.json");
    scenario["bearer"] = json!("s3cret");
    let mock = Mock::start("a2a", &scenario);
    let response = send(&mock.address, call(&mock, "GetTask", json!({ "id": "x" }))).await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    let mut wrong = call(&mock, "GetTask", json!({ "id": "x" }));
    wrong.headers_mut().insert("authorization", "Bearer other".parse().unwrap());
    assert_eq!(send(&mock.address, wrong).await.status(), StatusCode::UNAUTHORIZED);
    let mut right = call(&mock, "GetTask", json!({ "id": "x" }));
    right.headers_mut().insert("authorization", "Bearer s3cret".parse().unwrap());
    let answer = body_json(send(&mock.address, right).await).await;
    assert_eq!(answer["error"]["code"], json!(-32001));
    let card = request(Method::GET, &mock.address, "/.well-known/agent-card.json")
        .body(common::empty())
        .expect("request");
    assert_eq!(send(&mock.address, card).await.status(), StatusCode::OK);
    assert_eq!(mock.finish(), (0, String::new()));
}

// ACM-FR-YPFX, ACM-FR-ISWY: an interrupt on A2A: CancelTask ends the held
// task, and a new task in the same context that names the cancelled task in
// `referenceTaskIds` and holds the steering text plays the next turn.
#[tokio::test]
async fn a_steering_task_follows_a_cancelled_task_in_its_context() {
    let mut scenario = held_scenario();
    scenario["turns"].as_array_mut().unwrap().push(json!({
        "holds": "STEER",
        "events": [
            { "artifact": { "name": "result", "data": { "outcome": "completed" } } },
            { "status": { "state": "TASK_STATE_COMPLETED" } },
        ],
    }));
    let mock = Mock::start("a2a", &scenario);
    let response = send(
        &mock.address,
        call(&mock, "SendStreamingMessage", user_message("Build it.", None, None)),
    )
    .await;
    let mut events = Events::new(response);
    let task = events.next().await.expect("task event");
    let task_id = task["result"]["task"]["id"].as_str().unwrap().to_string();
    let context = task["result"]["task"]["contextId"].as_str().unwrap().to_string();
    events.next().await.expect("working event");
    let cancel = call(&mock, "CancelTask", json!({ "id": task_id }));
    let cancelled = body_json(send(&mock.address, cancel).await).await;
    assert_eq!(cancelled["result"]["status"]["state"], json!("TASK_STATE_CANCELED"));
    assert_eq!(kinds(&events.rest().await), ["statusUpdate TASK_STATE_CANCELED"]);

    let mut steering = user_message("STEER: cover the empty case", None, Some(&context));
    steering["message"]["referenceTaskIds"] = json!([task_id]);
    let second = stream_turn(&mock, steering).await;
    assert_eq!(kinds(&second), ["artifactUpdate", "statusUpdate TASK_STATE_COMPLETED"]);
    let update = &second[1]["result"]["statusUpdate"];
    assert_eq!(update["taskId"], json!("task-2"));
    assert_eq!(update["contextId"], json!(context));
    assert_eq!(mock.finish(), (0, String::new()));
}

// ACM-FR-YPFX: a message that names a task in a terminal state gets
// UnsupportedOperationError (-32004) and takes no turn.
#[tokio::test]
async fn a_message_for_a_terminal_task_is_unsupported() {
    let mut scenario = held_scenario();
    scenario["turns"].as_array_mut().unwrap().push(json!({
        "holds": "next",
        "events": [{ "status": { "state": "TASK_STATE_COMPLETED" } }],
    }));
    let mock = Mock::start("a2a", &scenario);
    let response = send(
        &mock.address,
        call(&mock, "SendStreamingMessage", user_message("Build it.", None, None)),
    )
    .await;
    let mut events = Events::new(response);
    let task = events.next().await.expect("task event");
    let task_id = task["result"]["task"]["id"].as_str().unwrap().to_string();
    let cancel = call(&mock, "CancelTask", json!({ "id": task_id }));
    body_json(send(&mock.address, cancel).await).await;
    events.rest().await;

    let late = call(&mock, "SendStreamingMessage", user_message("next", Some(&task_id), None));
    let answer = body_json(send(&mock.address, late).await).await;
    assert_eq!(answer["error"]["code"], json!(-32004));
    // The refused message took no turn, so the next one still plays it.
    let next = stream_turn(&mock, user_message("next", None, None)).await;
    assert_eq!(kinds(&next), ["statusUpdate TASK_STATE_COMPLETED"]);
    assert_eq!(mock.finish(), (0, String::new()));
}
