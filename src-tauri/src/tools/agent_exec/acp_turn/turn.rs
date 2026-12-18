//! The connected part of an ACP turn: connect, `initialize`, the session, the
//! prompt, the stop, and the close (EAP-FR-UTRW, EAP-FR-DOAB, EAP-FR-AUNE,
//! EAP-FR-MVLQ, EAP-FR-HCSR, EAP-FR-NLZD, EAP-FR-BTUF, EAP-FR-ZEWQ,
//! EAP-FR-ELSH, EAP-FR-QJIB).

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::super::descriptor::ActivityKind;
use super::super::live_turn::{SteeringInbox, SteeringMessage, SteeringWait};
use super::super::protocol::{self, LIMIT_STDERR};
use super::super::runtime::CapturedStream;
use super::super::{AgentExecution, AgentExecutionError, AgentExecutionRequest, ProcessOutcome};
use super::client::{AcpClient, TurnState};
use super::emit::{TurnEmitter, CHANNEL_EXECUTOR, CHANNEL_STDERR};
use super::outcome::{self, PromptEnd, TurnEnd};
use super::served_fs::ServedWorkspace;
use super::stop::{Stop, StopCause};
use super::terminals::{TerminalPlace, Terminals};
use super::{launch_failed, ProtocolCollaborators};
use crate::agent_protocols::PermissionPolicy;
use crate::agentic::SecretString;
use crate::log_fields;
use crate::logging::{LogLevel, LogSink};
use crate::protocol_exec::acp::connect::{AcpConnector, AcpEndpoint};
use crate::protocol_exec::acp::exec::{TerminalContainerLauncher, TerminalContainerSpec};
use crate::protocol_exec::acp::initialize::{initialize, AgentInitialize, InitializeError};
use crate::protocol_exec::acp::jsonrpc::{JsonRpcConnection, RpcError};
use crate::protocol_exec::acp::TransportError;

/// Everything the turn needs that the checks before it resolved.
pub(super) struct TurnPlan {
    pub backend_id: String,
    pub backend_name: String,
    pub transport: &'static str,
    pub endpoint: AcpEndpoint,
    pub bearer: Option<SecretString>,
    pub policy: PermissionPolicy,
    /// EAP-FR-DOAB: whether a terminal image is known.
    pub terminal_known: bool,
    /// EAP-FR-SKNF, EAP-FR-DOAB: the backend moves code through the exchange
    /// branch, and the client serves no file and no terminal.
    pub git_branch: bool,
    /// EAP-FR-SKNF: the exchange branch the turn pushed before `initialize`.
    pub ticket: Option<crate::git_exchange::ExchangeTicket>,
    /// EAP-FR-JHGK: the terminal launcher and container of a remote turn.
    pub remote_terminals: Option<(Box<dyn TerminalContainerLauncher>, TerminalContainerSpec)>,
    pub host_directory: PathBuf,
    /// EAP-FR-MVLQ: the workspace root.
    pub root: String,
    /// EAP-FR-HCSR: the task document, as a CLI gets it on stdin.
    pub document: Vec<u8>,
    /// EAP-FR-NLZD: the session to resume.
    pub resume: Option<String>,
    pub started: Instant,
}

/// EAP-FR-ELSH: the pre-launch code of a transport failure, and the message
/// of an image that could not start.
fn transport_failure(error: &TransportError) -> AgentExecutionError {
    match error {
        TransportError::ImageUnavailable(message) => {
            launch_failed("image_unavailable", Some(message.clone()))
        }
        TransportError::Tls(failure) => launch_failed(failure.wire(), None),
        TransportError::Closed | TransportError::Protocol(_) => {
            launch_failed("protocol_error", None)
        }
        other => launch_failed(other.kind(), None),
    }
}

/// EAP-FR-DOAB: the client capabilities of a turn. A `served_workspace`
/// turn serves the file system, and a terminal where its image is known. A
/// `git_branch` turn serves neither.
fn client_capabilities(terminal: bool, served: bool) -> Value {
    json!({
        "fs": { "readTextFile": served, "writeTextFile": served },
        "terminal": terminal && served,
    })
}

/// EAP-FR-HCSR: the two text blocks of a fresh prompt.
fn prompt_blocks(instruction: &str, contract: &str, document: &[u8]) -> Value {
    let lead = format!("{instruction}\n\n{contract}");
    json!([
        { "type": "text", "text": lead },
        { "type": "text", "text": String::from_utf8_lossy(document) },
    ])
}

/// What ended the work before the first prompt.
enum Early {
    /// A pre-launch error.
    Error(AgentExecutionError),
    /// A result with no prompt: a resume that cannot continue, or a session
    /// the agent refused.
    Result(Box<AgentExecution>),
    /// The turn stopped.
    Stopped,
}

/// Run `step` unless the turn stops first.
async fn unless_stopped<T>(stop: &Stop, step: impl std::future::Future<Output = T>) -> Option<T> {
    tokio::select! {
        biased;
        _ = stop.stopped() => None,
        value = step => Some(value),
    }
}

/// The stderr lines of an `acp_stdio` agent become `diagnostic` activities
/// and the result's stderr (EAP-FR-QJIB).
fn pump_stderr<S: LogSink + Clone + Send + Sync + 'static>(
    lines: Option<tokio::sync::mpsc::Receiver<String>>,
    emitter: Arc<TurnEmitter<S>>,
    held: Arc<Mutex<CapturedStream>>,
) -> Option<tokio::task::JoinHandle<()>> {
    let mut lines = lines?;
    Some(tokio::spawn(async move {
        while let Some(line) = lines.recv().await {
            let masked = emitter.mask(&line);
            {
                let mut held = held.lock().unwrap_or_else(|e| e.into_inner());
                if held.bytes.len() + masked.len() + 1 > LIMIT_STDERR {
                    held.truncated = true;
                } else {
                    held.bytes.extend_from_slice(masked.as_bytes());
                    held.bytes.push(b'\n');
                }
            }
            emitter.emit(CHANNEL_STDERR, ActivityKind::Diagnostic, &masked, &masked);
        }
    }))
}

/// A refused session call: `auth_required` (EAP-FR-AUNE), or the agent's own
/// words.
fn refused_session(code: i64, message: &str, secrets: &[&str], started: Instant) -> AgentExecution {
    let failure = if code == outcome::AUTH_REQUIRED_CODE {
        outcome::AUTH_REQUIRED_FAILURE.to_string()
    } else {
        format!("the agent refused the session: {message}")
    };
    AgentExecution {
        process_outcome: ProcessOutcome::NonZeroExit,
        exit_code: None,
        response: None,
        stdout: CapturedStream::default(),
        stderr: CapturedStream::default(),
        duration_ms: started.elapsed().as_millis() as u64,
        resume_unavailable: false,
        session: None,
        refusal: None,
        vendor_failure: protocol::vendor_failure_line(&failure, secrets),
        container_removed: true,
    }
}

/// EAP-FR-MVLQ, EAP-FR-NLZD: open the session. `Ok` is the session id.
async fn open_session<S: LogSink + Clone + Send + Sync + 'static>(
    connection: &mut JsonRpcConnection,
    state: &TurnState<S>,
    agent: &AgentInitialize,
    plan: &TurnPlan,
    limit: Duration,
    secrets: &[&str],
) -> Result<String, Early> {
    let emitter = &state.emitter;
    let Some(session_id) = &plan.resume else {
        let params = json!({ "cwd": plan.root, "mcpServers": [] });
        return match unless_stopped(&state.stop, connection.request("session/new", params, limit))
            .await
        {
            None => Err(Early::Stopped),
            Some(Ok(result)) => match result.get("sessionId").and_then(Value::as_str) {
                Some(id) if !id.is_empty() => Ok(id.to_string()),
                _ => Err(Early::Error(launch_failed("protocol_error", None))),
            },
            Some(Err(RpcError::Remote { code, message })) => {
                emitter.record(
                    LogLevel::Warn,
                    "acp session refused",
                    "session/new",
                    "refused",
                    log_fields! { "code" => code },
                );
                Err(Early::Result(Box::new(refused_session(code, &message, secrets, plan.started))))
            }
            Some(Err(RpcError::Transport(error))) => Err(Early::Error(transport_failure(&error))),
        };
    };
    // EAP-FR-NLZD: `session/resume` where declared, else `session/load`.
    let method = if agent.resume_session {
        "session/resume"
    } else if agent.load_session {
        "session/load"
    } else {
        emitter.record(
            LogLevel::Info,
            "acp agent cannot resume a session",
            "session/resume",
            "resume_unavailable",
            log_fields! {},
        );
        return Err(Early::Result(Box::new(super::super::launch_outcome::resume_unavailable(
            plan.started,
        ))));
    };
    let params = json!({ "sessionId": session_id, "cwd": plan.root, "mcpServers": [] });
    state.replaying.store(method == "session/load", Ordering::SeqCst);
    let answer = unless_stopped(&state.stop, connection.request(method, params, limit)).await;
    state.replaying.store(false, Ordering::SeqCst);
    match answer {
        None => Err(Early::Stopped),
        Some(Ok(_)) => Ok(session_id.clone()),
        Some(Err(RpcError::Remote { code, .. })) => {
            emitter.record(
                LogLevel::Info,
                "acp agent refused the session",
                method,
                "resume_unavailable",
                log_fields! { "code" => code },
            );
            Err(Early::Result(Box::new(super::super::launch_outcome::resume_unavailable(
                plan.started,
            ))))
        }
        Some(Err(RpcError::Transport(error))) => Err(Early::Error(transport_failure(&error))),
    }
}

/// What ended the wait for a prompt.
enum Waited {
    End(PromptEnd),
    /// EAP-FR-VAPX: an `interrupt` steering message was taken from the inbox.
    Interrupt(SteeringMessage),
}

/// Wait for the response to request `id`, handling what the agent sends on
/// the way. With `stop`, the wait also ends when the turn stops. With
/// `inbox`, it also ends when an `interrupt` message is queued.
async fn await_prompt(
    connection: &mut JsonRpcConnection,
    id: u64,
    stop: Option<&Stop>,
    inbox: Option<&dyn SteeringInbox>,
) -> Waited {
    let mut interrupt = inbox.map(|inbox| inbox.interrupt_waits());
    loop {
        let message = tokio::select! {
            biased;
            _ = stopped(stop) => return Waited::End(PromptEnd::Stopped),
            _ = interrupted(&mut interrupt) => {
                // RST-FR-TIYN: a message withdrawn after the wake is not
                // sent, and the prompt goes on.
                match inbox.and_then(|inbox| inbox.take(false)) {
                    Some(message) => return Waited::Interrupt(message),
                    None => {
                        interrupt = inbox.map(|inbox| inbox.interrupt_waits());
                        continue;
                    }
                }
            }
            message = connection.next_message() => message,
        };
        let message = match message {
            Ok(Some(message)) => message,
            Ok(None) | Err(_) => return Waited::End(PromptEnd::Lost),
        };
        match connection.handle(message, id).await {
            Ok(None) => {}
            Ok(Some(Ok(result))) => {
                return Waited::End(PromptEnd::Returned(outcome::stop_reason(&result)))
            }
            Ok(Some(Err(RpcError::Remote { message, .. }))) => {
                return Waited::End(PromptEnd::Refused(message))
            }
            Ok(Some(Err(RpcError::Transport(_)))) | Err(_) => return Waited::End(PromptEnd::Lost),
        }
    }
}

/// Ends when the turn stops; never where there is no stop.
async fn stopped(stop: Option<&Stop>) {
    match stop {
        Some(stop) => stop.stopped().await,
        None => std::future::pending().await,
    }
}

/// Ends when the wait ends; never where there is no wait.
async fn interrupted(wait: &mut Option<SteeringWait>) {
    match wait {
        Some(wait) => wait.await,
        None => std::future::pending().await,
    }
}

/// The wait for a prompt that must return: no stop and no interrupt.
async fn until_returned(connection: &mut JsonRpcConnection, id: u64) -> PromptEnd {
    match await_prompt(connection, id, None, None).await {
        Waited::End(end) => end,
        Waited::Interrupt(_) => PromptEnd::Lost,
    }
}

/// What one prompt of a turn gave.
pub(super) enum Prompted {
    End(PromptEnd),
    /// EAP-FR-VAPX: the prompt was stopped for this message, and returned
    /// with this end.
    Interrupted(SteeringMessage, PromptEnd),
}

/// EAP-FR-HCSR, EAP-FR-BTUF, EAP-FR-VAPX: send the prompt and wait for its
/// end. A stop sends `session/cancel` and waits at most the grace for the
/// prompt to return. An `interrupt` message sends `session/cancel` and waits
/// for the prompt to return.
pub(super) async fn prompt(
    connection: &mut JsonRpcConnection,
    stop: &Stop,
    session_id: &str,
    blocks: Value,
    grace: Duration,
    inbox: Option<&dyn SteeringInbox>,
) -> Prompted {
    let params = json!({ "sessionId": session_id, "prompt": blocks });
    let Ok(id) = connection.start_request("session/prompt", params).await else {
        return Prompted::End(PromptEnd::Lost);
    };
    let steering = match await_prompt(connection, id, Some(stop), inbox).await {
        Waited::End(PromptEnd::Stopped) => None,
        Waited::End(other) => return Prompted::End(other),
        Waited::Interrupt(message) => Some(message),
    };
    if connection.notify("session/cancel", json!({ "sessionId": session_id })).await.is_err() {
        return match steering {
            Some(message) => Prompted::Interrupted(message, PromptEnd::Lost),
            None => Prompted::End(PromptEnd::Stopped),
        };
    }
    if let Some(message) = steering {
        // EAP-FR-VAPX: wait for the live prompt to return. A stop on the way
        // keeps the grace of EAP-FR-BTUF.
        let end = match await_prompt(connection, id, Some(stop), None).await {
            Waited::End(PromptEnd::Stopped) => {
                match tokio::time::timeout(grace, until_returned(connection, id)).await {
                    Ok(PromptEnd::Returned(reason)) => PromptEnd::Returned(reason),
                    _ => PromptEnd::Stopped,
                }
            }
            Waited::End(end) => end,
            Waited::Interrupt(_) => PromptEnd::Lost,
        };
        return Prompted::Interrupted(message, end);
    }
    match tokio::time::timeout(grace, until_returned(connection, id)).await {
        Ok(PromptEnd::Returned(reason)) => Prompted::End(PromptEnd::Returned(reason)),
        _ => Prompted::End(PromptEnd::Stopped),
    }
}

/// EAP-FR-ZEWQ: `session/close` where the agent declares it, then the close
/// of the transport and of every terminal.
async fn close(
    connection: &mut JsonRpcConnection,
    terminals: &tokio::sync::Mutex<Terminals>,
    session: Option<(&str, bool)>,
    collaborators: &ProtocolCollaborators,
) {
    if let Some((session_id, true)) = session {
        let params = json!({ "sessionId": session_id });
        let _ = connection.request("session/close", params, collaborators.session_limit).await;
    }
    // A request of the agent that still waits can hold the terminals, so it
    // is cancelled before they close.
    connection.abandon_requests().await;
    terminals.lock().await.close().await;
    let _ = tokio::time::timeout(collaborators.close_limit, connection.close()).await;
}

/// Run the connected part of the turn.
pub(super) async fn run<S>(
    sink: &S,
    collaborators: &ProtocolCollaborators,
    connector: &dyn AcpConnector,
    request: AgentExecutionRequest,
    mut plan: TurnPlan,
) -> Result<AgentExecution, AgentExecutionError>
where
    S: LogSink + Clone + Send + Sync + 'static,
{
    let stop = Stop::new();
    let done = Arc::new(AtomicBool::new(false));
    let bearer_text = plan.bearer.as_ref().map(|b| b.expose().to_string());
    let emitter = Arc::new(TurnEmitter::new(
        sink.clone(),
        request.activity.clone(),
        request.durable_output.clone(),
        bearer_text.iter().cloned().collect(),
        plan.backend_id.clone(),
        plan.transport,
        stop.clone(),
        request.turn_kind.announces_milestones(),
    ));
    let limit = Duration::from_millis(request.task.execution.timeout_ms);
    let watch = stop.watch(request.cancellation.clone(), limit, done.clone());
    let mut result =
        connected(collaborators, connector, &request, &mut plan, &stop, &emitter).await;
    done.store(true, Ordering::SeqCst);
    watch.abort();

    // EAP-FR-SKNF: a completed work-kind turn applies the exchange branch.
    if let (Some(ticket), Ok(execution)) = (&plan.ticket, &result) {
        match super::super::exchange_turn::apply(
            sink,
            request.exchange.as_ref(),
            ticket,
            &plan.host_directory,
            request.turn_kind,
            execution,
        )
        .await
        {
            Ok(Some(applied)) => {
                let fetched = super::super::exchange_turn::fetched_summary(ticket, &applied);
                emitter.emit(CHANNEL_EXECUTOR, ActivityKind::Exchange, &fetched, &fetched);
                let written = super::super::exchange_turn::applied_summary(ticket, &applied);
                emitter.emit(CHANNEL_EXECUTOR, ActivityKind::Exchange, &written, &written);
            }
            Ok(None) => {}
            Err(error) => result = Err(error),
        }
    }

    // EAC-FR-ZVRP: a durable failure is the turn's error, after the close.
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
        "acp turn ended",
        "session/prompt",
        outcome,
        log_fields! { "duration_ms" => plan.started.elapsed().as_millis() as u64 },
    );
    result
}

async fn connected<S>(
    collaborators: &ProtocolCollaborators,
    connector: &dyn AcpConnector,
    request: &AgentExecutionRequest,
    plan: &mut TurnPlan,
    stop: &Stop,
    emitter: &Arc<TurnEmitter<S>>,
) -> Result<AgentExecution, AgentExecutionError>
where
    S: LogSink + Clone + Send + Sync + 'static,
{
    let started = plan.started;
    let stopped_early = |stop: &Stop| match stop.cause() {
        Some(StopCause::TimedOut) => AgentExecution {
            process_outcome: ProcessOutcome::Timeout,
            ..super::super::launch_outcome::cancelled_before_launch(started)
        },
        _ => super::super::launch_outcome::cancelled_before_launch(started),
    };

    // EAC-FR-34: the invocation, before the connection. It names the backend
    // and the transport, never a URL, a header, or the task (EAP-FR-QWOG).
    let invocation = format!(
        "{} {} · initialize, {}",
        plan.transport,
        plan.backend_name,
        if plan.resume.is_some() { "resume" } else { "session/new" },
    );
    emitter.emit(CHANNEL_EXECUTOR, ActivityKind::Invocation, &invocation, &invocation);
    emitter.record(LogLevel::Info, "acp turn started", "initialize", "started", log_fields! {});

    // EAP-FR-SKNF: the exchange branch, before `initialize`, and the task
    // document that names it.
    if plan.git_branch {
        let ticket = super::super::exchange_turn::prepare(
            &emitter.log,
            request.exchange.as_ref(),
            &plan.host_directory,
        )
        .await?;
        let pushed = super::super::exchange_turn::pushed_summary(&ticket);
        emitter.emit(CHANNEL_EXECUTOR, ActivityKind::Exchange, &pushed, &pushed);
        plan.document = super::super::exchange_turn::exchange_document(&request.task, &ticket)
            .map_err(AgentExecutionError::RequestTooLarge)?;
        plan.ticket = Some(ticket);
        if stop.cause().is_some() {
            return Ok(stopped_early(stop));
        }
    }

    let connect_limit = match plan.endpoint {
        AcpEndpoint::Stdio { .. } => collaborators.stdio_connect_limit,
        _ => collaborators.remote_connect_limit,
    };
    let opened = unless_stopped(
        stop,
        connector.open(&plan.endpoint, bearer_copy(&plan.bearer), connect_limit),
    )
    .await;
    let mut transport = match opened {
        None => return Ok(stopped_early(stop)),
        Some(Ok(transport)) => transport,
        Some(Err(error)) => {
            emitter.record(
                LogLevel::Warn,
                "acp transport could not open",
                "connect",
                error.kind(),
                log_fields! {},
            );
            return Err(transport_failure(&error));
        }
    };

    // EAP-FR-JHGK: where the commands of the turn run.
    let place = match (transport.command_runner(), plan.remote_terminals.take()) {
        (Some(exec), _) => TerminalPlace::Agent(exec),
        (None, Some((launcher, spec))) => TerminalPlace::Remote { launcher, spec, started: None },
        (None, None) => TerminalPlace::None,
    };
    let stderr_held = Arc::new(Mutex::new(CapturedStream::default()));
    let stderr_pump = pump_stderr(transport.take_stderr(), emitter.clone(), stderr_held.clone());
    let workspace = match ServedWorkspace::new(&plan.host_directory, plan.root.clone()) {
        Ok(workspace) => workspace,
        Err(kind) => {
            // The kind of the failure alone: the error names no path.
            emitter.record(
                LogLevel::Error,
                "acp served workspace could not open",
                "connect",
                "directory_inaccessible",
                log_fields! { "error" => kind },
            );
            transport.close().await;
            return Err(AgentExecutionError::ExecutionDirectoryInvalid(
                super::super::DirectoryProblem::Inaccessible,
            ));
        }
    };
    let state = Arc::new(TurnState {
        emitter: emitter.clone(),
        stop: stop.clone(),
        workspace,
        terminals: tokio::sync::Mutex::new(Terminals::new(place)),
        root: plan.root.clone(),
        policy: plan.policy,
        desk: request.permissions.clone(),
        answer: Mutex::new(Default::default()),
        replaying: AtomicBool::new(false),
        served: !plan.git_branch,
    });
    let mut connection =
        JsonRpcConnection::new(transport, Box::new(AcpClient { state: state.clone() }));

    let early = handshake(collaborators, &mut connection, &state, plan, stop, connect_limit).await;
    let (agent, session_id) = match early {
        Ok(ready) => ready,
        Err(early) => {
            close(&mut connection, &state.terminals, None, collaborators).await;
            finish_stderr(stderr_pump).await;
            return match early {
                Early::Error(error) => Err(error),
                Early::Result(execution) => Ok(*execution),
                Early::Stopped => Ok(stopped_early(stop)),
            };
        }
    };
    connection.bind_session(&session_id);
    emitter.record(LogLevel::Info, "acp session open", "session/new", "open", log_fields! {});

    // EAP-FR-HCSR: one prompt with the two text blocks, then one prompt for
    // each steering message (EAP-FR-VAPX, EAP-FR-IQKG).
    let contract = match plan.git_branch {
        true => protocol::EXCHANGE_RESPONSE_CONTRACT.as_str(),
        false => protocol::RESPONSE_CONTRACT.as_str(),
    };
    let blocks = prompt_blocks(&request.task.instruction, contract, &plan.document);
    let end = super::steer::prompts(
        &mut connection,
        &state,
        &session_id,
        blocks,
        collaborators.cancel_grace,
        request.steering.as_deref(),
    )
    .await;
    let lost = end == PromptEnd::Lost;
    emitter.record(
        if lost { LogLevel::Warn } else { LogLevel::Info },
        "acp prompt ended",
        "session/prompt",
        match &end {
            PromptEnd::Returned(_) => "returned",
            PromptEnd::Refused(_) => "refused",
            PromptEnd::Lost => outcome::CONNECTION_LOST,
            PromptEnd::Stopped => "stopped",
        },
        log_fields! {
            "stop_reason" => match &end {
                PromptEnd::Returned(reason) => reason.as_str(),
                _ => "",
            },
        },
    );
    let declared_close = !lost && agent.close_session;
    close(&mut connection, &state.terminals, Some((&session_id, declared_close)), collaborators)
        .await;
    finish_stderr(stderr_pump).await;

    let answer = state.take_answer();
    let stderr = std::mem::take(&mut *stderr_held.lock().unwrap_or_else(|e| e.into_inner()));
    let secrets: Vec<String> = plan.bearer.iter().map(|b| b.expose().to_string()).collect();
    let refs: Vec<&str> = secrets.iter().map(String::as_str).collect();
    let end = match end {
        PromptEnd::Refused(message) => PromptEnd::Refused(emitter.mask(&message)),
        other => other,
    };
    Ok(outcome::execution(
        TurnEnd {
            prompt: end,
            stop: stop.cause(),
            answer: answer.text,
            answer_truncated: answer.truncated,
            stderr,
            session: outcome::session_ref(&session_id, &plan.backend_id),
            contract: request.task.result_contract,
            started,
        },
        &refs,
    ))
}

/// EAP-FR-UTRW, EAP-FR-DOAB: `initialize`, then the session.
async fn handshake<S>(
    collaborators: &ProtocolCollaborators,
    connection: &mut JsonRpcConnection,
    state: &TurnState<S>,
    plan: &TurnPlan,
    stop: &Stop,
    connect_limit: Duration,
) -> Result<(AgentInitialize, String), Early>
where
    S: LogSink + Clone + Send + Sync + 'static,
{
    let emitter = &state.emitter;
    let capabilities = client_capabilities(plan.terminal_known, !plan.git_branch);
    let answer =
        match unless_stopped(stop, initialize(connection, capabilities, connect_limit)).await {
            None => return Err(Early::Stopped),
            Some(answer) => answer,
        };
    let agent = match answer {
        Ok(agent) => agent,
        Err(InitializeError::VersionUnsupported(version)) => {
            emitter.record(
                LogLevel::Warn,
                "acp agent speaks another protocol version",
                "initialize",
                "protocol_version_unsupported",
                log_fields! { "version" => version },
            );
            return Err(Early::Error(launch_failed("protocol_version_unsupported", None)));
        }
        Err(InitializeError::Transport(error)) => {
            emitter.record(
                LogLevel::Warn,
                "acp initialize failed",
                "initialize",
                error.kind(),
                log_fields! {},
            );
            return Err(Early::Error(transport_failure(&error)));
        }
    };
    let secrets: Vec<String> = plan.bearer.iter().map(|b| b.expose().to_string()).collect();
    let refs: Vec<&str> = secrets.iter().map(String::as_str).collect();
    let session =
        open_session(connection, state, &agent, plan, collaborators.session_limit, &refs).await?;
    Ok((agent, session))
}

/// The bearer for one open. The secret type is not `Clone`, so that a copy
/// is always made on purpose.
fn bearer_copy(bearer: &Option<SecretString>) -> Option<SecretString> {
    bearer.as_ref().map(|b| SecretString::new(b.expose().to_string()))
}

async fn finish_stderr(pump: Option<tokio::task::JoinHandle<()>>) {
    if let Some(pump) = pump {
        // The pump ends when the transport closes its stderr.
        let _ = tokio::time::timeout(Duration::from_secs(5), pump).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // EAP-FR-DOAB: the client declares the file system, and a terminal only
    // where a terminal image is known.
    #[test]
    fn the_client_capabilities_follow_the_terminal_image() {
        let with = client_capabilities(true, true);
        assert_eq!(with["fs"]["readTextFile"], true);
        assert_eq!(with["fs"]["writeTextFile"], true);
        assert_eq!(with["terminal"], true);
        assert_eq!(client_capabilities(false, true)["terminal"], false);
        assert_eq!(with.as_object().unwrap().len(), 2, "no other capability");
    }

    // EAP-FR-DOAB: a `git_branch` turn declares no file system and no
    // terminal, whatever image is known.
    #[test]
    fn a_git_branch_turn_declares_nothing() {
        let none = client_capabilities(true, false);
        assert_eq!(none["fs"]["readTextFile"], false);
        assert_eq!(none["fs"]["writeTextFile"], false);
        assert_eq!(none["terminal"], false);
    }

    // EAP-FR-HCSR: two text blocks: the instruction with the response
    // contract, and the task document.
    #[test]
    fn a_fresh_prompt_has_two_text_blocks() {
        let blocks = prompt_blocks(
            "Fix the bug.",
            protocol::RESPONSE_CONTRACT.as_str(),
            br#"{"protocol_version":1}"#,
        );
        let blocks = blocks.as_array().unwrap();
        assert_eq!(blocks.len(), 2);
        assert!(blocks.iter().all(|b| b["type"] == "text"));
        let lead = blocks[0]["text"].as_str().unwrap();
        assert!(lead.starts_with("Fix the bug.\n\n"));
        assert!(lead.ends_with(protocol::RESPONSE_CONTRACT.as_str()));
        assert_eq!(blocks[1]["text"], r#"{"protocol_version":1}"#);
    }
}
