//! EAP: the session of an ACP turn, end to end through the single entry point
//! (EAC-FR-NBVE), against an in-process agent.

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex as StdMutex};

use serde_json::{json, Value};

use super::acp_fake::*;
use super::support::*;
use super::*;
use crate::agent_protocols::{CodeExchange, Transport};
use crate::implementation_agents::connected::ConnectedTurnError;
use crate::implementation_agents::TurnReport;
use crate::protocol_exec::acp::connect::AcpEndpoint;
use crate::protocol_exec::acp::TransportError;

fn completed(run: &TurnRun) -> &TurnReport {
    run.result.as_ref().expect("the turn ran")
}

// EAC-FR-NBVE, EAP-FR-UTRW, EAP-FR-DOAB, EAP-FR-MVLQ, EAP-FR-HCSR,
// EAP-FR-FKAI, EAP-FR-GIDX, EAP-FR-YVOA, EAP-FR-ZEWQ, EAC-FR-YOEL: a fresh
// turn sends `initialize` and `session/new` as the spec says, one prompt with
// two text blocks, reads the answer as the envelope, closes the session that
// the agent declares closable, and then closes the transport.
#[test]
fn a_fresh_turn_runs_one_prompt_and_reads_the_answer() {
    let harness = acp_harness(backend(Transport::AcpWebsocket));
    let agent = FakeAgent::with(script(|mut agent| async move {
        agent.initialize(json!({ "sessionCapabilities": { "close": {} } })).await;
        agent.new_session("sess-1").await;
        let (id, _) = agent.prompt().await;
        agent.say("sess-1", &ENVELOPE[..20]);
        agent.say("sess-1", &ENVELOPE[20..]);
        agent.respond(&id, json!({ "stopReason": "end_turn" }));
        agent.drain().await;
    }));
    let run = run_turn(&harness, &agent, None, task("Fix the bug."), |_| {});
    let done = completed(&run);

    assert_eq!(done.process_outcome, ProcessOutcome::Completed);
    assert_eq!(run.places_asked, 0, "IMA-FR-MDUA: a remote agent has no local place");
    assert_eq!(done.response.as_ref().unwrap().summary, "done");
    assert_eq!(done.exit_code, None);
    let session = done.session.as_ref().expect("EAP-FR-YVOA: a session");
    assert_eq!(session.session_id.as_deref(), Some("sess-1"));
    assert_eq!(session.continuation_token, None);
    assert_eq!(session.vendor.as_deref(), Some("acp:pab-1"));

    let init = &agent.calls("initialize")[0];
    assert_eq!(init["protocolVersion"], 1);
    assert_eq!(init["clientInfo"]["name"], "synthesis");
    assert_eq!(init["clientInfo"]["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(init["clientCapabilities"]["fs"]["readTextFile"], true);
    assert_eq!(init["clientCapabilities"]["fs"]["writeTextFile"], true);
    assert_eq!(init["clientCapabilities"]["terminal"], false, "no workspace image");
    let session = &agent.calls("session/new")[0];
    assert_eq!(session["cwd"], "/workspace");
    assert_eq!(session["mcpServers"], json!([]));
    let prompts = agent.calls("session/prompt");
    assert_eq!(prompts.len(), 1);
    let blocks = prompts[0]["prompt"].as_array().unwrap();
    assert_eq!(blocks.len(), 2);
    assert!(blocks[0]["text"].as_str().unwrap().starts_with("Fix the bug.\n\n"));
    let document: Value = serde_json::from_str(blocks[1]["text"].as_str().unwrap()).unwrap();
    assert_eq!(document["instruction"], "Fix the bug.");
    assert!(document.get("response_contract").is_some());
    assert_eq!(agent.calls("session/close"), [json!({ "sessionId": "sess-1" })], "EAP-FR-ZEWQ");
    assert!(agent.calls("authenticate").is_empty(), "EAP-FR-AUNE");
    assert!(agent.closed.load(Ordering::SeqCst), "the transport is closed");
    let (endpoint, bearer) = agent.opened.lock().unwrap()[0].clone();
    assert_eq!(endpoint, AcpEndpoint::WebSocket { url: "wss://agent.example/acp".into() });
    assert_eq!(bearer, None);
}

// EAP-FR-PNWU, EAC-FR-HRTK: each update becomes one activity of its kind, and
// a milestone marker in the agent's text is announced.
#[test]
fn each_update_becomes_one_activity_of_its_kind() {
    let harness = acp_harness(backend(Transport::AcpWebsocket));
    let agent = FakeAgent::with(script(|mut agent| async move {
        agent.initialize(json!({})).await;
        agent.new_session("s").await;
        let (id, _) = agent.prompt().await;
        let thought = json!({ "type": "text", "text": "thinking" });
        agent.update("s", json!({ "sessionUpdate": "agent_thought_chunk", "content": thought }));
        agent.update("s", json!({ "sessionUpdate": "tool_call", "toolCallId": "t1", "title": "Read file", "kind": "read", "status": "pending", "rawInput": { "path": "/secret/content" } }));
        agent.update("s", json!({ "sessionUpdate": "tool_call_update", "toolCallId": "t1", "status": "completed", "content": [{ "type": "content", "content": { "type": "text", "text": "FILE BODY" } }] }));
        agent.update("s", json!({ "sessionUpdate": "plan", "entries": [{ "content": "Fix", "status": "pending" }] }));
        agent.update("s", json!({ "sessionUpdate": "usage_update", "used": 10, "size": 100 }));
        agent.update("s", json!({ "sessionUpdate": "current_mode_update", "currentModeId": "x" }));
        agent.say("s", "<<<milestone: start 1>>>\n");
        agent.say("s", ENVELOPE);
        agent.respond(&id, json!({ "stopReason": "end_turn" }));
        agent.drain().await;
    }));
    let run = run_turn(&harness, &agent, None, task("go"), |_| {});
    assert_eq!(completed(&run).process_outcome, ProcessOutcome::Completed);
    let kinds = run.activity.kinds();
    let expected = [
        "invocation",
        "reasoning",
        "tool_call",
        "tool_result",
        "plan",
        "usage",
        "unrecognized",
        "message",
    ];
    let mut at = 0;
    for kind in expected {
        let found = kinds[at..].iter().position(|k| k == kind);
        assert!(found.is_some(), "{kind} after position {at} in {kinds:?}");
        at += found.unwrap() + 1;
    }
    // EAP-FR-QWOG: no activity holds a tool's file content.
    let rendered = run.activity.rendered();
    assert!(!rendered.contains("FILE BODY"));
    assert!(!rendered.contains("/secret/content"));
}

// EAP-FR-UTRW: an agent of another protocol version is a pre-launch error,
// and the connection is closed.
#[test]
fn another_protocol_version_is_a_pre_launch_error() {
    let harness = acp_harness(backend(Transport::AcpWebsocket));
    let agent = FakeAgent::with(script(|mut agent| async move {
        let (id, _) = agent.expect("initialize").await;
        agent.respond(&id, json!({ "protocolVersion": 2 }));
        agent.drain().await;
    }));
    let run = run_turn(&harness, &agent, None, task("go"), |_| {});
    let Err(ConnectedTurnError::ProtocolLaunchFailed(failure)) = run.result else {
        panic!("a pre-launch error: {:?}", run.result);
    };
    assert_eq!(failure.code, "protocol_version_unsupported");
    assert!(agent.closed.load(Ordering::SeqCst));
}

// EAP-FR-ELSH: a transport failure before the first prompt is a pre-launch
// error with its code; an image that cannot start keeps the runtime's line.
#[test]
fn a_transport_failure_before_the_prompt_is_a_pre_launch_error() {
    let cases = [
        (TransportError::Unreachable, "unreachable", None),
        (TransportError::Rejected, "rejected", None),
        (TransportError::Protocol("bad_json"), "protocol_error", None),
        (
            TransportError::ImageUnavailable("pull access denied".into()),
            "image_unavailable",
            Some("pull access denied".to_string()),
        ),
    ];
    for (error, code, message) in cases {
        let harness = acp_harness(backend(Transport::AcpWebsocket));
        let agent = FakeAgent::failing(error);
        let run = run_turn(&harness, &agent, None, task("go"), |_| {});
        assert_eq!(
            run.result.unwrap_err(),
            ConnectedTurnError::ProtocolLaunchFailed(ProtocolLaunchFailure {
                code: code.into(),
                message,
            })
        );
    }
}

// EAP-FR-ELSH: a transport failure after the first prompt is a retryable
// `failed` result with the code `connection_lost`.
#[test]
fn a_lost_connection_after_the_prompt_is_a_retryable_failure() {
    let harness = acp_harness(backend(Transport::AcpWebsocket));
    let agent = FakeAgent::with(script(|mut agent| async move {
        agent.initialize(json!({})).await;
        agent.new_session("s").await;
        let _ = agent.prompt().await;
        // The agent ends here, and the channel with it.
    }));
    let run = run_turn(&harness, &agent, None, task("go"), |_| {});
    let done = completed(&run);
    assert_eq!(done.process_outcome, ProcessOutcome::Completed);
    let failure = done.response.as_ref().unwrap().failure.clone().unwrap();
    assert_eq!(failure.code, "connection_lost");
    assert!(failure.retryable);
}

// EAP-FR-AUNE: a session refused with `auth_required` is a `non_zero_exit`
// whose vendor failure says the backend supplies no authentication.
#[test]
fn a_session_that_asks_for_authentication_is_a_non_zero_exit() {
    let harness = acp_harness(backend(Transport::AcpWebsocket));
    let agent = FakeAgent::with(script(|mut agent| async move {
        agent.initialize(json!({})).await;
        let (id, _) = agent.expect("session/new").await;
        agent.fail(&id, -32000, "Authentication required");
        agent.drain().await;
    }));
    let run = run_turn(&harness, &agent, None, task("go"), |_| {});
    let done = completed(&run);
    assert_eq!(done.process_outcome, ProcessOutcome::NonZeroExit);
    assert_eq!(
        done.agent_failure.as_deref(),
        Some("the agent asks for authentication that the backend does not supply")
    );
}

// EAP-FR-GIDX: `max_tokens` is a retryable failure with the reason as code.
#[test]
fn a_prompt_that_reaches_its_token_limit_is_a_retryable_failure() {
    let harness = acp_harness(backend(Transport::AcpWebsocket));
    let agent = FakeAgent::with(script(|mut agent| async move {
        agent.initialize(json!({})).await;
        agent.new_session("s").await;
        let (id, _) = agent.prompt().await;
        agent.respond(&id, json!({ "stopReason": "max_tokens" }));
        agent.drain().await;
    }));
    let run = run_turn(&harness, &agent, None, task("go"), |_| {});
    let failure = completed(&run).response.as_ref().unwrap().failure.clone().unwrap();
    assert_eq!((failure.code.as_str(), failure.retryable), ("max_tokens", true));
}

// EAP-FR-BTUF: a cancellation sends `session/cancel`, the prompt returns
// `cancelled`, and the result is `cancelled`.
#[test]
fn a_cancellation_sends_session_cancel_and_ends_cancelled() {
    let harness = acp_harness(backend(Transport::AcpWebsocket));
    let token = CancellationToken::new();
    let cancel = token.clone();
    let agent = FakeAgent::with(script(move |mut agent| async move {
        agent.initialize(json!({})).await;
        agent.new_session("s").await;
        let (id, _) = agent.prompt().await;
        cancel.cancel();
        let (_, params) = agent.expect("session/cancel").await;
        assert_eq!(params["sessionId"], "s");
        agent.respond(&id, json!({ "stopReason": "cancelled" }));
        agent.drain().await;
    }));
    let run = run_turn(&harness, &agent, None, task("go"), |request| {
        request.cancellation = token;
    });
    assert_eq!(completed(&run).process_outcome, ProcessOutcome::Cancelled);
    assert!(agent.closed.load(Ordering::SeqCst));
}

// EAP-FR-BTUF: the time limit sends `session/cancel`; an agent that does not
// return the prompt within the grace has its transport closed, and the result
// is `timeout`.
#[test]
fn the_time_limit_ends_the_turn_after_the_grace() {
    let harness = acp_harness(backend(Transport::AcpWebsocket));
    let agent = FakeAgent::with(script(|mut agent| async move {
        agent.initialize(json!({})).await;
        agent.new_session("s").await;
        let _ = agent.prompt().await;
        let _ = agent.expect("session/cancel").await;
        // The prompt never returns.
        agent.drain().await;
    }));
    let run = run_turn(&harness, &agent, None, task("go"), |_| {});
    let done = completed(&run);
    assert_eq!(done.process_outcome, ProcessOutcome::Timeout);
    assert_eq!(done.session.as_ref().unwrap().session_id.as_deref(), Some("s"));
    assert!(agent.closed.load(Ordering::SeqCst));
}

fn resumed_task() -> AgentTaskRequest {
    let mut task = task("go on");
    task.resume = Some(SessionRef {
        session_id: Some("sess-old".into()),
        continuation_token: None,
        vendor: Some("acp:pab-1".into()),
    });
    task
}

// EAP-FR-NLZD: a resumed turn calls `session/resume` where the agent
// declares it.
#[test]
fn a_resumed_turn_calls_session_resume_where_declared() {
    let harness = acp_harness(backend(Transport::AcpWebsocket));
    let agent = FakeAgent::with(script(|mut agent| async move {
        agent
            .initialize(json!({ "loadSession": true, "sessionCapabilities": { "resume": {} } }))
            .await;
        let (id, params) = agent.expect("session/resume").await;
        assert_eq!(params["sessionId"], "sess-old");
        assert_eq!(params["cwd"], "/workspace");
        agent.respond(&id, json!({}));
        let (id, prompt) = agent.prompt().await;
        assert_eq!(prompt["sessionId"], "sess-old");
        agent.say("sess-old", ENVELOPE);
        agent.respond(&id, json!({ "stopReason": "end_turn" }));
        agent.drain().await;
    }));
    let run = run_turn(&harness, &agent, None, resumed_task(), |_| {});
    let done = completed(&run);
    assert_eq!(done.process_outcome, ProcessOutcome::Completed);
    assert!(!done.resume_unavailable);
    assert_eq!(done.session.as_ref().unwrap().session_id.as_deref(), Some("sess-old"));
}

// EAP-FR-NLZD: else `session/load`, whose replayed updates give no activity.
#[test]
fn a_loaded_session_replays_without_activity() {
    let harness = acp_harness(backend(Transport::AcpWebsocket));
    let agent = FakeAgent::with(script(|mut agent| async move {
        agent.initialize(json!({ "loadSession": true })).await;
        let (id, _) = agent.expect("session/load").await;
        agent.say("sess-old", "REPLAYED TEXT");
        agent.respond(&id, json!({}));
        let (id, _) = agent.prompt().await;
        agent.say("sess-old", ENVELOPE);
        agent.respond(&id, json!({ "stopReason": "end_turn" }));
        agent.drain().await;
    }));
    let run = run_turn(&harness, &agent, None, resumed_task(), |_| {});
    let done = completed(&run);
    assert_eq!(done.process_outcome, ProcessOutcome::Completed, "{done:?}");
    assert!(!run.activity.rendered().contains("REPLAYED TEXT"));
}

// EAP-FR-NLZD: an agent that declares neither, or refuses the session, gives
// `resume_unavailable` with no prompt.
#[test]
fn an_agent_that_cannot_resume_gives_resume_unavailable() {
    for refuses in [false, true] {
        let harness = acp_harness(backend(Transport::AcpWebsocket));
        let agent = FakeAgent::with(script(move |mut agent| async move {
            if refuses {
                agent.initialize(json!({ "loadSession": true })).await;
                let (id, _) = agent.expect("session/load").await;
                agent.fail(&id, -32002, "no such session");
            } else {
                agent.initialize(json!({})).await;
            }
            let rest = agent.drain().await;
            assert!(!rest.iter().any(|m| m["method"] == "session/prompt"));
        }));
        let run = run_turn(&harness, &agent, None, resumed_task(), |_| {});
        let done = completed(&run);
        assert!(done.resume_unavailable, "refuses = {refuses}");
        assert!(done.resume_refused_before_launch());
    }
}

// EAC-FR-WLOC, EAP-FR-NLZD: a session of another vendor is not resumed, and
// nothing connects.
#[test]
fn a_session_of_another_vendor_is_not_resumed() {
    let harness = acp_harness(backend(Transport::AcpWebsocket));
    let agent = FakeAgent::with(answering(json!({ "loadSession": true })));
    let mut task = resumed_task();
    task.resume.as_mut().unwrap().vendor = Some("claude_code".into());
    let run = run_turn(&harness, &agent, None, task, |_| {});
    assert!(completed(&run).resume_unavailable);
    assert_eq!(agent.opens(), 0);
}

// EAP-FR-HCSR, EAC-FR-08: the limits are checked before anything connects.
#[test]
fn an_oversized_task_is_refused_before_connect() {
    let harness = acp_harness(backend(Transport::AcpWebsocket));
    let agent = FakeAgent::with(answering(json!({})));
    let big = "x".repeat(protocol::LIMIT_INSTRUCTION + 1);
    let run = run_turn(&harness, &agent, None, task(&big), |_| {});
    assert_eq!(
        run.result.unwrap_err(),
        ConnectedTurnError::RequestTooLarge(LimitName::Instruction)
    );
    assert_eq!(agent.opens(), 0);
}

// EAP-FR-SKNF, GBX-FR-BFVX, GBX-FR-VKRT: a `git_branch` turn with no
// exchange scope is refused with `exchange_unavailable` before anything
// connects, so no turn starts.
#[test]
fn a_git_branch_turn_with_no_exchange_scope_is_refused_before_connect() {
    let mut record = backend(Transport::AcpWebsocket);
    record.code_exchange = CodeExchange::GitBranch;
    let harness = acp_harness(record);
    let agent = FakeAgent::with(answering(json!({})));
    let run = run_turn(&harness, &agent, None, task("go"), |_| {});
    assert_eq!(
        run.result.unwrap_err(),
        ConnectedTurnError::ProtocolLaunchFailed(ProtocolLaunchFailure {
            code: "exchange_unavailable".into(),
            message: None,
        })
    );
    assert_eq!(agent.opens(), 0);
}

// EAP-FR-KGSE, EAP-FR-QJIB, EAP-FR-MVLQ: an `acp_stdio` turn starts the
// backend's image with its command and variables and the execution directory
// mounted at its own path, which is the workspace root; stderr lines become
// `diagnostic` activities.
#[test]
fn a_stdio_turn_mounts_the_directory_and_reports_stderr() {
    let harness = acp_harness(backend(Transport::AcpStdio));
    let root = harness.workspace_target();
    let cwd = Arc::new(StdMutex::new(Value::Null));
    let held = cwd.clone();
    let agent =
        Arc::new(FakeAgent { stderr_lines: vec!["agent warming up".into()], ..Default::default() });
    *agent.script_slot() = Some(script(move |mut agent| async move {
        let init = agent.initialize(json!({})).await;
        assert_eq!(init["clientCapabilities"]["terminal"], true, "the image is known");
        *held.lock().unwrap() = agent.new_session("s").await["cwd"].clone();
        let (id, _) = agent.prompt().await;
        agent.say("s", ENVELOPE);
        agent.respond(&id, json!({ "stopReason": "end_turn" }));
        agent.drain().await;
    }));
    let run = run_turn(&harness, &agent, None, task("go"), |_| {});
    let done = completed(&run);
    assert_eq!(done.process_outcome, ProcessOutcome::Completed);
    assert_eq!(*cwd.lock().unwrap(), Value::String(root.clone()));
    let AcpEndpoint::Stdio { spec } = agent.opened.lock().unwrap()[0].0.clone() else {
        panic!("a stdio endpoint");
    };
    assert_eq!(spec.image, "registry.example/acp-agent:1");
    assert_eq!(spec.command, ["agent", "--acp"]);
    assert_eq!(spec.env_vars, ["MODE=test"]);
    assert_eq!(spec.mounts, [(root.clone(), root.clone())]);
    assert_eq!(spec.workdir.as_deref(), Some(root.as_str()));
    assert!(run.activity.events().iter().any(|e| e.kind == "diagnostic"
        && e.channel == "stderr"
        && e.summary == "agent warming up"));
}

// EAP-FR-QWOG, EAC-FR-29: the bearer goes to the transport and nowhere else:
// no log record and no activity holds it, and every record of the executor
// names the backend, the transport, the method, and the outcome.
#[test]
fn the_bearer_reaches_the_transport_and_no_record() {
    let harness = acp_harness(bearer_backend(Transport::AcpWebsocket));
    let agent = FakeAgent::with(script(|mut agent| async move {
        agent.initialize(json!({})).await;
        agent.new_session("s").await;
        let (id, _) = agent.prompt().await;
        agent.say("s", &format!("I saw {BEARER}\n"));
        agent.say("s", ENVELOPE);
        agent.respond(&id, json!({ "stopReason": "end_turn" }));
        agent.drain().await;
    }));
    let run = run_turn(&harness, &agent, None, task("go"), |_| {});
    assert!(run.result.is_ok(), "{:?}", run.result);
    assert_eq!(agent.opened.lock().unwrap()[0].1.as_deref(), Some(BEARER));
    assert!(!run.activity.rendered().contains(BEARER), "an activity holds the bearer");
    let page = super::super::log_buffer()
        .query(&crate::logging::LogFilter::default(), None, 50_000)
        .expect("query");
    let rendered = serde_json::to_string(&page).expect("serialise");
    assert!(!rendered.contains(BEARER), "a log record holds the bearer");
    let mine: Vec<_> = page
        .records
        .iter()
        .filter(|r| r.fields.get("backend_id").and_then(Value::as_str) == Some(BACKEND_ID))
        .collect();
    assert!(mine.iter().any(|r| r.message == "acp turn ended"));
    for record in mine {
        for key in ["transport", "method", "outcome"] {
            assert!(record.fields.contains_key(key), "{key} missing in {}", record.message);
        }
    }
}
