//! The CLI adapter of the implementation agent port
//! (`IMA-implementation-agents.md` IMA-FR-KWVB): one turn of the coding-agent
//! CLI that the project selected, in the place that the project selected.
//!
//! It is the border of this module. A turn becomes the executor's own request
//! here, and the executor's result becomes the report that the application
//! reads, so nothing past this file knows a container, a VM, or a vendor.

use std::sync::Arc;

use tauri::{AppHandle, Runtime};

use super::launch_parts::LaunchParts;
use super::remote::RemoteLaunch;
use super::sandbox::SandboxScope;
use super::sandbox_launch::{StdioVm, VmPlace};
use super::{
    cli_agents, start_check, AgentCliExecutor, AgentExecution, AgentExecutionError,
    AgentExecutionRequest, SupplementaryMount,
};
use crate::agent_protocols::Protocol;
use crate::agentic::AgenticInvocation;
use crate::implementation_agents::acp::{AcpPlace, AcpPlaces, PlaceAsk, PlaceFuture};
use crate::implementation_agents::{
    AgentIdentity, AgentRole, AgentTurn, ImplementationAgent, StartStep, SteeringWay, ToolCheck,
    ToolCheckFuture, TurnFailure, TurnFuture, TurnReport,
};
use crate::project::OpenProject as _;
use crate::protocol_exec::acp::container::StdioContainerLauncher;
use crate::protocol_exec::acp::exec::TerminalContainerLauncher;
use crate::protocol_exec::acp::sandboxed::{VmStdioLauncher, VmTerminals};

/// AIC-FR-10, AIC-FR-19: the CLI that a role resolved to, with the model and
/// the effort that the author selected for it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CliSelection {
    pub vendor: String,
    pub model_id: Option<String>,
    pub effort_id: Option<String>,
}

impl CliSelection {
    /// The CLI of `invocation`, or the protocol agent backend that it names.
    pub fn of(invocation: AgenticInvocation) -> Result<Self, (String, Protocol)> {
        match invocation {
            AgenticInvocation::Cli { vendor, model_id, effort_id, .. } => {
                Ok(CliSelection { vendor, model_id, effort_id })
            }
            AgenticInvocation::Protocol { backend_id, protocol } => Err((backend_id, protocol)),
        }
    }

    /// What the store resolves for `role`, as the resolver of the port reads it.
    #[cfg(test)]
    pub fn resolved(
        context: &super::LaunchContext<'_>,
        role: AgentRole,
    ) -> Result<Self, AgentExecutionError> {
        let invocation = crate::agentic::resolve_agentic_invocation(
            context.store,
            context.integrations,
            context.project_key,
            Some(role.as_str()),
        )
        .map_err(AgentExecutionError::IntegrationUnresolved)?;
        Self::of(invocation)
            .map_err(|(backend_id, _)| AgentExecutionError::UnsupportedIntegration(backend_id))
    }
}

/// REX-FR-KIND: gives the remote launch of one dispatch, or `None` where the
/// turn runs on this machine.
pub type RemoteTarget<R> = fn(
    &AppHandle<R>,
    &str,
    &crate::fs::RootFs,
    &AgentExecutionRequest,
) -> Result<Option<Arc<RemoteLaunch>>, AgentExecutionError>;

pub struct CliAdapter<R: Runtime> {
    pub app: AppHandle<R>,
    pub project_key: String,
    pub selection: CliSelection,
    pub remote: RemoteTarget<R>,
}

impl<R: Runtime> CliAdapter<R> {
    async fn run(&self, request: AgentExecutionRequest) -> Result<TurnReport, AgentExecutionError> {
        let app = &self.app;
        let parts = LaunchParts::resolve(app)?;
        // REX-FR-TRGT: the execution target of the project.
        let remote = match app.open_project_state().and_then(|s| s.require_root().ok()) {
            Some(root) => (self.remote)(app, &self.project_key, &root, &request)?,
            None => None,
        };
        let context = parts.context(&self.project_key);
        let execution = AgentCliExecutor::default()
            .with_remote(remote)
            .execute_agent_cli(app, &context, &self.selection, request)
            .await?;
        Ok(report_of(&self.selection.vendor, execution))
    }
}

impl<R: Runtime> ImplementationAgent for CliAdapter<R> {
    fn identity(&self) -> AgentIdentity {
        AgentIdentity::Cli { vendor: self.selection.vendor.clone() }
    }

    fn steering(&self) -> SteeringWay {
        SteeringWay::OnRead
    }

    fn check_start(&self, _role: AgentRole, step: StartStep) -> Result<(), String> {
        start_check::check(&self.app, &self.selection.vendor, step)
    }

    fn run_turn(&self, turn: AgentTurn) -> TurnFuture<'_> {
        Box::pin(async move { self.run(request_of(turn)).await.map_err(TurnFailure::from) })
    }

    fn check_tool(&self, check: ToolCheck) -> ToolCheckFuture<'_> {
        Box::pin(async move {
            let parts = LaunchParts::resolve(&self.app)?;
            let context = parts.context(&self.project_key);
            AgentCliExecutor::default()
                .probe_agent_image(&self.app, &context, &self.selection.vendor, check)
                .await
                .map_err(TurnFailure::from)
        })
    }
}

/// The request of the executor for `turn`.
pub fn request_of(turn: AgentTurn) -> AgentExecutionRequest {
    let AgentTurn { kind, task, cancellation, workspace, author, observers } = turn;
    AgentExecutionRequest {
        execution_directory: workspace.directory,
        task,
        cancellation,
        activity: observers.activity,
        durable_output: observers.durable_output,
        supplementary_mount: workspace
            .read_only_bundle
            .map(|host_path| SupplementaryMount::SemanticRebaseArtifact { host_path }),
        turn_kind: kind,
        // EAC-FR-SNMS: the queue of the run is the scope whose VM it shares.
        sandbox_scope: workspace.queue_key.map(|queue_key| SandboxScope { queue_key }),
        author_desk: author.author_desk,
        pull_request_desk: author.pull_request_desk,
        exchange: workspace.exchange,
        milestone_seed: author.milestone_seed,
        addressable_ids: author.addressable_ids,
    }
}

/// The report of `execution`, with what the CLI said about its own turn read
/// by the CLI's adapter.
pub fn report_of(vendor: &str, execution: AgentExecution) -> TurnReport {
    let usage = cli_agents::cli_agent(vendor)
        .and_then(|agent| agent.reported_usage(&String::from_utf8_lossy(&execution.stdout.bytes)));
    TurnReport {
        process_outcome: execution.process_outcome,
        exit_code: execution.exit_code,
        response: execution.response,
        refusal: execution.refusal,
        session: execution.session,
        resume_unavailable: execution.resume_unavailable,
        usage,
        agent_failure: execution.vendor_failure,
        duration_ms: execution.duration_ms,
        may_still_run: !execution.container_removed,
    }
}

/// The local places of an ACP turn in the open project (EAP-FR-KGSE,
/// EAP-FR-RBXQ). The settings are read only when a turn asks for a place.
pub struct ProjectPlaces<R: Runtime> {
    pub app: AppHandle<R>,
    pub project_key: String,
}

impl<R: Runtime> ProjectPlaces<R> {
    async fn hold(&self, ask: PlaceAsk<'_>) -> Result<StdioVm, TurnFailure> {
        let parts = LaunchParts::resolve(&self.app)?;
        let context = parts.context(&self.project_key);
        let executor = AgentCliExecutor::default();
        Ok(executor.hold_stdio_vm(&self.app, &context, VmPlace::of(&ask)).await?)
    }
}

impl<R: Runtime> AcpPlaces for ProjectPlaces<R> {
    fn agent<'a>(&'a self, ask: PlaceAsk<'a>) -> PlaceFuture<'a, dyn StdioContainerLauncher> {
        Box::pin(async move { Ok(agent_place(&self.app, self.hold(ask).await?)) })
    }

    fn terminals<'a>(
        &'a self,
        ask: PlaceAsk<'a>,
    ) -> PlaceFuture<'a, dyn TerminalContainerLauncher> {
        Box::pin(async move { Ok(terminal_place(self.hold(ask).await?)) })
    }
}

/// EAP-FR-KGSE: the launcher that starts the agent in the VM the turn holds.
pub fn agent_place<S>(sink: &S, vm: StdioVm) -> AcpPlace<dyn StdioContainerLauncher>
where
    S: crate::logging::LogSink + Clone + Send + Sync + 'static,
{
    match vm {
        StdioVm::Docker => AcpPlace::Docker,
        StdioVm::Held { held, user } => {
            AcpPlace::Vm(Box::new(VmStdioLauncher::new(sink.clone(), held, user)))
        }
        StdioVm::Cancelled => AcpPlace::Cancelled,
    }
}

/// EAP-FR-RBXQ: the launcher that runs the commands in the VM the turn holds.
pub fn terminal_place(vm: StdioVm) -> AcpPlace<dyn TerminalContainerLauncher> {
    match vm {
        StdioVm::Docker => AcpPlace::Docker,
        StdioVm::Held { held, user } => AcpPlace::Vm(Box::new(VmTerminals::new(held, user))),
        StdioVm::Cancelled => AcpPlace::Cancelled,
    }
}
