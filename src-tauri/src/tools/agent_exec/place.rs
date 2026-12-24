//! The place where a CLI turn runs: a Docker container, a micro VM, the dev
//! container of the project, or a remote machine.
//!
//! A place is a private matter of the CLI adapter (IMA-FR-TKLW). It is a closed
//! set, so each decision that depends on it is a `match` that the compiler
//! checks. A new CLI changes nothing here.

use std::collections::BTreeMap;
use std::sync::Arc;

use super::container_run::ContainerRun;
use super::devcontainer_launch::DevcontainerRun;
use super::final_event::FinalEventRule;
use super::remote::{self, RemoteRun, RemoteTurn};
use super::sandbox_launch::{SandboxRun, SANDBOX_PROGRAM};
use super::turn_clock::TurnClock;
use super::*;
use crate::isolation::SandboxSettings;

pub(super) enum Place<'a> {
    /// One new container on this machine (EAC-FR-13).
    Docker,
    /// EAC-FR-SNMS: the VM that the queue of the run shares.
    MicroVm {
        settings: SandboxSettings,
        scope: &'a sandbox::SandboxScope,
        /// EAC-FR-DWBS: its name, from the project and the queue.
        vm: String,
    },
    /// EAC-FR-GOAR.
    DevContainer(&'a DevcontainerLaunch),
    /// EAC-FR-RMTG: one session on a remote machine.
    Remote,
}

impl Place<'_> {
    pub(super) fn is_micro_vm(&self) -> bool {
        matches!(self, Place::MicroVm { .. })
    }

    /// EAC-FR-34: the program and the arguments that the activity names.
    pub(super) fn invocation(
        &self,
        container: &descriptor::ContainerSpec,
    ) -> (&'static str, Vec<String>) {
        match self {
            Place::MicroVm { vm, .. } => {
                (SANDBOX_PROGRAM, AgentCliExecutor::sandbox_invocation(vm, container))
            }
            Place::Docker | Place::DevContainer(_) | Place::Remote => {
                (descriptor::DOCKER_PROGRAM, container.docker_run_args())
            }
        }
    }
}

/// One composed turn, ready to run.
pub(super) struct PlaceRun<'a, S: LogSink + Clone + Send + Sync + 'static> {
    pub vendor: &'a str,
    pub turn_kind: TurnKind,
    pub scope: Option<&'a sandbox::SandboxScope>,
    pub container: &'a descriptor::ContainerSpec,
    /// The `docker run` arguments of `container`.
    pub argv: &'a [String],
    pub env: &'a BTreeMap<String, SecretString>,
    pub stdin: &'a [u8],
    /// The time limit of the turn. The clock adds the waits for the author.
    pub limit: Duration,
    pub clock: &'a TurnClock<'a>,
    pub cancel: runtime::CancellationToken,
    pub observer: &'a LaunchObserver<'a, S>,
    pub final_event: Option<FinalEventRule>,
    pub expected_session_id: Option<String>,
    /// EAC-FR-ZKMR.
    pub aligned: bool,
    pub served_port: Option<u16>,
}

impl AgentCliExecutor {
    /// EAC-FR-RMTG, EAC-FR-GOAR, EAC-FR-SNMS: where this launch runs. A remote
    /// launch uses no isolation of this machine. A launch that only brings
    /// earlier edits back runs here (REX-FR-CJSE).
    pub(super) fn place_of<'a>(
        &self,
        context: &LaunchContext<'_>,
        request: &'a AgentExecutionRequest,
        devcontainer: Option<&'a DevcontainerLaunch>,
    ) -> Result<Place<'a>, AgentExecutionError> {
        if self.remote.as_ref().is_some_and(|remote| !remote.stay_local) {
            return Ok(Place::Remote);
        }
        if let Some(launch) = devcontainer {
            return Ok(Place::DevContainer(launch));
        }
        Ok(match (self.sandbox_settings(context, request)?, request.sandbox_scope.as_ref()) {
            (Some(settings), Some(scope)) => {
                Place::MicroVm { settings, scope, vm: sandbox::vm_name(context.project_key, scope) }
            }
            _ => Place::Docker,
        })
    }

    /// The Docker runtime of this machine with `image` in it, or `None` where
    /// the caller cancelled the pull.
    pub(super) async fn docker_ready<S>(
        &self,
        sink: &S,
        context: &LaunchContext<'_>,
        vendor: &str,
        image: &str,
        cancel: &runtime::CancellationToken,
    ) -> Result<Option<Arc<dyn DockerRuntime>>, AgentExecutionError>
    where
        S: LogSink + Clone + Send + Sync + 'static,
    {
        let runtime = self.runtime_for(context.store)?;
        if runtime.ensure_available().await.is_err() {
            // EAC-FR-37: what was run and where it was looked for. Without it a
            // machine whose runtime is installed and running reports having
            // none, and the author is left to guess at the difference between
            // an absent runtime, a stopped one, and one this process cannot
            // reach — three different corrections behind one sentence.
            logging::log_warn(
                sink,
                &BUFFER,
                &[Domain::Backend],
                "no container runtime answered",
                log_fields! {
                    "program" => runtime.resolved_program().unwrap_or_default(),
                    "searched" => descriptor::docker_search_paths(),
                    "path" => std::env::var("PATH").unwrap_or_default(),
                },
            );
            return Err(AgentExecutionError::RuntimeUnavailable);
        }

        // EAC-FR-38: where the configured image is absent from the local image
        // store the backend may ask Docker to pull that reference, and a pull
        // that cannot find or fetch it is `ImageUnavailable`. `ensure_image`
        // inspects before it pulls, so an image the author built locally runs
        // without a registry ever being reached.
        // EAC-FR-GRVN: the pull has its own bound and the launch's token.
        let ready = super::image_pull::ensure_image(sink, runtime.as_ref(), image, cancel)
            .await
            .map_err(|error| match error {
                RuntimeError::ImageUnavailable => {
                    AgentExecutionError::ImageUnavailable(vendor.to_string())
                }
                RuntimeError::Unavailable => AgentExecutionError::RuntimeUnavailable,
                RuntimeError::LaunchFailed(reason) => AgentExecutionError::LaunchFailed(reason),
            })?;
        Ok((ready != super::image_pull::ImageReady::Cancelled).then_some(runtime))
    }

    /// Runs one composed turn in `place`, and says whether the end of its
    /// container is confirmed.
    pub(super) async fn run_in_place<S>(
        &self,
        sink: &S,
        context: &LaunchContext<'_>,
        place: &Place<'_>,
        runtime: Option<&Arc<dyn DockerRuntime>>,
        remote_turn: Option<&mut RemoteTurn>,
        run: PlaceRun<'_, S>,
    ) -> Result<(runtime::RuntimeOutcome, bool), AgentExecutionError>
    where
        S: LogSink + Clone + Send + Sync + 'static,
    {
        // EAC-FR-MSFR: every place runs under the turn clock.
        let clock = run.clock;
        let timeout = clock.runtime_limit();
        let cancel = run.cancel.clone();
        match place {
            Place::Remote => {
                let turn = remote_turn.ok_or(AgentExecutionError::RuntimeUnavailable)?;
                let remote_run = RemoteRun {
                    vendor: run.vendor,
                    turn_kind: run.turn_kind,
                    container: run.container,
                    env_names: &run.container.env_names,
                    env: run.env,
                    stdin: run.stdin,
                    timeout: remote::machine_limit(run.limit, timeout),
                    cancel: run.cancel,
                    observer: run.observer,
                    final_event: run.final_event,
                    expected_session_id: run.expected_session_id,
                };
                clock.bounded(turn.run(sink, remote_run), &cancel).await
            }
            // EAC-FR-GOAR: one exec in the scope's dev container, which stays.
            Place::DevContainer(launch) => {
                let exec = DevcontainerRun {
                    launch,
                    scope: run.scope,
                    vendor: run.vendor,
                    worktree: &run.container.workdir,
                    aligned: run.aligned,
                    mounts: &run.container.mounts[1..],
                    env: run.env,
                    env_names: &run.container.env_names,
                    env_literals: &run.container.env_literals,
                    vendor_args: &run.container.vendor_args,
                    stdin: run.stdin,
                    timeout,
                    cancel: run.cancel,
                    observer: run.observer,
                    final_event: run.final_event,
                };
                let outcome =
                    clock.bounded(self.run_in_devcontainer(sink, context, exec), &cancel).await?;
                // DVC-FR-TQHM: the turn's processes are the container here.
                let ended = !outcome.stop_unconfirmed;
                Ok((outcome, ended))
            }
            // EAC-FR-PZNB: the VM outlives the call, and the end of the process
            // is what a sandbox launch confirms.
            Place::MicroVm { settings, scope, vm } => {
                let process = SandboxRun {
                    settings,
                    scope,
                    turn_kind: run.turn_kind,
                    image: &run.container.image,
                    mounts: &run.container.mounts,
                    container: run.container,
                    env: run.env,
                    stdin: run.stdin,
                    timeout,
                    cancel: run.cancel,
                    observer: run.observer,
                    final_event: run.final_event,
                    served_port: run.served_port,
                };
                let ran = self.run_in_sandbox(sink, context, vm, process);
                Ok((clock.bounded(ran, &cancel).await?, true))
            }
            Place::Docker => {
                let runtime = runtime.ok_or(AgentExecutionError::RuntimeUnavailable)?;
                let container = ContainerRun {
                    vendor: run.vendor,
                    argv: run.argv,
                    container: run.container,
                    env: run.env,
                    stdin: run.stdin,
                    timeout,
                    cancel: run.cancel,
                    observer: run.observer,
                    final_event: run.final_event,
                };
                clock.bounded(self.run_in_container(sink, runtime, container), &cancel).await
            }
        }
    }
}
