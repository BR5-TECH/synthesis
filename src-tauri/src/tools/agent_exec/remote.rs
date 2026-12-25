//! A turn on a remote machine (`../core/REX-remote-execution.md`). The launch
//! composes the same container as for a local Docker turn. This module opens
//! the machine, moves the code through the exchange branch, runs the container
//! in a `tmux` session, and reads it.

mod back;
mod cleanup;
mod discard;
mod earlier;
mod finish;
mod follow;
mod open;
pub mod prepare;
pub(in crate::tools::agent_exec) mod script;
pub mod side;
mod step;

use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

use sha2::{Digest, Sha256};

pub use self::cleanup::{end_sessions, retry_ends};
use self::discard::gate_of;
#[cfg(test)]
pub use self::discard::is_discarded;
pub use self::discard::{after_pushes, mark_discarded, unmark_discarded};
use self::follow::{Followed, Frames, SessionEnd};
use self::open::{endpoint, token_line};
use self::prepare::{ImageWay, LocalImages};
use self::script::Folders;
use self::step::{step, SHORT_STEP};
pub(crate) use self::step::{with_elapsed, Tail};
use super::descriptor::ContainerSpec;
use super::exchange_turn::ExchangeScope;
use super::final_event::{FinalEventRule, FinalEventWatch};
use super::runtime::{
    CancellationToken, CapturedStream, RunEnd, RuntimeOutcome, StreamChannel, StreamObserver,
};
use super::{AgentExecution, AgentExecutionError, TurnKind};
use crate::agentic::SecretString;
use crate::compute::ledger::SessionRecord;
use crate::compute::manager::{ComputeManager, Lease};
use crate::compute::registry::ProviderRecord;
use crate::compute::shell::{self, Input, Shell, Tunnel};
use crate::compute::{
    ComputeError, ERR_CANCELLED, ERR_DEVCONTAINER, ERR_MACHINE_DESTROYED, ERR_REMOTE_COMMAND,
    ERR_SSH_APPROVAL, ERR_SSH_UNREACHABLE,
};
use crate::log_fields;
use crate::logging::{self, Domain, LogSink, BUFFER};

/// REX-FR-QUIT: the runs whose turn the exit of the application, or the close
/// of their project, cancels. That cancel detaches and ends nothing on the
/// machine.
static DETACHED: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Default::default);

fn detached() -> std::sync::MutexGuard<'static, HashSet<String>> {
    DETACHED.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn detach_run(run_id: &str) {
    detached().insert(run_id.to_string());
}

#[cfg(test)]
pub fn is_detached(run_id: &str) -> bool {
    detached().contains(run_id)
}

/// REX-FR-RCON: how long a lost link is tried again, and the longest pause.
#[derive(Clone, Copy, Debug)]
pub struct Reconnect {
    pub limit: Duration,
    pub first_delay: Duration,
    pub longest_delay: Duration,
}

impl Default for Reconnect {
    fn default() -> Self {
        Self {
            limit: Duration::from_secs(10 * 60),
            first_delay: Duration::from_secs(1),
            longest_delay: Duration::from_secs(30),
        }
    }
}

/// Who shows where the turn stands (REX-FR-PHAS).
pub trait RemoteStatus: Send + Sync {
    fn report(&self, phase: &str, detail: &str, lease: Option<&Lease>);
}

/// Everything a remote launch needs besides the request of the turn.
pub struct RemoteLaunch {
    pub manager: Arc<ComputeManager>,
    pub provider: ProviderRecord,
    pub project_key: String,
    pub stream_key: String,
    pub stream_name: String,
    pub run_id: String,
    /// The part of the loop, which with the run names the session.
    pub part: String,
    pub image_way: ImageWay,
    pub local_images: Arc<dyn LocalImages>,
    /// REX-FR-SIDE: the folders of the run that the exchange does not carry.
    pub side_folders: Vec<String>,
    /// All the providers, so that an earlier session can be reached on its
    /// own machine (REX-FR-CJSE).
    pub providers: Vec<ProviderRecord>,
    /// What names the folder on a host: the stream, or the run where it has
    /// no stream (REX-FR-LKAA).
    pub folder_key: String,
    /// The turn runs on this computer, and only brings earlier edits back.
    pub stay_local: bool,
    pub status: Arc<dyn RemoteStatus>,
    pub reconnect: Reconnect,
}

/// REX-FR-TIME: how long the machine lets a turn run. A turn that can wait for
/// the author gets a bounded time more, and not the days of the turn clock.
pub(super) fn machine_limit(turn: Duration, runtime: Duration) -> Duration {
    const AUTHOR_WAIT: Duration = Duration::from_secs(4 * 60 * 60);
    runtime.min(turn.saturating_add(AUTHOR_WAIT))
}

/// REX-FR-REFU: what a remote machine cannot run.
pub(super) fn refuse(
    devcontainer: bool,
    // The code and the sentence for a credential that cannot leave this machine.
    local_credential: Option<(&'static str, &'static str)>,
) -> Result<(), AgentExecutionError> {
    if devcontainer {
        return Err(AgentExecutionError::RemoteFailed(ComputeError::new(
            ERR_DEVCONTAINER,
            "A dev container project cannot run remotely. Set the execution target to Local.",
        )));
    }
    if let Some((code, message)) = local_credential {
        return Err(AgentExecutionError::RemoteFailed(ComputeError::new(code, message)));
    }
    Ok(())
}

/// What `open` needs of the launch.
pub(super) struct Opening<'a> {
    pub vendor: &'a str,
    pub image: &'a str,
    pub execution_directory: &'a Path,
    pub exchange: Option<&'a ExchangeScope>,
    pub launch_files: &'a [super::cli_agents::LaunchFile],
    pub resume: bool,
    pub cancel: CancellationToken,
}

pub(super) enum Opened {
    /// The launch has no remote target.
    Local,
    Turn(Box<RemoteTurn>),
    /// REX-FR-SESS: the machine does not hold the session to resume.
    ResumeUnavailable,
}

/// Bring the result of a remote turn back. A local turn has nothing to bring.
pub(super) async fn finish_turn<S>(
    turn: Option<&mut Box<RemoteTurn>>,
    sink: &S,
    request: &super::AgentExecutionRequest,
    directory: &Path,
    execution: &AgentExecution,
) -> Result<(), AgentExecutionError>
where
    S: LogSink + Clone + Send + Sync + 'static,
{
    match turn {
        Some(turn) => {
            turn.finish(
                sink,
                request.exchange.as_ref(),
                directory,
                request.turn_kind,
                execution,
                &request.cancellation,
            )
            .await
        }
        None => Ok(()),
    }
}

/// The machine of the launch, where it has a remote target.
pub(super) async fn open_turn<S>(
    remote: Option<&Arc<RemoteLaunch>>,
    sink: &S,
    opening: Opening<'_>,
) -> Result<Opened, AgentExecutionError>
where
    S: LogSink + Clone + Send + Sync + 'static,
{
    match remote {
        Some(launch) => launch.open(sink, opening).await,
        None => Ok(Opened::Local),
    }
}

/// One turn on one machine.
pub(super) struct RemoteTurn {
    launch: Arc<RemoteLaunch>,
    lease: Lease,
    folders: Folders,
    record: SessionRecord,
    /// The session was started before, so it is only read.
    attach: bool,
    tunnel: Option<Tunnel>,
    served_port: Option<u16>,
    /// REX-FR-QUIT: the exit of the application left the session.
    detached: bool,
    /// What the run says of the machine after the turn.
    note: String,
}

impl Drop for RemoteTurn {
    fn drop(&mut self) {
        // CPV-FR-IDLE: the VM is idle from here.
        self.launch.manager.release(&self.lease.machine_id);
        self.launch.status.report("idle", &self.note, Some(&self.lease));
    }
}

fn digest(parts: &[&str]) -> String {
    let digest = Sha256::digest(parts.join("\u{1f}").as_bytes());
    digest.iter().take(8).map(|b| format!("{b:02x}")).collect()
}

fn cancelled() -> ComputeError {
    ComputeError::new(ERR_CANCELLED, "The turn was cancelled.")
}

/// REX-FR-DKBT: whether the turn was cancelled during a step on the machine.
pub(super) fn is_cancel(error: &AgentExecutionError) -> bool {
    matches!(error, AgentExecutionError::RemoteFailed(failure) if failure.code == ERR_CANCELLED)
}

fn remote_failed(message: &str) -> AgentExecutionError {
    AgentExecutionError::RemoteFailed(ComputeError::new(ERR_REMOTE_COMMAND, message))
}

impl From<ComputeError> for AgentExecutionError {
    fn from(error: ComputeError) -> Self {
        AgentExecutionError::RemoteFailed(error)
    }
}

fn phase_of(turn_kind: TurnKind) -> &'static str {
    match turn_kind {
        TurnKind::Review | TurnKind::MergeReview => "reviewing",
        _ => "working",
    }
}

impl RemoteLaunch {
    fn log<S: LogSink + Clone + Send + 'static>(&self, sink: &S, step: &str, machine: &str) {
        logging::log_info(
            sink,
            &BUFFER,
            &[Domain::Ai, Domain::Backend, Domain::Remote],
            "remote turn step",
            log_fields! {
                "run_id" => self.run_id.as_str(),
                "part" => self.part.as_str(),
                "step" => step,
                "machine" => machine,
            },
        );
    }
}

impl RemoteTurn {
    pub(super) fn attached(&self) -> bool {
        self.attach
    }

    /// REX-FR-SERV: the URL that reaches the served tools from the machine.
    pub(super) async fn served_url(
        &mut self,
        served_port: u16,
    ) -> Result<String, AgentExecutionError> {
        let port = self.tunnel(served_port).await?;
        Ok(format!("http://127.0.0.1:{port}{}", crate::agent_mcp::MCP_PATH))
    }

    pub(super) fn expected_session_id(&self) -> Option<String> {
        Some(self.record.vendor_session_id.clone()).filter(|id| !id.is_empty())
    }

    async fn tunnel(&mut self, served_port: u16) -> Result<u16, AgentExecutionError> {
        let tunnel = self.lease.shell.reverse_tunnel(served_port, self.record.tunnel_port).await?;
        let port = tunnel.remote_port;
        self.record.tunnel_port = Some(port);
        self.served_port = Some(served_port);
        self.tunnel = Some(tunnel);
        Ok(port)
    }

    /// Replace each local source of the container's mounts with its place on
    /// the machine. `local` is the session folder and the launch files folder.
    pub(super) fn place(
        &self,
        vendor: &str,
        container: &mut ContainerSpec,
        execution_source: &str,
        local: [Option<&Path>; 2],
    ) -> Result<(), AgentExecutionError> {
        let [session_state, launch_files] =
            local.map(|dir| dir.and_then(super::descriptor::mount_source));
        for mount in &mut container.mounts {
            mount.source = if mount.source == execution_source {
                self.folders.repository()
            } else if session_state.as_ref() == Some(&mount.source) {
                self.folders.sessions(vendor)
            } else if launch_files.as_ref() == Some(&mount.source) {
                format!("{}/files", self.record.dir)
            } else {
                return Err(remote_failed(
                    "This turn needs a file that cannot reach a remote machine.",
                ));
            };
        }
        Ok(())
    }

    /// Start the session where none runs, then read it to its end.
    pub(super) async fn run<S>(
        &mut self,
        sink: &S,
        run: RemoteRun<'_>,
    ) -> Result<(RuntimeOutcome, bool), AgentExecutionError>
    where
        S: LogSink + Clone + Send + Sync + 'static,
    {
        if !self.attach {
            self.start(sink, &run).await?;
        }
        self.launch.status.report(phase_of(run.turn_kind), "", Some(&self.lease));
        // A stop that the machine did not answer is not unconfirmed: the
        // session is ended again later, and it does not block the run.
        Ok((self.read(sink, &run).await?, true))
    }

    async fn start<S>(&mut self, sink: &S, run: &RemoteRun<'_>) -> Result<(), AgentExecutionError>
    where
        S: LogSink + Clone + Send + Sync + 'static,
    {
        let started = self.start_session(sink, run).await;
        // REX-FR-KILL: the session can run although its start had no answer,
        // and the turn folder holds the task. An exit keeps both.
        let exit = run.cancel.is_cancelled() && detached().contains(&self.launch.run_id);
        if started.is_err() && !exit {
            // The agent can have run, so its edits stay for the next turn.
            if self.record.started {
                self.stop_session(sink).await;
            } else {
                self.end_session(sink).await;
            }
        }
        started
    }

    async fn start_session<S>(
        &mut self,
        sink: &S,
        run: &RemoteRun<'_>,
    ) -> Result<(), AgentExecutionError>
    where
        S: LogSink + Clone + Send + Sync + 'static,
    {
        let secrets = env_lines(run.env_names, run.env)?;
        let shell = self.lease.shell.clone();
        let cancel = &run.cancel;
        let entrypoint = entrypoint(&shell, &run.container.image, cancel).await?;
        let args =
            docker_args(run.container, entrypoint, self.tunnel.is_some(), &self.record.session);
        let script = script::run_script(
            &self.folders,
            &self.record.session,
            run.vendor,
            &args,
            &run.container.user(),
            run.timeout.as_secs().max(1),
        );
        let folder = crate::compute::shell::quote(&self.record.dir);
        let write = |name: &str| format!("mkdir -p {folder} && cat >{folder}/{name}");
        for (name, bytes) in [("run.sh", script.into_bytes()), ("request", run.stdin.to_vec())] {
            let path = write(name);
            let copy = shell::check(shell.as_ref(), &path, Input::Bytes(bytes), "task");
            step(cancel, SHORT_STEP, copy).await?;
        }
        self.record.started = true;
        self.record.work = super::exchange_turn::exchange_turn(run.turn_kind)
            == crate::git_exchange::ExchangeTurn::Work;
        self.record.vendor_session_id = run.expected_session_id.clone().unwrap_or_default();
        self.record.stdout_offset = 0;
        self.record.stderr_offset = 0;
        self.record.applied = false;
        self.record.kill_pending = false;
        self.save_record()?;
        self.launch.log(sink, "start session", &self.lease.machine_id);
        let start = script::start_session(&self.folders, &self.record.session);
        let started = shell::check(shell.as_ref(), &start, Input::Bytes(secrets), "session");
        step(cancel, SHORT_STEP, started).await?;
        Ok(())
    }

    /// REX-FR-RCON: the session outlives the link, so a lost link is made
    /// again and the reading goes on.
    async fn read<S>(
        &mut self,
        sink: &S,
        run: &RemoteRun<'_>,
    ) -> Result<RuntimeOutcome, AgentExecutionError>
    where
        S: LogSink + Clone + Send + Sync + 'static,
    {
        let watch = run.final_event.map(|rule| FinalEventWatch::new(rule, Some(run.observer)));
        let observer: &dyn StreamObserver = match &watch {
            Some(watch) => watch,
            None => run.observer,
        };
        let mut out = Followed::new(
            super::protocol::LIMIT_STDOUT,
            StreamChannel::Stdout,
            self.record.stdout_offset,
        );
        let mut err = Followed::new(
            super::protocol::LIMIT_STDERR,
            StreamChannel::Stderr,
            self.record.stderr_offset,
        );
        let started = tokio::time::Instant::now();
        // The machine enforces the limit. This one covers a machine that does
        // not.
        let deadline = started + run.timeout + Duration::from_secs(90);
        let mut shell = self.lease.shell.clone();
        let ended = loop {
            // A partial frame of a lost link is read again from the offset.
            let script = script::follow(&self.folders, &self.record.session, out.read, err.read);
            let mut frames = Frames::new(&mut out, &mut err, Some(observer));
            let outcome = {
                let following = shell.run(&script, Input::None, &mut frames);
                tokio::pin!(following);
                loop {
                    tokio::select! {
                        status = &mut following => break Ok(status),
                        () = tokio::time::sleep(Duration::from_millis(100)) => {
                            if run.cancel.is_cancelled() {
                                break Err(RunEnd::Cancelled);
                            }
                            if watch.as_ref().is_some_and(|w| w.grace_over()) {
                                break Err(RunEnd::EndedAfterFinalEvent);
                            }
                            if tokio::time::Instant::now() >= deadline {
                                break Err(RunEnd::TimedOut);
                            }
                        }
                    }
                }
            };
            let end = frames.end;
            self.note_offsets(out.delivered, err.delivered);
            match outcome {
                Err(stop) => break Err(stop),
                Ok(_) if end.is_some() => break Ok(end.expect("checked")),
                Ok(_) => {
                    logging::log_warn(
                        sink,
                        &BUFFER,
                        &[Domain::Ai, Domain::Backend, Domain::Remote],
                        "remote turn lost its link",
                        log_fields! {
                            "run_id" => self.launch.run_id.as_str(),
                            "machine" => self.lease.machine_id.as_str(),
                        },
                    );
                    match self.reconnect(&run.cancel).await? {
                        Some(next) => shell = next,
                        None => break Err(RunEnd::Cancelled),
                    }
                    self.launch.status.report(phase_of(run.turn_kind), "", Some(&self.lease));
                }
            }
        };
        self.lease.shell = shell.clone();
        let stdout = out.finish(Some(observer));
        let stderr = err.finish(Some(observer));
        Ok(self.settle(sink, run, ended, started.elapsed(), stdout, stderr).await)
    }

    /// What the end of the reading means for the run and the session.
    async fn settle<S>(
        &mut self,
        sink: &S,
        run: &RemoteRun<'_>,
        ended: Result<SessionEnd, RunEnd>,
        elapsed: Duration,
        stdout: CapturedStream,
        stderr: CapturedStream,
    ) -> RuntimeOutcome
    where
        S: LogSink + Clone + Send + Sync + 'static,
    {
        let (end, exit_code) = match ended {
            Ok(SessionEnd::Exit(code)) => {
                // `timeout` answers 124 where it stopped the turn.
                let timed_out = code == 124 || (code == 137 && elapsed >= run.timeout);
                (if timed_out { RunEnd::TimedOut } else { RunEnd::Exited }, Some(code))
            }
            // The session stopped with no result. Its container can still
            // run, and its edits are still there.
            Ok(SessionEnd::Gone) => {
                self.stop_session(sink).await;
                (RunEnd::Terminated, None)
            }
            Err(stop) => {
                // REX-FR-QUIT: the session stays for the next start.
                if stop == RunEnd::Cancelled && detached().contains(&self.launch.run_id) {
                    self.detached = true;
                    self.launch.log(sink, "detach", &self.lease.machine_id);
                } else if stop == RunEnd::EndedAfterFinalEvent {
                    // The record stays until the result is here.
                    let end = script::end_answered_session(&self.folders, &self.record.session);
                    let done = shell::check(self.lease.shell.as_ref(), &end, Input::None, "end");
                    let _ = tokio::time::timeout(SHORT_STEP, done).await;
                } else {
                    self.stop_session(sink).await;
                }
                (stop, None)
            }
        };
        RuntimeOutcome { end, exit_code, stdout, stderr, stop_unconfirmed: false }
    }

    /// REX-FR-KILL: end every process of the session. Its folder and record
    /// stay until the edits are here.
    async fn stop_session<S: LogSink + Clone + Send + 'static>(&mut self, sink: &S) {
        let kill = script::kill_session(&self.record.session);
        let done = shell::check(self.lease.shell.as_ref(), &kill, Input::None, "session end");
        let ended = matches!(tokio::time::timeout(SHORT_STEP, done).await, Ok(Ok(_)));
        self.launch.log(sink, "kill session", &self.lease.machine_id);
        self.record.collect_pending = true;
        self.record.kill_pending = !ended;
        self.update_record();
        // REX-FR-KILL: the end of a discarded run can write the record during
        // the kill. This reads the mark after the write, so no edits stay.
        if self.discarded() {
            self.end_session(sink).await;
        }
    }

    /// End a session whose edits nobody takes, and forget it.
    async fn end_session<S: LogSink + Clone + Send + 'static>(&mut self, sink: &S) {
        // The turn folder holds the task, so it goes with the session.
        let kill = format!(
            "{}\nrm -rf -- {}",
            script::kill_session(&self.record.session),
            crate::compute::shell::quote(&self.record.dir)
        );
        let done = shell::check(self.lease.shell.as_ref(), &kill, Input::None, "session end");
        let ended = matches!(tokio::time::timeout(SHORT_STEP, done).await, Ok(Ok(_)));
        self.launch.log(sink, "kill session", &self.lease.machine_id);
        if ended {
            let _ = self.launch.manager.ledger.remove_session(&self.record.session);
        } else {
            self.record.kill_pending = true;
            self.record.collect_pending = false;
            self.update_record();
        }
    }

    /// Write a record that the ledger holds. A record that was discarded
    /// during the turn does not come back.
    fn update_record(&self) {
        let _ = self.launch.manager.ledger.update_session(&self.record);
    }

    /// Write the session record, where the ledger still holds its machine.
    fn save_record(&self) -> Result<(), ComputeError> {
        let ledger = &self.launch.manager.ledger;
        ledger.put_session_of(self.record.clone(), self.lease.provisioned)?;
        // REX-FR-KILL: a discarded run keeps no record. This reads the mark
        // after the write, so this or the end of the run removes the record.
        if self.discarded() {
            ledger.remove_session(&self.record.session)?;
            return Err(cancelled());
        }
        Ok(())
    }

    fn discarded(&self) -> bool {
        gate_of(&self.launch.run_id).discarded()
    }

    /// Whether the VM of the turn was destroyed.
    fn machine_destroyed(&self) -> bool {
        self.lease.provisioned
            && self.launch.manager.ledger.machine(&self.lease.machine_id).is_none()
    }

    /// REX-FR-RCON: the author hears it now, so the record goes.
    fn destroyed(&self) -> AgentExecutionError {
        let _ = self.launch.manager.ledger.remove_session(&self.record.session);
        AgentExecutionError::RemoteFailed(ComputeError::new(
            ERR_MACHINE_DESTROYED,
            "The VM of this turn was destroyed, so the turn is lost. Use Continue to run it again on a new VM.",
        ))
    }

    fn note_offsets(&mut self, stdout: u64, stderr: u64) {
        if self.record.stdout_offset == stdout && self.record.stderr_offset == stderr {
            return;
        }
        self.record.stdout_offset = stdout;
        self.record.stderr_offset = stderr;
        self.update_record();
    }

    /// `None` where the turn was cancelled while the link was down.
    async fn reconnect(
        &mut self,
        cancel: &CancellationToken,
    ) -> Result<Option<Shell>, AgentExecutionError> {
        let policy = self.launch.reconnect;
        let started = tokio::time::Instant::now();
        let mut delay = policy.first_delay;
        loop {
            if self.machine_destroyed() {
                return Err(self.destroyed());
            }
            self.launch.status.report(
                "reconnecting",
                "The connection to the machine was lost. The turn continues there.",
                Some(&self.lease),
            );
            let wake = tokio::time::Instant::now() + delay;
            while tokio::time::Instant::now() < wake {
                if cancel.is_cancelled() {
                    return Ok(None);
                }
                tokio::time::sleep(delay.min(Duration::from_millis(100))).await;
            }
            if self.machine_destroyed() {
                return Err(self.destroyed());
            }
            let connected = self.launch.manager.connector.connect(&self.lease.target).await;
            // CPV-FR-SBLD: this one does not end by itself.
            let asks = connected.as_ref().err().filter(|error| error.code == ERR_SSH_APPROVAL);
            let asks = asks.cloned();
            if let Ok(shell) = connected {
                self.lease.shell = shell.clone();
                if let Some(local) = self.served_port {
                    // The agent holds the URL of the earlier port.
                    let _ = self.tunnel(local).await;
                }
                return Ok(Some(shell));
            }
            // The VM can be gone at the vendor while the ledger holds it.
            let manager = &self.launch.manager;
            let provider = &self.launch.provider;
            if self.lease.provisioned
                && manager.forget_if_gone(&self.lease.machine_id, provider).await
            {
                return Err(self.destroyed());
            }
            if started.elapsed() >= policy.limit {
                return Err(AgentExecutionError::RemoteFailed(asks.unwrap_or_else(|| ComputeError::new(
                    ERR_SSH_UNREACHABLE,
                    "The connection to the machine was lost and did not come back. The turn session stays there, and the run continues when the machine answers again.",
                ))));
            }
            delay = (delay * 2).min(policy.longest_delay);
        }
    }
}

/// What one run of the container needs.
pub(super) struct RemoteRun<'a> {
    pub vendor: &'a str,
    pub turn_kind: TurnKind,
    pub container: &'a ContainerSpec,
    pub env_names: &'a [String],
    pub env: &'a BTreeMap<String, SecretString>,
    pub stdin: &'a [u8],
    pub timeout: Duration,
    pub cancel: CancellationToken,
    pub observer: &'a dyn StreamObserver,
    pub final_event: Option<FinalEventRule>,
    /// The session id the answer must name, where the executor set one.
    pub expected_session_id: Option<String>,
}

/// REX-FR-ACRD: the variables of the container, one per line.
fn env_lines(
    names: &[String],
    env: &BTreeMap<String, SecretString>,
) -> Result<Vec<u8>, AgentExecutionError> {
    let mut lines = String::new();
    for name in names {
        let Some(value) = env.get(name) else { continue };
        if value.expose().contains(['\n', '\r']) {
            return Err(remote_failed("A launch variable holds a line break."));
        }
        lines.push_str(&format!("{name}={}\n", value.expose()));
    }
    Ok(lines.into_bytes())
}

/// The entrypoint of the image, which the variable reader starts in its place.
async fn entrypoint(
    shell: &Shell,
    image: &str,
    cancel: &CancellationToken,
) -> Result<Vec<String>, AgentExecutionError> {
    let inspect = format!(
        "docker image inspect --format '{{{{json .Config.Entrypoint}}}}' {}",
        crate::compute::shell::quote(image)
    );
    let query = shell::check(shell.as_ref(), &inspect, Input::None, "image");
    let answer = step(cancel, SHORT_STEP, query).await?;
    Ok(serde_json::from_str::<Option<Vec<String>>>(&answer.text())
        .ok()
        .flatten()
        .unwrap_or_default())
}

/// The `docker` arguments of the launch: the same specification as a local
/// turn, with the variable reader in front of the agent and no log driver. The
/// container has the name of the session, so a cancel finds it.
fn docker_args(
    spec: &ContainerSpec,
    entrypoint: Vec<String>,
    served: bool,
    session: &str,
) -> Vec<String> {
    let mut spec = spec.clone();
    spec.name = session.to_string();
    let mut command = vec!["-c".to_string(), script::ENV_READER.to_string(), "sh".to_string()];
    command.extend(entrypoint);
    command.extend(spec.vendor_args);
    spec.vendor_args = command;
    spec.entrypoint = Some("/bin/sh".to_string());
    spec.env_names = Vec::new();
    spec.extra_hosts = Vec::new();
    if served {
        // The tunnel listens on the loopback of the machine.
        spec.network = "host";
    }
    let mut args = spec.docker_run_args();
    args.splice(1..1, ["--log-driver".to_string(), "none".to_string()]);
    args
}
