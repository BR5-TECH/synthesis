//! One turn of a remote agent through A2A 1.0 (`EAA-execute-a2a-agent.md`),
//! against a scripted server on 127.0.0.1 and an exchange remote on disk.

use std::sync::Arc;

use serde_json::{json, Value};

use super::a2a_fake::*;
use super::support::*;
use super::*;
use crate::git_exchange::test_support::{self as git, Fixture};
use crate::implementation_agents::connected::ConnectedTurnError;
use crate::implementation_agents::TurnReport;
use crate::logging::{LogFilter, BUFFER};
use crate::tools::agent_exec::protocol::{AgentOutcome, SessionRef};

const INSTRUCTION: &str = "Build the PRIVATE-INSTRUCTION-TEXT feature.";

fn work_task() -> AgentTaskRequest {
    task(INSTRUCTION)
}

/// A completed task: the agent pushes `edits`, then the stream sends the
/// task, a status message, the envelope, and the completion.
fn completing(f: &Fixture, edits: &'static [(&'static str, Option<&'static str>)]) -> A2aScript {
    let (remote, scratch) = (f.remote.path.clone(), f.agent.clone());
    Box::new(move |call, _| match call.method.as_str() {
        "SendStreamingMessage" => {
            git::push_to_branch(&remote, &scratch, BRANCH, edits);
            Reply::Events(vec![
                task_event("task-1", "ctx-1", "TASK_STATE_SUBMITTED"),
                status_event(
                    "task-1",
                    "ctx-1",
                    "TASK_STATE_WORKING",
                    Some(agent_message(json!([{ "text": "Reading the code" }]))),
                ),
                envelope_artifact("task-1", "ctx-1"),
                status_event("task-1", "ctx-1", "TASK_STATE_COMPLETED", None),
            ])
        }
        _ => Reply::Error(-32601),
    })
}

fn kinds(run: &A2aRun) -> Vec<(&'static str, String)> {
    run.activity.events().into_iter().map(|e| (e.kind, e.summary)).collect()
}

fn log_text() -> String {
    let records = BUFFER.query(&LogFilter::default(), None, 1000).unwrap().records;
    serde_json::to_string(&records).unwrap()
}

fn records_with(message: &str) -> Vec<crate::logging::LogRecord> {
    let records = BUFFER.query(&LogFilter::default(), None, 1000).unwrap().records;
    records.into_iter().filter(|r| r.message == message).collect()
}

// EAA-FR-QMBE, EAA-FR-NPGZ, EAA-FR-CKRV, EAA-FR-TXOD, EAA-FR-OCTN, EAA-FR-FYWE,
// EAA-FR-DHKT, GBX-FR-YTPA: a fresh turn sends one user message with the
// instruction and the task document, with the bearer secret, the version
// header and the tenant. The completed task's envelope is the answer, and the
// agent's pushed work is written to the working copy.
#[test]
fn a_fresh_turn_completes_and_applies_the_exchange_branch() {
    let f = git::fixture();
    let server = a2a_server(completing(&f, &[("src/remote.rs", Some("fn r() {}\n"))]));
    let harness = a2a_harness(&server, &f);
    let head = git::head_of(&f.work);
    let run = run_a2a(&harness, &f, work_task(), |_| {});
    let summaries = kinds(&run);

    let execution = run.result.expect("the turn completes");
    assert_eq!(execution.process_outcome, ProcessOutcome::Completed);
    let response = execution.response.expect("an envelope");
    assert_eq!(response.outcome, AgentOutcome::Success);
    let session = execution.session.expect("a session");
    assert_eq!(session.session_id.as_deref(), Some("ctx-1"));
    assert_eq!(session.continuation_token.as_deref(), Some("task-1"));
    assert_eq!(session.vendor.as_deref(), Some("a2a:pab-1"));

    assert_eq!(server.methods(), ["SendStreamingMessage"]);
    let call = server.call(0);
    assert_eq!(call.authorization.as_deref(), Some(format!("Bearer {BEARER}").as_str()));
    assert_eq!(call.version.as_deref(), Some("1.0"));
    assert_eq!(call.content_type.as_deref(), Some("application/json"));
    assert_eq!(call.params["tenant"], TENANT);
    let message = &call.params["message"];
    assert_eq!(message["role"], "ROLE_USER");
    assert!(message["messageId"].as_str().is_some_and(|id| !id.is_empty()));
    assert!(message.get("taskId").is_none() && message.get("contextId").is_none());
    let text = message["parts"][0]["text"].as_str().unwrap();
    assert!(text.starts_with(INSTRUCTION));
    assert!(text.contains("rewrite the history"), "the exchange contract");
    assert_eq!(document_of(&call)["input"]["exchange"]["branch"], BRANCH);
    assert_eq!(message["metadata"]["synthesis.turn_kind"], "work");
    assert_eq!(message["metadata"]["synthesis.skill_id"], "code");

    assert_eq!(git::head_of(&f.work), head, "HEAD does not move");
    assert_eq!(git::read(&f.work, "src/remote.rs").as_deref(), Some("fn r() {}\n"));
    let exchange: Vec<&String> =
        summaries.iter().filter(|(k, _)| *k == "exchange").map(|(_, s)| s).collect();
    assert_eq!(exchange.len(), 3, "{summaries:?}");
    assert_eq!(exchange[2], &format!("Applied 1 file from {BRANCH}"));
}

// EAA-FR-HUVA, EAA-FR-RFKO, EAA-FR-GVTB: each event is one activity of the
// agent channel; an event that does not parse is `unrecognized` and the
// stream goes on. Every record names the task and its state, and no record
// holds the bearer secret, the URL, or the task.
#[test]
fn each_event_is_one_activity_and_the_records_hold_no_secret() {
    let f = git::fixture();
    let server = a2a_server(Box::new(|call, _| match call.method.as_str() {
        "SendStreamingMessage" => Reply::Events(vec![
            task_event("task-1", "ctx-1", "TASK_STATE_WORKING"),
            Event::Raw("this is not json"),
            envelope_artifact("task-1", "ctx-1"),
            status_event("task-1", "ctx-1", "TASK_STATE_COMPLETED", None),
        ]),
        _ => Reply::Error(-32601),
    }));
    let harness = a2a_harness(&server, &f);
    let run = run_a2a(&harness, &f, work_task(), |_| {});

    let events = run.activity.events();
    assert_eq!(run.result.unwrap().process_outcome, ProcessOutcome::Completed);
    let agent: Vec<&str> =
        events.iter().filter(|e| e.channel == "stdout").map(|e| e.kind).collect();
    assert_eq!(agent.len(), 4, "{agent:?}");
    assert_eq!(agent[1], "unrecognized");
    for event in &events {
        assert!(!event.payload.contains(BEARER));
        assert!(!event.payload.contains("PRIVATE-INSTRUCTION-TEXT"), "{}", event.payload);
        assert!(!event.summary.contains("127.0.0.1"), "{}", event.summary);
    }

    let text = log_text();
    assert!(!text.contains(BEARER), "no secret in a record");
    assert!(!text.contains("PRIVATE-INSTRUCTION-TEXT"), "no task in a record");
    assert!(!text.contains(&server.url), "no URL in a record");
    let ended = records_with("a2a turn ended");
    assert_eq!(ended.len(), 1);
    assert_eq!(ended[0].fields.get("task_id").and_then(Value::as_str), Some("task-1"));
    assert_eq!(ended[0].fields.get("state").and_then(Value::as_str), Some("TASK_STATE_COMPLETED"));
    assert_eq!(ended[0].fields.get("backend_id").and_then(Value::as_str), Some(BACKEND_ID));
}

fn escalation_data() -> Value {
    json!({
        "reason": "The schema is unclear.",
        "questions": [{
            "question": "Which database?",
            "options": [
                { "answer": "postgres", "summary": "Postgres", "description": "Relational" },
            ],
        }],
    })
}

// ESU-FR-GGKI, EAA-FR-IXQA, EAA-FR-XNRD: a task in `TASK_STATE_INPUT_REQUIRED`, which
// ends the stream, raises the
// envelope form of an escalation, read from the data part of the status
// message, and the session names the waiting task.
#[test]
fn an_input_required_task_raises_an_escalation() {
    let f = git::fixture();
    let server = a2a_server(Box::new(|call, _| match call.method.as_str() {
        "SendStreamingMessage" => Reply::Events(vec![
            task_event("task-1", "ctx-1", "TASK_STATE_WORKING"),
            status_event(
                "task-1",
                "ctx-1",
                "TASK_STATE_INPUT_REQUIRED",
                Some(agent_message(json!([
                    { "text": "I need an answer." },
                    { "data": escalation_data() },
                ]))),
            ),
        ]),
        _ => Reply::Error(-32601),
    }));
    let harness = a2a_harness(&server, &f);
    let run = run_a2a(&harness, &f, work_task(), |_| {});

    let execution = run.result.expect("the turn completes");
    assert_eq!(execution.process_outcome, ProcessOutcome::Completed);
    let response = execution.response.expect("an envelope");
    assert_eq!(response.outcome, AgentOutcome::EscalationRequired);
    let escalation = response.escalation.expect("an escalation");
    assert_eq!(escalation.reason, "The schema is unclear.");
    assert_eq!(escalation.questions.len(), 1);
    assert_eq!(escalation.questions[0].options[0].answer, "postgres");
    let session = execution.session.expect("a session");
    assert_eq!(session.continuation_token.as_deref(), Some("task-1"));
}

// ESU-FR-GGKI, EAA-FR-IXQA: a status message with text alone is the reason and
// the one question, with no fixed responses.
#[test]
fn an_input_required_text_is_the_reason_and_the_question() {
    let f = git::fixture();
    let server = a2a_server(Box::new(|call, _| match call.method.as_str() {
        "SendStreamingMessage" => Reply::Events(vec![status_event(
            "task-1",
            "ctx-1",
            "TASK_STATE_INPUT_REQUIRED",
            Some(agent_message(json!([{ "text": "Which port?" }]))),
        )]),
        _ => Reply::Error(-32601),
    }));
    let harness = a2a_harness(&server, &f);
    let run = run_a2a(&harness, &f, work_task(), |_| {});

    let escalation = run.result.unwrap().response.unwrap().escalation.unwrap();
    assert_eq!(escalation.reason, "Which port?");
    assert_eq!(escalation.questions.len(), 1);
    assert_eq!(escalation.questions[0].question, "Which port?");
    assert!(escalation.questions[0].options.is_empty());
}

fn resumed_task() -> AgentTaskRequest {
    let mut task = work_task();
    task.resume = Some(SessionRef {
        session_id: Some("ctx-1".into()),
        continuation_token: Some("task-1".into()),
        vendor: Some("a2a:pab-1".into()),
    });
    let mut input = serde_json::Map::new();
    input.insert(
        "escalation_answers".into(),
        json!([{ "position": 1, "answer": "postgres", "summary": "Postgres" }]),
    );
    task.input = Some(input);
    task
}

// ESU-FR-RYRO, EAA-FR-SAVM: the answers to an escalation go to the same task:
// `GetTask` finds it waiting, and the message names its `taskId` and
// `contextId`, with the answers in the text and the document in the data.
#[test]
fn the_answers_continue_the_same_task() {
    let f = git::fixture();
    let (remote, scratch) = (f.remote.path.clone(), f.agent.clone());
    let server = a2a_server(Box::new(move |call, _| match call.method.as_str() {
        "GetTask" => Reply::Json(json!({
            "id": "task-1", "contextId": "ctx-1",
            "status": { "state": "TASK_STATE_INPUT_REQUIRED" },
        })),
        "SendStreamingMessage" => {
            git::push_to_branch(&remote, &scratch, BRANCH, &[("db.txt", Some("postgres\n"))]);
            Reply::Events(vec![
                status_event("task-1", "ctx-1", "TASK_STATE_WORKING", None),
                envelope_artifact("task-1", "ctx-1"),
                status_event("task-1", "ctx-1", "TASK_STATE_COMPLETED", None),
            ])
        }
        _ => Reply::Error(-32601),
    }));
    let harness = a2a_harness(&server, &f);
    let run = run_a2a(&harness, &f, resumed_task(), |_| {});

    let execution = run.result.expect("the turn completes");
    assert_eq!(execution.response.unwrap().outcome, AgentOutcome::Success);
    assert_eq!(server.methods(), ["GetTask", "SendStreamingMessage"]);
    assert_eq!(server.call(0).params["id"], "task-1");
    assert_eq!(server.call(0).params["tenant"], TENANT);
    let send = server.call(1);
    let message = &send.params["message"];
    assert_eq!(message["taskId"], "task-1");
    assert_eq!(message["contextId"], "ctx-1");
    assert!(message.get("referenceTaskIds").is_none());
    let text = message["parts"][0]["text"].as_str().unwrap();
    assert!(text.starts_with("The author answered your questions:\n1. postgres"), "{text}");
    assert_eq!(document_of(&send)["input"]["exchange"]["branch"], BRANCH);
    assert_eq!(git::read(&f.work, "db.txt").as_deref(), Some("postgres\n"));
}

// EAA-FR-WZKG: a task the server no longer knows is continued as a new task
// in the same context that names the earlier one.
#[test]
fn a_task_that_is_gone_continues_as_a_new_task_in_the_context() {
    let f = git::fixture();
    let server = a2a_server(Box::new(|call, _| match call.method.as_str() {
        "GetTask" => Reply::Error(-32001),
        "SendStreamingMessage" => Reply::Events(vec![
            task_event("task-2", "ctx-1", "TASK_STATE_WORKING"),
            envelope_artifact("task-2", "ctx-1"),
            status_event("task-2", "ctx-1", "TASK_STATE_COMPLETED", None),
        ]),
        _ => Reply::Error(-32601),
    }));
    let harness = a2a_harness(&server, &f);
    let run = run_a2a(&harness, &f, resumed_task(), |_| {});

    let execution = run.result.expect("the turn completes");
    assert_eq!(execution.session.unwrap().continuation_token.as_deref(), Some("task-2"));
    let message = server.call(1).params["message"].clone();
    assert_eq!(message["contextId"], "ctx-1");
    assert!(message.get("taskId").is_none());
    assert_eq!(message["referenceTaskIds"], json!(["task-1"]));
}

// EAA-FR-WZKG, EAC-FR-WLOC: a server that refuses the context gives
// `resume_unavailable`; a session of another vendor is not sent at all.
#[test]
fn a_refused_or_foreign_context_is_resume_unavailable() {
    let f = git::fixture();
    let server = a2a_server(Box::new(|call, _| match call.method.as_str() {
        "GetTask" => Reply::Error(-32001),
        _ => Reply::Error(-32603),
    }));
    let harness = a2a_harness(&server, &f);
    let run = run_a2a(&harness, &f, resumed_task(), |_| {});
    assert!(run.result.unwrap().resume_unavailable);
    assert_eq!(server.methods(), ["GetTask", "SendStreamingMessage"]);

    let mut foreign = resumed_task();
    foreign.resume.as_mut().unwrap().vendor = Some("claude_code".into());
    let run = run_a2a(&harness, &f, foreign, |_| {});
    assert!(run.result.unwrap().resume_unavailable);
    assert_eq!(server.methods().len(), 2, "nothing more was sent");
}

// EAA-FR-ZGLC: a stream that closes before the task settles is reopened with
// `SubscribeToTask`, and the turn reads the rest of the task there.
#[test]
fn a_closed_stream_is_reopened_with_subscribe_to_task() {
    let f = git::fixture();
    let server = a2a_server(Box::new(|call, _| match call.method.as_str() {
        "SendStreamingMessage" => {
            Reply::Events(vec![task_event("task-1", "ctx-1", "TASK_STATE_WORKING")])
        }
        "SubscribeToTask" => Reply::Events(vec![
            envelope_artifact("task-1", "ctx-1"),
            status_event("task-1", "ctx-1", "TASK_STATE_COMPLETED", None),
        ]),
        _ => Reply::Error(-32601),
    }));
    let harness = a2a_harness(&server, &f);
    let run = run_a2a(&harness, &f, work_task(), |_| {});

    assert_eq!(run.result.unwrap().response.unwrap().outcome, AgentOutcome::Success);
    assert_eq!(server.methods(), ["SendStreamingMessage", "SubscribeToTask"]);
    assert_eq!(server.call(1).params["id"], "task-1");
}

// EAA-FR-ZGLC: after three refused resubscriptions and one `GetTask` that
// does not settle the task, the turn is a retryable `stream_lost` failure.
#[test]
fn a_stream_that_cannot_be_reopened_is_lost() {
    let f = git::fixture();
    let server = a2a_server(Box::new(|call, _| match call.method.as_str() {
        "SendStreamingMessage" => {
            Reply::Events(vec![task_event("task-1", "ctx-1", "TASK_STATE_WORKING")])
        }
        "SubscribeToTask" => Reply::Status(503),
        "GetTask" => Reply::Json(json!({
            "id": "task-1", "contextId": "ctx-1", "status": { "state": "TASK_STATE_WORKING" },
        })),
        _ => Reply::Error(-32601),
    }));
    let harness = a2a_harness(&server, &f);
    let run = run_a2a(&harness, &f, work_task(), |_| {});

    let execution = run.result.unwrap();
    let failure = execution.response.unwrap().failure.expect("a failure");
    assert_eq!(failure.code, "stream_lost");
    assert!(failure.retryable);
    assert_eq!(
        server.methods(),
        [
            "SendStreamingMessage",
            "SubscribeToTask",
            "SubscribeToTask",
            "SubscribeToTask",
            "GetTask"
        ]
    );
}

/// An activity sink that cancels the turn when the first agent event comes.
struct CancelOnAgent {
    inner: Arc<CollectedActivity>,
    token: CancellationToken,
}

impl AgentActivitySink for CancelOnAgent {
    fn activity(&self, event: AgentActivityEvent) {
        if event.channel == "stdout" {
            self.token.cancel();
        }
        self.inner.activity(event);
    }
}

fn cancelled_run(cancel_reply: Reply) -> (A2aServer, A2aRun) {
    let f = git::fixture();
    let server = a2a_server(Box::new(move |call, _| match call.method.as_str() {
        "SendStreamingMessage" => {
            Reply::Hold(vec![task_event("task-1", "ctx-1", "TASK_STATE_WORKING")])
        }
        "CancelTask" => cancel_reply.clone(),
        _ => Reply::Error(-32601),
    }));
    let harness = a2a_harness(&server, &f);
    let token = CancellationToken::new();
    let collected = Arc::new(CollectedActivity::default());
    let sink = Arc::new(CancelOnAgent { inner: collected.clone(), token: token.clone() });
    let mut run = run_a2a(&harness, &f, work_task(), |request| {
        request.cancellation = token;
        request.observers.activity = Some(sink);
    });
    run.activity = collected;
    (server, run)
}

// EAA-FR-UJOB, EAA-FR-PCVY: a stopped turn sends `CancelTask` for the live
// task, and its result is `cancelled`.
#[test]
fn a_stopped_turn_cancels_the_task() {
    let (server, run) = cancelled_run(Reply::Json(json!({
        "id": "task-1", "contextId": "ctx-1", "status": { "state": "TASK_STATE_CANCELED" },
    })));
    assert_eq!(run.result.unwrap().process_outcome, ProcessOutcome::Cancelled);
    assert_eq!(server.methods(), ["SendStreamingMessage", "CancelTask"]);
    assert_eq!(server.call(1).params["id"], "task-1");
    let asked = records_with("a2a task cancel asked");
    assert_eq!(asked[0].fields.get("outcome").and_then(Value::as_str), Some("cancel_sent"));
}

// EAA-FR-UJOB: `TaskNotCancelableError` is logged and ignored.
#[test]
fn a_task_that_cannot_be_cancelled_still_ends_the_turn() {
    let (server, run) = cancelled_run(Reply::Error(-32002));
    assert_eq!(run.result.unwrap().process_outcome, ProcessOutcome::Cancelled);
    assert_eq!(server.methods(), ["SendStreamingMessage", "CancelTask"]);
    let asked = records_with("a2a task cancel asked");
    assert_eq!(asked[0].fields.get("outcome").and_then(Value::as_str), Some("task_not_cancelable"));
}

fn launch_code(result: Result<TurnReport, ConnectedTurnError>) -> String {
    match result {
        Err(ConnectedTurnError::ProtocolLaunchFailed(failure)) => failure.code,
        other => panic!("expected a pre-launch error, got {other:?}"),
    }
}

// EAA-FR-KFLR: an error of the first call is a pre-launch error: a version
// the server does not speak, a refused secret, and any other JSON-RPC error.
#[test]
fn a_failed_first_call_is_a_pre_launch_error() {
    for (reply, code) in [
        (Reply::Error(-32009), "protocol_version_unsupported"),
        (Reply::Events(vec![Event::Error(-32009)]), "protocol_version_unsupported"),
        (Reply::Status(401), "rejected"),
        (Reply::Error(-32603), "agent_error"),
    ] {
        let f = git::fixture();
        let server = a2a_server(Box::new(move |_, _| reply.clone()));
        let harness = a2a_harness(&server, &f);
        let run = run_a2a(&harness, &f, work_task(), |_| {});
        assert_eq!(launch_code(run.result), code);
    }
}

// EAA-FR-OCTN, GBX-FR-EVMK, EAA-FR-NPGZ: a review turn names its kind in the
// metadata and applies nothing that the agent pushed.
#[test]
fn a_review_turn_applies_nothing() {
    let f = git::fixture();
    let server = a2a_server(completing(&f, &[("src/remote.rs", Some("x\n"))]));
    let harness = a2a_harness(&server, &f);
    let run = run_a2a(&harness, &f, work_task(), |request| {
        request.kind = TurnKind::Review;
    });

    assert_eq!(run.result.unwrap().process_outcome, ProcessOutcome::Completed);
    assert_eq!(server.call(0).params["message"]["metadata"]["synthesis.turn_kind"], "review");
    assert_eq!(git::read(&f.work, "src/remote.rs"), None);
}

// EAA-FR-OCTN, GBX-FR-BFVX, GBX-FR-VKRT: an A2A turn with no exchange scope
// is refused with `exchange_unavailable` before any call.
#[test]
fn a_turn_with_no_exchange_scope_is_refused_before_any_call() {
    let f = git::fixture();
    let server = a2a_server(completing(&f, &[]));
    let harness = a2a_harness(&server, &f);
    let run = run_a2a(&harness, &f, work_task(), |request| request.workspace.exchange = None);
    assert_eq!(launch_code(run.result), "exchange_unavailable");
    assert!(server.methods().is_empty());
}

// EAA-FR-CKRV: a backend whose card speaks another major version is refused
// before anything is sent, and the refusal holds no URL.
#[test]
fn a_card_of_another_major_version_is_refused_before_the_first_call() {
    let f = git::fixture();
    let server = a2a_server(Box::new(|_, _| panic!("nothing is sent")));
    let harness = a2a_harness(&server, &f);
    let mut records = harness.store.load_protocol_registry().expect("registry");
    let card = records[0].card.as_mut().expect("a card");
    card.interface.protocol_version = "0.3.0".into();
    let url = card.interface.url.clone();
    harness.store.save_protocol_registry(records).expect("saved");

    let error = run_a2a(&harness, &f, work_task(), |_| {}).result.unwrap_err();

    assert!(!format!("{error:?}").contains(&url), "no URL in the refusal");
    assert_eq!(launch_code(Err(error)), "protocol_version_unsupported");
}
