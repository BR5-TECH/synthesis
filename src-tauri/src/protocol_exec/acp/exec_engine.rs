//! Agent commands through the Docker Engine (EAP-FR-RBXQ, EAP-FR-JHGK).
//!
//! Under `cfg(test)` the Engine is never reached, as in `BollardDocker`.

use std::sync::Arc;

use super::exec::{
    ContainerExec, ExecCommand, TerminalContainer, TerminalContainerLauncher, TerminalContainerSpec,
};
use super::BoxFuture;
use crate::terminals::process::ProcessHandle;

/// Starts terminal containers through the Docker Engine the author verified.
pub struct EngineTerminals {
    #[cfg_attr(test, allow(dead_code))]
    pub endpoint: crate::docker::DockerEndpoint,
}

/// Runs commands in a named container through the Docker Engine.
pub struct EngineExec {
    #[cfg_attr(test, allow(dead_code))]
    pub endpoint: crate::docker::DockerEndpoint,
    #[cfg_attr(test, allow(dead_code))]
    pub container: String,
}

#[cfg(test)]
impl TerminalContainerLauncher for EngineTerminals {
    fn start(
        &self,
        _spec: TerminalContainerSpec,
    ) -> BoxFuture<'_, Result<Arc<dyn TerminalContainer>, String>> {
        Box::pin(async { Err("no Docker Engine under test".to_string()) })
    }
}

#[cfg(test)]
impl ContainerExec for EngineExec {
    fn exec(&self, _command: ExecCommand) -> BoxFuture<'_, Result<ProcessHandle, String>> {
        Box::pin(async { Err("no Docker Engine under test".to_string()) })
    }
}

#[cfg(test)]
impl TerminalContainer for EngineExec {
    fn remove(&self) -> BoxFuture<'_, ()> {
        Box::pin(async {})
    }
}

#[cfg(not(test))]
mod engine {
    use std::sync::Mutex;
    use std::time::Duration;

    use futures_util::StreamExt;
    use tokio::sync::{mpsc, oneshot};

    use super::super::exec::{pid_file, KEEP_ALIVE, PID_KILL, PID_WRAPPER};
    use super::super::one_line;
    use super::*;
    use crate::terminals::process::{ProcessControl, OUTPUT_QUEUE_CHUNKS};

    const CONTROL: Duration = Duration::from_secs(30);

    fn docker(endpoint: &crate::docker::DockerEndpoint) -> Result<bollard::Docker, String> {
        crate::docker::connect(endpoint, crate::docker::connect_bound(CONTROL))
            .map_err(|_| "the Docker Engine is not available".to_string())
    }

    /// Ends an Engine exec: the Engine has no exec kill, so the process is
    /// killed through a second exec, by the id it wrote to its pid file.
    struct EngineControl {
        kill: Mutex<Option<oneshot::Sender<()>>>,
    }

    impl ProcessControl for EngineControl {
        fn write(&self, _data: &[u8]) -> std::io::Result<()> {
            Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "no input"))
        }

        fn resize(&self, _cols: u16, _rows: u16) -> std::io::Result<()> {
            Ok(())
        }

        fn terminate(&self) {
            let sender = self.kill.lock().unwrap_or_else(|e| e.into_inner()).take();
            if let Some(sender) = sender {
                let _ = sender.send(());
            }
        }
    }

    /// EAP-FR-OMXF: the pid that the Engine reports for an exec is a host
    /// pid, so the kill uses the pid file that the command wrote inside the
    /// container.
    async fn kill_exec(docker: &bollard::Docker, container: &str, pid_file: &str) {
        let options = bollard::exec::CreateExecOptions::<String> {
            cmd: Some(vec!["/bin/sh".into(), "-c".into(), PID_KILL.into(), pid_file.to_string()]),
            ..Default::default()
        };
        if let Ok(created) = docker.create_exec(container, options).await {
            let detached = bollard::exec::StartExecOptions { detach: true, ..Default::default() };
            let _ = docker.start_exec(&created.id, Some(detached)).await;
        }
    }

    pub(super) async fn exec(
        endpoint: &crate::docker::DockerEndpoint,
        container: &str,
        command: ExecCommand,
    ) -> Result<ProcessHandle, String> {
        let docker = docker(endpoint)?;
        let pid_file = pid_file();
        let mut cmd = vec!["/bin/sh".to_string(), "-c".to_string(), PID_WRAPPER.to_string()];
        cmd.push(pid_file.clone());
        cmd.push(command.program.clone());
        cmd.extend(command.args.iter().cloned());
        let env = command.env.iter().map(|(name, value)| format!("{name}={value}")).collect();
        let options = bollard::exec::CreateExecOptions::<String> {
            attach_stdout: Some(true),
            attach_stderr: Some(true),
            tty: Some(false),
            env: Some(env),
            cmd: Some(cmd),
            working_dir: Some(command.cwd.clone()),
            ..Default::default()
        };
        let created = docker
            .create_exec(container, options)
            .await
            .map_err(|e| one_line(&e.to_string(), 300))?;
        let started = docker
            .start_exec(&created.id, None)
            .await
            .map_err(|e| one_line(&e.to_string(), 300))?;
        let bollard::exec::StartExecResults::Attached { mut output, .. } = started else {
            return Err("the exec did not attach".to_string());
        };
        let (output_tx, output_rx) = mpsc::channel::<Vec<u8>>(OUTPUT_QUEUE_CHUNKS);
        let (exit_tx, exit_rx) = oneshot::channel::<Option<i32>>();
        let (kill_tx, mut kill_rx) = oneshot::channel::<()>();
        let id = created.id.clone();
        let name = container.to_string();
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    item = output.next() => match item {
                        Some(Ok(item)) => {
                            let bytes = item.into_bytes().to_vec();
                            if output_tx.send(bytes).await.is_err() {
                                break;
                            }
                        }
                        _ => break,
                    },
                    _ = &mut kill_rx => {
                        kill_exec(&docker, &name, &pid_file).await;
                        break;
                    }
                }
            }
            drop(output_tx);
            let code = docker
                .inspect_exec(&id)
                .await
                .ok()
                .and_then(|inspect| inspect.exit_code)
                .map(|code| code as i32);
            let _ = exit_tx.send(code);
        });
        Ok(ProcessHandle {
            output: output_rx,
            exit: exit_rx,
            control: Arc::new(EngineControl { kill: Mutex::new(Some(kill_tx)) }),
            environment_name: Some(container.to_string()),
        })
    }

    pub(super) async fn remove(endpoint: &crate::docker::DockerEndpoint, container: &str) {
        let Ok(docker) = docker(endpoint) else { return };
        let options =
            bollard::query_parameters::RemoveContainerOptionsBuilder::default().force(true).build();
        let _ = docker.remove_container(container, Some(options)).await;
    }

    pub(super) async fn start(
        endpoint: &crate::docker::DockerEndpoint,
        spec: &TerminalContainerSpec,
    ) -> Result<(), String> {
        use crate::tools::agent_exec::runtime::{CancellationToken, DockerRuntime, PullEnd};
        let runtime = crate::tools::agent_exec::runtime::BollardDocker::new(endpoint.clone());
        if !runtime.has_image(&spec.image).await.unwrap_or(false) {
            match runtime.pull_image(&spec.image, CancellationToken::new()).await {
                Ok(PullEnd::Pulled) => {}
                _ => return Err("the terminal image could not be pulled".to_string()),
            }
        }
        let docker = docker(endpoint)?;
        let (uid, gid) = crate::tools::agent_exec::descriptor::host_ids();
        let mount = bollard::models::Mount {
            target: Some(spec.target.clone()),
            source: Some(spec.host_directory.clone()),
            typ: Some(bollard::models::MountType::BIND),
            ..Default::default()
        };
        let config = bollard::models::ContainerCreateBody {
            image: Some(spec.image.clone()),
            entrypoint: Some(vec!["/bin/sh".to_string()]),
            cmd: Some(KEEP_ALIVE.iter().map(|s| s.to_string()).collect()),
            user: Some(format!("{uid}:{gid}")),
            working_dir: Some(spec.target.clone()),
            host_config: Some(bollard::models::HostConfig {
                mounts: Some(vec![mount]),
                auto_remove: Some(true),
                ..Default::default()
            }),
            ..Default::default()
        };
        let create = bollard::query_parameters::CreateContainerOptionsBuilder::default()
            .name(&spec.name)
            .build();
        // EAP-FR-OMXF: a start that fails or is dropped after the create
        // can leave the container behind, so it is removed by name.
        let (held, name) = (endpoint.clone(), spec.name.clone());
        let guard = super::super::cleanup::RemoveOnDrop::new(move || {
            Box::pin(async move { remove(&held, &name).await })
        });
        if let Err(e) = docker.create_container(Some(create), config).await {
            guard.remove_now().await;
            return Err(one_line(&e.to_string(), 300));
        }
        if let Err(e) = docker
            .start_container(&spec.name, None::<bollard::query_parameters::StartContainerOptions>)
            .await
        {
            guard.remove_now().await;
            return Err(one_line(&e.to_string(), 300));
        }
        guard.disarm();
        Ok(())
    }
}

#[cfg(not(test))]
impl ContainerExec for EngineExec {
    fn exec(&self, command: ExecCommand) -> BoxFuture<'_, Result<ProcessHandle, String>> {
        Box::pin(engine::exec(&self.endpoint, &self.container, command))
    }
}

#[cfg(not(test))]
impl TerminalContainer for EngineExec {
    fn remove(&self) -> BoxFuture<'_, ()> {
        Box::pin(engine::remove(&self.endpoint, &self.container))
    }
}

#[cfg(not(test))]
impl TerminalContainerLauncher for EngineTerminals {
    fn start(
        &self,
        spec: TerminalContainerSpec,
    ) -> BoxFuture<'_, Result<Arc<dyn TerminalContainer>, String>> {
        Box::pin(async move {
            engine::start(&self.endpoint, &spec).await?;
            let container: Arc<dyn TerminalContainer> =
                Arc::new(EngineExec { endpoint: self.endpoint.clone(), container: spec.name });
            Ok(container)
        })
    }
}
