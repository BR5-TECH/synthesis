//! One agent container of the Docker runtime: its start, its end, and its
//! removal (EAC-FR-13, EAC-FR-17, EAC-FR-24, EAC-FR-26, EAC-FR-KCVM,
//! EAC-FR-XPCH).
//!
//! Split out of `launch.rs` for size alone.

use std::collections::BTreeMap;

use super::final_event::FinalEventRule;
use super::launch_outcome::{docker_cli_launch_failure, remove_confirmed};
use super::*;

/// What one container run needs of its launch.
pub(super) struct ContainerRun<'a, S: LogSink + Clone + Send + Sync + 'static> {
    pub vendor: &'a str,
    pub argv: &'a [String],
    pub container: &'a descriptor::ContainerSpec,
    pub env: &'a BTreeMap<String, SecretString>,
    pub stdin: &'a [u8],
    pub timeout: Duration,
    pub cancel: runtime::CancellationToken,
    pub observer: &'a LaunchObserver<'a, S>,
    pub final_event: Option<FinalEventRule>,
}

impl AgentCliExecutor {
    /// Runs the container and answers its outcome, with whether its removal is
    /// confirmed.
    pub(super) async fn run_in_container<S>(
        &self,
        sink: &S,
        runtime: &Arc<dyn DockerRuntime>,
        run: ContainerRun<'_, S>,
    ) -> Result<(runtime::RuntimeOutcome, bool), AgentExecutionError>
    where
        S: LogSink + Clone + Send + Sync + 'static,
    {
        let ContainerRun {
            vendor,
            argv,
            container,
            env,
            stdin,
            timeout,
            cancel,
            observer,
            final_event,
        } = run;
        // EAC-FR-XPCH: from here until its removal is confirmed, the
        // application exit removes this container.
        let live = self.live_containers;
        // EAC-FR-KCVM: after the exit removal started, nothing would
        // remove this container, so it is not started.
        if !live.register(&container.name, runtime.clone()) {
            logging::log_warn(
                sink,
                &BUFFER,
                &[Domain::Ai, Domain::Backend],
                "agent container not started: the application is exiting",
                log_fields! {
                    "vendor" => vendor,
                    "container" => container.name.as_str(),
                },
            );
            return Err(AgentExecutionError::LaunchFailed(
                "the application is exiting".to_string(),
            ));
        }
        let outcome = runtime
            .run(RunRequest {
                argv,
                container: Some(container),
                env,
                stdin,
                timeout,
                cancel,
                stdout_limit: protocol::LIMIT_STDOUT,
                stderr_limit: protocol::LIMIT_STDERR,
                observer: Some(observer),
                final_event,
            })
            .await;
        // EAC-FR-24: a kill that the runtime refused. The forced
        // removal below still asks for the container to go.
        if outcome.as_ref().is_ok_and(|ran| ran.stop_unconfirmed) {
            logging::log_warn(
                sink,
                &BUFFER,
                &[Domain::Ai, Domain::Backend],
                "agent container kill was not confirmed",
                log_fields! {
                    "vendor" => vendor,
                    "container" => container.name.as_str(),
                },
            );
        }

        // EAC-FR-26: removal is confirmed on *every* path out, including the
        // one where the run itself failed. `--rm` handles a clean exit; a
        // killed client does not necessarily take the container with it.
        // The answer is not discarded. A removal that fails means a container
        // is still running under a name that will never be reused, holding the
        // worktree mount and — for Claude Code — a live token in its
        // environment. Nothing here can clean that up on the caller's behalf,
        // but it is exactly the kind of handled failure that is invisible
        // unless it is reported (EAC-FR-29), so it is logged and returned.
        let container_removed = remove_confirmed(sink, runtime.as_ref(), &container.name).await;
        if container_removed {
            live.removed(&container.name);
        }
        if !container_removed {
            logging::log_error(
                sink,
                &BUFFER,
                &[Domain::Ai, Domain::Backend],
                "agent container could not be removed",
                log_fields! {
                    "vendor" => vendor,
                    // The generated name, which is not sensitive and is the one
                    // thing that makes the leftover findable by hand.
                    "container" => container.name.as_str(),
                },
            );
        }

        let outcome = outcome.map_err(|error| match error {
            RuntimeError::Unavailable => AgentExecutionError::RuntimeUnavailable,
            RuntimeError::ImageUnavailable => {
                AgentExecutionError::ImageUnavailable(vendor.to_string())
            }
            RuntimeError::LaunchFailed(reason) => AgentExecutionError::LaunchFailed(reason),
        })?;
        // EAC-FR-17: the CLI refused to start the container, and the
        // agent never ran.
        if let Some(reason) = docker_cli_launch_failure(&outcome, &observer.secret_refs()) {
            logging::log_error(
                sink,
                &BUFFER,
                &[Domain::Ai, Domain::Backend],
                "agent container could not be started",
                log_fields! {
                    "vendor" => vendor,
                    "container" => container.name.as_str(),
                    "exit_code" => outcome.exit_code,
                    "stderr_tail" => reason.as_str(),
                },
            );
            return Err(AgentExecutionError::LaunchFailed(reason));
        }
        Ok((outcome, container_removed))
    }
}
