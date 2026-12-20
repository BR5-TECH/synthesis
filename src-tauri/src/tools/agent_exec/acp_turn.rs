//! EAC-FR-NBVE / `EAP-execute-acp-agent.md`: one turn of an ACP agent.
//!
//! The single entry point of the executor hands a protocol resolution here. An
//! `acp` backend runs its turn over the transport of the backend's record; an
//! `a2a` backend runs its turn through `a2a_turn`.

use std::sync::Arc;
use std::time::{Duration, Instant};

use super::*;
use crate::agent_protocols::{resolve_protocol_backend_launch, CodeExchange, Protocol, Transport};
use crate::ai_shared::SecretStore;
use crate::protocol_exec::acp::connect::{AcpConnector, AcpEndpoint, TransportConnector};
use crate::protocol_exec::acp::container::{StdioContainerLauncher, StdioContainerSpec};
use crate::protocol_exec::acp::exec::{TerminalContainerLauncher, TerminalContainerSpec};

mod client;
pub(super) mod emit;
pub(super) mod outcome;
mod served_fs;
mod steer;
pub(super) mod stop;
mod terminals;
mod turn;
mod updates;

/// EAP-FR-MVLQ: the workspace root of a remote transport.
pub const REMOTE_WORKSPACE_ROOT: &str = "/workspace";

/// Builds the connector of one turn from the store and, for a scoped
/// `acp_stdio` turn under the Microsandbox isolation, the launcher that starts
/// the agent in the VM the turn holds (EAP-FR-KGSE).
pub type ConnectorFactory = Box<
    dyn Fn(&GlobalSettingsStore, Option<Box<dyn StdioContainerLauncher>>) -> Box<dyn AcpConnector>
        + Send
        + Sync,
>;
/// Builds the terminal launcher of one turn, likewise.
pub type TerminalsFactory =
    Box<dyn Fn(&GlobalSettingsStore, bool) -> Box<dyn TerminalContainerLauncher> + Send + Sync>;

/// EAC-FR-NBVE: what a protocol turn runs through. Production uses the vault,
/// the real transports, and the machine's container runtime; a test names
/// in-process doubles.
pub struct ProtocolCollaborators {
    pub secrets: Arc<dyn SecretStore>,
    pub connector: ConnectorFactory,
    pub terminals: TerminalsFactory,
    /// How long a remote transport may take to open and to answer
    /// `initialize`.
    pub remote_connect_limit: Duration,
    /// How long an `acp_stdio` container may take to start, an image pull
    /// included.
    pub stdio_connect_limit: Duration,
    /// How long a session call (`session/new`, `session/load`,
    /// `session/resume`, `session/close`) may take.
    pub session_limit: Duration,
    /// EAP-FR-BTUF: how long a stopped prompt may take to return.
    pub cancel_grace: Duration,
    /// How long the close of the transport may take.
    pub close_limit: Duration,
    /// EAA-FR-TXOD: how long one A2A call, or the opening of its stream, may
    /// take.
    pub a2a_request_limit: Duration,
    /// EAA-FR-ZGLC: the waits before each `SubscribeToTask`.
    pub a2a_resubscribe_delays: Vec<Duration>,
    /// EAA-FR-UJOB: how long the answer to `CancelTask` may take.
    pub a2a_cancel_grace: Duration,
}

impl Default for ProtocolCollaborators {
    fn default() -> Self {
        ProtocolCollaborators {
            secrets: crate::agent_protocols::vault_secrets(),
            connector: Box::new(|store, sandboxed| {
                Box::new(TransportConnector {
                    launcher: sandboxed.unwrap_or_else(|| {
                        crate::protocol_exec::acp::container::turn_launcher(store)
                    }),
                })
            }),
            terminals: Box::new(|store, scoped| {
                crate::protocol_exec::acp::exec::production_terminals(store, scoped)
            }),
            remote_connect_limit: Duration::from_secs(30),
            stdio_connect_limit: Duration::from_secs(300),
            session_limit: Duration::from_secs(60),
            cancel_grace: Duration::from_secs(10),
            close_limit: Duration::from_secs(10),
            a2a_request_limit: Duration::from_secs(30),
            a2a_resubscribe_delays: vec![
                Duration::from_secs(1),
                Duration::from_secs(2),
                Duration::from_secs(4),
            ],
            a2a_cancel_grace: Duration::from_secs(5),
        }
    }
}

/// A turn that a protocol agent backend runs.
pub(super) struct Route {
    pub backend_id: String,
    pub protocol: Protocol,
}

/// EAC-FR-NBVE: the route of a turn whose stage resolves a protocol agent
/// backend. `None` for every other resolution, a failed one included, which
/// the CLI launch reports itself.
pub(super) fn protocol_route(
    context: &LaunchContext<'_>,
    turn_kind: TurnKind,
    overrides: Option<&std::collections::BTreeMap<String, String>>,
) -> Option<Route> {
    match agentic::resolve_agentic_invocation_with(
        context.store,
        context.integrations,
        context.project_key,
        Some(turn_kind.selection_key()),
        overrides,
    ) {
        Ok(AgenticInvocation::Protocol { backend_id, protocol }) => {
            Some(Route { backend_id, protocol })
        }
        _ => None,
    }
}

/// EAP-FR-ELSH: a pre-launch error with `code`.
fn launch_failed(code: impl Into<String>, message: Option<String>) -> AgentExecutionError {
    AgentExecutionError::ProtocolLaunchFailed(ProtocolLaunchFailure { code: code.into(), message })
}

/// The transport id of a record, for a log field.
fn transport_id(transport: Transport) -> &'static str {
    match transport {
        Transport::AcpStdio => "acp_stdio",
        Transport::AcpWebsocket => "acp_websocket",
        Transport::AcpHttp => "acp_http",
        Transport::A2aJsonrpc => "a2a_jsonrpc",
    }
}

impl AgentCliExecutor {
    /// EAC-FR-NBVE: run one protocol turn. Every check that needs no
    /// connection comes first: the task (EAC-FR-07, EAC-FR-08), the backend
    /// (PAB-FR-OGPT), the execution directory (EAC-FR-06), and the vendor of a
    /// resumed session (EAC-FR-WLOC).
    pub(super) async fn launch_protocol<S>(
        &self,
        sink: &S,
        context: &LaunchContext<'_>,
        request: AgentExecutionRequest,
        route: Route,
    ) -> Result<AgentExecution, AgentExecutionError>
    where
        S: LogSink + Clone + Send + Sync + 'static,
    {
        let started = Instant::now();
        request.task.validate().map_err(AgentExecutionError::TaskInvalid)?;
        let document =
            request.task.to_stdin_bytes().map_err(AgentExecutionError::RequestTooLarge)?;
        let collaborators = match &self.protocol {
            Some(held) => held.clone(),
            None => Arc::new(ProtocolCollaborators::default()),
        };
        let launch = resolve_protocol_backend_launch(
            context.store,
            collaborators.secrets.as_ref(),
            &route.backend_id,
        )
        .map_err(|code| launch_failed(code, None))?;
        if route.protocol == Protocol::A2a || launch.record.protocol == Protocol::A2a {
            return self.launch_a2a(sink, context, request, launch, collaborators, started).await;
        }
        // EAP-FR-SKNF, EAP-FR-DOAB: a `git_branch` backend serves no file and
        // no terminal, and its code moves through the exchange branch.
        let git_branch = launch.record.code_exchange == CodeExchange::GitBranch;
        let directory = self.validate_directory(context.fs, &request.execution_directory)?;
        let transport = transport_id(launch.record.transport);
        let root = match launch.record.transport {
            Transport::AcpStdio => descriptor::container_path(&directory).ok_or(
                AgentExecutionError::ExecutionDirectoryInvalid(DirectoryProblem::Unmountable),
            )?,
            _ => REMOTE_WORKSPACE_ROOT.to_string(),
        };
        let host_directory = descriptor::container_path(&directory)
            .ok_or(AgentExecutionError::ExecutionDirectoryInvalid(DirectoryProblem::Unmountable))?;

        // EAC-FR-WLOC: a session of another vendor is not resumed here.
        let vendor = outcome::vendor_of(&launch.record.id);
        let resume = request.task.resume.clone().filter(|r| !r.is_empty());
        if let Some(resume) = &resume {
            if resume.session_id.is_none()
                || resume.vendor.as_deref().is_some_and(|held| held != vendor)
            {
                logging::log_info(
                    sink,
                    &BUFFER,
                    &[Domain::Ai, Domain::Backend],
                    "acp resume refused before connect",
                    log_fields! {
                        "backend_id" => launch.record.id.as_str(),
                        "transport" => transport,
                        "method" => "session/resume",
                        "outcome" => "resume_unavailable",
                    },
                );
                return Ok(launch_outcome::resume_unavailable(started));
            }
        }
        if request.cancellation.is_cancelled() {
            return Ok(launch_outcome::cancelled_before_launch(started));
        }

        let (endpoint, terminal_image) = match launch.record.transport {
            Transport::AcpStdio => {
                let spec = StdioContainerSpec {
                    name: descriptor::unique_container_name(),
                    image: launch.record.image.clone().unwrap_or_default(),
                    command: launch.record.command.clone(),
                    env_vars: launch.record.env_vars.clone(),
                    mounts: vec![(host_directory.clone(), root.clone())],
                    workdir: Some(root.clone()),
                };
                (AcpEndpoint::Stdio { spec }, launch.record.image.clone())
            }
            Transport::AcpHttp => (
                AcpEndpoint::Http { url: launch.record.url.clone().unwrap_or_default() },
                launch.record.workspace_image.clone(),
            ),
            _ => (
                AcpEndpoint::WebSocket { url: launch.record.url.clone().unwrap_or_default() },
                launch.record.workspace_image.clone(),
            ),
        };
        let terminal_image = terminal_image.filter(|_| !git_branch);
        let remote_terminals = match (&endpoint, &terminal_image) {
            (AcpEndpoint::Stdio { .. }, _) | (_, None) => None,
            (_, Some(image)) => {
                // EAP-FR-RBXQ / EAC-FR-QYBJ: a scoped turn under the
                // Microsandbox isolation runs its commands in the scope's VM.
                let launcher: Box<dyn TerminalContainerLauncher> = match self
                    .hold_stdio_vm(
                        sink,
                        context,
                        &request,
                        sandbox_launch::VmPlace {
                            image,
                            host_directory: &host_directory,
                            root: REMOTE_WORKSPACE_ROOT,
                            transport,
                        },
                    )
                    .await?
                {
                    // The VM decision is made: this turn uses Docker
                    // (EAC-FR-QYBJ), also where it has a scope.
                    sandbox_launch::StdioVm::Docker => {
                        (collaborators.terminals)(context.store, false)
                    }
                    sandbox_launch::StdioVm::Held { held, user } => {
                        Box::new(crate::protocol_exec::acp::sandboxed::VmTerminals::new(held, user))
                    }
                    sandbox_launch::StdioVm::Cancelled => {
                        return Ok(launch_outcome::cancelled_before_launch(started));
                    }
                };
                Some((
                    launcher,
                    TerminalContainerSpec {
                        name: descriptor::unique_container_name(),
                        image: image.clone(),
                        host_directory: host_directory.clone(),
                        target: REMOTE_WORKSPACE_ROOT.to_string(),
                    },
                ))
            }
        };
        // EAP-FR-KGSE / EAC-FR-QYBJ: a scoped stdio turn under the Microsandbox
        // isolation holds its scope's VM and starts the agent in it.
        let mut sandboxed: Option<Box<dyn StdioContainerLauncher>> = None;
        if let AcpEndpoint::Stdio { spec } = &endpoint {
            match self
                .hold_stdio_vm(
                    sink,
                    context,
                    &request,
                    sandbox_launch::VmPlace {
                        image: &spec.image,
                        host_directory: &host_directory,
                        root: &root,
                        transport,
                    },
                )
                .await?
            {
                sandbox_launch::StdioVm::Docker => {}
                sandbox_launch::StdioVm::Held { held, user } => {
                    sandboxed =
                        Some(Box::new(crate::protocol_exec::acp::sandboxed::VmStdioLauncher::new(
                            sink.clone(),
                            held,
                            user,
                        )));
                }
                sandbox_launch::StdioVm::Cancelled => {
                    return Ok(launch_outcome::cancelled_before_launch(started));
                }
            }
        }
        let connector = (collaborators.connector)(context.store, sandboxed);
        let plan = turn::TurnPlan {
            backend_id: launch.record.id.clone(),
            backend_name: launch.record.name.clone(),
            transport,
            endpoint,
            bearer: launch.bearer,
            policy: launch.record.permission_policy,
            terminal_known: terminal_image.is_some(),
            git_branch,
            ticket: None,
            remote_terminals,
            host_directory: directory,
            root,
            document,
            resume: resume.and_then(|r| r.session_id),
            started,
        };
        turn::run(sink, &collaborators, connector.as_ref(), request, plan).await
    }
}
