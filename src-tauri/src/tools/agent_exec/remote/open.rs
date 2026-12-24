//! The machine of one turn: the checks on this computer, the acquisition, the
//! session that is attached to, and the preparation of a new one
//! (REX-FR-SKRK, REX-FR-REAT).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::super::exchange_turn::{self, ExchangeScope};
use super::super::runtime::CancellationToken;
use super::super::AgentExecutionError;
use super::discard::gate_of;
use super::finish::{LEFT_THERE, NO_RUN_FOLDERS};
use super::prepare::{self, Delivery, ImageJob};
use super::script::{self, Folders};
use super::step::{step, MachineCommand, Tail, LONG_STEP, SHORT_STEP};
use super::{
    cancelled, detached, digest, is_cancel, remote_failed, side, Opened, Opening, RemoteLaunch,
    RemoteTurn,
};
use crate::agentic::SecretString;
use crate::compute::folders::HostFolder;
use crate::compute::ledger::SessionRecord;
use crate::compute::manager::Request;
use crate::compute::shell::{self, quote, Input};
use crate::compute::{ComputeError, ERR_MACHINE_DESTROYED, ERR_REMOTE_COMMAND};
use crate::git_exchange::{ExchangeEndpoint, ExchangeTicket};
use crate::log_fields;
use crate::logging::{self, Domain, LogSink, BUFFER};

/// REX-FR-AKLY: the folder of the application on the machine is for the SSH
/// user only.
const HOME: &str =
    r#"mkdir -p "$HOME/.synthesis" && chmod 700 "$HOME/.synthesis" && printf %s "$HOME""#;

impl RemoteLaunch {
    /// The architecture of the VMs of the provider, where it makes them. The
    /// record holds it after a connection test.
    async fn vm_architecture(&self) -> Option<String> {
        if !self.provider.kind.provisions() || self.provider.architecture.is_some() {
            return self.provider.architecture.clone();
        }
        let adapter = self.manager.registry.adapter(&self.provider).ok()?;
        // The provisioning reports a vendor that does not answer.
        let quote = tokio::task::spawn_blocking(move || adapter.quote()).await.ok()?.ok()?;
        quote.architecture
    }

    /// REX-FR-NIYX: whether this turn needs a new VM and has no earlier edits
    /// that must come back before the snapshot.
    fn starts_fresh(&self) -> bool {
        let ledger = self.manager.ledger.read();
        let held = ledger.machines.iter().any(|m| {
            m.provider_id == self.provider.id
                && m.project_key == self.project_key
                && m.stream_key == self.stream_key
        });
        // A refusal with no call to the vendor sends no code.
        self.provider.kind.provisions()
            && !held
            && self.sessions().is_empty()
            && self.manager.may_provision(&self.provider).is_ok()
    }

    /// REX-FR-EXCH: push the snapshot of the execution directory.
    async fn push<S>(
        &self,
        sink: &S,
        opening: &Opening<'_>,
    ) -> Result<ExchangeTicket, AgentExecutionError>
    where
        S: LogSink + Clone + Send + Sync + 'static,
    {
        // GRD-FR-LCWE: the delete of the branch of a discarded run waits for
        // this push, and no push starts after it.
        let gate = gate_of(&self.run_id);
        let _push = gate.push.lock().await;
        if gate.discarded() {
            return Err(cancelled().into());
        }
        Ok(exchange_turn::prepare(sink, opening.exchange, opening.execution_directory).await?)
    }

    /// REX-FR-SKRK: all that needs only this computer, so that a refusal makes
    /// no VM.
    async fn check_here(
        &self,
        opening: &Opening<'_>,
    ) -> Result<ExchangeEndpoint, AgentExecutionError> {
        let endpoint = endpoint(opening.exchange, opening.execution_directory).await?;
        match self.image_way.delivery(opening.vendor) {
            Delivery::Ship => {
                let local = self.local_images.inspect(opening.image).await?;
                let local = local.ok_or_else(prepare::not_built_here)?;
                if let Some(machine) = self.vm_architecture().await {
                    prepare::check_architecture(&local, &machine, true)?;
                }
            }
            Delivery::Build(None) => return Err(prepare::no_dockerfile().into()),
            Delivery::Build(Some(_)) => {}
        }
        Ok(endpoint)
    }

    /// The session of this turn that a later process can still read.
    fn attachable(&self) -> Option<SessionRecord> {
        self.manager.ledger.session(&self.project_key, &self.run_id, &self.part).filter(|held| {
            held.started && !held.collect_pending && held.provider_id == self.provider.id
        })
    }

    /// The session that a cancel before the attach must end. An exit of the
    /// application leaves it (REX-FR-QUIT), and the end of a discarded run
    /// ends it (REX-FR-KILL).
    fn left_by_a_cancel(&self) -> Option<SessionRecord> {
        let kept = detached().contains(&self.run_id) || gate_of(&self.run_id).discarded();
        self.attachable().filter(|held| !held.lost && !kept)
    }

    /// REX-FR-KILL: with no connection, the session is marked and the timer
    /// ends it. Its edits stay for the next turn.
    fn mark_to_end(&self) {
        let Some(mut record) = self.left_by_a_cancel() else { return };
        record.kill_pending = true;
        record.collect_pending = record.work;
        let _ = self.manager.ledger.update_session(&record);
        let note = if record.work { LEFT_THERE } else { NO_RUN_FOLDERS };
        self.status.report("idle", note, None);
    }

    /// Acquire the machine, and either find the session of this turn or make
    /// the machine ready to start one.
    pub(super) async fn open<S>(
        self: &Arc<Self>,
        sink: &S,
        opening: Opening<'_>,
    ) -> Result<Opened, AgentExecutionError>
    where
        S: LogSink + Clone + Send + Sync + 'static,
    {
        // REX-FR-QUIT: the mark of an earlier exit does not apply to this turn.
        if !opening.cancel.is_cancelled() {
            detached().remove(&self.run_id);
        }
        self.tell_lost()?;
        if self.stay_local {
            self.bring_earlier(sink, &opening, None).await?;
            return Ok(Opened::Local);
        }
        // A turn that attaches to its session needs no image and no remote.
        let attaches = self.attachable().is_some_and(|held| {
            !self.provider.kind.provisions()
                || self.manager.ledger.machine(&held.machine_id).is_some()
        });
        let checked = match attaches {
            true => None,
            false => Some(self.check_here(&opening).await?),
        };
        let status = self.status.clone();
        // A push that fails ends the provisioning too, and so does a cancel.
        let stop = opening.cancel.linked();
        let fresh = checked.is_some() && self.starts_fresh();
        let is_stopped = || stop.is_cancelled();
        let phase = |phase: &str, detail: &str| status.report(phase, detail, None);
        let request = Request {
            provider: &self.provider,
            project_key: &self.project_key,
            stream_key: &self.stream_key,
            stream_name: &self.stream_name,
            cancelled: &is_stopped,
            phase: &phase,
        };
        let push = async {
            if !fresh {
                return Ok(None);
            }
            self.push(sink, &opening).await.map(Some).inspect_err(|_| stop.cancel())
        };
        let (acquired, pushed) = tokio::join!(self.manager.acquire(&request), push);
        let ticket = match pushed {
            Ok(ticket) => ticket,
            Err(error) => {
                if let Ok(lease) = &acquired {
                    self.manager.release(&lease.machine_id);
                }
                return Err(error);
            }
        };
        let lease = acquired.map_err(|error| {
            if opening.cancel.is_cancelled() {
                self.mark_to_end();
                return cancelled();
            }
            // The acquisition told of the lost edits.
            if error.code == ERR_MACHINE_DESTROYED {
                self.forget_lost();
            }
            error
        })?;
        // A name of its own, so that a late end of an earlier session of this
        // part cannot reach this one.
        let parts = [&self.project_key, &self.run_id, &self.part, &crate::notes::new_note_id()];
        let session = format!("synth-{}", digest(&parts.map(String::as_str)));
        let mut turn = Box::new(RemoteTurn {
            launch: self.clone(),
            folders: Folders::new("", ""),
            record: SessionRecord {
                project_key: self.project_key.clone(),
                run_id: self.run_id.clone(),
                part: self.part.clone(),
                provider_id: self.provider.id.clone(),
                machine_id: lease.machine_id.clone(),
                stream_key: self.stream_key.clone(),
                session,
                ..Default::default()
            },
            lease,
            attach: false,
            tunnel: None,
            served_port: None,
            detached: false,
            note: String::new(),
        });
        match turn.make_ready(sink, &opening, checked, ticket).await {
            Ok(true) => Ok(Opened::Turn(turn)),
            Ok(false) => Ok(Opened::ResumeUnavailable),
            Err(error) => {
                if opening.cancel.is_cancelled() {
                    turn.end_unattached(sink).await;
                }
                Err(error)
            }
        }
    }
}

impl RemoteTurn {
    /// Attach to the session of this turn, or make the machine ready to start
    /// one. `false` where the machine does not hold the session to resume.
    async fn make_ready<S>(
        &mut self,
        sink: &S,
        opening: &Opening<'_>,
        checked: Option<ExchangeEndpoint>,
        pushed: Option<ExchangeTicket>,
    ) -> Result<bool, AgentExecutionError>
    where
        S: LogSink + Clone + Send + Sync + 'static,
    {
        let launch = self.launch.clone();
        launch.status.report("connecting", "Checking the machine", Some(&self.lease));
        let cancel = &opening.cancel;
        let shell = self.lease.shell.clone();
        let asked = shell::check(shell.as_ref(), HOME, Input::None, "home");
        let home = step(cancel, SHORT_STEP, asked).await?.text();
        let stream = digest(&[&launch.project_key, &launch.folder_key]);
        self.folders = Folders::new(&home, &stream);
        self.record.dir = self.folders.turn(&self.record.session);
        // REX-FR-LKAA: the end of the stream removes its folder on a host.
        if !self.lease.provisioned {
            launch.manager.note_host_folder(HostFolder {
                provider_id: launch.provider.id.clone(),
                project_key: launch.project_key.clone(),
                stream_key: launch.folder_key.clone(),
                path: self.folders.stream.clone(),
                ended: false,
            })?;
        }

        // REX-FR-REAT: a session that is not read is attached to.
        let held = launch.attachable().filter(|held| held.machine_id == self.lease.machine_id);
        if let Some(held) = held {
            let probe = script::probe_session(&self.folders, &held.session);
            let asked = shell::check(shell.as_ref(), &probe, Input::None, "session");
            if step(cancel, SHORT_STEP, asked).await?.text() == "attach" {
                launch.log(sink, "attach", &self.lease.machine_id);
                self.record = held;
                self.attach = true;
                return Ok(true);
            }
        }
        launch.bring_earlier(sink, opening, Some(&self.lease)).await?;

        if opening.resume {
            let held = format!(
                "[ -n \"$(ls -A {} 2>/dev/null)\" ] && echo yes || echo no",
                quote(&self.folders.sessions(opening.vendor))
            );
            let asked = shell::check(shell.as_ref(), &held, Input::None, "session state");
            if step(cancel, SHORT_STEP, asked).await?.text() != "yes" {
                return Ok(false);
            }
        }
        let endpoint = match checked {
            Some(endpoint) => endpoint,
            None => launch.check_here(opening).await?,
        };
        self.prepare(sink, opening, &home, &endpoint, pushed).await?;
        Ok(true)
    }

    /// REX-FR-KILL: a cancel while the application connects to the session of
    /// this turn ends that session too.
    async fn end_unattached<S>(&mut self, sink: &S)
    where
        S: LogSink + Clone + Send + Sync + 'static,
    {
        let launch = self.launch.clone();
        let Some(held) = launch.left_by_a_cancel() else { return };
        if held.machine_id != self.lease.machine_id {
            return launch.mark_to_end();
        }
        self.record = held;
        if self.record.work {
            self.stop_session(sink).await;
            self.note = LEFT_THERE.to_string();
        } else {
            // No edits to bring, so the session goes as a whole.
            self.end_session(sink).await;
            self.note = NO_RUN_FOLDERS.to_string();
        }
    }

    async fn prepare<S>(
        &mut self,
        sink: &S,
        opening: &Opening<'_>,
        home: &str,
        endpoint: &ExchangeEndpoint,
        pushed: Option<ExchangeTicket>,
    ) -> Result<(), AgentExecutionError>
    where
        S: LogSink + Clone + Send + Sync + 'static,
    {
        let launch = self.launch.clone();
        let status = launch.status.clone();
        let lease = self.lease.clone();
        let report = move |detail: &str| status.report("preparing", detail, Some(&lease));
        // REX-FR-LOGS: the step and its exit status, and no output.
        let machine = self.lease.machine_id.clone();
        let failed = move |name: &str, status: Option<u32>| {
            logging::log_warn(
                sink,
                &BUFFER,
                &[Domain::Ai, Domain::Backend, Domain::Remote],
                "remote turn step failed",
                log_fields! {
                    "step" => name,
                    "machine" => machine.as_str(),
                    "exit_status" => status,
                },
            );
        };
        let shell = self.lease.shell.clone();
        let cancel = &opening.cancel;
        let folder = self.record.dir.clone();
        report("Checking the tools");
        launch.log(sink, "prepare tools", &self.lease.machine_id);
        prepare::tools(shell.as_ref(), self.lease.provisioned, &folder, cancel, &report, &failed)
            .await?;

        // REX-FR-EXCH: the snapshot goes through the project remote.
        let ticket = match pushed {
            Some(ticket) => ticket,
            None => {
                report("Sending the code through the git remote");
                launch.push(sink, opening).await?
            }
        };
        self.record.base_commit = ticket.base_commit.clone();
        self.record.branch = ticket.branch.clone();
        self.record.repository_url = ticket.repository_url.clone();
        let (side, names) = side::pack(opening.execution_directory, &launch.side_folders)?;
        self.record.side_files = names;
        // REX-FR-REAT: recorded before the session can start.
        self.save_record()?;
        // REX-FR-MRCX: a build needs the clone, and a shipped image does not.
        // The end of one of the two ends the other.
        let stop = cancel.linked();
        let ships = matches!(launch.image_way.delivery(opening.vendor), Delivery::Ship);
        let code = async {
            let copied = self.copy_code(opening, endpoint, &ticket, side, &stop, &failed).await;
            copied.inspect_err(|_| stop.cancel())
        };
        let image = async {
            let made = self.make_image(sink, opening, home, endpoint, &stop, &failed).await;
            made.inspect_err(|_| stop.cancel())
        };
        if !ships {
            code.await?;
            return image.await;
        }
        let (copied, made) = tokio::join!(code, image);
        // The failure that came first is the cause of the cancel of the other.
        match (copied, made) {
            (Err(copied), Err(made)) if is_cancel(&copied) => Err(made),
            (copied, made) => copied.and(made),
        }
    }

    /// Clone the snapshot and copy the files of the turn to the machine. `side`
    /// is the archive of the run folders.
    async fn copy_code(
        &self,
        opening: &Opening<'_>,
        endpoint: &ExchangeEndpoint,
        ticket: &ExchangeTicket,
        side: Vec<u8>,
        cancel: &CancellationToken,
        failed: prepare::StepFailed<'_>,
    ) -> Result<(), AgentExecutionError> {
        let launch = &self.launch;
        let shell = self.lease.shell.as_ref();
        let folder = &self.record.dir;
        let workspace = script::prepare_workspace(
            &self.folders,
            &endpoint.transfer_url,
            &ticket.repository_url,
            &ticket.branch,
            &ticket.base_commit,
        );
        let clone = MachineCommand { shell, folder, cancel, limit: LONG_STEP };
        let mut output = Tail::default();
        let cloned = clone.run(&workspace, Input::Bytes(token_line(endpoint)), &mut output).await?;
        if cloned != 0 {
            failed("clone", Some(cloned));
            let token = endpoint.token.as_ref().map(SecretString::expose).unwrap_or_default();
            return Err(ComputeError::new(
                ERR_REMOTE_COMMAND,
                format!(
                    "The step \"clone\" failed on the machine (exit {cloned}).{}",
                    output.cause(&[token])
                ),
            )
            .into());
        }

        let upload = script::upload_side_folders(&self.folders, &launch.side_folders);
        let copy = shell::check(shell, &upload, Input::Bytes(side), "run folders");
        step(cancel, LONG_STEP, copy).await?;

        if !opening.launch_files.is_empty() {
            let files = side::pack_files(
                opening.launch_files.iter().map(|f| (f.name, f.contents.as_slice())),
            )?;
            let target = quote(&format!("{folder}/files"));
            let unpack =
                format!("mkdir -p {target} && chmod 755 {target} && tar -C {target} -xf -");
            let copy = shell::check(shell, &unpack, Input::Bytes(files), "launch files");
            step(cancel, SHORT_STEP, copy).await?;
        }
        Ok(())
    }

    /// Ship the image of the launch, or build it from the cloned branch.
    async fn make_image<S>(
        &self,
        sink: &S,
        opening: &Opening<'_>,
        home: &str,
        endpoint: &ExchangeEndpoint,
        cancel: &CancellationToken,
        failed: prepare::StepFailed<'_>,
    ) -> Result<(), AgentExecutionError>
    where
        S: LogSink + Clone + Send + Sync + 'static,
    {
        let launch = &self.launch;
        launch.log(sink, "prepare image", &self.lease.machine_id);
        let delivery = launch.image_way.delivery(opening.vendor);
        let status = launch.status.clone();
        let lease = self.lease.clone();
        let secrets = [endpoint.token.as_ref().map(SecretString::expose).unwrap_or_default()];
        ImageJob {
            shell: self.lease.shell.as_ref(),
            provisioned: self.lease.provisioned,
            home,
            folders: &self.folders,
            image: opening.image,
            delivery: &delivery,
            local: launch.local_images.as_ref(),
            cancel,
            folder: &self.record.dir,
            secrets: &secrets,
            failed,
        }
        .prepare(move |detail: &str| status.report("preparing", detail, Some(&lease)))
        .await?;
        Ok(())
    }
}

pub(super) async fn endpoint(
    scope: Option<&ExchangeScope>,
    directory: &Path,
) -> Result<ExchangeEndpoint, AgentExecutionError> {
    let Some(scope) = scope.cloned() else {
        return Err(remote_failed("This turn has no git remote to move its code through."));
    };
    let directory: PathBuf = directory.to_path_buf();
    tokio::task::spawn_blocking(move || scope.remote.endpoint(&directory))
        .await
        .map_err(|_| remote_failed("The git remote of the project could not be read."))?
        .map_err(|error| exchange_turn::launch_error(error).into())
}

/// The git token on one line, for the standard input of a script.
pub(super) fn token_line(endpoint: &ExchangeEndpoint) -> Vec<u8> {
    let token = endpoint.token.as_ref().map(SecretString::expose).unwrap_or_default();
    format!("{token}\n").into_bytes()
}
