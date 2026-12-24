//! The way of a session's files from the machine to this computer: the change
//! set through the exchange branch, and the folders of the run over SSH
//! (REX-FR-PUSH, REX-FR-SIDE, REX-FR-UHPR).

use std::path::Path;
use std::sync::Arc;

use super::super::exchange_turn::{self, ExchangeScope};
use super::super::runtime::CancellationToken;
use super::super::{AgentExecutionError, TurnKind};
use super::discard::gate_of;
use super::script::{self, Folders};
use super::step::{step, MachineCommand, Tail, LONG_STEP, SHORT_STEP};
use super::{endpoint, remote_failed, side, token_line};
use crate::agentic::SecretString;
use crate::compute::ledger::SessionRecord;
use crate::compute::manager::ComputeManager;
use crate::compute::shell::{self, quote, Input, RemoteShell};
use crate::compute::ComputeError;
use crate::git_exchange::{ExchangeTicket, ERR_FETCH_FAILED, ERR_NO_REMOTE, ERR_NO_TOKEN};
use crate::log_fields;
use crate::logging::{self, Domain, LogSink, BUFFER};

/// What it takes to bring the files of a session back.
pub(super) struct Back<'a> {
    pub shell: &'a dyn RemoteShell,
    pub run_id: &'a str,
    pub exchange: Option<&'a ExchangeScope>,
    pub directory: &'a Path,
    pub side_folders: &'a [String],
    pub cancel: &'a CancellationToken,
}

impl Back<'_> {
    /// REX-FR-PUSH: commit the working tree on the machine, push it, and apply
    /// it to the execution directory. A discarded run does neither
    /// (REX-FR-KILL).
    pub(super) async fn changes<S>(
        &self,
        sink: &S,
        record: &SessionRecord,
        turn_kind: TurnKind,
    ) -> Result<(), AgentExecutionError>
    where
        S: LogSink + Clone + Send + Sync + 'static,
    {
        // GRD-FR-LCWE: the delete of the exchange branch waits for this push.
        let gate = gate_of(self.run_id);
        let _push = gate.push.lock().await;
        if gate.discarded() {
            return Ok(());
        }
        let endpoint = endpoint(self.exchange, self.directory).await?;
        let collect = script::collect_workspace(
            &Folders::of_turn(&record.dir),
            &endpoint.transfer_url,
            &record.branch,
            &record.base_commit,
            self.side_folders,
        );
        let push = MachineCommand {
            shell: self.shell,
            folder: &record.dir,
            cancel: self.cancel,
            limit: LONG_STEP,
        };
        let mut output = Tail::default();
        let status = push.run(&collect, Input::Bytes(token_line(&endpoint)), &mut output).await?;
        if status != 0 {
            // REX-FR-LOGS: the step and its exit status, and no output.
            logging::log_warn(
                sink,
                &BUFFER,
                &[Domain::Ai, Domain::Backend, Domain::Remote],
                "remote turn step failed",
                log_fields! {
                    "step" => "push",
                    "machine" => record.machine_id.as_str(),
                    "exit_status" => status,
                },
            );
            let token = endpoint.token.as_ref().map(SecretString::expose).unwrap_or_default();
            return Err(remote_failed(&format!(
                "The step \"push\" failed on the machine (exit {status}).{}",
                output.cause(&[token])
            )));
        }
        let ticket = ExchangeTicket {
            run_id: self.run_id.to_string(),
            repository_url: record.repository_url.clone(),
            branch: record.branch.clone(),
            base_commit: record.base_commit.clone(),
        };
        // The apply reads the paths after its fetch, right before it writes.
        // A discarded run keeps each path out, so the apply writes nothing.
        let scope = self.exchange.map(|scope| {
            let (gate, ignored) = (gate.clone(), scope.ignored.clone());
            let ignored = Arc::new(move |path: &str| gate.discarded() || ignored(path));
            ExchangeScope { ignored, ..scope.clone() }
        });
        let scope = scope.as_ref();
        match exchange_turn::apply_change_set(sink, scope, &ticket, self.directory, turn_kind).await
        {
            Err(error) if !gate.discarded() => Err(error.into()),
            _ => Ok(()),
        }
    }

    /// REX-FR-SIDE: the folders of the run, as the machine holds them.
    pub(super) async fn run_folders(
        &self,
        record: &SessionRecord,
    ) -> Result<(), AgentExecutionError> {
        // REX-FR-KILL: a discarded run brings no folder back.
        let gate = gate_of(self.run_id);
        if gate.discarded() {
            return Ok(());
        }
        let folders = Folders::of_turn(&record.dir);
        let download = script::download_side_folders(&folders, self.side_folders);
        let read = shell::read_whole(self.shell, &download, side::ARCHIVE_LIMIT);
        let archive = step(self.cancel, LONG_STEP, read).await?;
        if !gate.discarded() {
            side::unpack(self.directory, self.side_folders, &record.side_files, &archive)?;
        }
        Ok(())
    }
}

/// Forget a session whose files are here, and remove its turn folder.
pub(super) async fn drop_session(
    manager: &ComputeManager,
    shell: &dyn RemoteShell,
    record: &SessionRecord,
) -> Result<(), ComputeError> {
    manager.ledger.remove_session(&record.session)?;
    let clean = format!("rm -rf -- {}", quote(&record.dir));
    let done = shell::capture(shell, &clean, Input::None);
    let _ = tokio::time::timeout(SHORT_STEP, done).await;
    Ok(())
}

/// Whether the change set cannot apply, so that no later try can bring it.
pub(super) fn refused(error: &AgentExecutionError) -> bool {
    matches!(
        error,
        AgentExecutionError::ExchangeFailed(failure)
            if ![ERR_FETCH_FAILED, ERR_NO_REMOTE, ERR_NO_TOKEN].contains(&failure.code.as_str())
    )
}
