//! The Docker Engine backend of the runtime seam, over Bollard (EAC-FR-39).
//!
//! Split out of `runtime.rs` for size alone.

use std::collections::BTreeMap;
use std::time::Duration;

use super::RunEnd;
#[cfg(not(test))]
use super::{
    observer_of, pull, volumes, BuildVolume, CancellationToken, FinalEventWatch, PullEnd,
    SocketGroupProbe, StreamCapture, StreamChannel, CONTROL_TIMEOUT, PULL_TIMEOUT,
};
use super::{BoxFuture, ContainerRemoval, DockerRuntime, RunRequest, RuntimeError, RuntimeOutcome};
use crate::agentic::SecretString;

/// EAC-FR-38, EAC-FR-17: what one image inspection says. A 404 is an image
/// that is absent, which a pull can correct. Another error is a daemon that
/// did not answer, which is `Unavailable`: a pull would fail for the same
/// cause and report it as an image that is not available.
pub(crate) fn image_presence(
    answer: Result<(), bollard::errors::Error>,
) -> Result<bool, RuntimeError> {
    match answer {
        Ok(()) => Ok(true),
        Err(bollard::errors::Error::DockerResponseServerError { status_code: 404, .. }) => {
            Ok(false)
        }
        Err(_) => Err(RuntimeError::Unavailable),
    }
}

/// EAC-FR-15: the Engine backend's environment for one container, in the
/// Engine API's `NAME=value` form. Each name the spec passes takes its value
/// from `env`, in the spec's order, and the executor's own literals follow.
pub(crate) fn engine_env(
    spec: &crate::tools::agent_exec::descriptor::ContainerSpec,
    env: &BTreeMap<String, SecretString>,
) -> Vec<String> {
    let mut entries: Vec<String> = Vec::new();
    for name in &spec.env_names {
        if let Some(value) = env.get(name) {
            entries.push(format!("{name}={}", value.expose()));
        }
    }
    for (name, value) in &spec.env_literals {
        entries.push(format!("{name}={value}"));
    }
    entries
}

/// EAC-FR-10 / EAC-FR-ZKMR: the Engine backend's rendering of one
/// [`ContainerSpec`], composed apart from the connection that sends it.
///
/// Pure, and separate for the reason the CLI backend's argv is: the two
/// backends must create the **same** container, and a rendering that can only
/// be read by starting one is a rendering nothing compares.
pub(crate) fn engine_config(
    spec: &crate::tools::agent_exec::descriptor::ContainerSpec,
    env: Vec<String>,
) -> bollard::models::ContainerCreateBody {
    let mounts: Vec<bollard::models::Mount> = spec
        .mounts
        .iter()
        .map(|mount| bollard::models::Mount {
            typ: Some(bollard::models::MountType::BIND),
            source: Some(mount.source.clone()),
            target: Some(mount.target.clone()),
            read_only: Some(mount.read_only),
            ..Default::default()
        })
        // EAC-FR-BRBW: the same volumes the CLI vector names.
        .chain(spec.volumes.iter().map(|volume| bollard::models::Mount {
            typ: Some(bollard::models::MountType::VOLUME),
            source: Some(volume.name.clone()),
            target: Some(volume.target.clone()),
            read_only: Some(false),
            ..Default::default()
        }))
        .collect();

    let host_config = bollard::models::HostConfig {
        mounts: Some(mounts),
        network_mode: Some(spec.network.to_string()),
        cap_drop: Some(spec.dropped_capabilities()),
        security_opt: Some(spec.security_options()),
        // EAC-FR-DKRS: the same supplementary groups and host mappings the CLI
        // vector carries, and absent when Docker-in-Docker is off, so a launch
        // without it is the launch it always was.
        group_add: (!spec.groups.is_empty()).then(|| spec.group_add()),
        extra_hosts: (!spec.extra_hosts.is_empty()).then(|| spec.extra_hosts.clone()),
        // EAC-FR-26: removed when the agent exits, exactly as `--rm`.
        auto_remove: Some(true),
        // EAC-FR-JXRC: the init process reaps orphans, exactly as `--init`.
        init: Some(true),
        ..Default::default()
    };

    bollard::models::ContainerCreateBody {
        image: Some(spec.image.clone()),
        cmd: Some(spec.vendor_args.clone()),
        entrypoint: spec.entrypoint.clone().map(|program| vec![program]),
        env: Some(env),
        user: Some(spec.user()),
        // EAC-FR-ZKMR: the same directory the CLI backend names, so which
        // backend a machine uses changes nothing about where the turn stands.
        working_dir: Some(spec.workdir.clone()),
        // EAC-FR-09: the task reaches the agent on stdin and nowhere else, so
        // stdin is opened and attached. Never a TTY: a terminal would let the
        // CLI print progress decoration into the very stream EAC-FR-19 parses.
        open_stdin: Some(true),
        stdin_once: Some(true),
        attach_stdin: Some(true),
        attach_stdout: Some(true),
        attach_stderr: Some(true),
        tty: Some(false),
        host_config: Some(host_config),
        ..Default::default()
    }
}

/// EAC-FR-39: the runtime seam bound to the **Docker Engine** at the endpoint
/// the author configured and verified (GSS-FR-36, GSS-FR-40).
///
/// It creates and starts the *same* [`ContainerSpec`](crate::tools::agent_exec::descriptor::ContainerSpec)
/// the Docker CLI backend renders into a `docker run` vector — the same mounts,
/// the same working directory, the same user mapping, the same capabilities and
/// security options, the same network, and the same stdin and stream handling —
/// so which backend a machine uses changes how Docker is reached and nothing
/// about what the agent runs in.
pub struct BollardDocker {
    /// Read by the connection this backend opens, which is compiled out under
    /// `cfg(test)` — the suite must run identically with and without a Docker
    /// daemon, so a test binds a recording double through the same seam.
    #[cfg_attr(test, allow(dead_code))]
    pub(super) endpoint: crate::docker::DockerEndpoint,
}

impl BollardDocker {
    pub fn new(endpoint: crate::docker::DockerEndpoint) -> Self {
        BollardDocker { endpoint }
    }

    /// The connection every call on this backend is made through.
    ///
    /// It is given a bound wider than [`CONTROL_TIMEOUT`] on purpose. A Docker
    /// Engine request is answered with a header only when the daemon has
    /// something to say — a pull says nothing until the registry has answered,
    /// and a wait says nothing until the container has stopped — so a
    /// connection bound equal to the control deadline would end those calls
    /// itself. The deadline each call names is what bounds it, and this is the
    /// backstop under a connection that nothing else bounds.
    #[cfg(not(test))]
    pub(super) fn connect(&self) -> Result<bollard::Docker, RuntimeError> {
        crate::docker::connect(&self.endpoint, crate::docker::connect_bound(CONTROL_TIMEOUT))
            .map_err(|_| RuntimeError::Unavailable)
    }
}

#[cfg(not(test))]
impl DockerRuntime for BollardDocker {
    /// EAC-FR-GKSW: the helper container through the same Engine connection.
    fn socket_group<'a>(
        &'a self,
        probe: &'a SocketGroupProbe,
        cancel: CancellationToken,
    ) -> BoxFuture<'a, Result<u32, String>> {
        Box::pin(crate::tools::agent_exec::docker_in_docker::read_socket_group(self, probe, cancel))
    }

    /// EAC-FR-17: a backend that will not answer is `RuntimeUnavailable`. The
    /// endpoint is not re-verified here — this is the daemon failing to answer
    /// a launch, which is a different thing from a selection that never proved
    /// itself (GSS-FR-40).
    fn ensure_available(&self) -> BoxFuture<'_, Result<(), RuntimeError>> {
        Box::pin(async move {
            let docker = self.connect()?;
            match tokio::time::timeout(CONTROL_TIMEOUT, docker.version()).await {
                Ok(Ok(_)) => Ok(()),
                _ => Err(RuntimeError::Unavailable),
            }
        })
    }

    /// The Engine backend runs no host program, so it has none to name.
    fn resolved_program(&self) -> Option<String> {
        None
    }

    /// EAC-FR-38: inspect before pulling, so an image the author built locally
    /// runs without a registry ever being reached.
    fn has_image<'a>(&'a self, image: &'a str) -> BoxFuture<'a, Result<bool, RuntimeError>> {
        Box::pin(async move {
            let docker = self.connect()?;
            image_presence(docker.inspect_image(image).await.map(|_| ()))
        })
    }

    fn image_entrypoint<'a>(
        &'a self,
        image: &'a str,
    ) -> BoxFuture<'a, Result<Vec<String>, RuntimeError>> {
        Box::pin(async move {
            let docker = self.connect()?;
            let image =
                docker.inspect_image(image).await.map_err(|_| RuntimeError::ImageUnavailable)?;
            Ok(image.config.and_then(|config| config.entrypoint).unwrap_or_default())
        })
    }

    /// EAC-FR-GRVN: a pull that cannot find or fetch the reference is
    /// `Failed`, one that does not end in [`PULL_TIMEOUT`] is `TimedOut`, and
    /// one that the caller cancels is `Cancelled`.
    fn pull_image<'a>(
        &'a self,
        image: &'a str,
        cancel: CancellationToken,
    ) -> BoxFuture<'a, Result<PullEnd, RuntimeError>> {
        Box::pin(async move {
            // The pull has a connection of its own with a wider bound: the
            // daemon sends no header until the registry has answered.
            let docker =
                crate::docker::connect(&self.endpoint, crate::docker::connect_bound(PULL_TIMEOUT))
                    .map_err(|_| RuntimeError::Unavailable)?;
            pull::engine_pull(&docker, image, PULL_TIMEOUT, &cancel).await
        })
    }

    fn run<'a>(
        &'a self,
        request: RunRequest<'a>,
    ) -> BoxFuture<'a, Result<RuntimeOutcome, RuntimeError>> {
        Box::pin(async move {
            use futures_util::StreamExt;
            use tokio::io::AsyncWriteExt;

            let Some(spec) = request.container else {
                // Production always carries one; a caller that does not has
                // asked this backend to start something it cannot describe.
                return Err(RuntimeError::LaunchFailed(
                    "the Docker Engine backend needs a container specification".to_string(),
                ));
            };
            let docker = self.connect()?;

            // The environment, in the Engine API's `NAME=value` form. The
            // variables the CLI forwards *by name* take their values from this
            // process's own environment here, so a secret still never reaches
            // an argument vector (EAC-FR-15) — there is no argument vector at
            // all on this path.
            let config = engine_config(spec, engine_env(spec, request.env));

            let create = bollard::query_parameters::CreateContainerOptionsBuilder::default()
                .name(&spec.name)
                .build();
            docker
                .create_container(Some(create), config)
                .await
                .map_err(|e| RuntimeError::LaunchFailed(e.to_string()))?;

            let attach = bollard::query_parameters::AttachContainerOptionsBuilder::default()
                .stream(true)
                .stdin(true)
                .stdout(true)
                .stderr(true)
                .build();
            let mut attached = docker
                .attach_container(&spec.name, Some(attach))
                .await
                .map_err(|e| RuntimeError::LaunchFailed(e.to_string()))?;

            docker
                .start_container(
                    &spec.name,
                    None::<bollard::query_parameters::StartContainerOptions>,
                )
                .await
                .map_err(|e| RuntimeError::LaunchFailed(e.to_string()))?;

            // The whole task, then end-of-input: both pinned CLIs read their
            // prompt to EOF.
            let _ = attached.input.write_all(request.stdin).await;
            let _ = attached.input.flush().await;
            let _ = attached.input.shutdown().await;

            let mut stdout = StreamCapture::new(request.stdout_limit, StreamChannel::Stdout);
            let mut stderr = StreamCapture::new(request.stderr_limit, StreamChannel::Stderr);
            let deadline = tokio::time::Instant::now() + request.timeout;
            let mut end = RunEnd::Exited;
            // EAC-FR-HZIE: the watch sees every line before the observer does.
            let watch =
                request.final_event.map(|rule| FinalEventWatch::new(rule, request.observer));
            let observer = observer_of(&watch, request.observer);

            loop {
                if request.cancel.is_cancelled() {
                    end = RunEnd::Cancelled;
                    break;
                }
                if watch.as_ref().is_some_and(FinalEventWatch::grace_over) {
                    end = RunEnd::EndedAfterFinalEvent;
                    break;
                }
                let next = tokio::time::timeout_at(
                    deadline.min(tokio::time::Instant::now() + POLL_SLICE),
                    attached.output.next(),
                )
                .await;
                match next {
                    Err(_) if tokio::time::Instant::now() >= deadline => {
                        end = RunEnd::TimedOut;
                        break;
                    }
                    // The slice elapsed without a line; go round and ask the
                    // cancellation token again.
                    Err(_) => continue,
                    Ok(None) => break,
                    Ok(Some(Err(_))) => {
                        end = RunEnd::Terminated;
                        break;
                    }
                    Ok(Some(Ok(output))) => match output {
                        bollard::container::LogOutput::StdOut { message }
                        | bollard::container::LogOutput::Console { message } => {
                            stdout.push(&message, observer);
                        }
                        bollard::container::LogOutput::StdErr { message } => {
                            stderr.push(&message, observer);
                        }
                        bollard::container::LogOutput::StdIn { .. } => {}
                    },
                }
            }

            let exit_code = if stopping(end) {
                None
            } else {
                // EAC-FR-25: the wait for the exit code also looks at the
                // cancellation token, so a cancel after the streams closed does
                // not wait for the run deadline.
                let mut wait = docker.wait_container(
                    &spec.name,
                    None::<bollard::query_parameters::WaitContainerOptions>,
                );
                loop {
                    if request.cancel.is_cancelled() {
                        end = RunEnd::Cancelled;
                        break None;
                    }
                    let slice = deadline.min(tokio::time::Instant::now() + POLL_SLICE);
                    match tokio::time::timeout_at(slice, wait.next()).await {
                        Ok(Some(Ok(response))) => break Some(response.status_code as i32),
                        // The Engine client reports a non-zero exit as an error
                        // that carries the exit code. It is an exit, not a
                        // termination from outside.
                        Ok(Some(Err(bollard::errors::Error::DockerContainerWaitError {
                            code,
                            ..
                        }))) => break Some(code as i32),
                        // A container removed by `auto_remove` before the wait
                        // arrived has already exited; the streams say what it did.
                        Ok(Some(Err(_))) | Ok(None) => break None,
                        Err(_) if tokio::time::Instant::now() >= deadline => {
                            end = RunEnd::TimedOut;
                            break None;
                        }
                        Err(_) => continue,
                    }
                }
            };

            let mut stop_unconfirmed = false;
            if stopping(end) {
                // EAC-FR-24 / EAC-FR-25 / EAC-FR-HZIE: the container and its
                // whole process tree are terminated, and removal is confirmed
                // by the caller's own `remove_container` on the way out. A kill
                // that the daemon refuses leaves the end of the container not
                // confirmed (EAC-FR-KWXB), and the caller logs it.
                let killed = docker
                    .kill_container(
                        &spec.name,
                        None::<bollard::query_parameters::KillContainerOptions>,
                    )
                    .await;
                stop_unconfirmed = !kill_confirmed(&killed);
            } else if exit_code.is_none() {
                end = RunEnd::Terminated;
            }

            Ok(RuntimeOutcome {
                stop_unconfirmed,
                end,
                exit_code,
                stdout: stdout.finish(observer),
                stderr: stderr.finish(observer),
            })
        })
    }

    fn remove_container<'a>(
        &'a self,
        name: &'a str,
    ) -> BoxFuture<'a, Result<ContainerRemoval, RuntimeError>> {
        Box::pin(async move {
            let docker = self.connect()?;
            let options = bollard::query_parameters::RemoveContainerOptionsBuilder::default()
                .force(true)
                .build();
            match docker.remove_container(name, Some(options)).await {
                Ok(()) => Ok(ContainerRemoval::Gone),
                Err(bollard::errors::Error::DockerResponseServerError { status_code, message }) => {
                    refused_removal(status_code, message)
                }
                Err(e) => Err(RuntimeError::LaunchFailed(e.to_string())),
            }
        })
    }

    /// EAC-FR-HYHG: the volumes that carry the label of a build folder.
    fn build_volumes(&self) -> BoxFuture<'_, Result<Vec<BuildVolume>, RuntimeError>> {
        Box::pin(async move {
            let docker = self.connect()?;
            let filters = std::collections::HashMap::from([(
                "label".to_string(),
                vec![volumes::CHECKOUT_LABEL.to_string()],
            )]);
            let options = bollard::query_parameters::ListVolumesOptionsBuilder::default()
                .filters(&filters)
                .build();
            let listed = control(docker.list_volumes(Some(options))).await?;
            Ok(volumes::of_engine(listed.volumes.unwrap_or_default()))
        })
    }

    fn create_build_volume<'a>(
        &'a self,
        volume: &'a BuildVolume,
    ) -> BoxFuture<'a, Result<(), RuntimeError>> {
        Box::pin(async move {
            let docker = self.connect()?;
            let request = bollard::models::VolumeCreateRequest {
                name: Some(volume.name.clone()),
                labels: Some(std::collections::HashMap::from([(
                    volumes::CHECKOUT_LABEL.to_string(),
                    volume.checkout.clone(),
                )])),
                ..Default::default()
            };
            control(docker.create_volume(request)).await.map(|_| ())
        })
    }

    fn remove_build_volume<'a>(&'a self, name: &'a str) -> BoxFuture<'a, Result<(), RuntimeError>> {
        Box::pin(async move {
            let docker = self.connect()?;
            let options = None::<bollard::query_parameters::RemoveVolumeOptions>;
            control(docker.remove_volume(name, options)).await
        })
    }
}

/// EAC-FR-26, EAC-FR-QMVT: what a removal that the daemon did not accept says
/// of the container. Already gone, because `auto_remove` took it, is the
/// outcome the removal asks for, and `auto_remove` can still be at work on it.
pub(crate) fn refused_removal(
    status_code: u16,
    message: String,
) -> Result<ContainerRemoval, RuntimeError> {
    match status_code {
        404 => Ok(ContainerRemoval::Gone),
        409 if super::removal_in_progress(&message) => Ok(ContainerRemoval::InProgress),
        _ => Err(RuntimeError::LaunchFailed(message)),
    }
}

/// One volume call, bounded so an unresponsive daemon cannot wedge a launch.
#[cfg(not(test))]
async fn control<T>(
    call: impl std::future::Future<Output = Result<T, bollard::errors::Error>>,
) -> Result<T, RuntimeError> {
    match tokio::time::timeout(CONTROL_TIMEOUT, call).await {
        Ok(Ok(answer)) => Ok(answer),
        Ok(Err(error)) => Err(RuntimeError::LaunchFailed(error.to_string())),
        Err(_) => Err(RuntimeError::Unavailable),
    }
}

/// Under `cfg(test)` this backend reaches nothing: the suite must run
/// identically on a machine with a Docker daemon and on one without, so a test
/// binds a recording double through the same seam instead.
#[cfg(test)]
impl DockerRuntime for BollardDocker {
    fn ensure_available(&self) -> BoxFuture<'_, Result<(), RuntimeError>> {
        Box::pin(async move { Err(RuntimeError::Unavailable) })
    }

    fn has_image<'a>(&'a self, _image: &'a str) -> BoxFuture<'a, Result<bool, RuntimeError>> {
        Box::pin(async move { Err(RuntimeError::Unavailable) })
    }

    fn run<'a>(
        &'a self,
        _request: RunRequest<'a>,
    ) -> BoxFuture<'a, Result<RuntimeOutcome, RuntimeError>> {
        Box::pin(async move { Err(RuntimeError::Unavailable) })
    }

    fn remove_container<'a>(
        &'a self,
        _name: &'a str,
    ) -> BoxFuture<'a, Result<ContainerRemoval, RuntimeError>> {
        Box::pin(async move { Err(RuntimeError::Unavailable) })
    }
}

/// The ends of a run that the backend stops itself.
fn stopping(end: RunEnd) -> bool {
    matches!(end, RunEnd::TimedOut | RunEnd::Cancelled | RunEnd::EndedAfterFinalEvent)
}

/// Whether a kill ended the container. A container that is already gone
/// (404) or no longer runs (409) has ended, which is what the kill asks for.
fn kill_confirmed(answer: &Result<(), bollard::errors::Error>) -> bool {
    match answer {
        Ok(()) => true,
        Err(bollard::errors::Error::DockerResponseServerError { status_code, .. }) => {
            matches!(status_code, 404 | 409)
        }
        Err(_) => false,
    }
}

/// How long the Engine loop waits for a line before asking the cancellation
/// token again.
// The Engine loop is compiled out under `cfg(test)`, so the constant is unused
// there.
#[cfg_attr(test, allow(dead_code))]
const POLL_SLICE: Duration = Duration::from_millis(100);

#[cfg(test)]
mod tests {
    use super::*;

    fn refused(status_code: u16) -> Result<(), bollard::errors::Error> {
        Err(bollard::errors::Error::DockerResponseServerError {
            status_code,
            message: "refused".to_string(),
        })
    }

    // EAC-FR-24, EAC-FR-KWXB: a kill that the daemon refuses leaves the end of
    // the container not confirmed. A container that is gone or stopped has
    // ended.
    #[test]
    fn a_refused_kill_leaves_the_end_not_confirmed() {
        assert!(kill_confirmed(&Ok(())));
        assert!(kill_confirmed(&refused(404)));
        assert!(kill_confirmed(&refused(409)));
        assert!(!kill_confirmed(&refused(500)));
        // A failure with no answer from the daemon confirms nothing.
        assert!(!kill_confirmed(&Err(bollard::errors::Error::RequestTimeoutError)));
    }

    // EAC-FR-38, EAC-FR-17: a 404 is an absent image, which a pull corrects.
    // Another error is a daemon that did not answer, and no pull is started.
    #[test]
    fn only_a_404_inspection_is_an_absent_image() {
        assert_eq!(image_presence(Ok(())), Ok(true));
        assert_eq!(image_presence(refused(404)), Ok(false));
        assert_eq!(image_presence(refused(500)), Err(RuntimeError::Unavailable));
        assert_eq!(
            image_presence(Err(bollard::errors::Error::RequestTimeoutError)),
            Err(RuntimeError::Unavailable)
        );
    }

    // EAC-FR-24, EAC-FR-25, EAC-FR-HZIE: the backend stops a run that timed
    // out, was cancelled, or ended after its final event, and no other.
    #[test]
    fn the_backend_stops_only_the_ends_it_caused() {
        assert!(stopping(RunEnd::TimedOut));
        assert!(stopping(RunEnd::Cancelled));
        assert!(stopping(RunEnd::EndedAfterFinalEvent));
        assert!(!stopping(RunEnd::Exited));
        assert!(!stopping(RunEnd::Terminated));
    }
}
