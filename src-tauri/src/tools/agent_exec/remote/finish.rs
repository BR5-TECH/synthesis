//! The end of a turn: what comes back from the machine, and what becomes of
//! the session record (REX-FR-PUSH, REX-FR-UHPR, REX-FR-PVYF).

use std::path::Path;

use super::super::exchange_turn::ExchangeScope;
use super::super::runtime::CancellationToken;
use super::super::{AgentExecution, AgentExecutionError, ProcessOutcome, TurnKind};
use super::back::{drop_session, refused, Back};
use super::{detached, is_cancel, phase_of, RemoteTurn};
use crate::log_fields;
use crate::logging::{self, Domain, LogSink, BUFFER};

/// REX-FR-PVYF: what the run says where the next turn reads the same result.
const STILL_THERE: &str =
    "The edits of this turn are still on the machine. Use Continue to bring them back.";
/// REX-FR-PVYF / REX-FR-SIDE: where no later turn reads the run folders.
pub(super) const LEFT_THERE: &str = "The edits of this turn are still on the machine, and its run folders do not come back. Use Continue to bring the edits back.";
/// REX-FR-SIDE: what the run says where the edits are here and no more.
pub(super) const NO_RUN_FOLDERS: &str =
    "The run folders of this turn did not come back from the machine.";
/// REX-FR-UREN: what the run says of a turn whose VM went.
const LOST: &str = "The VM of this turn is gone, so its edits are lost.";

impl RemoteTurn {
    /// Bring the files of the turn back, then drop its session.
    pub(super) async fn finish<S>(
        &mut self,
        sink: &S,
        exchange: Option<&ExchangeScope>,
        directory: &Path,
        turn_kind: TurnKind,
        execution: &AgentExecution,
        cancel: &CancellationToken,
    ) -> Result<(), AgentExecutionError>
    where
        S: LogSink + Clone + Send + Sync + 'static,
    {
        // REX-FR-QUIT: an exit of the application brings nothing back.
        if self.detached {
            return Ok(());
        }
        let answered = execution.response.as_ref().is_some_and(|response| {
            response.outcome != crate::tools::agent_exec::protocol::AgentOutcome::Failure
        });
        let mut brought = Ok(());
        if self.discarded() {
            // Nothing comes back.
        } else if execution.process_outcome == ProcessOutcome::Completed && answered {
            brought = self.bring_result(sink, exchange, directory, turn_kind, cancel).await;
            if let Err(error) = &brought {
                self.note_result_not_back(error);
            }
        } else {
            self.bring_edits(sink, exchange, directory, turn_kind).await;
        }
        // REX-FR-KILL: a discard can come at any time until here.
        if self.discarded() {
            self.note.clear();
            self.end_session(sink).await;
            return Ok(());
        }
        brought
    }

    fn note_result_not_back(&mut self, error: &AgentExecutionError) {
        if self.machine_destroyed() {
            self.note = LOST.to_string();
        } else if refused(error) {
            self.note = cannot_apply(&self.record.branch);
        } else if !is_cancel(error) {
            self.note = STILL_THERE.to_string();
        } else if !detached().contains(&self.launch.run_id) {
            // REX-FR-REAT: the author cancelled, so the next turn starts a new
            // session. It brings these edits back first.
            self.record.collect_pending = true;
            self.update_record();
            let folders_only = self.record.applied || !self.record.work;
            self.note = if folders_only { NO_RUN_FOLDERS } else { LEFT_THERE }.to_string();
        }
    }

    /// REX-FR-PUSH / REX-FR-SIDE: the result of a turn that completed. A
    /// failure here keeps the session, so a later turn reads the same result.
    async fn bring_result<S>(
        &mut self,
        sink: &S,
        exchange: Option<&ExchangeScope>,
        directory: &Path,
        turn_kind: TurnKind,
        cancel: &CancellationToken,
    ) -> Result<(), AgentExecutionError>
    where
        S: LogSink + Clone + Send + Sync + 'static,
    {
        let status = self.launch.status.clone();
        status.report(phase_of(turn_kind), "Bringing the result back", Some(&self.lease));
        let shell = self.lease.shell.clone();
        let back = Back {
            shell: shell.as_ref(),
            run_id: &self.launch.run_id,
            exchange,
            directory,
            side_folders: &self.launch.side_folders,
            cancel,
        };
        if self.record.work && !self.record.applied {
            if let Err(error) = back.changes(sink, &self.record, turn_kind).await {
                // A result that cannot apply would block each later turn of
                // this run. It stays on the exchange branch.
                if refused(&error) {
                    drop_session(&self.launch.manager, shell.as_ref(), &self.record).await?;
                }
                return Err(error);
            }
            self.record.applied = true;
            self.launch.manager.ledger.update_session(&self.record)?;
        }
        back.run_folders(&self.record).await?;
        drop_session(&self.launch.manager, shell.as_ref(), &self.record).await?;
        self.launch.log(sink, "finished", &self.lease.machine_id);
        Ok(())
    }

    /// REX-FR-UHPR: the edits of a turn that did not complete. The turn keeps
    /// its own outcome, so a failure here is a sentence on the run and no error.
    async fn bring_edits<S>(
        &mut self,
        sink: &S,
        exchange: Option<&ExchangeScope>,
        directory: &Path,
        turn_kind: TurnKind,
    ) where
        S: LogSink + Clone + Send + Sync + 'static,
    {
        if self.machine_destroyed() {
            if self.record.work {
                self.note = LOST.to_string();
            }
            return;
        }
        // The machine did not answer the end of the session. A session with no
        // edits only has to end.
        if self.record.kill_pending {
            self.record.collect_pending = self.record.work;
            self.update_record();
            if self.record.work {
                self.note = LEFT_THERE.to_string();
            }
            return;
        }
        self.record.collect_pending = true;
        self.update_record();
        let status = self.launch.status.clone();
        status.report(phase_of(turn_kind), "Bringing the edits back", Some(&self.lease));
        let shell = self.lease.shell.clone();
        // A cancel of the turn does not stop this: it is what ended the turn.
        let cancel = CancellationToken::new();
        let back = Back {
            shell: shell.as_ref(),
            run_id: &self.launch.run_id,
            exchange,
            directory,
            side_folders: &self.launch.side_folders,
            cancel: &cancel,
        };
        if self.record.work && !self.record.applied {
            if let Err(error) = back.changes(sink, &self.record, turn_kind).await {
                if refused(&error) {
                    let _ = drop_session(&self.launch.manager, shell.as_ref(), &self.record).await;
                    self.note = cannot_apply(&self.record.branch);
                } else {
                    self.note = LEFT_THERE.to_string();
                }
                self.log_not_back(sink, &error);
                return;
            }
            self.record.applied = true;
            self.update_record();
        }
        if let Err(error) = back.run_folders(&self.record).await {
            self.note = NO_RUN_FOLDERS.to_string();
            self.log_not_back(sink, &error);
        }
        let _ = drop_session(&self.launch.manager, shell.as_ref(), &self.record).await;
        self.launch.log(sink, "edits back", &self.lease.machine_id);
    }

    fn log_not_back<S>(&self, sink: &S, error: &AgentExecutionError)
    where
        S: LogSink + Clone + Send + Sync + 'static,
    {
        let code = match error {
            AgentExecutionError::RemoteFailed(failure) => failure.code.to_string(),
            AgentExecutionError::ExchangeFailed(failure) => failure.code.clone(),
            _ => String::new(),
        };
        logging::log_warn(
            sink,
            &BUFFER,
            &[Domain::Ai, Domain::Backend, Domain::Remote],
            "remote turn edits did not come back",
            log_fields! {
                "run_id" => self.launch.run_id.as_str(),
                "machine" => self.lease.machine_id.as_str(),
                "outcome" => code,
            },
        );
    }
}

/// REX-FR-PUSH: what the run says of a change set that no turn can apply.
fn cannot_apply(branch: &str) -> String {
    format!("The edits of this turn cannot apply to this computer. They are on the branch {branch} until the next turn of the run.")
}
