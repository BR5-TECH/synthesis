//! The sessions of a run that this turn does not attach to: their edits come
//! back before this turn starts a session (REX-FR-PVYF, REX-FR-UREN,
//! REX-FR-CJSE).

use super::super::AgentExecutionError;
use super::back::{drop_session, refused, Back};
use super::script;
use super::step::{step, SHORT_STEP};
use super::{is_cancel, remote_failed, Opening, RemoteLaunch, TurnKind};
use crate::compute::ledger::SessionRecord;
use crate::compute::manager::{edits_lost, Lease};
use crate::compute::shell::{self, Input, Shell};
use crate::compute::{ComputeError, ERR_SSH_UNREACHABLE};
use crate::log_fields;
use crate::logging::{self, Domain, LogSink, BUFFER};

impl RemoteLaunch {
    pub(super) fn sessions(&self) -> Vec<SessionRecord> {
        self.manager.ledger.sessions_of_run(&self.project_key, &self.run_id)
    }

    /// REX-FR-UREN: forget the sessions whose edits are lost with their VM.
    pub(super) fn forget_lost(&self) -> bool {
        let lost: Vec<_> = self.sessions().into_iter().filter(|s| s.lost).collect();
        for record in &lost {
            let _ = self.manager.ledger.remove_session(&record.session);
        }
        !lost.is_empty()
    }

    /// REX-FR-UREN: the author hears one time that edits are lost.
    pub(super) fn tell_lost(&self) -> Result<(), AgentExecutionError> {
        match self.forget_lost() {
            true => Err(edits_lost().into()),
            false => Ok(()),
        }
    }

    /// Bring back the edits of each earlier session of the run. `here` is the
    /// machine of this turn, where it has one. The run folders are those of
    /// the new turn already, so they stay.
    pub(super) async fn bring_earlier<S>(
        &self,
        sink: &S,
        opening: &Opening<'_>,
        here: Option<&Lease>,
    ) -> Result<(), AgentExecutionError>
    where
        S: LogSink + Clone + Send + Sync + 'static,
    {
        for mut record in self.sessions().into_iter().filter(SessionRecord::holds_machine) {
            let on_this_machine = here.filter(|lease| lease.machine_id == record.machine_id);
            let shell = match on_this_machine {
                Some(lease) => Ok(lease.shell.clone()),
                None => {
                    let held = self.manager.ledger.machine(&record.machine_id).is_some();
                    match self.providers.iter().find(|p| p.id == record.provider_id) {
                        // With no VM there are no edits to bring.
                        Some(provider) if provider.kind.provisions() && !held => {
                            self.manager.ledger.remove_session(&record.session)?;
                            continue;
                        }
                        Some(provider) => {
                            let shell = self.manager.shell_of(&record.machine_id, provider);
                            step(&opening.cancel, SHORT_STEP, shell).await.map_err(Into::into)
                        }
                        None => Err(unreachable(
                            "The provider of that machine is not in the settings.".to_string(),
                        )),
                    }
                }
            };
            let brought = match &shell {
                Ok(shell) => self.bring_one(sink, opening, shell, &mut record).await,
                Err(error) => Err(error.clone()),
            };
            let Err(error) = brought else { continue };
            if is_cancel(&error) {
                return Err(error);
            }
            logging::log_warn(
                sink,
                &BUFFER,
                &[Domain::Ai, Domain::Backend, Domain::Remote],
                "remote turn edits did not come back",
                log_fields! {
                    "run_id" => self.run_id.as_str(),
                    "machine" => record.machine_id.as_str(),
                },
            );
            if refused(&error) {
                // A refusal comes from the push or the apply, so there is a
                // shell.
                if let Ok(shell) = &shell {
                    drop_session(&self.manager, shell.as_ref(), &record).await?;
                }
                return Err(remote_failed(&format!(
                    "The edits of an earlier turn cannot apply to this computer. They are on the branch {} until the next turn of the run. Use Continue to run the turn without them.",
                    record.branch
                )));
            }
            // With no edits there, the session only has to end, and the turn
            // does not wait for it.
            if !record.holds_edits() {
                record.kill_pending = true;
                record.collect_pending = false;
                self.manager.ledger.update_session(&record)?;
                continue;
            }
            let cause = match &error {
                AgentExecutionError::RemoteFailed(failure) => failure.message.clone(),
                _ => String::new(),
            };
            // REX-FR-PVYF / REX-FR-CJSE: the turns that do not start before the
            // author goes on without the edits.
            let (limit, held_where) = match on_this_machine {
                Some(_) => (2, "The edits of the last turn are still on the machine and did not come back."),
                None => (1, "The edits of an earlier turn are on another machine, which did not give them back."),
            };
            if record.failed_returns >= limit {
                record.kill_pending = true;
                record.collect_pending = false;
                self.manager.ledger.update_session(&record)?;
                continue;
            }
            record.failed_returns += 1;
            record.collect_pending = true;
            self.manager.ledger.update_session(&record)?;
            let next = match record.failed_returns < limit {
                true => "Use Continue to try again.",
                false => "Use Continue to run the turn without them.",
            };
            return Err(unreachable(format!("{held_where} {next} {cause}")));
        }
        Ok(())
    }

    async fn bring_one<S>(
        &self,
        sink: &S,
        opening: &Opening<'_>,
        shell: &Shell,
        record: &mut SessionRecord,
    ) -> Result<(), AgentExecutionError>
    where
        S: LogSink + Clone + Send + Sync + 'static,
    {
        let kill = script::kill_session(&record.session);
        let ended = shell::check(shell.as_ref(), &kill, Input::None, "session end");
        step(&opening.cancel, SHORT_STEP, ended).await?;
        record.kill_pending = false;
        record.collect_pending = true;
        self.manager.ledger.update_session(record)?;
        if record.work && !record.applied {
            let back = Back {
                shell: shell.as_ref(),
                run_id: &self.run_id,
                exchange: opening.exchange,
                directory: opening.execution_directory,
                side_folders: &self.side_folders,
                cancel: &opening.cancel,
            };
            back.changes(sink, record, TurnKind::Work).await?;
            record.applied = true;
            self.manager.ledger.update_session(record)?;
        }
        drop_session(&self.manager, shell.as_ref(), record).await?;
        // CPV-FR-IDLE: a VM that held the edits is idle from here.
        self.manager.touch(&record.machine_id);
        self.log(sink, "earlier edits back", &record.machine_id);
        Ok(())
    }
}

fn unreachable(message: String) -> AgentExecutionError {
    ComputeError::new(ERR_SSH_UNREACHABLE, message.trim_end().to_string()).into()
}
