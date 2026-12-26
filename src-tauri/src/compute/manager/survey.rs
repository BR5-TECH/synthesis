//! The state of each VM: the heartbeat of each minute, and the full check at a
//! start and on demand (CPV-FR-HBEA, CPV-FR-VSVE, CPV-FR-VEWK).

use std::collections::HashMap;
use std::sync::MutexGuard;
use std::time::Duration;

use futures_util::future::join_all;
use serde::Serialize;

use super::{blocking, log_failed, log_info, ComputeManager};
use crate::compute::ledger::MachineRecord;
use crate::compute::provider::Purpose;
use crate::compute::registry::ProviderRecord;
use crate::compute::setup;
use crate::compute::shell::{self, Input, RemoteShell};
use crate::compute::{ComputeError, ERR_NOT_READY};

/// CPV-FR-VSVE: the time limit of the check of one VM.
const CHECK_LIMIT: Duration = Duration::from_secs(20);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MachineState {
    Creating,
    RunningTurn,
    HoldsEdits,
    Idle,
    PoweredOff,
    Unreachable,
    /// The vendor did not confirm its delete yet.
    Ending,
}

/// What the last look at a VM found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Observed {
    pub at_ms: u64,
    /// `Ok` where the VM answered.
    pub answer: Result<Sessions, Silent>,
    /// A turn session that the ledger does not hold ran at the last answer. A
    /// VM that is silent now can still run it.
    pub unknown_turn: bool,
}

/// Which turn sessions run on the VM.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Sessions {
    /// One that the ledger holds.
    pub known: bool,
    /// One that it does not hold.
    pub unknown: bool,
}

/// Why a VM gave no answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Silent {
    PoweredOff,
    Unreachable,
}

impl ComputeManager {
    pub(super) fn observations(&self) -> MutexGuard<'_, HashMap<String, Observed>> {
        self.observed.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub(super) fn runs_unknown_turn(&self, machine_id: &str) -> bool {
        self.observations().get(machine_id).is_some_and(|seen| seen.unknown_turn)
    }

    /// When the VM was looked at for the last time.
    pub fn checked_at_ms(&self, machine_id: &str) -> Option<u64> {
        self.observations().get(machine_id).map(|seen| seen.at_ms)
    }

    /// CPV-FR-VEWK, from the last look and from what this process knows.
    pub fn state_of(&self, machine: &MachineRecord) -> MachineState {
        let seen = self.observations().get(&machine.id).map(|seen| seen.answer);
        if machine.end.as_ref().is_some_and(|end| end.tries > 0 || !end.reason.yields_to_a_turn()) {
            return MachineState::Ending;
        }
        if !machine.ready {
            return MachineState::Creating;
        }
        if self.is_busy(&machine.id) {
            return MachineState::RunningTurn;
        }
        match seen {
            Some(Err(Silent::PoweredOff)) => MachineState::PoweredOff,
            Some(Err(Silent::Unreachable)) => MachineState::Unreachable,
            Some(Ok(sessions)) if sessions.unknown => MachineState::RunningTurn,
            Some(Ok(sessions)) if sessions.known && self.holds_results(&machine.id) => {
                MachineState::RunningTurn
            }
            _ if self.holds_results(&machine.id) => MachineState::HoldsEdits,
            _ => MachineState::Idle,
        }
    }

    /// Keep an answer. Gives whether it differs from the one before.
    fn note(&self, machine_id: &str, answer: Result<Sessions, Silent>) -> bool {
        // A VM that went during the look leaves nothing.
        if self.ledger.machine(machine_id).is_none() {
            return false;
        }
        let mut observations = self.observations();
        let unknown_turn = match answer {
            Ok(sessions) => sessions.unknown,
            // A VM that is powered off runs nothing.
            Err(Silent::PoweredOff) => false,
            Err(Silent::Unreachable) => {
                observations.get(machine_id).is_some_and(|seen| seen.unknown_turn)
            }
        };
        let next = Observed { at_ms: (self.now_ms)(), answer, unknown_turn };
        let before = observations.insert(machine_id.to_string(), next);
        before.map(|seen| seen.answer) != Some(answer)
    }

    fn is_powered_off(&self, machine_id: &str) -> bool {
        let answer = self.observations().get(machine_id).map(|seen| seen.answer);
        answer == Some(Err(Silent::PoweredOff))
    }

    pub(super) fn note_powered_off(&self, machine_id: &str) -> bool {
        self.note(machine_id, Err(Silent::PoweredOff))
    }

    /// Write the heartbeat of a VM, and read its turn sessions.
    pub(super) async fn beat(
        &self,
        machine: &MachineRecord,
        shell: &dyn RemoteShell,
    ) -> Result<Sessions, ComputeError> {
        let script = setup::heartbeat(machine.rescue_until_ms);
        let answer = tokio::time::timeout(
            CHECK_LIMIT,
            shell::check(shell, &script, Input::None, "heartbeat"),
        )
        .await
        .map_err(|_| {
            ComputeError::new(ERR_NOT_READY, format!("{} did not answer.", machine.id))
        })??;
        let held = self.ledger.read().sessions;
        let mut sessions = Sessions::default();
        for name in answer.text().lines() {
            match held.iter().any(|s| s.machine_id == machine.id && s.session == name) {
                true => sessions.known = true,
                false => sessions.unknown = true,
            }
        }
        Ok(sessions)
    }

    /// One look over SSH. It includes the heartbeat.
    async fn look(&self, machine: &MachineRecord) -> bool {
        let asked = async {
            let shell = self.connector.connect(&self.vm_target(machine)?).await?;
            self.beat(machine, shell.as_ref()).await
        };
        let answer = tokio::time::timeout(CHECK_LIMIT, asked).await.unwrap_or_else(|_| {
            Err(ComputeError::new(ERR_NOT_READY, format!("{} did not answer.", machine.id)))
        });
        match answer {
            // A turn that starts between the two reads is in the ledger before
            // its session exists, so an unknown session is a real one.
            Ok(sessions) => self.note(&machine.id, Ok(sessions)),
            Err(error) => {
                log_failed("compute heartbeat failed", &machine.id, &error);
                // The timer knows from the vendor that a VM is powered off.
                !self.is_powered_off(&machine.id)
                    && self.note(&machine.id, Err(Silent::Unreachable))
            }
        }
    }

    /// Write the heartbeat of each held VM (CPV-FR-HBEA). Gives whether the
    /// state of one changed.
    pub async fn heartbeat(&self, providers: &[ProviderRecord]) -> bool {
        let machines = self.ledger.read().machines;
        let changed = join_all(machines.iter().filter(|m| m.ready).map(|m| self.look(m)))
            .await
            .contains(&true);
        self.reach_silent(providers).await || changed
    }

    /// AWP-FR-SKVD: a VM that does not answer can be behind a firewall that
    /// knows an earlier address of this computer. Let this computer in, and look
    /// again. Gives whether the state of one changed.
    async fn reach_silent(&self, providers: &[ProviderRecord]) -> bool {
        let machines = self.ledger.read().machines;
        let silent: Vec<_> = {
            let seen = self.observations();
            let is_silent = |m: &&MachineRecord| {
                seen.get(&m.id).is_some_and(|s| s.answer == Err(Silent::Unreachable))
            };
            machines.iter().filter(|m| m.ready).filter(is_silent).collect()
        };
        let asked = providers.iter().filter(|p| silent.iter().any(|m| m.provider_id == p.id));
        let changed = join_all(asked.map(|provider| async {
            let allowed = match self.registry.adapter(provider) {
                Ok(adapter) => self.allow_access(Purpose::Run, adapter).await,
                Err(error) => Err(error),
            };
            match allowed {
                Ok(false) => false,
                Ok(true) => {
                    let mine = silent.iter().filter(|m| m.provider_id == provider.id);
                    join_all(mine.map(|machine| self.look(machine))).await.contains(&true)
                }
                Err(error) => {
                    log_failed("compute firewall not changed", &provider.id, &error);
                    false
                }
            }
        }));
        changed.await.contains(&true)
    }

    /// CPV-FR-VSVE: ask the vendor and each VM. It destroys nothing.
    pub async fn survey(&self, providers: &[ProviderRecord]) {
        let machines = self.ledger.read().machines;
        join_all(machines.iter().filter(|m| m.ready).map(|machine| async move {
            let provider = providers.iter().find(|p| p.id == machine.provider_id);
            let adapter = provider.and_then(|provider| self.registry.adapter(provider).ok());
            let (Some(adapter), Some(id)) = (adapter, machine.vendor_id.clone()) else {
                self.note(&machine.id, Err(Silent::Unreachable));
                return;
            };
            let status =
                tokio::time::timeout(CHECK_LIMIT, blocking(move || adapter.status(&id))).await;
            match status {
                Ok(Ok(None)) => {
                    let _ = self.forget(&machine.id);
                }
                Ok(Ok(Some(vendor))) if !vendor.is_running() => {
                    self.note_powered_off(&machine.id);
                }
                Ok(Ok(Some(_))) => {
                    // The VM runs, so an earlier "powered off" is not true now.
                    if self.is_powered_off(&machine.id) {
                        self.observations().remove(&machine.id);
                    }
                    self.look(machine).await;
                }
                _ => {
                    self.note(&machine.id, Err(Silent::Unreachable));
                }
            }
            let state = match self.ledger.machine(&machine.id) {
                Some(machine) => format!("{:?}", self.state_of(&machine)),
                None => "Gone".to_string(),
            };
            log_info("compute machine checked", &machine.id, &state);
        }))
        .await;
        self.reach_silent(providers).await;
    }
}
