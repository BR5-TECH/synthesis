//! A steering message withdrawn after the wake and before the executor takes
//! it (`../core/RST-run-steering.md` RST-FR-TIYN): the ACP executor
//! (`EAP-execute-acp-agent.md` EAP-FR-VAPX) and the A2A executor
//! (`EAA-execute-a2a-agent.md` EAA-FR-EJYQ) stop nothing and send nothing.

use serde_json::json;

use super::a2a_fake::{self, Reply};
use super::acp_fake::*;
use super::steering_turns::{completed, with_inbox, FakeInbox};
use super::support::*;
use super::*;
use crate::agent_protocols::Transport;
use crate::git_exchange::test_support::{self as git};

// RST-FR-TIYN, RST-FR-HQZO, EAP-FR-VAPX: the author withdraws an `interrupt`
// message after it woke the executor and before the executor takes it. The
// executor sends no `session/cancel` and no steering prompt, and the first
// prompt completes as the turn's answer.
#[test]
fn acp_a_message_withdrawn_before_the_take_cancels_nothing() {
    let harness = acp_harness(backend(Transport::AcpWebsocket));
    let inbox = FakeInbox::new();
    let queue = inbox.clone();
    let agent = FakeAgent::with(script(move |mut agent| async move {
        agent.initialize(json!({})).await;
        agent.new_session("s").await;
        let (first, _) = agent.prompt().await;
        queue.withdraw_before_next_take("i1");
        queue.push("i1", SteeringMode::Interrupt, "Use the cache instead.");
        // The executor woke and found the message withdrawn.
        queue.withdrew_at_take().await;
        agent.say("s", ENVELOPE);
        agent.respond(&first, json!({ "stopReason": "end_turn" }));
        agent.drain().await;
    }));
    let run = run_turn(&harness, &agent, None, task("go"), with_inbox(&inbox));
    let done = completed(&run.result);
    assert_eq!(done.process_outcome, ProcessOutcome::Completed);
    assert_eq!(done.response.as_ref().unwrap().summary, "done", "the first prompt's answer");
    assert!(agent.calls("session/cancel").is_empty(), "no cancel for a withdrawn message");
    assert_eq!(agent.calls("session/prompt").len(), 1, "no steering prompt");
    assert!(inbox.taken().is_empty());
    assert_eq!(inbox.withdrawn(), ["i1"]);
    assert!(run.activity.events().iter().all(|e| e.kind != "steering"));
}

// RST-FR-TIYN, RST-FR-HQZO, EAA-FR-EJYQ: the same on A2A. The executor sends
// no `CancelTask` and opens no new task, and the first task's answer is the
// turn's answer.
#[test]
fn a2a_a_message_withdrawn_before_the_take_cancels_nothing() {
    let f = git::fixture();
    let inbox = FakeInbox::new();
    let queue = inbox.clone();
    let server = a2a_fake::a2a_server(Box::new(move |call, _| match call.method.as_str() {
        "SendStreamingMessage" => {
            queue.withdraw_before_next_take("m1");
            queue.push("m1", SteeringMode::Interrupt, "Rename the module.");
            Reply::Events(vec![
                a2a_fake::task_event("task-1", "ctx-1", "TASK_STATE_WORKING"),
                a2a_fake::envelope_artifact("task-1", "ctx-1"),
                a2a_fake::status_event("task-1", "ctx-1", "TASK_STATE_COMPLETED", None),
            ])
        }
        _ => Reply::Error(-32601),
    }));
    let harness = a2a_fake::a2a_harness(&server, &f);
    let run = a2a_fake::run_a2a(&harness, &f, task("go"), with_inbox(&inbox));
    let done = completed(&run.result);
    assert_eq!(done.process_outcome, ProcessOutcome::Completed);
    assert_eq!(done.response.as_ref().unwrap().summary, "done", "the first task's answer");
    assert_eq!(server.methods(), ["SendStreamingMessage"], "no CancelTask and no new task");
    assert!(inbox.taken().is_empty());
    assert_eq!(inbox.withdrawn(), ["m1"], "the executor woke for the message");
    assert!(run.activity.events().iter().all(|e| e.kind != "steering"));
}
