//! Run steering on a live protocol turn (`../core/RST-run-steering.md`):
//! the ACP executor (`EAP-execute-acp-agent.md` EAP-FR-VAPX, EAP-FR-IQKG) and
//! the A2A executor (`EAA-execute-a2a-agent.md` EAA-FR-EJYQ, EAA-FR-RYPM),
//! against the in-process doubles and an inbox double.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex as StdMutex};

use serde_json::{json, Value};
use tokio::sync::watch;

use super::a2a_fake::{self, A2aScript, Reply};
use super::acp_fake::*;
use super::support::*;
use super::*;
use crate::agent_protocols::Transport;
use crate::git_exchange::test_support::{self as git};
use crate::implementation_agents::connected::ConnectedTurnError;
use crate::implementation_agents::{AgentTurn, TurnReport};

// ---------------------------------------------------------------------------
// The inbox double
// ---------------------------------------------------------------------------

/// Holds the queued messages; `taken` records what the executor took, in
/// order. A withdrawn message leaves the queue (RST-FR-TIYN): the executor
/// cannot take it, and no wait ends for it.
pub(super) struct FakeInbox {
    queued: StdMutex<Vec<SteeringMessage>>,
    taken: StdMutex<Vec<String>>,
    withdrawn: StdMutex<Vec<String>>,
    /// The message the author withdraws just before the next `take`, after
    /// the wake: the order of RST-FR-TIYN that the executor must allow.
    withdraw_at_take: StdMutex<Option<String>>,
    /// Ends when a `take` withdrew `withdraw_at_take`.
    withdrew_at_take: tokio::sync::Notify,
    wake: watch::Sender<u64>,
}

impl FakeInbox {
    pub(super) fn new() -> Arc<Self> {
        Arc::new(FakeInbox {
            queued: StdMutex::default(),
            taken: StdMutex::default(),
            withdrawn: StdMutex::default(),
            withdraw_at_take: StdMutex::default(),
            withdrew_at_take: tokio::sync::Notify::new(),
            wake: watch::channel(0).0,
        })
    }

    /// RST-FR-WQFY: withdraw a queued message, as the author's command does.
    /// A message that is not queued is `not_queued`.
    pub(super) fn withdraw(&self, id: &str) -> Result<(), &'static str> {
        let mut queued = self.queued.lock().unwrap();
        let at = queued.iter().position(|m| m.id == id).ok_or("not_queued")?;
        queued.remove(at);
        self.withdrawn.lock().unwrap().push(id.to_string());
        Ok(())
    }

    /// The author withdraws `id` just before the executor's next `take`.
    pub(super) fn withdraw_before_next_take(&self, id: &str) {
        *self.withdraw_at_take.lock().unwrap() = Some(id.to_string());
    }

    /// Ends when a `take` met the withdrawal of `withdraw_before_next_take`.
    pub(super) async fn withdrew_at_take(&self) {
        self.withdrew_at_take.notified().await;
    }

    pub(super) fn withdrawn(&self) -> Vec<String> {
        self.withdrawn.lock().unwrap().clone()
    }

    /// Queue one message, as the author's command does.
    pub(super) fn push(&self, id: &str, mode: SteeringMode, text: &str) {
        self.queued.lock().unwrap().push(SteeringMessage {
            by: Default::default(),
            id: id.into(),
            text: text.into(),
            mode,
        });
        self.wake.send_modify(|n| *n += 1);
    }

    pub(super) fn taken(&self) -> Vec<String> {
        self.taken.lock().unwrap().clone()
    }

    pub(super) fn left(&self) -> Vec<String> {
        self.queued.lock().unwrap().iter().map(|m| m.id.clone()).collect()
    }

    fn interrupt_queued(&self) -> bool {
        self.queued.lock().unwrap().iter().any(|m| m.mode == SteeringMode::Interrupt)
    }
}

impl SteeringInbox for Arc<FakeInbox> {
    fn interrupt_waits(&self) -> SteeringWait {
        let inbox = self.clone();
        let mut receiver = self.wake.subscribe();
        Box::pin(async move {
            loop {
                receiver.borrow_and_update();
                if inbox.interrupt_queued() {
                    return;
                }
                if receiver.changed().await.is_err() {
                    return std::future::pending().await;
                }
            }
        })
    }

    fn take(&self, after_step: bool) -> Option<SteeringMessage> {
        if let Some(id) = self.withdraw_at_take.lock().unwrap().take() {
            if self.withdraw(&id).is_ok() {
                self.withdrew_at_take.notify_one();
            }
        }
        let mut queued = self.queued.lock().unwrap();
        let at = queued.iter().position(|m| m.mode == SteeringMode::Interrupt).or_else(|| {
            after_step.then(|| queued.iter().position(|m| m.mode == SteeringMode::AfterStep))?
        })?;
        let message = queued.remove(at);
        self.taken.lock().unwrap().push(message.id.clone());
        Some(message)
    }
}

pub(super) fn with_inbox(inbox: &Arc<FakeInbox>) -> impl FnOnce(&mut AgentTurn) {
    let inbox: Arc<dyn SteeringInbox> = Arc::new(inbox.clone());
    move |request| request.author.steering = Some(inbox)
}

fn prompt_text(params: &Value) -> Vec<String> {
    params["prompt"]
        .as_array()
        .map(|blocks| blocks.iter().map(|b| b["text"].as_str().unwrap_or("").to_string()).collect())
        .unwrap_or_default()
}

fn steering_summaries(activity: &CollectedActivity) -> Vec<String> {
    activity.events().into_iter().filter(|e| e.kind == "steering").map(|e| e.summary).collect()
}

pub(super) fn completed(result: &Result<TurnReport, ConnectedTurnError>) -> &TurnReport {
    result.as_ref().expect("the turn ends with a result")
}

// ---------------------------------------------------------------------------
// ACP
// ---------------------------------------------------------------------------

// EAP-FR-VAPX, RST-FR-HQZO, RST-FR-SXBO, RST-FR-TIYN: an `interrupt` message
// sends `session/cancel`, waits for the live prompt to return, and sends the
// text as one `text` block in the same session. The turn's answer is the
// answer of the last prompt, and one `steering` activity names the mode.
#[test]
fn acp_an_interrupt_cancels_the_prompt_and_sends_the_message() {
    let harness = acp_harness(backend(Transport::AcpWebsocket));
    let inbox = FakeInbox::new();
    let queue = inbox.clone();
    let agent = FakeAgent::with(script(move |mut agent| async move {
        agent.initialize(json!({})).await;
        agent.new_session("s").await;
        let (first, _) = agent.prompt().await;
        agent.say("s", "not the answer");
        queue.push("i1", SteeringMode::Interrupt, "Use the cache instead.");
        let (_, cancel) = agent.expect("session/cancel").await;
        assert_eq!(cancel["sessionId"], "s");
        agent.respond(&first, json!({ "stopReason": "cancelled" }));
        let (second, params) = agent.prompt().await;
        assert_eq!(params["sessionId"], "s", "the same session");
        assert_eq!(prompt_text(&params), vec!["Use the cache instead.".to_string()]);
        agent.say("s", ENVELOPE);
        agent.respond(&second, json!({ "stopReason": "end_turn" }));
        agent.drain().await;
    }));
    let run = run_turn(&harness, &agent, None, task("go"), with_inbox(&inbox));
    let done = completed(&run.result);
    assert_eq!(done.process_outcome, ProcessOutcome::Completed, "not `terminated`");
    assert_eq!(done.response.as_ref().unwrap().summary, "done");
    assert_eq!(inbox.taken(), ["i1"]);
    assert_eq!(steering_summaries(&run.activity), ["interrupt: Use the cache instead."]);
    assert_eq!(agent.calls("session/prompt").len(), 2);
}

// EAP-FR-IQKG, RST-FR-GFPS: an `after_step` message waits until the live
// prompt returns `end_turn`, and goes as the next prompt of the session. The
// answer of the earlier prompt is not the turn's answer.
#[test]
fn acp_an_after_step_message_is_the_next_prompt() {
    let harness = acp_harness(backend(Transport::AcpWebsocket));
    let inbox = FakeInbox::new();
    let queue = inbox.clone();
    let agent = FakeAgent::with(script(move |mut agent| async move {
        agent.initialize(json!({})).await;
        agent.new_session("s").await;
        let (first, _) = agent.prompt().await;
        queue.push("a1", SteeringMode::AfterStep, "Also cover the empty case.");
        agent.say(
            "s",
            r#"{"protocol_version":1,"outcome":"success","summary":"first","result":{}}"#,
        );
        agent.respond(&first, json!({ "stopReason": "end_turn" }));
        let (second, params) = agent.prompt().await;
        assert_eq!(prompt_text(&params), vec!["Also cover the empty case.".to_string()]);
        agent.say("s", ENVELOPE);
        agent.respond(&second, json!({ "stopReason": "end_turn" }));
        agent.drain().await;
    }));
    let run = run_turn(&harness, &agent, None, task("go"), with_inbox(&inbox));
    let done = completed(&run.result);
    assert_eq!(done.response.as_ref().unwrap().summary, "done", "the last prompt's answer");
    assert!(agent.calls("session/cancel").is_empty(), "no cancel for an after_step message");
    assert_eq!(steering_summaries(&run.activity), ["after_step: Also cover the empty case."]);
}

// RST-FR-ZNEV, RST-FR-GFPS: two `interrupt` messages that arrive before the
// first is sent go as two prompts in submission order, and both come before
// an `after_step` message that waited first. The `after_step` message goes
// after the last interrupt's prompt ends normally.
#[test]
fn acp_interrupts_go_first_in_submission_order() {
    let harness = acp_harness(backend(Transport::AcpWebsocket));
    let inbox = FakeInbox::new();
    let queue = inbox.clone();
    let agent = FakeAgent::with(script(move |mut agent| async move {
        agent.initialize(json!({})).await;
        agent.new_session("s").await;
        let (first, _) = agent.prompt().await;
        queue.push("a1", SteeringMode::AfterStep, "after");
        queue.push("i1", SteeringMode::Interrupt, "first interrupt");
        queue.push("i2", SteeringMode::Interrupt, "second interrupt");
        agent.expect("session/cancel").await;
        agent.respond(&first, json!({ "stopReason": "cancelled" }));
        let mut texts = Vec::new();
        loop {
            let (id, params) = agent.prompt().await;
            let text = prompt_text(&params).join("");
            texts.push(text.clone());
            if text == "first interrupt" {
                agent.expect("session/cancel").await;
                agent.respond(&id, json!({ "stopReason": "cancelled" }));
                continue;
            }
            agent.say("s", ENVELOPE);
            agent.respond(&id, json!({ "stopReason": "end_turn" }));
            if text == "after" {
                break;
            }
        }
        assert_eq!(texts, ["first interrupt", "second interrupt", "after"]);
        agent.drain().await;
    }));
    let run = run_turn(&harness, &agent, None, task("go"), with_inbox(&inbox));
    assert_eq!(completed(&run.result).process_outcome, ProcessOutcome::Completed);
    assert_eq!(inbox.taken(), ["i1", "i2", "a1"]);
}

// EAP-FR-IQKG, RST-FR-KCPL: a prompt that does not end with `end_turn`
// sends no `after_step` message, so it stays queued for the caller.
#[test]
fn acp_an_after_step_message_waits_for_a_normal_end() {
    let harness = acp_harness(backend(Transport::AcpWebsocket));
    let inbox = FakeInbox::new();
    let queue = inbox.clone();
    let agent = FakeAgent::with(script(move |mut agent| async move {
        agent.initialize(json!({})).await;
        agent.new_session("s").await;
        let (first, _) = agent.prompt().await;
        queue.push("a1", SteeringMode::AfterStep, "after");
        agent.respond(&first, json!({ "stopReason": "refusal" }));
        agent.drain().await;
    }));
    let run = run_turn(&harness, &agent, None, task("go"), with_inbox(&inbox));
    assert_eq!(completed(&run.result).process_outcome, ProcessOutcome::NonZeroExit);
    assert!(inbox.taken().is_empty());
    assert_eq!(inbox.left(), ["a1"]);
    assert_eq!(agent.calls("session/prompt").len(), 1);
}

// ---------------------------------------------------------------------------
// A2A
// ---------------------------------------------------------------------------

/// A server whose first task works and stays open until `CancelTask`, or
/// completes where `complete_first` is true. Every later task completes with
/// the envelope.
fn steered_server(
    f: &git::Fixture,
    inbox: &Arc<FakeInbox>,
    mode: SteeringMode,
) -> a2a_fake::A2aServer {
    let sends = Arc::new(AtomicUsize::new(0));
    let (remote, scratch) = (f.remote.path.clone(), f.agent.clone());
    let queue = inbox.clone();
    let script: A2aScript = Box::new(move |call, _| match call.method.as_str() {
        "SendStreamingMessage" => {
            let index = sends.fetch_add(1, Ordering::SeqCst);
            let task = format!("task-{}", index + 1);
            if index == 0 {
                git::push_to_branch(
                    &remote,
                    &scratch,
                    a2a_fake::BRANCH,
                    &[("src/s.rs", Some("1"))],
                );
                queue.push("m1", mode, "Rename the module.");
                let working = a2a_fake::task_event(&task, "ctx-1", "TASK_STATE_WORKING");
                return match mode {
                    SteeringMode::Interrupt => Reply::Hold(vec![working]),
                    SteeringMode::AfterStep => Reply::Events(vec![
                        working,
                        a2a_fake::status_event(&task, "ctx-1", "TASK_STATE_COMPLETED", None),
                    ]),
                };
            }
            Reply::Events(vec![
                a2a_fake::task_event(&task, "ctx-1", "TASK_STATE_WORKING"),
                a2a_fake::envelope_artifact(&task, "ctx-1"),
                a2a_fake::status_event(&task, "ctx-1", "TASK_STATE_COMPLETED", None),
            ])
        }
        "CancelTask" => Reply::Json(json!({
            "id": "task-1", "contextId": "ctx-1", "status": { "state": "TASK_STATE_CANCELED" },
        })),
        _ => Reply::Error(-32601),
    });
    a2a_fake::a2a_server(script)
}

/// The messages of the `SendStreamingMessage` calls the server saw.
fn sent_messages(server: &a2a_fake::A2aServer) -> Vec<Value> {
    server
        .calls
        .lock()
        .unwrap()
        .iter()
        .filter(|c| c.method == "SendStreamingMessage")
        .map(|c| c.params["message"].clone())
        .collect()
}

// EAA-FR-EJYQ, RST-FR-HQZO, RST-FR-SXBO: an `interrupt` message sends
// `CancelTask` for the live task, then a new task in the same `contextId`
// whose `referenceTaskIds` names the cancelled task. Its message holds the
// steering text and the task document. The turn's answer is the last task's.
#[test]
fn a2a_an_interrupt_cancels_the_task_and_opens_a_new_one() {
    let f = git::fixture();
    let inbox = FakeInbox::new();
    let server = steered_server(&f, &inbox, SteeringMode::Interrupt);
    let harness = a2a_fake::a2a_harness(&server, &f);
    let run = a2a_fake::run_a2a(&harness, &f, task("go"), with_inbox(&inbox));
    let done = completed(&run.result);
    assert_eq!(done.process_outcome, ProcessOutcome::Completed, "not `terminated`");
    assert_eq!(done.response.as_ref().unwrap().summary, "done");
    let session = done.session.as_ref().unwrap();
    assert_eq!(session.continuation_token.as_deref(), Some("task-2"), "the last task");
    assert_eq!(server.methods(), ["SendStreamingMessage", "CancelTask", "SendStreamingMessage"]);
    let cancel = server.call(1);
    assert_eq!(cancel.params["id"], "task-1");
    let messages = sent_messages(&server);
    let steering = &messages[1];
    assert_eq!(steering["contextId"], "ctx-1");
    assert!(steering.get("taskId").is_none());
    assert_eq!(steering["referenceTaskIds"], json!(["task-1"]));
    assert_eq!(steering["parts"][0]["text"], "Rename the module.");
    assert_eq!(steering["parts"][1]["data"], messages[0]["parts"][1]["data"], "the task document");
    assert_eq!(inbox.taken(), ["m1"]);
    assert_eq!(
        run.activity.events().iter().filter(|e| e.kind == "steering").count(),
        1,
        "one steering activity"
    );
    assert_eq!(git::read(&f.work, "src/s.rs").as_deref(), Some("1"), "the branch is applied");
}

// EAA-FR-RYPM, RST-FR-GFPS: an `after_step` message waits until the task is
// `TASK_STATE_COMPLETED`, then a new task in the same context carries it.
// The turn's answer is the envelope of the last task; no task is cancelled.
#[test]
fn a2a_an_after_step_message_follows_the_completed_task() {
    let f = git::fixture();
    let inbox = FakeInbox::new();
    let server = steered_server(&f, &inbox, SteeringMode::AfterStep);
    let harness = a2a_fake::a2a_harness(&server, &f);
    let run = a2a_fake::run_a2a(&harness, &f, task("go"), with_inbox(&inbox));
    let done = completed(&run.result);
    assert_eq!(done.process_outcome, ProcessOutcome::Completed);
    assert_eq!(done.response.as_ref().unwrap().summary, "done", "the last task's envelope");
    assert_eq!(server.methods(), ["SendStreamingMessage", "SendStreamingMessage"]);
    let messages = sent_messages(&server);
    assert_eq!(messages[1]["referenceTaskIds"], json!(["task-1"]));
    assert_eq!(messages[1]["parts"][0]["text"], "Rename the module.");
    assert_eq!(inbox.taken(), ["m1"]);
}

// EAA-FR-RYPM: a task that ends in another way than `TASK_STATE_COMPLETED`
// leaves an `after_step` message queued.
#[test]
fn a2a_a_failed_task_leaves_the_after_step_message() {
    let f = git::fixture();
    let inbox = FakeInbox::new();
    let queue = inbox.clone();
    let server = a2a_fake::a2a_server(Box::new(move |call, _| match call.method.as_str() {
        "SendStreamingMessage" => {
            queue.push("m1", SteeringMode::AfterStep, "after");
            Reply::Events(vec![
                a2a_fake::task_event("task-1", "ctx-1", "TASK_STATE_WORKING"),
                a2a_fake::status_event("task-1", "ctx-1", "TASK_STATE_FAILED", None),
            ])
        }
        _ => Reply::Error(-32601),
    }));
    let harness = a2a_fake::a2a_harness(&server, &f);
    let run = a2a_fake::run_a2a(&harness, &f, task("go"), with_inbox(&inbox));
    assert_eq!(completed(&run.result).process_outcome, ProcessOutcome::NonZeroExit);
    assert!(inbox.taken().is_empty());
    assert_eq!(inbox.left(), ["m1"]);
    assert_eq!(server.methods(), ["SendStreamingMessage"]);
}
