//! Preparation of the machine: its tools and the vendor image
//! (REX-FR-TOOL .. REX-FR-BNDS).

use std::pin::Pin;
use std::process::Stdio;
use std::task::{Context, Poll};
use std::time::Duration;

use sha2::{Digest, Sha256};
use tokio::io::{AsyncRead, ReadBuf};

use super::super::runtime::{BoxFuture, CancellationToken};
use super::script::Folders;
use super::step::{step, with_elapsed, MachineCommand, Tail, SHORT_STEP};
use crate::compute::shell::{capture, quote, Input, RemoteShell};
use crate::compute::{
    ComputeError, ERR_IMAGE_ARCH, ERR_IMAGE_MISSING, ERR_IMAGE_PREPARE, ERR_TIMEOUT,
    ERR_TOOL_MISSING,
};
use crate::docker::ResolvedDockerBackend;

/// REX-FR-BNDS: the time limit of each step.
const INSTALL_LIMIT: Duration = Duration::from_secs(15 * 60);
const IMAGE_LIMIT: Duration = Duration::from_secs(60 * 60);
const QUERY_LIMIT: Duration = SHORT_STEP;
/// How often a shipped image reports its progress.
const PROGRESS_STEP: u64 = 50 * 1024 * 1024;

/// How the image reaches the machine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Delivery {
    Ship,
    /// `None` where the image has no Dockerfile in the project.
    Build(Option<BuildSpec>),
}

/// The Dockerfile and the context, relative to the project root.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildSpec {
    pub dockerfile: String,
    pub context: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalImage {
    pub id: String,
    pub architecture: String,
}

/// The images of this computer, for the `ship` way.
pub trait LocalImages: Send + Sync {
    /// `None` where this computer does not hold the image.
    fn inspect<'a>(
        &'a self,
        reference: &'a str,
    ) -> BoxFuture<'a, Result<Option<LocalImage>, ComputeError>>;

    /// The archive of `docker save`, as a stream.
    fn save(&self, reference: &str) -> Result<Pin<Box<dyn AsyncRead + Send>>, ComputeError>;
}

/// The verified Docker backend of this computer.
pub struct HostImages(pub Option<ResolvedDockerBackend>);

/// Records a failed step in the log: its name and its exit status, where it has
/// one. It gets no output.
pub(super) type StepFailed<'a> = &'a (dyn Fn(&str, Option<u32>) + Send + Sync);

fn prepare_failed(step: &str, reason: &str) -> ComputeError {
    ComputeError::new(ERR_IMAGE_PREPARE, format!("The {step} step {reason} on the machine."))
}

pub(super) fn not_built_here() -> ComputeError {
    ComputeError::new(
        ERR_IMAGE_MISSING,
        "The image is not built on this computer. Build it here, or choose the Build way in Project settings.",
    )
}

pub(super) fn no_dockerfile() -> ComputeError {
    ComputeError::new(
        ERR_IMAGE_MISSING,
        "The image has no Dockerfile in the project, so it cannot be built on the machine.",
    )
}

fn no_local_docker() -> ComputeError {
    ComputeError::new(
        ERR_IMAGE_MISSING,
        "Docker on this computer did not answer. Start it, or choose the Build way in Project settings.",
    )
}

/// The output of a `docker save` process, which ends with the reader.
struct Saved {
    _child: tokio::process::Child,
    stdout: tokio::process::ChildStdout,
}

impl AsyncRead for Saved {
    fn poll_read(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.stdout).poll_read(context, buffer)
    }
}

impl LocalImages for HostImages {
    fn inspect<'a>(
        &'a self,
        reference: &'a str,
    ) -> BoxFuture<'a, Result<Option<LocalImage>, ComputeError>> {
        Box::pin(async move {
            match &self.0 {
                Some(ResolvedDockerBackend::Cli { path }) => {
                    let output = tokio::process::Command::new(path)
                        .args([
                            "image",
                            "inspect",
                            "--format",
                            "{{.Id}} {{.Architecture}}",
                            reference,
                        ])
                        .stdin(Stdio::null())
                        .kill_on_drop(true)
                        .output();
                    let output = tokio::time::timeout(QUERY_LIMIT, output)
                        .await
                        .map_err(|_| no_local_docker())?
                        .map_err(|_| no_local_docker())?;
                    let text = String::from_utf8_lossy(&output.stdout);
                    let mut words = text.split_whitespace();
                    Ok(match (output.status.success(), words.next(), words.next()) {
                        (true, Some(id), Some(architecture)) => Some(LocalImage {
                            id: id.to_string(),
                            architecture: architecture.to_string(),
                        }),
                        _ => None,
                    })
                }
                Some(ResolvedDockerBackend::Engine { endpoint }) => {
                    engine_inspect(endpoint, reference).await
                }
                None => Err(no_local_docker()),
            }
        })
    }

    fn save(&self, reference: &str) -> Result<Pin<Box<dyn AsyncRead + Send>>, ComputeError> {
        match &self.0 {
            Some(ResolvedDockerBackend::Cli { path }) => {
                let mut child = tokio::process::Command::new(path)
                    .args(["save", reference])
                    .stdin(Stdio::null())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::null())
                    .kill_on_drop(true)
                    .spawn()
                    .map_err(|_| no_local_docker())?;
                let stdout = child.stdout.take().ok_or_else(no_local_docker)?;
                Ok(Box::pin(Saved { _child: child, stdout }))
            }
            Some(ResolvedDockerBackend::Engine { endpoint }) => engine_save(endpoint, reference),
            None => Err(no_local_docker()),
        }
    }
}

/// The test build reaches no Docker Engine of this computer.
#[cfg(test)]
async fn engine_inspect(
    _: &crate::docker::DockerEndpoint,
    _: &str,
) -> Result<Option<LocalImage>, ComputeError> {
    Err(no_local_docker())
}

#[cfg(test)]
fn engine_save(
    _: &crate::docker::DockerEndpoint,
    _: &str,
) -> Result<Pin<Box<dyn AsyncRead + Send>>, ComputeError> {
    Err(no_local_docker())
}

#[cfg(not(test))]
async fn engine_inspect(
    endpoint: &crate::docker::DockerEndpoint,
    reference: &str,
) -> Result<Option<LocalImage>, ComputeError> {
    let docker = crate::docker::connect(endpoint, QUERY_LIMIT).map_err(|_| no_local_docker())?;
    Ok(docker.inspect_image(reference).await.ok().and_then(|image| {
        Some(LocalImage { id: image.id?, architecture: image.architecture.unwrap_or_default() })
    }))
}

#[cfg(not(test))]
fn engine_save(
    endpoint: &crate::docker::DockerEndpoint,
    reference: &str,
) -> Result<Pin<Box<dyn AsyncRead + Send>>, ComputeError> {
    let docker = crate::docker::connect(endpoint, IMAGE_LIMIT).map_err(|_| no_local_docker())?;
    let (mut writer, reader) = tokio::io::duplex(1024 * 1024);
    let reference = reference.to_string();
    tokio::spawn(async move {
        use futures_util::StreamExt;
        use tokio::io::AsyncWriteExt;
        let mut stream = docker.export_image(&reference);
        // A broken archive makes `docker load` fail on the machine.
        while let Some(Ok(chunk)) = stream.next().await {
            if writer.write_all(&chunk).await.is_err() {
                break;
            }
        }
    });
    Ok(Box::pin(reader))
}

/// Counts the bytes of a shipped image and reports them.
struct Counted {
    inner: Pin<Box<dyn AsyncRead + Send>>,
    sent: u64,
    next: u64,
    report: Box<dyn Fn(u64) + Send>,
}

impl AsyncRead for Counted {
    fn poll_read(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        let before = buffer.filled().len();
        let polled = self.inner.as_mut().poll_read(context, buffer);
        self.sent += (buffer.filled().len() - before) as u64;
        if self.sent >= self.next {
            self.next = self.sent + PROGRESS_STEP;
            (self.report)(self.sent);
        }
        polled
    }
}

/// Run a query of one step, but stop it on a cancel or after the query limit.
async fn bounded<T>(
    work: impl std::future::Future<Output = Result<T, ComputeError>>,
    cancel: &CancellationToken,
    name: &str,
) -> Result<T, ComputeError> {
    step(cancel, QUERY_LIMIT, work).await.map_err(|error| named(error, name))
}

/// REX-FR-BNDS: a time limit is a failure of the step that it ended.
fn named(error: ComputeError, step: &str) -> ComputeError {
    match error.code {
        ERR_TIMEOUT => prepare_failed(step, "did not finish in time"),
        _ => error,
    }
}

/// One long command of the preparation, with its progress and its cause.
struct Long<'a> {
    command: MachineCommand<'a>,
    step: &'a str,
    /// The sentence that a report puts in front of the elapsed time.
    label: &'a str,
    secrets: &'a [&'a str],
    failed: StepFailed<'a>,
}

impl Long<'_> {
    async fn run(
        &self,
        script: &str,
        input: Input,
        report: &(dyn Fn(&str) + Sync),
    ) -> Result<(), ComputeError> {
        let mut tail = Tail::default();
        let work = self.command.run(script, input, &mut tail);
        let status = match with_elapsed(work, self.label, report).await {
            Ok(status) => status,
            Err(error) => {
                if error.code == ERR_TIMEOUT {
                    (self.failed)(self.step, None);
                }
                return Err(named(error, self.step));
            }
        };
        if status == 0 {
            return Ok(());
        }
        (self.failed)(self.step, Some(status));
        // REX-FR-SXUK: the author reads the cause on the run.
        let mut error = prepare_failed(self.step, &format!("failed (exit {status})"));
        error.message.push_str(&tail.cause(self.secrets));
        Err(error)
    }
}

const CHECK_TOOLS: &str = r#"for t in tmux git docker; do command -v "$t" >/dev/null 2>&1 || echo "$t"; done
if command -v docker >/dev/null 2>&1 && ! docker info >/dev/null 2>&1; then echo docker-access; fi"#;

/// REX-FR-INST: the one install procedure of a provisioned VM. It holds no
/// secret. A first boot can still run its own package work, so it waits.
const INSTALL_TOOLS: &str = r#"set -e
export DEBIAN_FRONTEND=noninteractive
if command -v cloud-init >/dev/null 2>&1; then cloud-init status --wait >/dev/null 2>&1 || true; fi
need=""
command -v tmux >/dev/null 2>&1 || need="$need tmux"
command -v git >/dev/null 2>&1 || need="$need git"
command -v docker >/dev/null 2>&1 || need="$need docker.io"
if [ -n "$need" ]; then
  apt-get -o DPkg::Lock::Timeout=600 update -q
  case "$need " in *" docker.io "*)
    if apt-cache show docker-buildx >/dev/null 2>&1; then need="$need docker-buildx"; fi ;;
  esac
  apt-get -o DPkg::Lock::Timeout=600 install -y -q $need
fi
docker info >/dev/null 2>&1 || systemctl start docker"#;

/// The tools the machine lacks, one name each.
pub(crate) async fn missing_tools(shell: &dyn RemoteShell) -> Result<Vec<String>, ComputeError> {
    let answer = capture(shell, CHECK_TOOLS, Input::None).await?;
    Ok(answer.text().lines().map(str::to_string).collect())
}

/// REX-FR-TOOL / REX-FR-NOIN. `folder` is the turn folder on the machine.
pub(super) async fn tools(
    shell: &dyn RemoteShell,
    provisioned: bool,
    folder: &str,
    cancel: &CancellationToken,
    report: &(dyn Fn(&str) + Sync),
    failed: StepFailed<'_>,
) -> Result<(), ComputeError> {
    let mut missing = bounded(missing_tools(shell), cancel, "install").await?;
    if !missing.is_empty() && provisioned {
        let label = format!("Installing {}", missing.join(", "));
        report(&label);
        let install = Long {
            command: MachineCommand { shell, folder, cancel, limit: INSTALL_LIMIT },
            step: "install",
            label: &label,
            secrets: &[],
            failed,
        };
        install.run(INSTALL_TOOLS, Input::None, report).await?;
        missing = bounded(missing_tools(shell), cancel, "install").await?;
    }
    if missing.is_empty() {
        return Ok(());
    }
    let names = missing.join(", ").replace("docker-access", "access to Docker for the SSH user");
    Err(ComputeError::new(
        ERR_TOOL_MISSING,
        format!("The machine lacks {names}. Install it on the host, then use Continue."),
    ))
}

fn digest(text: &str) -> String {
    Sha256::digest(text.as_bytes()).iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// The image of the launch, on the machine. It is prepared again only where
/// its key changed (REX-FR-CACH).
pub(super) struct ImageJob<'a> {
    pub shell: &'a dyn RemoteShell,
    pub home: &'a str,
    pub folders: &'a Folders,
    pub image: &'a str,
    pub delivery: &'a Delivery,
    pub local: &'a dyn LocalImages,
    pub cancel: &'a CancellationToken,
    /// The turn folder on the machine.
    pub folder: &'a str,
    /// The values that no sentence of a failure can show.
    pub secrets: &'a [&'a str],
    pub failed: StepFailed<'a>,
}

impl ImageJob<'_> {
    async fn query(&self, script: &str, step: &str) -> Result<(u32, String), ComputeError> {
        let work = async {
            let answer = capture(self.shell, script, Input::None).await?;
            Ok((answer.status, answer.text()))
        };
        bounded(work, self.cancel, step).await
    }

    pub(super) async fn prepare(
        &self,
        report: impl Fn(&str) + Send + Sync + Clone + 'static,
    ) -> Result<(), ComputeError> {
        let marker = format!("{}/.synthesis/images/{}", self.home, digest(self.image));
        let (key, step) = match self.delivery {
            Delivery::Ship => {
                let local = self.local.inspect(self.image).await?.ok_or_else(not_built_here)?;
                let (_, remote) =
                    self.query("docker version --format '{{.Server.Arch}}'", "ship").await?;
                if !local.architecture.is_empty() && local.architecture != remote {
                    return Err(ComputeError::new(
                        ERR_IMAGE_ARCH,
                        format!(
                            "The image is built for {}, and the machine is {remote}. Choose the Build way in Project settings.",
                            local.architecture
                        ),
                    ));
                }
                (format!("ship {}", local.id), "ship")
            }
            Delivery::Build(spec) => {
                let spec = spec.as_ref().ok_or_else(no_dockerfile)?;
                let hash = format!(
                    "cd {} && sha256sum < {}",
                    quote(&self.folders.repository()),
                    quote(&spec.dockerfile)
                );
                let (status, sum) = self.query(&hash, "build").await?;
                if status != 0 {
                    return Err(ComputeError::new(
                        ERR_IMAGE_MISSING,
                        "The Dockerfile of the image is not in the branch that the machine cloned.",
                    ));
                }
                (format!("build {} {sum}", spec.context), "build")
            }
        };
        let held = format!(
            "[ \"$(cat {marker} 2>/dev/null)\" = {key} ] && docker image inspect {image} >/dev/null 2>&1",
            marker = quote(&marker),
            key = quote(&key),
            image = quote(self.image),
        );
        if self.query(&held, step).await?.0 == 0 {
            return Ok(());
        }
        let (script, input, label) = match self.delivery {
            Delivery::Ship => {
                report("Shipping the image");
                let progress = report.clone();
                let counted = Counted {
                    inner: self.local.save(self.image)?,
                    sent: 0,
                    next: PROGRESS_STEP,
                    report: Box::new(move |sent| {
                        progress(&format!("Shipping the image: {} MB sent", sent / (1024 * 1024)))
                    }),
                };
                let input = Input::Reader(Box::pin(counted));
                ("docker load".to_string(), input, "Shipping the image")
            }
            Delivery::Build(Some(spec)) => {
                report("Building the image on the machine");
                // BuildKit needs the `buildx` plugin, which not each Docker has.
                let script = format!(
                    "cd {} || exit 1\nif docker buildx version >/dev/null 2>&1; then export DOCKER_BUILDKIT=1; fi\ndocker build -q -f {} -t {} {}",
                    quote(&self.folders.repository()),
                    quote(&spec.dockerfile),
                    quote(self.image),
                    quote(&spec.context),
                );
                (script, Input::None, "Building the image on the machine")
            }
            Delivery::Build(None) => return Err(no_dockerfile()),
        };
        let prepare = Long {
            command: MachineCommand {
                shell: self.shell,
                folder: self.folder,
                cancel: self.cancel,
                limit: IMAGE_LIMIT,
            },
            step,
            label,
            secrets: self.secrets,
            failed: self.failed,
        };
        // A shipped image reports the bytes that it sent, and no elapsed time.
        match self.delivery {
            Delivery::Ship => prepare.run(&script, input, &|_| {}).await?,
            Delivery::Build(_) => prepare.run(&script, input, &report).await?,
        }
        // The image that `docker load` made must answer to the reference.
        let mark = format!(
            "docker image inspect {image} >/dev/null && mkdir -p {folder} && printf %s {key} >{marker}",
            image = quote(self.image),
            folder = quote(&format!("{}/.synthesis/images", self.home)),
            key = quote(&key),
            marker = quote(&marker),
        );
        match self.query(&mark, step).await?.0 {
            0 => Ok(()),
            status => {
                (self.failed)(step, Some(status));
                Err(prepare_failed(step, "did not give the image"))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    /// The machine of a remote turn runs Linux (REX-FR-ENTR).
    #[cfg(target_os = "linux")]
    mod linux {
        use super::super::*;
        use crate::compute::tests::{fake_programs, LocalMachine};

        /// `apt-get` of the VM: it records the install and makes the programs.
        const APT_GET: &str = r#"#!/bin/sh
case "$*" in *update*) exit 0 ;; esac
for word in "$@"; do
  case "$word" in
    tmux|docker.io) printf '#!/bin/sh\nexit 0\n' >"$BIN/${word%.io}"; chmod +x "$BIN/${word%.io}" ;;
  esac
done
echo "$@" >"$STATE/installed"
"#;

        // REX-FR-INST, REX-FR-BULD: a provisioned VM gets `buildx` with its Docker
        // where the distribution has that package.
        #[tokio::test]
        async fn a_new_vm_gets_buildx_where_the_distribution_has_it() {
            for (has_buildx, packages) in
                [(true, "tmux docker.io docker-buildx"), (false, "tmux docker.io")]
            {
                let root = tempfile::tempdir().unwrap();
                let apt_cache =
                    if has_buildx { "#!/bin/sh\nexit 0\n" } else { "#!/bin/sh\nexit 1\n" };
                let programs =
                    [("apt-get", APT_GET), ("apt-cache", apt_cache), ("git", "#!/bin/sh\n")];
                let bin = fake_programs(root.path(), &programs);
                // Only these programs of this computer are on the VM.
                let path = std::env::var_os("PATH").unwrap();
                for name in ["sh", "timeout", "mkdir", "cat", "chmod"] {
                    let real = std::env::split_paths(&path)
                        .map(|dir| dir.join(name))
                        .find(|file| file.is_file())
                        .expect(name);
                    std::os::unix::fs::symlink(real, bin.join(name)).unwrap();
                }
                let text = |path: &std::path::Path| path.display().to_string();
                let env = [("PATH", text(&bin)), ("BIN", text(&bin)), ("STATE", text(root.path()))]
                    .map(|(name, value)| (name.to_string(), value))
                    .to_vec();
                let machine = LocalMachine::new(env);
                let folder = text(&root.path().join("turn"));

                let cancel = CancellationToken::new();
                tools(machine.as_ref(), true, &folder, &cancel, &|_| {}, &|_, _| {}).await.unwrap();

                let installed = std::fs::read_to_string(root.path().join("installed")).unwrap();
                assert!(installed.trim_end().ends_with(&format!("-q {packages}")), "{installed}");
            }
        }
    }
}
