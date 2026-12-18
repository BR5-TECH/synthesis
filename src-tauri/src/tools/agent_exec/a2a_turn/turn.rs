//! The connected part of an A2A turn: the exchange snapshot, the first call,
//! the stream and its resubscriptions, the stop, and the apply
//! (EAA-FR-QMBE, EAA-FR-HUVA, EAA-FR-RFKO, EAA-FR-XNRD, EAA-FR-SAVM,
//! EAA-FR-WZKG, EAA-FR-ZGLC, EAA-FR-UJOB, EAA-FR-KFLR, EAA-FR-OCTN,
//! EAA-FR-GVTB).

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::super::acp_turn::emit::{TurnEmitter, CHANNEL_AGENT, CHANNEL_EXECUTOR};
use super::super::acp_turn::stop::{Stop, StopCause};
use super::super::acp_turn::ProtocolCollaborators;
use super::super::descriptor::ActivityKind;
use super::super::live_turn::{SteeringInbox, SteeringMessage, SteeringWait};
use super::super::protocol::{self, SessionRef};
use super::super::{
    exchange_turn, launch_outcome, AgentExecution, AgentExecutionError, AgentExecutionRequest,
    ProcessOutcome, ProtocolLaunchFailure,
};
use super::message::{self, Target};
use super::outcome::{self, A2aEnd, StreamEnd};
use super::view::{self, TaskView};
use super::TRANSPORT;
use crate::log_fields;
use crate::logging::{LogLevel, LogSink};
use crate::protocol_exec::a2a::{
    A2aClient, A2aEndpoint, A2aError, A2aStream, StreamItem, TASK_NOT_CANCELABLE, TASK_NOT_FOUND,
    UNSUPPORTED_OPERATION, VERSION_NOT_SUPPORTED,
};
use crate::protocol_exec::acp::TransportError;

pub(super) const SEND: &str = "SendStreamingMessage";
const SUBSCRIBE: &str = "SubscribeToTask";
const GET: &str = "GetTask";
const CANCEL: &str = "CancelTask";

/// Everything the turn needs that the checks before it resolved.
pub(super) struct A2aPlan {
    pub backend_id: String,
    pub backend_name: String,
    pub endpoint: A2aEndpoint,
    /// EAA-FR-NPGZ: the skill the stage binding names.
    pub skill_id: Option<String>,
    pub directory: PathBuf,
    /// EAA-FR-SAVM: the session to continue.
    pub resume: Option<SessionRef>,
    pub started: Instant,
}

/// EAA-FR-KFLR: the pre-launch error of a call that ends the first call.
fn first_call_error(error: &A2aError) -> AgentExecutionError {
    let (code, message) = match error {
        A2aError::Rpc { code, .. } if *code == VERSION_NOT_SUPPORTED => {
            ("protocol_version_unsupported".to_string(), None)
        }
        A2aError::Rpc { code, .. } => {
            ("agent_error".to_string(), Some(format!("JSON-RPC error {code}")))
        }
        A2aError::Transport(TransportError::Tls(failure)) => (failure.wire(), None),
        A2aError::Transport(TransportError::Protocol(_) | TransportError::Closed) => {
            ("protocol_error".to_string(), None)
        }
        A2aError::Transport(other) => (other.kind().to_string(), None),
    };
    AgentExecutionError::ProtocolLaunchFailed(ProtocolLaunchFailure { code, message })
}

/// The kind of an error, for a log field. Never the agent's text.
fn error_kind(error: &A2aError) -> String {
    match error {
        A2aError::Rpc { code, .. } => format!("rpc_{code}"),
        A2aError::Transport(transport) => transport.kind().to_string(),
    }
}

/// Run `step` unless the turn stops first.
async fn unless_stopped<T>(stop: &Stop, step: impl std::future::Future<Output = T>) -> Option<T> {
    tokio::select! {
        biased;
        _ = stop.stopped() => None,
        value = step => Some(value),
    }
}

/// Open a stream and read its first event. A first event that is a JSON-RPC
/// error is the call's error (EAA-FR-KFLR).
pub(super) async fn start(
    client: &mut A2aClient,
    method: &str,
    params: Value,
) -> Result<(A2aStream, Option<StreamItem>), A2aError> {
    let mut stream = client.stream(method, params).await?;
    match stream.next().await {
        Ok(Some(StreamItem::Error { code, message })) => Err(A2aError::Rpc { code, message }),
        Ok(first) => Ok((stream, first)),
        Err(transport) => Err(A2aError::Transport(transport)),
    }
}

/// What the first call gave.
enum Opened {
    Stream(Box<A2aStream>, Option<StreamItem>),
    /// EAA-FR-WZKG: the server refused the context of a resumed turn.
    ResumeUnavailable,
}

/// GetTask answers a `Task`; a server that wraps it is read too.
fn task_of(result: &Value) -> &Value {
    result.get("task").filter(|t| t.is_object()).unwrap_or(result)
}

/// EAA-FR-QMBE, EAA-FR-SAVM, EAA-FR-WZKG: the first call of the turn.
async fn open(
    client: &mut A2aClient,
    request: &AgentExecutionRequest,
    plan: &A2aPlan,
    document: &[u8],
) -> Result<Opened, A2aError> {
    let contract = protocol::EXCHANGE_RESPONSE_CONTRACT.as_str();
    let kind = request.turn_kind;
    let skill = plan.skill_id.as_deref();
    let Some(resume) = &plan.resume else {
        let text = message::fresh_text(&request.task, contract);
        let params = message::build(&text, document, &Target::default(), kind, skill);
        let (stream, first) = start(client, SEND, params).await?;
        return Ok(Opened::Stream(Box::new(stream), first));
    };
    let text = message::resume_text(&request.task, contract);
    let context = resume.session_id.clone();
    let earlier = resume.continuation_token.clone();
    let refused = |code: i64| code == TASK_NOT_FOUND || code == UNSUPPORTED_OPERATION;
    if let Some(task_id) = &earlier {
        // EAA-FR-SAVM: a task in `TASK_STATE_INPUT_REQUIRED` gets the answers.
        let waiting = match client.call(GET, json!({ "id": task_id })).await {
            Ok(result) => {
                task_of(&result)["status"]["state"].as_str() == Some(view::INPUT_REQUIRED)
            }
            Err(A2aError::Rpc { code, .. }) if refused(code) => false,
            Err(error) => return Err(error),
        };
        if waiting {
            let target = Target {
                context_id: context.clone(),
                task_id: Some(task_id.clone()),
                reference_task_ids: Vec::new(),
            };
            let params = message::build(&text, document, &target, kind, skill);
            match start(client, SEND, params).await {
                Ok((stream, first)) => return Ok(Opened::Stream(Box::new(stream), first)),
                Err(A2aError::Rpc { code, .. }) if refused(code) => {}
                Err(error) => return Err(error),
            }
        }
    }
    // EAA-FR-WZKG: a new task in the same context, naming the earlier task.
    let target = Target {
        context_id: context,
        task_id: None,
        reference_task_ids: earlier.into_iter().collect(),
    };
    let params = message::build(&text, document, &target, kind, skill);
    match start(client, SEND, params).await {
        Ok((stream, first)) => Ok(Opened::Stream(Box::new(stream), first)),
        Err(A2aError::Rpc { code, .. }) if code != VERSION_NOT_SUPPORTED => {
            Ok(Opened::ResumeUnavailable)
        }
        Err(error) => Err(error),
    }
}

/// EAA-FR-GVTB: an event as an activity payload. A task's history holds the
/// messages this application sent, the task document among them, so it is
/// left out.
fn payload_of(result: &Value) -> String {
    let mut copy = result.clone();
    if let Some(task) = copy.get_mut("task").and_then(Value::as_object_mut) {
        task.remove("history");
    }
    copy.to_string()
}

/// How one stream ended.
enum Consumed {
    Settled,
    Closed,
    Stopped,
    /// EAA-FR-EJYQ: an `interrupt` steering message was taken from the inbox.
    Interrupted(SteeringMessage),
}

/// How the following of one task ended.
pub(super) enum Followed {
    End(StreamEnd),
    /// EAA-FR-EJYQ: the task is live, and this message stops it.
    Interrupted(SteeringMessage),
}

/// Ends when the wait ends; never where there is no wait.
async fn interrupted(wait: &mut Option<SteeringWait>) {
    match wait {
        Some(wait) => wait.await,
        None => std::future::pending().await,
    }
}

/// The turn's stream state, shared by the first stream and the
/// resubscriptions.
pub(super) struct Follow<'a, S: LogSink + Clone + Send + Sync + 'static> {
    pub emitter: &'a Arc<TurnEmitter<S>>,
    pub stop: &'a Stop,
    pub view: TaskView,
    /// RST: the author's messages to the live turn.
    pub inbox: Option<&'a dyn SteeringInbox>,
}

impl<S: LogSink + Clone + Send + Sync + 'static> Follow<'_, S> {
    /// EAA-FR-HUVA, EAA-FR-RFKO: one event becomes one activity. An event
    /// that does not parse is `unrecognized`, and the stream goes on.
    fn take(&mut self, item: StreamItem) -> bool {
        match item {
            StreamItem::Result(result) => {
                let observed = self.view.observe(&result);
                let emitter = self.emitter;
                emitter.set_context("task_id", self.view.task_id.as_deref().unwrap_or_default());
                emitter.set_context("state", self.view.state.as_deref().unwrap_or_default());
                if let Some(text) = &observed.text {
                    emitter.scan_message(&format!("{text}\n"));
                }
                emitter.emit(CHANNEL_AGENT, observed.kind, &observed.summary, &payload_of(&result));
                true
            }
            StreamItem::Unparsed => {
                let summary = "An event that does not parse as a JSON-RPC response";
                self.emitter.emit(CHANNEL_AGENT, ActivityKind::Unrecognized, summary, summary);
                true
            }
            StreamItem::Error { code, .. } => {
                let summary = format!("The agent sent the JSON-RPC error {code} on the stream");
                self.emitter.emit(CHANNEL_AGENT, ActivityKind::Diagnostic, &summary, &summary);
                false
            }
        }
    }

    /// Read `stream` until the task settles, the stream closes, or the turn
    /// stops.
    async fn consume(&mut self, stream: &mut A2aStream, first: Option<StreamItem>) -> Consumed {
        if let Some(first) = first {
            if !self.take(first) {
                return Consumed::Closed;
            }
        }
        let mut interrupt: Option<SteeringWait> = None;
        loop {
            if self.view.settled() {
                return Consumed::Settled;
            }
            // EAA-FR-EJYQ: an interrupt stops the live task, so it waits
            // until the stream names the task.
            if interrupt.is_none() && self.view.task_id.is_some() {
                interrupt = self.inbox.map(|inbox| inbox.interrupt_waits());
            }
            let next = tokio::select! {
                biased;
                _ = self.stop.stopped() => return Consumed::Stopped,
                _ = interrupted(&mut interrupt) => {
                    // RST-FR-TIYN: a message withdrawn after the wake is not
                    // sent, and the stream goes on.
                    match self.inbox.and_then(|inbox| inbox.take(false)) {
                        Some(message) => return Consumed::Interrupted(message),
                        None => {
                            interrupt = self.inbox.map(|inbox| inbox.interrupt_waits());
                            continue;
                        }
                    }
                }
                next = stream.next() => next,
            };
            match next {
                Ok(Some(item)) => {
                    if !self.take(item) {
                        return Consumed::Closed;
                    }
                }
                Ok(None) | Err(_) => return Consumed::Closed,
            }
        }
    }

    /// EAA-FR-ZGLC: follow the task to its end: the stream, at most three
    /// resubscriptions after the delays, and one `GetTask`.
    pub(super) async fn follow(
        &mut self,
        client: &mut A2aClient,
        mut stream: A2aStream,
        first: Option<StreamItem>,
        delays: &[Duration],
    ) -> Followed {
        match self.consume(&mut stream, first).await {
            Consumed::Settled => return Followed::End(StreamEnd::Settled),
            Consumed::Stopped => return Followed::End(StreamEnd::Stopped),
            Consumed::Interrupted(message) => return Followed::Interrupted(message),
            Consumed::Closed => {}
        }
        drop(stream);
        Followed::End(self.reopen(client, delays).await)
    }

    /// EAA-FR-ZGLC: the resubscriptions and the `GetTask` of a stream that
    /// closed early.
    async fn reopen(&mut self, client: &mut A2aClient, delays: &[Duration]) -> StreamEnd {
        let Some(task_id) = self.view.task_id.clone() else {
            return StreamEnd::Lost;
        };
        for delay in delays {
            if unless_stopped(self.stop, tokio::time::sleep(*delay)).await.is_none() {
                return StreamEnd::Stopped;
            }
            let params = json!({ "id": task_id });
            let opened = match unless_stopped(self.stop, start(client, SUBSCRIBE, params)).await {
                None => return StreamEnd::Stopped,
                Some(opened) => opened,
            };
            self.emitter.record(
                LogLevel::Warn,
                "a2a stream reopened",
                SUBSCRIBE,
                if opened.is_ok() { "subscribed" } else { "refused" },
                log_fields! {},
            );
            let Ok((mut again, first)) = opened else { continue };
            match self.consume(&mut again, first).await {
                Consumed::Settled => return StreamEnd::Settled,
                Consumed::Stopped => return StreamEnd::Stopped,
                // A resubscribed stream reads no inbox, so this does not
                // come. The message stays delivered and the stream ends.
                Consumed::Interrupted(_) => return StreamEnd::Lost,
                Consumed::Closed => {}
            }
        }
        let read = match unless_stopped(self.stop, client.call(GET, json!({ "id": task_id }))).await
        {
            None => return StreamEnd::Stopped,
            Some(read) => read,
        };
        if let Ok(result) = read {
            let _ = self.take(StreamItem::Result(json!({ "task": task_of(&result) })));
        }
        if self.view.settled() {
            StreamEnd::Settled
        } else {
            StreamEnd::Lost
        }
    }
}

/// Run the connected part of the turn.
pub(super) async fn run<S>(
    sink: &S,
    collaborators: &ProtocolCollaborators,
    request: AgentExecutionRequest,
    plan: A2aPlan,
) -> Result<AgentExecution, AgentExecutionError>
where
    S: LogSink + Clone + Send + Sync + 'static,
{
    let stop = Stop::new();
    let done = Arc::new(AtomicBool::new(false));
    let secrets: Vec<String> =
        plan.endpoint.bearer.iter().map(|b| b.expose().to_string()).collect();
    let emitter = Arc::new(
        TurnEmitter::new(
            sink.clone(),
            request.activity.clone(),
            request.durable_output.clone(),
            secrets.clone(),
            plan.backend_id.clone(),
            TRANSPORT,
            stop.clone(),
            request.turn_kind.announces_milestones(),
        )
        .with_activity_method("stream"),
    );
    emitter.set_context("task_id", "");
    emitter.set_context("state", "");
    let limit = Duration::from_millis(request.task.execution.timeout_ms);
    let watch = stop.watch(request.cancellation.clone(), limit, done.clone());
    let result = connected(collaborators, &request, &plan, &stop, &emitter, &secrets).await;
    done.store(true, Ordering::SeqCst);
    watch.abort();

    // EAC-FR-ZVRP: a durable failure is the turn's error.
    if let Some(mut failure) = emitter.take_durable_failure() {
        failure.container_removed = true;
        return Err(AgentExecutionError::DurableOutputFailed(failure));
    }
    let (level, outcome) = match &result {
        Ok(execution) => (LogLevel::Info, execution.process_outcome.as_str()),
        Err(error) => (LogLevel::Warn, error.kind()),
    };
    emitter.record(
        level,
        "a2a turn ended",
        SEND,
        outcome,
        log_fields! { "duration_ms" => plan.started.elapsed().as_millis() as u64 },
    );
    result
}

async fn connected<S>(
    collaborators: &ProtocolCollaborators,
    request: &AgentExecutionRequest,
    plan: &A2aPlan,
    stop: &Stop,
    emitter: &Arc<TurnEmitter<S>>,
    secrets: &[String],
) -> Result<AgentExecution, AgentExecutionError>
where
    S: LogSink + Clone + Send + Sync + 'static,
{
    let started = plan.started;
    let stopped_early = |stop: &Stop| match stop.cause() {
        Some(StopCause::TimedOut) => AgentExecution {
            process_outcome: ProcessOutcome::Timeout,
            ..launch_outcome::cancelled_before_launch(started)
        },
        _ => launch_outcome::cancelled_before_launch(started),
    };
    // EAC-FR-34: the invocation names the backend and the transport, never the
    // URL, a header, or the task (EAA-FR-GVTB).
    let invocation = format!(
        "{TRANSPORT} {} · {}",
        plan.backend_name,
        if plan.resume.is_some() { "resume" } else { SEND },
    );
    emitter.emit(CHANNEL_EXECUTOR, ActivityKind::Invocation, &invocation, &invocation);
    emitter.record(LogLevel::Info, "a2a turn started", SEND, "started", log_fields! {});

    // EAA-FR-OCTN: the exchange branch, before the first call.
    let ticket =
        exchange_turn::prepare(&emitter.log, request.exchange.as_ref(), &plan.directory).await?;
    let pushed = exchange_turn::pushed_summary(&ticket);
    emitter.emit(CHANNEL_EXECUTOR, ActivityKind::Exchange, &pushed, &pushed);
    // EAA-FR-LJAW, EAA-FR-NPGZ: the document, checked against the limits.
    let document = exchange_turn::exchange_document(&request.task, &ticket)
        .map_err(AgentExecutionError::RequestTooLarge)?;
    if stop.cause().is_some() {
        return Ok(stopped_early(stop));
    }

    let endpoint = A2aEndpoint {
        url: plan.endpoint.url.clone(),
        tenant: plan.endpoint.tenant.clone(),
        bearer: plan
            .endpoint
            .bearer
            .as_ref()
            .map(|b| crate::agentic::SecretString::new(b.expose().to_string())),
    };
    let mut client = A2aClient::new(endpoint, collaborators.a2a_request_limit)
        .map_err(|e| first_call_error(&e))?;
    let opened = match unless_stopped(stop, open(&mut client, request, plan, &document)).await {
        None => return Ok(stopped_early(stop)),
        Some(Ok(opened)) => opened,
        Some(Err(error)) => {
            emitter.record(
                LogLevel::Warn,
                "a2a first call failed",
                SEND,
                &error_kind(&error),
                log_fields! {},
            );
            return Err(first_call_error(&error));
        }
    };
    let (stream, first) = match opened {
        Opened::Stream(stream, first) => (*stream, first),
        Opened::ResumeUnavailable => {
            emitter.record(
                LogLevel::Info,
                "a2a agent refused the context",
                SEND,
                "resume_unavailable",
                log_fields! {},
            );
            return Ok(launch_outcome::resume_unavailable(started));
        }
    };

    let mut follow =
        Follow { emitter, stop, view: TaskView::default(), inbox: request.steering.as_deref() };
    let followed =
        follow.follow(&mut client, stream, first, &collaborators.a2a_resubscribe_delays).await;
    let end = super::steer::steered(
        &mut client,
        &mut follow,
        followed,
        super::steer::Steering {
            collaborators,
            document: &document,
            turn_kind: request.turn_kind,
            skill_id: plan.skill_id.as_deref(),
        },
    )
    .await;
    emitter.flush_message();
    if end == StreamEnd::Stopped {
        cancel(&mut client, &follow.view, emitter, collaborators.a2a_cancel_grace).await;
    }
    let refs: Vec<&str> = secrets.iter().map(String::as_str).collect();
    let execution = outcome::execution(
        A2aEnd {
            view: &follow.view,
            end,
            stop: stop.cause(),
            backend_id: &plan.backend_id,
            contract: request.task.result_contract,
            started,
        },
        &refs,
    );
    emitter.record(
        LogLevel::Info,
        "a2a stream ended",
        SEND,
        match end {
            StreamEnd::Settled => "settled",
            StreamEnd::Lost => outcome::STREAM_LOST,
            StreamEnd::Stopped => "stopped",
        },
        log_fields! {},
    );

    // EAA-FR-OCTN: a completed work-kind turn applies the branch.
    let applied = exchange_turn::apply(
        &emitter.log,
        request.exchange.as_ref(),
        &ticket,
        &plan.directory,
        request.turn_kind,
        &execution,
    )
    .await?;
    if let Some(applied) = applied {
        let fetched = exchange_turn::fetched_summary(&ticket, &applied);
        emitter.emit(CHANNEL_EXECUTOR, ActivityKind::Exchange, &fetched, &fetched);
        let written = exchange_turn::applied_summary(&ticket, &applied);
        emitter.emit(CHANNEL_EXECUTOR, ActivityKind::Exchange, &written, &written);
    }
    Ok(execution)
}

/// EAA-FR-UJOB: `CancelTask` for the live task, waited for at most `grace`.
/// `TaskNotCancelableError` is logged and ignored.
pub(super) async fn cancel<S: LogSink + Clone + Send + Sync + 'static>(
    client: &mut A2aClient,
    view: &TaskView,
    emitter: &Arc<TurnEmitter<S>>,
    grace: Duration,
) {
    let Some(task_id) = view.task_id.clone() else { return };
    let answer = tokio::time::timeout(grace, client.call(CANCEL, json!({ "id": task_id }))).await;
    let outcome = match &answer {
        Ok(Ok(_)) => "cancel_sent".to_string(),
        Ok(Err(A2aError::Rpc { code, .. })) if *code == TASK_NOT_CANCELABLE => {
            "task_not_cancelable".to_string()
        }
        Ok(Err(error)) => error_kind(error),
        Err(_) => "timed_out".to_string(),
    };
    emitter.record(LogLevel::Info, "a2a task cancel asked", CANCEL, &outcome, log_fields! {});
}

#[cfg(test)]
mod tests {
    use super::*;

    // EAA-FR-KFLR: each first-call error maps to its pre-launch code.
    #[test]
    fn first_call_errors_map_to_pre_launch_codes() {
        let code = |error: A2aError| match first_call_error(&error) {
            AgentExecutionError::ProtocolLaunchFailed(failure) => failure.code,
            other => panic!("{other:?}"),
        };
        assert_eq!(
            code(A2aError::Rpc { code: VERSION_NOT_SUPPORTED, message: "x".into() }),
            "protocol_version_unsupported"
        );
        assert_eq!(code(A2aError::Rpc { code: -32603, message: "x".into() }), "agent_error");
        assert_eq!(code(A2aError::Transport(TransportError::Rejected)), "rejected");
        assert_eq!(code(A2aError::Transport(TransportError::Unreachable)), "unreachable");
        assert_eq!(code(A2aError::Transport(TransportError::TimedOut)), "timed_out");
        assert_eq!(code(A2aError::Transport(TransportError::Protocol("x"))), "protocol_error");
    }

    // EAA-FR-GVTB: a task's history, which holds the task document, is not
    // in an activity payload.
    #[test]
    fn a_task_payload_leaves_out_the_history() {
        let result = json!({ "task": { "id": "t", "history": [{ "parts": [{ "data": { "secret": 1 } }] }] } });
        let payload = payload_of(&result);
        assert!(!payload.contains("history"));
        assert!(payload.contains("\"id\":\"t\""));
    }
}
