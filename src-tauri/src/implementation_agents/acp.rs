//! The ACP adapter of the implementation agent port
//! (`EAP-execute-acp-agent.md`): one turn of an ACP agent over the transport
//! of its backend's record.
//!
//! An agent on a remote transport has no local place. An `acp_stdio` agent,
//! and the terminal commands of a remote one, run in a container of this
//! machine, which the adapter asks [`AcpPlaces`] for.

use std::future::Future;
use std::path::Path;
use std::pin::Pin;
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::connected::{
    checked_document, launch_failed, log_refusal, resume_of, ConnectedTurnError,
};
use super::{
    execution_directory, AgentIdentity, AgentRole, AgentTurn, CancellationToken, DirectoryProblem,
    ImplementationAgent, ProcessOutcome, StartStep, SteeringWay, TurnFailure, TurnFuture, TurnKind,
    TurnReport,
};
use crate::agent_protocols::{resolve_protocol_backend_launch, CodeExchange, Transport};
use crate::ai_shared::SecretStore;
use crate::fs::FsAccess;
use crate::global_settings::GlobalSettingsStore;
use crate::log_fields;
use crate::logging::{self, Domain, LogSink, BUFFER};
use crate::protocol_exec::acp::connect::{AcpConnector, AcpEndpoint, TransportConnector};
use crate::protocol_exec::acp::container::{StdioContainerLauncher, StdioContainerSpec};
use crate::protocol_exec::acp::exec::{TerminalContainerLauncher, TerminalContainerSpec};

mod client;
mod outcome;
mod served_fs;
mod steer;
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
/// Builds the terminal launcher of one turn that holds no VM.
pub type TerminalsFactory =
    Box<dyn Fn(&GlobalSettingsStore) -> Box<dyn TerminalContainerLauncher> + Send + Sync>;

/// What an ACP turn runs through. Production uses the vault, the real
/// transports, and the machine's container runtime; a test names in-process
/// doubles.
pub struct AcpCollaborators {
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
}

impl Default for AcpCollaborators {
    fn default() -> Self {
        AcpCollaborators {
            secrets: crate::agent_protocols::vault_secrets(),
            connector: Box::new(|store, sandboxed| {
                Box::new(TransportConnector {
                    launcher: sandboxed.unwrap_or_else(|| {
                        crate::protocol_exec::acp::container::turn_launcher(store)
                    }),
                })
            }),
            // The VM decision is made before this is asked (EAC-FR-QYBJ), so a
            // turn with a queue comes here only where it uses Docker.
            terminals: Box::new(|store| {
                crate::protocol_exec::acp::exec::production_terminals(store, false)
            }),
            remote_connect_limit: Duration::from_secs(30),
            stdio_connect_limit: Duration::from_secs(300),
            session_limit: Duration::from_secs(60),
            cancel_grace: Duration::from_secs(10),
            close_limit: Duration::from_secs(10),
        }
    }
}

/// EAP-FR-KGSE / EAP-FR-RBXQ: what a container of an ACP turn boots and
/// mounts.
pub struct PlaceAsk<'a> {
    /// The agent's image for `acp_stdio`, the terminal image otherwise.
    pub image: &'a str,
    /// The host path of the execution directory.
    pub host_directory: &'a str,
    /// Where the directory is mounted.
    pub root: &'a str,
    /// The transport id, for the log record.
    pub transport: &'static str,
    pub kind: TurnKind,
    pub queue_key: Option<&'a str>,
    pub cancellation: &'a CancellationToken,
}

/// Where a container of an ACP turn starts.
pub enum AcpPlace<T: ?Sized> {
    /// Through Docker (EAC-FR-QYBJ).
    Docker,
    /// In the VM of the queue, which the launcher holds.
    Vm(Box<T>),
    /// The run was cancelled while the VM was made ready (EAC-FR-MIQG).
    Cancelled,
}

pub type PlaceFuture<'a, T> =
    Pin<Box<dyn Future<Output = Result<AcpPlace<T>, TurnFailure>> + Send + 'a>>;

/// The local places of an ACP turn. A turn that needs none asks for none
/// (IMA-FR-MDUA).
pub trait AcpPlaces: Send + Sync {
    /// Where the agent of an `acp_stdio` turn starts.
    fn agent<'a>(&'a self, ask: PlaceAsk<'a>) -> PlaceFuture<'a, dyn StdioContainerLauncher>;
    /// Where the terminal commands of a remote transport run.
    fn terminals<'a>(&'a self, ask: PlaceAsk<'a>)
        -> PlaceFuture<'a, dyn TerminalContainerLauncher>;
}

/// What one turn resolves against.
pub struct AcpContext<'a> {
    pub store: &'a GlobalSettingsStore,
    pub fs: &'a FsAccess,
    pub collaborators: &'a AcpCollaborators,
    pub places: &'a dyn AcpPlaces,
}

fn container_path(directory: &Path) -> Result<String, ConnectedTurnError> {
    crate::tools::agent_exec::descriptor::container_path(directory)
        .ok_or(ConnectedTurnError::ExecutionDirectoryInvalid(DirectoryProblem::Unmountable))
}

/// Run one turn of the backend `backend_id`. Every check that needs no
/// connection comes first: the task (EAC-FR-07, EAC-FR-08), the backend
/// (PAB-FR-OGPT), the execution directory (EAC-FR-06), and the vendor of a
/// resumed session (EAC-FR-WLOC).
pub async fn run_acp_turn<S>(
    sink: &S,
    context: AcpContext<'_>,
    backend_id: &str,
    turn: AgentTurn,
) -> Result<TurnReport, ConnectedTurnError>
where
    S: LogSink + Clone + Send + Sync + 'static,
{
    let started = Instant::now();
    let AcpContext { store, fs, collaborators, places } = context;
    let document = checked_document(&turn)?;
    let launch = resolve_protocol_backend_launch(store, collaborators.secrets.as_ref(), backend_id)
        .map_err(|code| launch_failed(code, None))?;
    // EAP-FR-SKNF, EAP-FR-DOAB: a `git_branch` backend serves no file and
    // no terminal, and its code moves through the exchange branch.
    let git_branch = launch.record.code_exchange == CodeExchange::GitBranch;
    let directory = execution_directory(fs, &turn.workspace.directory)
        .map_err(ConnectedTurnError::ExecutionDirectoryInvalid)?;
    let transport = launch.record.transport.as_str();
    let host_directory = container_path(&directory)?;
    let root = match launch.record.transport {
        Transport::AcpStdio => host_directory.clone(),
        _ => REMOTE_WORKSPACE_ROOT.to_string(),
    };

    // EAC-FR-WLOC: a session of another vendor is not resumed here.
    let Ok(resume) = resume_of(&turn, &outcome::vendor_of(&launch.record.id)) else {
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
        return Ok(TurnReport::resume_unavailable(started));
    };
    let cancelled = || Ok(TurnReport::ended(ProcessOutcome::Cancelled, started));
    if turn.cancellation.is_cancelled() {
        return cancelled();
    }

    let (endpoint, terminal_image) = match launch.record.transport {
        Transport::AcpStdio => {
            let spec = StdioContainerSpec {
                name: crate::tools::agent_exec::descriptor::unique_container_name(),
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
    let ask = |image| PlaceAsk {
        image,
        host_directory: &host_directory,
        root: &root,
        transport,
        kind: turn.kind,
        queue_key: turn.workspace.queue_key.as_deref(),
        cancellation: &turn.cancellation,
    };
    let place_failed = |failure| ConnectedTurnError::PlaceFailed(Box::new(failure));
    let terminal_image = terminal_image.filter(|_| !git_branch);
    let remote_terminals = match (&endpoint, &terminal_image) {
        (AcpEndpoint::Stdio { .. }, _) | (_, None) => None,
        (_, Some(image)) => {
            // EAP-FR-RBXQ / EAC-FR-QYBJ: a turn of a queue under the
            // Microsandbox isolation runs its commands in the queue's VM.
            let launcher = match places.terminals(ask(image)).await.map_err(place_failed)? {
                AcpPlace::Docker => (collaborators.terminals)(store),
                AcpPlace::Vm(launcher) => launcher,
                AcpPlace::Cancelled => return cancelled(),
            };
            Some((
                launcher,
                TerminalContainerSpec {
                    name: crate::tools::agent_exec::descriptor::unique_container_name(),
                    image: image.clone(),
                    host_directory: host_directory.clone(),
                    target: REMOTE_WORKSPACE_ROOT.to_string(),
                },
            ))
        }
    };
    // EAP-FR-KGSE / EAC-FR-QYBJ: a stdio turn of a queue under the Microsandbox
    // isolation holds the queue's VM and starts the agent in it.
    let sandboxed = match &endpoint {
        AcpEndpoint::Stdio { spec } => {
            match places.agent(ask(&spec.image)).await.map_err(place_failed)? {
                AcpPlace::Docker => None,
                AcpPlace::Vm(launcher) => Some(launcher),
                AcpPlace::Cancelled => return cancelled(),
            }
        }
        _ => None,
    };
    let connector = (collaborators.connector)(store, sandboxed);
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
    turn::run(sink, collaborators, connector.as_ref(), turn, plan).await
}

/// The production adapter of one backend.
pub struct AcpAgent<R: tauri::Runtime> {
    pub app: tauri::AppHandle<R>,
    pub project_key: String,
    pub backend_id: String,
    pub identity: AgentIdentity,
    pub places: Box<dyn AcpPlaces>,
}

impl<R: tauri::Runtime> ImplementationAgent for AcpAgent<R> {
    fn identity(&self) -> AgentIdentity {
        self.identity.clone()
    }

    fn steering(&self) -> SteeringWay {
        SteeringWay::Prompt
    }

    fn check_start(&self, role: AgentRole, step: StartStep) -> Result<(), String> {
        super::connected::check_start(&self.app, &self.project_key, role, &self.backend_id, step)
    }

    /// EAP-FR-SKNF.
    fn reads_pushed_code(&self) -> bool {
        super::connected::stores(&self.app).is_ok_and(|(store, _)| {
            store.load_protocol_registry().is_ok_and(|records| {
                records.iter().any(|record| {
                    record.id == self.backend_id && record.code_exchange == CodeExchange::GitBranch
                })
            })
        })
    }

    fn run_turn(&self, turn: AgentTurn) -> TurnFuture<'_> {
        Box::pin(async move {
            let started = Instant::now();
            let collaborators = AcpCollaborators::default();
            let result = async {
                let (store, fs) = super::connected::stores(&self.app)?;
                let context = AcpContext {
                    store: &store,
                    fs: &fs,
                    collaborators: &collaborators,
                    places: self.places.as_ref(),
                };
                run_acp_turn(&self.app, context, &self.backend_id, turn)
                    .await
                    .map_err(TurnFailure::from)
            }
            .await;
            if let Err(error) = &result {
                log_refusal(&self.app, error, started);
            }
            result
        })
    }
}
