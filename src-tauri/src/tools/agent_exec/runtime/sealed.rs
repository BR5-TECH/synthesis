//! The Docker runtime of the service of a remote environment
//! (`RNV-remote-environments.md` RNV-FR-NODK).
//!
//! Docker keeps each variable of a container in a file of its own until the
//! container is gone. So this runtime names no variable with a credential: a
//! reader in front of the agent takes them from the standard input.

use std::collections::BTreeMap;
use std::sync::Arc;

use super::*;
use crate::tools::agent_exec::remote::script::ENV_READER;

pub struct SealedDocker(pub Arc<dyn DockerRuntime>);

/// The lines that the reader takes, up to the first empty one.
fn lines(env: &BTreeMap<String, SecretString>) -> Result<Vec<u8>, RuntimeError> {
    let mut lines = String::new();
    for (name, value) in env {
        if value.expose().contains(['\n', '\r']) {
            return Err(RuntimeError::LaunchFailed("a launch variable holds a line break".into()));
        }
        lines.push_str(&format!("{name}={}\n", value.expose()));
    }
    lines.push('\n');
    Ok(lines.into_bytes())
}

impl DockerRuntime for SealedDocker {
    fn ensure_available(&self) -> BoxFuture<'_, Result<(), RuntimeError>> {
        self.0.ensure_available()
    }

    fn resolved_program(&self) -> Option<String> {
        self.0.resolved_program()
    }

    fn has_image<'a>(&'a self, image: &'a str) -> BoxFuture<'a, Result<bool, RuntimeError>> {
        self.0.has_image(image)
    }

    fn image_entrypoint<'a>(
        &'a self,
        image: &'a str,
    ) -> BoxFuture<'a, Result<Vec<String>, RuntimeError>> {
        self.0.image_entrypoint(image)
    }

    fn pull_image<'a>(
        &'a self,
        image: &'a str,
        cancel: CancellationToken,
    ) -> BoxFuture<'a, Result<PullEnd, RuntimeError>> {
        self.0.pull_image(image, cancel)
    }

    fn run<'a>(
        &'a self,
        request: RunRequest<'a>,
    ) -> BoxFuture<'a, Result<RuntimeOutcome, RuntimeError>> {
        Box::pin(async move {
            let spec = match request.container {
                Some(spec) if !request.env.is_empty() => spec,
                _ => return self.0.run(request).await,
            };
            let first = match &spec.entrypoint {
                Some(program) => vec![program.clone()],
                None => self.0.image_entrypoint(&spec.image).await?,
            };
            let mut command = vec!["-c".to_string(), ENV_READER.to_string(), "sh".to_string()];
            command.extend(first);
            command.extend(spec.vendor_args.iter().cloned());
            let mut sealed = spec.clone();
            sealed.entrypoint = Some("/bin/sh".to_string());
            sealed.vendor_args = command;
            sealed.env_names = Vec::new();
            let argv = sealed.docker_run_args();
            let stdin = [lines(request.env)?, request.stdin.to_vec()].concat();
            let none = BTreeMap::new();
            self.0
                .run(RunRequest {
                    argv: &argv,
                    container: Some(&sealed),
                    env: &none,
                    stdin: &stdin,
                    ..request
                })
                .await
        })
    }

    fn remove_container<'a>(
        &'a self,
        name: &'a str,
    ) -> BoxFuture<'a, Result<ContainerRemoval, RuntimeError>> {
        self.0.remove_container(name)
    }

    fn socket_group<'a>(
        &'a self,
        probe: &'a SocketGroupProbe,
        cancel: CancellationToken,
    ) -> BoxFuture<'a, Result<u32, String>> {
        self.0.socket_group(probe, cancel)
    }

    fn build_volumes(&self) -> BoxFuture<'_, Result<Vec<BuildVolume>, RuntimeError>> {
        self.0.build_volumes()
    }

    fn create_build_volume<'a>(
        &'a self,
        volume: &'a BuildVolume,
    ) -> BoxFuture<'a, Result<(), RuntimeError>> {
        self.0.create_build_volume(volume)
    }

    fn remove_build_volume<'a>(&'a self, name: &'a str) -> BoxFuture<'a, Result<(), RuntimeError>> {
        self.0.remove_build_volume(name)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::tools::agent_exec::descriptor::{ContainerSpec, NETWORK};

    #[derive(Default)]
    struct Seen(Mutex<Option<(Vec<String>, usize, String)>>);

    impl DockerRuntime for Seen {
        fn ensure_available(&self) -> BoxFuture<'_, Result<(), RuntimeError>> {
            Box::pin(async { Ok(()) })
        }
        fn has_image<'a>(&'a self, _: &'a str) -> BoxFuture<'a, Result<bool, RuntimeError>> {
            Box::pin(async { Ok(true) })
        }
        fn image_entrypoint<'a>(
            &'a self,
            _: &'a str,
        ) -> BoxFuture<'a, Result<Vec<String>, RuntimeError>> {
            Box::pin(async { Ok(vec!["/entry".to_string()]) })
        }
        fn run<'a>(
            &'a self,
            request: RunRequest<'a>,
        ) -> BoxFuture<'a, Result<RuntimeOutcome, RuntimeError>> {
            let stdin = String::from_utf8_lossy(request.stdin).into_owned();
            *self.0.lock().unwrap() = Some((request.argv.to_vec(), request.env.len(), stdin));
            Box::pin(async { Err(RuntimeError::Unavailable) })
        }
        fn remove_container<'a>(
            &'a self,
            _: &'a str,
        ) -> BoxFuture<'a, Result<ContainerRemoval, RuntimeError>> {
            Box::pin(async { Err(RuntimeError::Unavailable) })
        }
    }

    // RNV-FR-NODK: Docker hears neither the name nor the value of a credential.
    // The reader gets them, and the agent then gets its task.
    #[tokio::test]
    async fn a_credential_goes_in_through_the_standard_input() {
        let spec = ContainerSpec {
            name: "turn".to_string(),
            image: "agent:1".to_string(),
            vendor_args: vec!["--print".to_string()],
            env_names: vec!["AGENT_TOKEN".to_string()],
            env_literals: Vec::new(),
            mounts: Vec::new(),
            volumes: Vec::new(),
            groups: Vec::new(),
            extra_hosts: Vec::new(),
            workdir: "/w".to_string(),
            host_uid: 1,
            host_gid: 1,
            entrypoint: None,
            network: NETWORK,
        };
        let env =
            BTreeMap::from([("AGENT_TOKEN".to_string(), SecretString::new("s3cret".to_string()))]);
        let seen = Arc::new(Seen::default());
        let argv = spec.docker_run_args();
        let request = RunRequest {
            argv: &argv,
            container: Some(&spec),
            env: &env,
            stdin: b"the task",
            timeout: Duration::from_secs(1),
            cancel: CancellationToken::new(),
            stdout_limit: 1,
            stderr_limit: 1,
            observer: None,
            final_event: None,
        };
        let _ = SealedDocker(seen.clone()).run(request).await;
        let (argv, env, stdin) = seen.0.lock().unwrap().take().unwrap();
        let line = argv.join(" ");
        assert!(!line.contains("AGENT_TOKEN") && !line.contains("s3cret"), "{line}");
        assert!(line.contains("--entrypoint /bin/sh") && line.ends_with("sh /entry --print"));
        assert_eq!((env, stdin.as_str()), (0, "AGENT_TOKEN=s3cret\n\nthe task"));
    }
}
