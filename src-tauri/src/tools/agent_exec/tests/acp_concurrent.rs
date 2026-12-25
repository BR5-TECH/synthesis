//! EAP, RST: a request of the agent that waits does not hold back the rest
//! of the turn. A steering interrupt reaches the agent while a permission
//! waits on the author, and a second request is answered while a wait for a
//! terminal's exit is outstanding.

use std::sync::{Arc, Mutex as StdMutex};

use serde_json::{json, Value};
use tokio::sync::{mpsc, oneshot, watch};

use super::acp_fake::*;
use super::support::*;
use super::*;
use crate::agent_protocols::{PermissionPolicy, ProtocolBackendRecord, Transport};
use crate::implementation_agents::{SteeringInbox, SteeringMessage, SteeringMode, SteeringWait};
use crate::protocol_exec::acp::exec::{ContainerExec, ExecCommand};
use crate::protocol_exec::acp::BoxFuture;
use crate::terminals::process::{ProcessControl, ProcessHandle};

// ---------------------------------------------------------------------------
// Doubles
// ---------------------------------------------------------------------------

/// An inbox that holds at most one `interrupt` message.
struct OneInterrupt {
    queued: StdMutex<Option<SteeringMessage>>,
    taken: StdMutex<Vec<String>>,
    wake: watch::Sender<bool>,
}

impl OneInterrupt {
    fn new() -> Arc<Self> {
        Arc::new(OneInterrupt {
            queued: StdMutex::default(),
            taken: StdMutex::default(),
            wake: watch::channel(false).0,
        })
    }

    fn push(&self, id: &str, text: &str) {
        *self.queued.lock().unwrap() = Some(SteeringMessage {
            by: Default::default(),
            id: id.into(),
            text: text.into(),
            mode: SteeringMode::Interrupt,
        });
        self.wake.send_replace(true);
    }
}

impl SteeringInbox for Arc<OneInterrupt> {
    fn interrupt_waits(&self) -> SteeringWait {
        let mut queued = self.wake.subscribe();
        Box::pin(async move {
            if queued.wait_for(|queued| *queued).await.is_err() {
                std::future::pending::<()>().await;
            }
        })
    }

    fn take(&self, _after_step: bool) -> Option<SteeringMessage> {
        let message = self.queued.lock().unwrap().take()?;
        self.wake.send_replace(false);
        self.taken.lock().unwrap().push(message.id.clone());
        Some(message)
    }
}

/// A command that runs until it is killed; the kill ends it with 137.
struct UntilKilled;

/// The output sender and the exit sender of a command that still runs.
type Running = (mpsc::Sender<Vec<u8>>, oneshot::Sender<Option<i32>>);

struct KillSwitch(StdMutex<Option<Running>>);

impl ProcessControl for KillSwitch {
    fn write(&self, _data: &[u8]) -> std::io::Result<()> {
        Ok(())
    }
    fn resize(&self, _cols: u16, _rows: u16) -> std::io::Result<()> {
        Ok(())
    }
    fn terminate(&self) {
        if let Some((output, exit)) = self.0.lock().unwrap().take() {
            drop(output);
            let _ = exit.send(Some(137));
        }
    }
}

impl ContainerExec for UntilKilled {
    fn exec(&self, _command: ExecCommand) -> BoxFuture<'_, Result<ProcessHandle, String>> {
        Box::pin(async move {
            let (output_tx, output_rx) = mpsc::channel(4);
            let (exit_tx, exit_rx) = oneshot::channel();
            Ok(ProcessHandle {
                output: output_rx,
                exit: exit_rx,
                control: Arc::new(KillSwitch(StdMutex::new(Some((output_tx, exit_tx))))),
                environment_name: None,
            })
        })
    }
}

fn permission_request(id: u64) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": "session/request_permission",
        "params": {
            "sessionId": "s",
            "toolCall": { "toolCallId": "t1", "title": "Run tests", "kind": "execute" },
            "options": [{ "optionId": "yes", "name": "Allow", "kind": "allow_once" }],
        },
    })
}

fn ask_author() -> ProtocolBackendRecord {
    ProtocolBackendRecord {
        permission_policy: PermissionPolicy::AskAuthor,
        ..backend(Transport::AcpWebsocket)
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

// RST-FR-HQZO, EAP-FR-VAPX, EAP-FR-CBQE: an `interrupt` message reaches the
// agent while a permission request waits on the author: `session/cancel`
// goes, and the message is the next prompt. The request that the author
// never answered is withdrawn from the desk when the turn ends.
#[test]
fn an_interrupt_is_delivered_while_a_permission_waits() {
    let harness = acp_harness(ask_author());
    let inbox = OneInterrupt::new();
    let queue = inbox.clone();
    let desk = Arc::new(FakeDesk::default());
    let seen_desk = desk.clone();
    let agent = FakeAgent::with(script(move |mut agent| async move {
        agent.initialize(json!({})).await;
        agent.new_session("s").await;
        let (first, _) = agent.prompt().await;
        agent.send(permission_request(77));
        seen_desk.wait_asked(1).await;
        queue.push("i1", "Stop and use the cache.");
        let (_, cancel) = agent.expect("session/cancel").await;
        assert_eq!(cancel["sessionId"], "s");
        agent.respond(&first, json!({ "stopReason": "cancelled" }));
        let (second, params) = agent.prompt().await;
        assert_eq!(params["prompt"][0]["text"], "Stop and use the cache.");
        agent.say("s", ENVELOPE);
        agent.respond(&second, json!({ "stopReason": "end_turn" }));
        agent.drain().await;
    }));
    let inbox_for_turn: Arc<dyn SteeringInbox> = Arc::new(inbox.clone());
    let held_desk = desk.clone();
    let run = run_turn(&harness, &agent, None, task("go"), move |request| {
        request.author.steering = Some(inbox_for_turn);
        request.author.permissions = Some(held_desk);
    });
    let done = run.result.as_ref().expect("a result");
    assert_eq!(done.process_outcome, ProcessOutcome::Completed);
    assert_eq!(*inbox.taken.lock().unwrap(), ["i1"]);
    let asked = desk.asked.lock().unwrap();
    assert_eq!(asked.len(), 1);
    assert_eq!(*desk.withdrawn.lock().unwrap(), [asked[0].request_id.clone()]);
}

// EAP-FR-OMXF: `terminal/kill` is answered while a `terminal/wait_for_exit`
// of the same terminal is outstanding, and the kill ends that wait with the
// exit of the killed command. Each answer carries the id of its request.
#[test]
fn a_kill_is_answered_while_a_wait_for_exit_is_outstanding() {
    let harness = acp_harness(backend(Transport::AcpStdio));
    let runner: Arc<dyn ContainerExec> = Arc::new(UntilKilled);
    let agent = Arc::new(FakeAgent { runner: Some(runner), ..Default::default() });
    let answers = Arc::new(StdMutex::new(Vec::new()));
    let held = answers.clone();
    *agent.script_slot() = Some(script(move |mut agent| async move {
        agent.initialize(json!({})).await;
        agent.new_session("s").await;
        let (id, _) = agent.prompt().await;
        let created =
            agent.call("terminal/create", json!({ "sessionId": "s", "command": "sleep" })).await;
        let terminal = created["result"]["terminalId"].clone();
        let params = json!({ "sessionId": "s", "terminalId": terminal });
        agent.send(json!({
            "jsonrpc": "2.0", "id": 501, "method": "terminal/wait_for_exit", "params": params,
        }));
        let killed = agent.call("terminal/kill", params.clone()).await;
        let waited = loop {
            let message = agent.next().await.expect("the wait is answered");
            if message["id"] == 501 && message.get("method").is_none() {
                break message;
            }
        };
        held.lock().unwrap().extend([killed, waited]);
        agent.say("s", ENVELOPE);
        agent.respond(&id, json!({ "stopReason": "end_turn" }));
        agent.drain().await;
    }));
    let run = run_turn(&harness, &agent, None, task("go"), |_| {});
    assert_eq!(run.result.as_ref().expect("a result").process_outcome, ProcessOutcome::Completed);
    let answers = answers.lock().unwrap();
    assert_eq!(answers[0]["result"], json!({}), "the kill is answered");
    assert_eq!(answers[1]["result"], json!({ "exitCode": 137, "signal": null }));
}
