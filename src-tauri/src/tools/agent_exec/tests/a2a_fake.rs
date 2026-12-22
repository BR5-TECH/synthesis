//! The in-process doubles of an A2A turn: a scripted A2A server on
//! 127.0.0.1 that speaks the JSON-RPC binding with streaming, and a working
//! copy whose exchange remote is a bare repository on disk.

use std::convert::Infallible;
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;

use futures_util::StreamExt;
use http_body_util::combinators::BoxBody;
use http_body_util::{BodyExt, Full, StreamBody};
use hyper::body::{Bytes, Frame};
use serde_json::{json, Value};

use super::*;
use crate::agent_protocols::{
    A2aCardSummary, CardInterface, CardSkill, Protocol, ProtocolBackendRecord, StageBinding,
    Stages, StoredAuth, Transport,
};
use crate::git_exchange::test_support::{BareRemote, Fixture};
use crate::tools::agent_exec::acp_turn::ProtocolCollaborators;
use crate::tools::agent_exec::exchange_turn::ExchangeScope;

pub(super) const BACKEND_ID: &str = "pab-1";
pub(super) const BEARER: &str = "a2a-bearer-FAKE-TEST-SECRET-0123456789";
pub(super) const TENANT: &str = "acme";
pub(super) const RUN_ID: &str = "run-a2a";
pub(super) const BRANCH: &str = "synthesis-work/exchange/run-a2a";
pub(super) const ENVELOPE: &str =
    r#"{"protocol_version":1,"outcome":"success","summary":"done","result":{}}"#;

// ---------------------------------------------------------------------------
// The scripted server
// ---------------------------------------------------------------------------

/// One event of a streamed answer.
#[derive(Clone, Debug)]
pub(super) enum Event {
    /// A `StreamResponse` as the `result` of a JSON-RPC response.
    Result(Value),
    /// A JSON-RPC error.
    Error(i64),
    /// Data that is not a JSON-RPC response.
    Raw(&'static str),
}

/// How the server answers one call.
#[derive(Clone, Debug)]
pub(super) enum Reply {
    /// A JSON-RPC response with this `result`.
    Json(Value),
    /// A JSON-RPC error response.
    Error(i64),
    /// An event stream that ends after these events.
    Events(Vec<Event>),
    /// An event stream that sends these events and stays open.
    Hold(Vec<Event>),
    /// An HTTP status and no body.
    Status(u16),
    /// An HTTP status with this text as its body.
    StatusText(u16, String),
    /// A JSON-RPC error response with this message.
    ErrorText(i64, String),
}

/// One call the server saw.
#[derive(Clone, Debug)]
pub(super) struct Call {
    pub method: String,
    pub params: Value,
    pub authorization: Option<String>,
    pub version: Option<String>,
    pub content_type: Option<String>,
}

pub(super) type A2aScript = Box<dyn Fn(&Call, usize) -> Reply + Send + Sync>;

/// A running server: its URL and every call it saw.
pub(super) struct A2aServer {
    pub url: String,
    pub calls: Arc<StdMutex<Vec<Call>>>,
}

impl A2aServer {
    pub(super) fn methods(&self) -> Vec<String> {
        self.calls.lock().unwrap().iter().map(|c| c.method.clone()).collect()
    }

    pub(super) fn call(&self, index: usize) -> Call {
        self.calls.lock().unwrap()[index].clone()
    }
}

type Body = BoxBody<Bytes, Infallible>;

fn event_text(id: &Value, event: &Event) -> String {
    let data = match event {
        Event::Result(result) => {
            json!({ "jsonrpc": "2.0", "id": id, "result": result }).to_string()
        }
        Event::Error(code) => json!({
            "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": "refused" },
        })
        .to_string(),
        Event::Raw(text) => text.to_string(),
    };
    format!("data: {data}\n\n")
}

fn respond(id: &Value, reply: Reply) -> hyper::Response<Body> {
    let full = |status: u16, content_type: &str, text: String| {
        hyper::Response::builder()
            .status(status)
            .header("content-type", content_type)
            .body(Full::new(Bytes::from(text)).boxed())
            .unwrap()
    };
    match reply {
        Reply::Json(result) => full(
            200,
            "application/json",
            json!({ "jsonrpc": "2.0", "id": id, "result": result }).to_string(),
        ),
        Reply::Error(code) => full(
            200,
            "application/json",
            json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": "refused" } })
                .to_string(),
        ),
        Reply::Events(events) => {
            let text: String = events.iter().map(|e| event_text(id, e)).collect();
            full(200, "text/event-stream", text)
        }
        Reply::Hold(events) => {
            let frames: Vec<Result<Frame<Bytes>, Infallible>> =
                events.iter().map(|e| Ok(Frame::data(Bytes::from(event_text(id, e))))).collect();
            let stream = futures_util::stream::iter(frames).chain(futures_util::stream::pending());
            hyper::Response::builder()
                .status(200)
                .header("content-type", "text/event-stream")
                .body(BodyExt::boxed(StreamBody::new(stream)))
                .unwrap()
        }
        Reply::Status(status) => full(status, "text/plain", String::new()),
        Reply::StatusText(status, text) => full(status, "text/plain", text),
        Reply::ErrorText(code, message) => full(
            200,
            "application/json",
            json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
                .to_string(),
        ),
    }
}

/// Start a server on 127.0.0.1 that answers each call with `script(call,
/// index)`, where `index` counts the calls before this one.
pub(super) fn a2a_server(script: A2aScript) -> A2aServer {
    let calls: Arc<StdMutex<Vec<Call>>> = Arc::default();
    let state = Arc::clone(&calls);
    let script = Arc::new(script);
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
        runtime.block_on(async move {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            sender.send(listener.local_addr().unwrap().port()).unwrap();
            loop {
                let Ok((stream, _)) = listener.accept().await else { return };
                let (state, script) = (Arc::clone(&state), Arc::clone(&script));
                tokio::spawn(async move {
                    let handler = hyper::service::service_fn(
                        move |request: hyper::Request<hyper::body::Incoming>| {
                            let (state, script) = (Arc::clone(&state), Arc::clone(&script));
                            async move {
                                let header = |name: &str| {
                                    request
                                        .headers()
                                        .get(name)
                                        .and_then(|v| v.to_str().ok())
                                        .map(str::to_string)
                                };
                                let authorization = header("authorization");
                                let version = header("a2a-version");
                                let content_type = header("content-type");
                                let bytes = request
                                    .into_body()
                                    .collect()
                                    .await
                                    .map(|b| b.to_bytes())
                                    .unwrap_or_default();
                                let body: Value =
                                    serde_json::from_slice(&bytes).unwrap_or_default();
                                let call = Call {
                                    method: body["method"].as_str().unwrap_or_default().into(),
                                    params: body["params"].clone(),
                                    authorization,
                                    version,
                                    content_type,
                                };
                                let index = {
                                    let mut seen = state.lock().unwrap();
                                    seen.push(call.clone());
                                    seen.len() - 1
                                };
                                let reply = script(&call, index);
                                Ok::<_, Infallible>(respond(&body["id"], reply))
                            }
                        },
                    );
                    let io = hyper_util::rt::TokioIo::new(stream);
                    let _ = hyper::server::conn::http1::Builder::new()
                        .serve_connection(io, handler)
                        .await;
                });
            }
        });
    });
    let port = receiver.recv().unwrap();
    A2aServer { url: format!("http://127.0.0.1:{port}/a2a"), calls }
}

// ---------------------------------------------------------------------------
// Stream responses
// ---------------------------------------------------------------------------

pub(super) fn task_event(task: &str, context: &str, state: &str) -> Event {
    Event::Result(json!({
        "task": { "id": task, "contextId": context, "status": { "state": state } },
    }))
}

pub(super) fn status_event(
    task: &str,
    context: &str,
    state: &str,
    message: Option<Value>,
) -> Event {
    let mut status = json!({ "state": state });
    if let Some(message) = message {
        status["message"] = message;
    }
    Event::Result(json!({
        "statusUpdate": { "taskId": task, "contextId": context, "status": status },
    }))
}

pub(super) fn agent_message(parts: Value) -> Value {
    json!({ "messageId": "m-agent", "role": "ROLE_AGENT", "parts": parts })
}

/// An artifact whose data part is the success envelope.
pub(super) fn envelope_artifact(task: &str, context: &str) -> Event {
    let envelope: Value = serde_json::from_str(ENVELOPE).unwrap();
    Event::Result(json!({
        "artifactUpdate": {
            "taskId": task,
            "contextId": context,
            "artifact": { "artifactId": "a1", "name": "answer", "parts": [{ "data": envelope }] },
        },
    }))
}

/// The task document a `SendStreamingMessage` call carried.
pub(super) fn document_of(call: &Call) -> Value {
    call.params["message"]["parts"][1]["data"].clone()
}

// ---------------------------------------------------------------------------
// The harness
// ---------------------------------------------------------------------------

/// A verified A2A backend whose card names `url`, with a bearer secret, that
/// serves the `work` and `review` stages.
pub(super) fn a2a_backend(url: &str) -> ProtocolBackendRecord {
    let binding = Some(StageBinding { skill_id: Some("code".into()) });
    ProtocolBackendRecord {
        id: BACKEND_ID.into(),
        name: "Remote coder".into(),
        protocol: Protocol::A2a,
        transport: Transport::A2aJsonrpc,
        url: Some(url.to_string()),
        verified_at: Some("2026-12-18T10:00:00Z".into()),
        auth: StoredAuth::of_kind(crate::agent_protocols::AUTH_BEARER),
        stages: Stages { work: binding.clone(), review: binding },
        card: Some(A2aCardSummary {
            streaming: true,
            interface: CardInterface {
                url: url.to_string(),
                protocol_version: "1.0".into(),
                tenant: Some(TENANT.into()),
            },
            skills: vec![CardSkill { id: "code".into(), ..CardSkill::default() }],
            ..A2aCardSummary::default()
        }),
        ..ProtocolBackendRecord::default()
    }
}

/// A harness whose `work` and `review` stages run on the A2A backend of
/// `server`, with file access to the working copy of `f`.
pub(super) fn a2a_harness(server: &A2aServer, f: &Fixture) -> Harness {
    let mut harness = harness_for("claude_code");
    harness.ai = harness.ai.with_protocol_secrets(Arc::new(keys()));
    harness.store.save_protocol_registry(vec![a2a_backend(&server.url)]).expect("registry");
    for stage in ["work", "review"] {
        harness
            .store
            .save_agentic_stage_override(PROJECT_KEY, stage, Some("protocol:pab-1"))
            .expect("override");
    }
    harness.fs = crate::fs::FsAccess::builder()
        .allow_root(&f.work)
        .allow_root(harness.sessions.path())
        .build()
        .expect("fs");
    harness
}

fn keys() -> Arc<FakeKeys> {
    let keys = Arc::new(FakeKeys::default());
    keys.0.lock().unwrap().insert(BACKEND_ID.to_string(), BEARER.to_string());
    keys
}

/// The collaborators of a test: the bearer secret, short resubscription
/// delays, and generous limits.
pub(super) fn a2a_collaborators() -> ProtocolCollaborators {
    ProtocolCollaborators {
        secrets: Arc::new(keys()),
        a2a_request_limit: Duration::from_secs(30),
        a2a_resubscribe_delays: vec![Duration::from_millis(1); 3],
        a2a_cancel_grace: Duration::from_secs(10),
        ..ProtocolCollaborators::default()
    }
}

/// The exchange scope of the run: the bare repository of `f`.
pub(super) fn a2a_scope(f: &Fixture) -> ExchangeScope {
    ExchangeScope {
        run_id: RUN_ID.into(),
        remote: Arc::new(BareRemote {
            path: f.remote.path.clone(),
            token: None,
            calls: StdMutex::new(0),
        }),
        ignored: Arc::new(|_: &str| false),
    }
}

/// What one A2A turn gave.
pub(super) struct A2aRun {
    pub result: Result<AgentExecution, AgentExecutionError>,
    pub activity: Arc<CollectedActivity>,
}

/// Run one turn against the harness, on a runtime with the real clock: the
/// server answers over real sockets.
pub(super) fn run_a2a(
    harness: &Harness,
    f: &Fixture,
    task: AgentTaskRequest,
    adjust: impl FnOnce(&mut AgentExecutionRequest),
) -> A2aRun {
    let activity = Arc::new(CollectedActivity::default());
    let mut request = AgentExecutionRequest {
        stage_overrides: None,
        steering: None,
        permissions: None,
        author_desk: None,
        pull_request_desk: None,
        exchange: Some(a2a_scope(f)),
        sandbox_scope: None,
        turn_kind: TurnKind::Work,
        execution_directory: f.work.clone(),
        task,
        cancellation: CancellationToken::new(),
        activity: Some(activity.clone()),
        durable_output: None,
        supplementary_mount: None,
        milestone_seed: None,
        addressable_ids: Vec::new(),
    };
    adjust(&mut request);
    let executor = AgentCliExecutor::new(RecordingRuntime::replying(""))
        .with_session_state_root(harness.sessions_root())
        .with_protocol(a2a_collaborators());
    let result = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime")
        .block_on(executor.execute_agent_cli(&Silent, &harness.context(), request));
    A2aRun { result, activity }
}
