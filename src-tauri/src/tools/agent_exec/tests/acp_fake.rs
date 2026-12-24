//! The in-process doubles of an ACP turn: a scripted agent behind a channel
//! transport, a permission desk, and terminal runners. No network and no
//! container runtime is used.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;

use serde_json::{json, Value};
use tokio::sync::{mpsc, oneshot};

use super::*;
use crate::agent_protocols::{
    PermissionPolicy, Protocol, ProtocolBackendRecord, StageBinding, Stages, StoredAuth, Transport,
};
use crate::agentic::SecretString;
use crate::implementation_agents::acp::{
    run_acp_turn, AcpCollaborators, AcpContext, AcpPlace, AcpPlaces, PlaceAsk, PlaceFuture,
};
use crate::implementation_agents::connected::ConnectedTurnError;
use crate::implementation_agents::{AgentTurn, TurnObservers, TurnReport, TurnWorkspace};
use crate::protocol_exec::acp::connect::{AcpConnector, AcpEndpoint};
use crate::protocol_exec::acp::container::StdioContainerLauncher;
use crate::protocol_exec::acp::exec::{
    ContainerExec, ExecCommand, TerminalContainer, TerminalContainerLauncher, TerminalContainerSpec,
};
use crate::protocol_exec::acp::{BoxFuture, MessageTransport, TransportError};
use crate::terminals::process::{ProcessControl, ProcessHandle};

pub(super) const BACKEND_ID: &str = "pab-1";
pub(super) const BEARER: &str = "acp-bearer-FAKE-TEST-SECRET-0123456789";
pub(super) const ENVELOPE: &str =
    r#"{"protocol_version":1,"outcome":"success","summary":"done","result":{}}"#;

// ---------------------------------------------------------------------------
// The scripted agent
// ---------------------------------------------------------------------------

/// The agent's end of the channel transport.
pub(super) struct AgentSide {
    seen: Arc<StdMutex<Vec<Value>>>,
    rx: mpsc::UnboundedReceiver<Value>,
    tx: mpsc::UnboundedSender<Value>,
    next_id: u64,
}

impl AgentSide {
    /// The next message of the client, or `None` once the client closed.
    pub(super) async fn next(&mut self) -> Option<Value> {
        let message = self.rx.recv().await?;
        self.seen.lock().unwrap().push(message.clone());
        Some(message)
    }

    /// The next message, which must be a call of `method`. The answer is the
    /// id (null for a notification) and the params.
    pub(super) async fn expect(&mut self, method: &str) -> (Value, Value) {
        let message = self.next().await.unwrap_or_else(|| panic!("no {method}: closed"));
        assert_eq!(message["method"], method, "expected {method}, got {message}");
        (message.get("id").cloned().unwrap_or(Value::Null), message["params"].clone())
    }

    pub(super) fn send(&self, message: Value) {
        let _ = self.tx.send(message);
    }

    pub(super) fn respond(&self, id: &Value, result: Value) {
        self.send(json!({ "jsonrpc": "2.0", "id": id, "result": result }));
    }

    pub(super) fn fail(&self, id: &Value, code: i64, message: &str) {
        self.send(json!({
            "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message },
        }));
    }

    pub(super) fn update(&self, session: &str, update: Value) {
        self.send(json!({
            "jsonrpc": "2.0",
            "method": "session/update",
            "params": { "sessionId": session, "update": update },
        }));
    }

    pub(super) fn say(&self, session: &str, text: &str) {
        self.update(
            session,
            json!({ "sessionUpdate": "agent_message_chunk", "content": { "type": "text", "text": text } }),
        );
    }

    /// Send a request to the client and wait for its response. The response
    /// is the whole message, so a test can read `result` or `error`.
    pub(super) async fn call(&mut self, method: &str, params: Value) -> Value {
        self.next_id += 1;
        let id = 1000 + self.next_id;
        self.send(json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }));
        loop {
            let message = self.next().await.expect("the client answers");
            if message.get("method").is_none() && message["id"] == id {
                return message;
            }
        }
    }

    /// `initialize` with the agent's capabilities. The answer is the
    /// client's params.
    pub(super) async fn initialize(&mut self, capabilities: Value) -> Value {
        let (id, params) = self.expect("initialize").await;
        self.respond(
            &id,
            json!({
                "protocolVersion": 1,
                "agentCapabilities": capabilities,
                "agentInfo": { "name": "mock-acp", "version": "1.0.0" },
            }),
        );
        params
    }

    /// `session/new`, answered with `session`. The answer is the params.
    pub(super) async fn new_session(&mut self, session: &str) -> Value {
        let (id, params) = self.expect("session/new").await;
        self.respond(&id, json!({ "sessionId": session }));
        params
    }

    /// The prompt: its id and params.
    pub(super) async fn prompt(&mut self) -> (Value, Value) {
        self.expect("session/prompt").await
    }

    /// Answer every later message until the client closes: `session/close`
    /// is answered, the rest is kept. The answer is what was seen.
    pub(super) async fn drain(&mut self) -> Vec<Value> {
        let mut seen = Vec::new();
        while let Some(message) = self.next().await {
            if message["method"] == "session/close" {
                self.respond(&message["id"], json!({}));
            }
            seen.push(message);
        }
        seen
    }
}

pub(super) type AgentScript = Box<dyn FnOnce(AgentSide) -> BoxFuture<'static, ()> + Send>;

/// Build a script from an async closure.
pub(super) fn script<F, Fut>(body: F) -> AgentScript
where
    F: FnOnce(AgentSide) -> Fut + Send + 'static,
    Fut: std::future::Future<Output = ()> + Send + 'static,
{
    Box::new(move |side| Box::pin(body(side)))
}

/// The connector double: each open runs the script against a new channel
/// transport.
#[derive(Default)]
pub(super) struct FakeAgent {
    pub(super) script: StdMutex<Option<AgentScript>>,
    pub(super) opened: StdMutex<Vec<(AcpEndpoint, Option<String>)>>,
    pub(super) fail: StdMutex<Option<TransportError>>,
    pub(super) closed: Arc<AtomicBool>,
    /// Every message the client sent, in order.
    pub(super) seen: Arc<StdMutex<Vec<Value>>>,
    pub(super) stderr_lines: Vec<String>,
    pub(super) runner: Option<Arc<dyn ContainerExec>>,
    pub(super) finished: StdMutex<Option<tokio::task::JoinHandle<()>>>,
}

impl FakeAgent {
    pub(super) fn with(script: AgentScript) -> Arc<Self> {
        Arc::new(FakeAgent { script: StdMutex::new(Some(script)), ..FakeAgent::default() })
    }

    pub(super) fn failing(error: TransportError) -> Arc<Self> {
        Arc::new(FakeAgent { fail: StdMutex::new(Some(error)), ..FakeAgent::default() })
    }

    /// The script slot, for an agent built by hand.
    pub(super) fn script_slot(&self) -> std::sync::MutexGuard<'_, Option<AgentScript>> {
        self.script.lock().unwrap()
    }

    /// The params of every call of `method` the client sent.
    pub(super) fn calls(&self, method: &str) -> Vec<Value> {
        let seen = self.seen.lock().unwrap();
        seen.iter().filter(|m| m["method"] == method).map(|m| m["params"].clone()).collect()
    }

    pub(super) fn opens(&self) -> usize {
        self.opened.lock().unwrap().len()
    }
}

pub(super) struct Shared(pub(super) Arc<FakeAgent>);

impl AcpConnector for Shared {
    fn open<'a>(
        &'a self,
        endpoint: &'a AcpEndpoint,
        bearer: Option<SecretString>,
        _limit: Duration,
    ) -> BoxFuture<'a, Result<Box<dyn MessageTransport>, TransportError>> {
        Box::pin(async move {
            let agent = &self.0;
            agent
                .opened
                .lock()
                .unwrap()
                .push((endpoint.clone(), bearer.as_ref().map(|b| b.expose().to_string())));
            if let Some(error) = agent.fail.lock().unwrap().take() {
                return Err(error);
            }
            let (to_agent, agent_rx) = mpsc::unbounded_channel();
            let (agent_tx, from_agent) = mpsc::unbounded_channel();
            let side =
                AgentSide { seen: agent.seen.clone(), rx: agent_rx, tx: agent_tx, next_id: 0 };
            let script = agent.script.lock().unwrap().take().expect("one open per script");
            *agent.finished.lock().unwrap() = Some(tokio::spawn(script(side)));
            let stderr = if agent.stderr_lines.is_empty() {
                None
            } else {
                let (tx, rx) = mpsc::channel(16);
                for line in &agent.stderr_lines {
                    tx.try_send(line.clone()).unwrap();
                }
                Some(rx)
            };
            let transport: Box<dyn MessageTransport> = Box::new(ChannelTransport {
                to_agent: Some(to_agent),
                from_agent,
                closed: agent.closed.clone(),
                stderr,
                runner: agent.runner.clone(),
            });
            Ok(transport)
        })
    }
}

struct ChannelTransport {
    to_agent: Option<mpsc::UnboundedSender<Value>>,
    from_agent: mpsc::UnboundedReceiver<Value>,
    closed: Arc<AtomicBool>,
    stderr: Option<mpsc::Receiver<String>>,
    runner: Option<Arc<dyn ContainerExec>>,
}

impl MessageTransport for ChannelTransport {
    fn send<'a>(&'a mut self, message: &'a Value) -> BoxFuture<'a, Result<(), TransportError>> {
        Box::pin(async move {
            let sender = self.to_agent.as_ref().ok_or(TransportError::Closed)?;
            sender.send(message.clone()).map_err(|_| TransportError::Closed)
        })
    }

    fn receive(&mut self) -> BoxFuture<'_, Result<Option<Value>, TransportError>> {
        Box::pin(async move { Ok(self.from_agent.recv().await) })
    }

    fn take_stderr(&mut self) -> Option<mpsc::Receiver<String>> {
        self.stderr.take()
    }

    fn command_runner(&self) -> Option<Arc<dyn ContainerExec>> {
        self.runner.clone()
    }

    fn close(&mut self) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            self.to_agent = None;
            self.closed.store(true, Ordering::SeqCst);
        })
    }
}

// ---------------------------------------------------------------------------
// Terminals
// ---------------------------------------------------------------------------

struct NoControl;

impl ProcessControl for NoControl {
    fn write(&self, _data: &[u8]) -> std::io::Result<()> {
        Ok(())
    }
    fn resize(&self, _cols: u16, _rows: u16) -> std::io::Result<()> {
        Ok(())
    }
    fn terminate(&self) {}
}

/// Runs every command at once: it writes `output` and exits with `code`.
pub(super) struct FakeExec {
    pub(super) commands: StdMutex<Vec<ExecCommand>>,
    pub(super) output: Vec<u8>,
    pub(super) code: i32,
}

impl FakeExec {
    pub(super) fn new(output: &str, code: i32) -> Arc<Self> {
        Arc::new(FakeExec {
            commands: StdMutex::new(Vec::new()),
            output: output.as_bytes().to_vec(),
            code,
        })
    }
}

impl ContainerExec for FakeExec {
    fn exec(&self, command: ExecCommand) -> BoxFuture<'_, Result<ProcessHandle, String>> {
        self.commands.lock().unwrap().push(command);
        let output = self.output.clone();
        let code = self.code;
        Box::pin(async move {
            let (tx, rx) = mpsc::channel(4);
            tx.try_send(output).unwrap();
            let (exit_tx, exit_rx) = oneshot::channel();
            let _ = exit_tx.send(Some(code));
            Ok(ProcessHandle {
                output: rx,
                exit: exit_rx,
                control: Arc::new(NoControl),
                environment_name: None,
            })
        })
    }
}

/// The terminal container double of a remote turn.
pub(super) struct FakeTerminals {
    pub(super) exec: Arc<FakeExec>,
    pub(super) starts: StdMutex<Vec<TerminalContainerSpec>>,
    pub(super) removed: Arc<AtomicUsize>,
}

struct FakeTerminalContainer {
    exec: Arc<FakeExec>,
    removed: Arc<AtomicUsize>,
}

impl ContainerExec for FakeTerminalContainer {
    fn exec(&self, command: ExecCommand) -> BoxFuture<'_, Result<ProcessHandle, String>> {
        self.exec.exec(command)
    }
}

impl TerminalContainer for FakeTerminalContainer {
    fn remove(&self) -> BoxFuture<'_, ()> {
        self.removed.fetch_add(1, Ordering::SeqCst);
        Box::pin(async {})
    }
}

struct SharedTerminals(Arc<FakeTerminals>);

impl TerminalContainerLauncher for SharedTerminals {
    fn start(
        &self,
        spec: TerminalContainerSpec,
    ) -> BoxFuture<'_, Result<Arc<dyn TerminalContainer>, String>> {
        self.0.starts.lock().unwrap().push(spec);
        let container: Arc<dyn TerminalContainer> = Arc::new(FakeTerminalContainer {
            exec: self.0.exec.clone(),
            removed: self.0.removed.clone(),
        });
        Box::pin(async move { Ok(container) })
    }
}

impl FakeTerminals {
    pub(super) fn new(output: &str) -> Arc<Self> {
        Arc::new(FakeTerminals {
            exec: FakeExec::new(output, 0),
            starts: StdMutex::new(Vec::new()),
            removed: Arc::new(AtomicUsize::new(0)),
        })
    }
}

// ---------------------------------------------------------------------------
// The permission desk
// ---------------------------------------------------------------------------

/// Answers every ask with `answer`, or never where it is `None`.
#[derive(Default)]
pub(super) struct FakeDesk {
    pub(super) answer: Option<String>,
    pub(super) asked: StdMutex<Vec<PermissionAsk>>,
    pub(super) withdrawn: StdMutex<Vec<String>>,
    /// Woken on each ask, so a test waits for a state, not for time.
    pub(super) changed: tokio::sync::Notify,
}

impl FakeDesk {
    /// Wait until `count` requests were asked.
    pub(super) async fn wait_asked(&self, count: usize) {
        loop {
            let changed = self.changed.notified();
            if self.asked.lock().unwrap().len() >= count {
                return;
            }
            changed.await;
        }
    }
}

impl PermissionDesk for FakeDesk {
    fn ask(&self, ask: PermissionAsk) -> super::super::live_turn::PermissionAnswer {
        self.asked.lock().unwrap().push(ask);
        self.changed.notify_waiters();
        match self.answer.clone() {
            Some(answer) => Box::pin(async move { Some(answer) }),
            None => Box::pin(std::future::pending()),
        }
    }

    fn withdraw(&self, request_id: &str) {
        self.withdrawn.lock().unwrap().push(request_id.to_string());
    }
}

// ---------------------------------------------------------------------------
// The harness
// ---------------------------------------------------------------------------

/// An ACP backend record, verified, that serves the `work` stage.
pub(super) fn backend(transport: Transport) -> ProtocolBackendRecord {
    let stdio = transport == Transport::AcpStdio;
    ProtocolBackendRecord {
        id: BACKEND_ID.into(),
        name: "Remote coder".into(),
        protocol: Protocol::Acp,
        transport,
        url: (!stdio).then(|| "wss://agent.example/acp".to_string()),
        image: stdio.then(|| "registry.example/acp-agent:1".to_string()),
        command: if stdio { vec!["agent".into(), "--acp".into()] } else { Vec::new() },
        env_vars: if stdio { vec!["MODE=test".into()] } else { Vec::new() },
        permission_policy: PermissionPolicy::AllowInScope,
        verified_at: Some("2026-12-18T10:00:00Z".into()),
        stages: Stages { work: Some(StageBinding { skill_id: None }), review: None },
        ..ProtocolBackendRecord::default()
    }
}

/// The same record with a bearer secret.
pub(super) fn bearer_backend(transport: Transport) -> ProtocolBackendRecord {
    ProtocolBackendRecord {
        auth: StoredAuth::of_kind(crate::agent_protocols::AUTH_BEARER),
        ..backend(transport)
    }
}

/// A harness whose `work` stage runs on `record`.
pub(super) fn acp_harness(record: ProtocolBackendRecord) -> Harness {
    let mut harness = harness_for("claude_code");
    harness.ai = harness.ai.with_protocol_secrets(Arc::new(bearer_keys()));
    harness.store.save_protocol_registry(vec![record]).expect("registry");
    harness
        .store
        .save_agentic_stage_override(PROJECT_KEY, "work", Some("protocol:pab-1"))
        .expect("override");
    harness
}

/// A key store that holds the bearer secret of the backend.
fn bearer_keys() -> Arc<FakeKeys> {
    let keys = Arc::new(FakeKeys::default());
    keys.0.lock().unwrap().insert(BACKEND_ID.to_string(), BEARER.to_string());
    keys
}

/// The collaborators of a test: the fake agent, the terminals double, and a
/// key store that holds the bearer secret.
fn collaborators(
    agent: &Arc<FakeAgent>,
    terminals: Option<Arc<FakeTerminals>>,
) -> AcpCollaborators {
    let keys = bearer_keys();
    let agent = agent.clone();
    let terminals = terminals.unwrap_or_else(|| FakeTerminals::new(""));
    AcpCollaborators {
        secrets: Arc::new(keys),
        connector: Box::new(move |_, _| Box::new(Shared(agent.clone()))),
        terminals: Box::new(move |_| Box::new(SharedTerminals(terminals.clone()))),
        remote_connect_limit: Duration::from_secs(30),
        stdio_connect_limit: Duration::from_secs(30),
        session_limit: Duration::from_secs(30),
        cancel_grace: Duration::from_secs(10),
        close_limit: Duration::from_secs(10),
    }
}

/// The places of a turn that no queue shares a VM with, and how many times the
/// turn asked for one.
#[derive(Default)]
pub(super) struct DockerPlaces {
    asked: AtomicUsize,
}

impl AcpPlaces for DockerPlaces {
    fn agent<'a>(&'a self, _ask: PlaceAsk<'a>) -> PlaceFuture<'a, dyn StdioContainerLauncher> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        Box::pin(async { Ok(AcpPlace::Docker) })
    }

    fn terminals<'a>(
        &'a self,
        _ask: PlaceAsk<'a>,
    ) -> PlaceFuture<'a, dyn TerminalContainerLauncher> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        Box::pin(async { Ok(AcpPlace::Docker) })
    }
}

/// What one turn gave.
pub(super) struct TurnRun {
    pub(super) result: Result<TurnReport, ConnectedTurnError>,
    pub(super) activity: Arc<CollectedActivity>,
    pub(super) places_asked: usize,
}

/// Run one `work` turn on a runtime with a paused clock, so every limit and
/// every grace passes at once when nothing else can run.
pub(super) fn run_turn(
    harness: &Harness,
    agent: &Arc<FakeAgent>,
    terminals: Option<Arc<FakeTerminals>>,
    task: AgentTaskRequest,
    adjust: impl FnOnce(&mut AgentTurn),
) -> TurnRun {
    run_turn_on(true, harness, agent, terminals, task, adjust)
}

/// Run one turn on a runtime with the real clock. A turn that does blocking
/// work (the git branch exchange) needs it: a paused clock moves on while a
/// blocking task runs, so every limit would pass at once.
pub(super) fn run_live_turn(
    harness: &Harness,
    agent: &Arc<FakeAgent>,
    task: AgentTaskRequest,
    adjust: impl FnOnce(&mut AgentTurn),
) -> TurnRun {
    run_turn_on(false, harness, agent, None, task, adjust)
}

fn run_turn_on(
    paused: bool,
    harness: &Harness,
    agent: &Arc<FakeAgent>,
    terminals: Option<Arc<FakeTerminals>>,
    task: AgentTaskRequest,
    adjust: impl FnOnce(&mut AgentTurn),
) -> TurnRun {
    let activity = Arc::new(CollectedActivity::default());
    let mut request = AgentTurn {
        kind: TurnKind::Work,
        task,
        cancellation: CancellationToken::new(),
        workspace: TurnWorkspace {
            directory: harness.workspace(),
            queue_key: None,
            exchange: None,
            read_only_bundle: None,
        },
        author: Default::default(),
        observers: TurnObservers { activity: Some(activity.clone()), durable_output: None },
    };
    adjust(&mut request);
    let collaborators = collaborators(agent, terminals);
    let places = DockerPlaces::default();
    let context = AcpContext {
        store: &harness.store,
        fs: &harness.fs,
        collaborators: &collaborators,
        places: &places,
    };
    let result = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .start_paused(paused)
        .build()
        .expect("runtime")
        .block_on(async {
            let result = run_acp_turn(&Silent, context, BACKEND_ID, request).await;
            // The agent ends once the client closed; a failed assertion in
            // its script fails the test here.
            let finished = agent.finished.lock().unwrap().take();
            if let Some(finished) = finished {
                if let Err(error) = finished.await {
                    if error.is_panic() {
                        std::panic::resume_unwind(error.into_panic());
                    }
                }
            }
            result
        });
    TurnRun { result, activity, places_asked: places.asked.load(Ordering::SeqCst) }
}

/// A fresh turn whose agent answers `ENVELOPE` and declares `capabilities`.
pub(super) fn answering(capabilities: Value) -> AgentScript {
    script(move |mut agent| async move {
        agent.initialize(capabilities).await;
        agent.new_session("sess-1").await;
        let (id, _) = agent.prompt().await;
        agent.say("sess-1", ENVELOPE);
        agent.respond(&id, json!({ "stopReason": "end_turn" }));
        agent.drain().await;
    })
}
