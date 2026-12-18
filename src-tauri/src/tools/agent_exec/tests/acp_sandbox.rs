//! The `acp_stdio` turn under the Microsandbox isolation (EAP-FR-KGSE,
//! EAP-FR-QJIB, EAC-FR-QYBJ, EAC-FR-DWBS). The executor holds the scope's VM
//! and the agent runs in it as an in-process double of the sandbox seam, so
//! no test needs virtualisation, an image, or a network.

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;

use serde_json::json;

use super::acp_fake::{acp_harness, backend, ENVELOPE};
use super::*;
use crate::agent_protocols::Transport;
use crate::protocol_exec::acp::connect::{AcpConnector, AcpEndpoint, TransportConnector};
use crate::protocol_exec::acp::TransportError;
use crate::tools::agent_exec::acp_turn::ProtocolCollaborators;
use crate::tools::agent_exec::sandbox::fake_stdio::ScriptedVm;

/// An ACP agent that answers one fresh turn with [`ENVELOPE`].
fn turn_agent() -> ScriptedVm {
    ScriptedVm::new(|message| {
        let id = message["id"].clone();
        match message["method"].as_str() {
            Some("initialize") => vec![json!({
                "jsonrpc": "2.0", "id": id,
                "result": {
                    "protocolVersion": 1,
                    "agentCapabilities": {},
                    "agentInfo": { "name": "vm-agent", "version": "1.0.0" },
                },
            })],
            Some("session/new") => {
                vec![json!({ "jsonrpc": "2.0", "id": id, "result": { "sessionId": "vm-s" } })]
            }
            Some("session/prompt") => vec![
                json!({
                    "jsonrpc": "2.0",
                    "method": "session/update",
                    "params": { "sessionId": "vm-s", "update": {
                        "sessionUpdate": "agent_message_chunk",
                        "content": { "type": "text", "text": ENVELOPE },
                    } },
                }),
                json!({ "jsonrpc": "2.0", "id": id, "result": { "stopReason": "end_turn" } }),
            ],
            _ => Vec::new(),
        }
    })
}

fn microsandbox() -> crate::isolation::ResolvedIsolation {
    crate::isolation::ResolvedIsolation::Microsandbox(crate::isolation::SandboxSettings {
        cpus: 2,
        memory_gib: 4,
        disk_gib: 16,
        block_local_network: true,
        allowed: Vec::new(),
        unsupported_reason: None,
    })
}

/// A connector that reaches nothing: the Docker and remote routes of a turn
/// that holds no VM.
struct Unreachable;

impl AcpConnector for Unreachable {
    fn open<'a>(
        &'a self,
        _endpoint: &'a AcpEndpoint,
        _bearer: Option<crate::agentic::SecretString>,
        _limit: Duration,
    ) -> crate::protocol_exec::acp::BoxFuture<
        'a,
        Result<Box<dyn crate::protocol_exec::acp::MessageTransport>, TransportError>,
    > {
        Box::pin(async { Err(TransportError::Unreachable) })
    }
}

/// What one turn gave, and whether the connector got the VM launcher.
struct VmTurn {
    result: Result<AgentExecution, AgentExecutionError>,
    sandboxed: bool,
    activity: Arc<CollectedActivity>,
}

/// One `work` turn on an `acp_stdio` backend under the Microsandbox
/// isolation, with `scope` as its sandbox scope. The connector uses the VM
/// launcher where the executor gives one, and reaches nothing where it gives
/// none.
fn run_vm_turn(
    harness: &Harness,
    pool: Arc<sandbox::SandboxPool>,
    scope: Option<sandbox::SandboxScope>,
) -> VmTurn {
    let given = Arc::new(StdMutex::new(None));
    let seen = given.clone();
    let collaborators = ProtocolCollaborators {
        secrets: Arc::new(Arc::new(FakeKeys::default())),
        connector: Box::new(move |_, sandboxed| {
            *seen.lock().unwrap() = Some(sandboxed.is_some());
            match sandboxed {
                Some(launcher) => Box::new(TransportConnector { launcher }),
                None => Box::new(Unreachable),
            }
        }),
        stdio_connect_limit: Duration::from_secs(30),
        ..ProtocolCollaborators::default()
    };
    let activity = Arc::new(CollectedActivity::default());
    let request = AgentExecutionRequest {
        steering: None,
        permissions: None,
        exchange: None,
        sandbox_scope: scope,
        turn_kind: TurnKind::Work,
        execution_directory: harness.workspace(),
        task: task("go"),
        cancellation: CancellationToken::new(),
        activity: Some(activity.clone()),
        durable_output: None,
        supplementary_mount: None,
    };
    let executor = AgentCliExecutor::new(RecordingRuntime::replying(""))
        .with_session_state_root(harness.sessions_root())
        .with_isolation(microsandbox())
        .with_sandbox_pool(pool)
        .with_protocol(collaborators);
    let result = block_on(executor.execute_agent_cli(&Silent, &harness.context(), request));
    let sandboxed = given.lock().unwrap().unwrap_or(false);
    VmTurn { result, sandboxed, activity }
}

fn pool_of(vm: &Arc<ScriptedVm>) -> Arc<sandbox::SandboxPool> {
    let runtime: Arc<dyn sandbox::SandboxRuntime> = Arc::new(vm.clone());
    Arc::new(sandbox::SandboxPool::new(runtime))
}

// EAP-FR-KGSE, EAP-FR-QJIB, EAC-FR-QYBJ, EAC-FR-DWBS: a scoped stdio turn under
// the Microsandbox isolation boots the scope's VM from the backend's image
// with the execution directory mounted, runs the backend's command in it with
// the image's entrypoint, reads the answer, gives the agent's stderr as
// `diagnostic` activities, and ends the agent with the turn, keeping the VM.
#[test]
fn a_scoped_stdio_turn_runs_its_agent_in_the_scope_vm() {
    let harness = acp_harness(backend(Transport::AcpStdio));
    let root = harness.workspace_target();
    let mut agent = turn_agent();
    agent.stderr_lines = vec!["agent warming up".into()];
    let vm = Arc::new(agent);
    let pool = pool_of(&vm);
    let scope = sandbox::SandboxScope { queue_key: "stream-1".into() };
    let name = sandbox::vm_name(PROJECT_KEY, &scope);
    let run = run_vm_turn(&harness, pool.clone(), Some(scope));
    let done = run.result.expect("a completed turn");
    assert_eq!(done.process_outcome, ProcessOutcome::Completed);
    assert!(run.sandboxed, "the connector gets the VM launcher");
    assert_eq!(vm.lifecycle(), [format!("boot {name} registry.example/acp-agent:1")]);
    let calls = vm.stdio_calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].vm, name);
    assert_eq!(calls[0].args, ["agent", "--acp"]);
    assert!(calls[0].entrypoint);
    assert_eq!(calls[0].env, ["MODE=test"]);
    assert_eq!(calls[0].workdir, root);
    let booted = pool.booted(&name).expect("the slot is given back and the VM kept");
    assert_eq!(booted.image, "registry.example/acp-agent:1");
    assert_eq!(booted.mounts.len(), 1);
    assert_eq!(booted.mounts[0].target, root);
    assert!(!booted.mounts[0].read_only);
    assert_eq!(vm.kills.load(Ordering::SeqCst), 1, "the agent ends with the turn");
    assert!(run.activity.events().iter().any(|e| e.kind == "diagnostic"
        && e.channel == "stderr"
        && e.summary == "agent warming up"));
}

// EAC-FR-QYBJ: a stdio turn with no sandbox scope starts its agent through
// Docker whatever the isolation is, and touches no VM.
#[test]
fn an_unscoped_stdio_turn_uses_docker() {
    let harness = acp_harness(backend(Transport::AcpStdio));
    let vm = Arc::new(turn_agent());
    let run = run_vm_turn(&harness, pool_of(&vm), None);
    assert!(!run.sandboxed);
    assert!(vm.lifecycle().is_empty());
    assert!(vm.stdio_calls().is_empty());
    assert!(run.result.is_err(), "the unreachable connector fails the turn");
}

// EAC-FR-QYBJ: a remote transport never holds a VM, also for a scoped turn.
#[test]
fn a_remote_transport_holds_no_vm() {
    let harness = acp_harness(backend(Transport::AcpWebsocket));
    let vm = Arc::new(turn_agent());
    let scope = sandbox::SandboxScope { queue_key: "stream-1".into() };
    let run = run_vm_turn(&harness, pool_of(&vm), Some(scope));
    assert!(!run.sandboxed);
    assert!(vm.lifecycle().is_empty());
    assert!(vm.stdio_calls().is_empty());
}
