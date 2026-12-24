//! What the error paths of a protocol turn never hold: the bearer secret,
//! the URL with a credential, a file's content, a command's output, and the
//! task document (EAA-FR-GVTB, EAP-FR-QWOG, PAB-FR-MYFC).

use serde_json::json;

use super::a2a_fake::{self, a2a_harness, a2a_server, run_a2a, Reply};
use super::acp_fake::*;
use super::support::*;
use crate::agent_protocols::{PermissionPolicy, Transport};
use crate::git_exchange::test_support as git;
use crate::implementation_agents::connected::ConnectedTurnError;
use crate::logging::{LogFilter, BUFFER};

/// Every log record of the process, as text.
fn log_text() -> String {
    let records = BUFFER.query(&LogFilter::default(), None, 50_000).unwrap().records;
    serde_json::to_string(&records).unwrap()
}

/// The URL of the agent with the secret in its user info.
fn credential_url(secret: &str) -> String {
    format!("https://coder:{secret}@agent.example/a2a")
}

// EAA-FR-GVTB, PAB-FR-MYFC: the agent answers the first call with HTTP 500,
// or with a JSON-RPC error, whose text holds the bearer and the URL with the
// credential. The launch failure, the activities, and the log records hold
// neither.
#[test]
fn an_a2a_error_that_echoes_the_secret_leaks_nothing() {
    let echoed = format!(
        "upstream said Bearer {} at {}",
        a2a_fake::BEARER,
        credential_url(a2a_fake::BEARER)
    );
    for reply in [Reply::StatusText(500, echoed.clone()), Reply::ErrorText(-32603, echoed.clone())]
    {
        let f = git::fixture();
        let server = a2a_server(Box::new(move |_, _| reply.clone()));
        let harness = a2a_harness(&server, &f);
        let run = run_a2a(&harness, &f, task("go"), |_| {});
        let failure = match run.result {
            Err(ConnectedTurnError::ProtocolLaunchFailed(failure)) => failure,
            other => panic!("expected a launch failure, got {other:?}"),
        };
        let rendered = format!("{failure:?} {}", run.activity.rendered());
        let logs = log_text();
        for text in [&rendered, &logs] {
            assert!(!text.contains(a2a_fake::BEARER), "the bearer leaked: {text}");
            assert!(!text.contains("coder:"), "the credential URL leaked: {text}");
        }
    }
}

// EAP-FR-QWOG, PAB-FR-MYFC: an ACP agent that refuses the session with a
// message that holds the bearer and the URL with the credential: the result,
// the activities, and the log records hold neither.
#[test]
fn an_acp_refusal_that_echoes_the_secret_leaks_nothing() {
    let harness = acp_harness(bearer_backend(Transport::AcpWebsocket));
    let echoed = format!("bad token {BEARER} for {}", credential_url(BEARER));
    let agent = FakeAgent::with(script(move |mut agent| async move {
        agent.initialize(json!({})).await;
        let (id, _) = agent.expect("session/new").await;
        agent.fail(&id, -32000, &echoed);
        agent.drain().await;
    }));
    let run = run_turn(&harness, &agent, None, task("go"), |_| {});
    let rendered = format!("{:?} {}", run.result, run.activity.rendered());
    let logs = log_text();
    for text in [&rendered, &logs] {
        assert!(!text.contains(BEARER), "the bearer leaked: {text}");
        assert!(!text.contains(&format!("coder:{BEARER}")), "the credential leaked");
    }
}

// EAP-FR-QWOG: no log record holds a file the agent wrote, the output of a
// command it ran, a permission's command, or the task document.
#[test]
fn no_log_record_holds_content_output_or_the_task() {
    const FILE: &str = "FILE-CONTENT-MARKER-4711";
    const OUTPUT: &str = "COMMAND-OUTPUT-MARKER-4712";
    const TASK: &str = "TASK-DOCUMENT-MARKER-4713";
    let mut record = backend(Transport::AcpWebsocket);
    record.workspace_image = Some("registry.example/workspace:1".into());
    record.permission_policy = PermissionPolicy::AllowInScope;
    let harness = acp_harness(record);
    let agent = FakeAgent::with(script(move |mut agent| async move {
        agent.initialize(json!({})).await;
        agent.new_session("s").await;
        let (id, _) = agent.prompt().await;
        let write = json!({ "sessionId": "s", "path": "/workspace/a.txt", "content": FILE });
        agent.call("fs/write_text_file", write).await;
        agent
            .call("fs/read_text_file", json!({ "sessionId": "s", "path": "/workspace/a.txt" }))
            .await;
        let created = agent
            .call(
                "terminal/create",
                json!({ "sessionId": "s", "command": "make", "args": ["test"] }),
            )
            .await;
        let terminal = created["result"]["terminalId"].clone();
        agent.call("terminal/output", json!({ "sessionId": "s", "terminalId": terminal })).await;
        agent.say("s", ENVELOPE);
        agent.respond(&id, json!({ "stopReason": "end_turn" }));
        agent.drain().await;
    }));
    let terminals = FakeTerminals::new(OUTPUT);
    let run = run_turn(&harness, &agent, Some(terminals), task(TASK), |_| {});
    assert!(run.result.is_ok(), "{:?}", run.result);
    assert_eq!(std::fs::read_to_string(harness.workspace().join("a.txt")).unwrap(), FILE);
    let logs = log_text();
    assert!(logs.contains("acp turn ended"), "the turn logged");
    for marker in [FILE, OUTPUT, TASK] {
        assert!(!logs.contains(marker), "a log record holds {marker}");
    }
}
