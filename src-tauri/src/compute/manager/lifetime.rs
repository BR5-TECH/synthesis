//! The end of the VMs: the heartbeat, the limits, and the durable mark of an
//! end that the vendor did not confirm (CPV-FR-HBEA, CPV-FR-DEST, CPV-FR-FRJR).

use std::sync::Arc;

use futures_util::future::join_all;

use super::{blocking, log_failed, log_info, ComputeManager};
use crate::compute::ledger::{EndReason, EndRequest, MachineRecord};
use crate::compute::provider::ComputeProvider;
use crate::compute::registry::ProviderRecord;
use crate::compute::{ComputeError, ERR_LOGIN, ERR_PROVIDER_IN_USE, ERR_TOKEN_REJECTED};

/// CPV-FR-AGSD: the failed deletes after which the author hears of a VM.
pub const ENDS_AFTER_TRIES: u32 = 3;
/// CPV-FR-WTWS.
const RESCUE_MS: u64 = 60 * 60_000;

/// CPV-FR-SDMQ: whether the author can remove the record of a VM whose delete
/// failed so.
pub fn is_forgettable(failure: Option<&str>) -> bool {
    matches!(failure, Some(ERR_TOKEN_REJECTED | ERR_LOGIN))
}

impl ComputeManager {
    /// What a start of the application changes in the ledger before any turn or
    /// timer reads it. A VM whose making did not end cannot be used, and a VM
    /// that holds work after its lifetime gets its rescue time (CPV-FR-WTWS).
    pub fn settle_after_start(&self) {
        let now = (self.now_ms)();
        let holds: Vec<String> = self
            .ledger
            .read()
            .machines
            .into_iter()
            .map(|m| m.id)
            .filter(|id| self.holds_results(id))
            .collect();
        let _ = self.ledger.change(|data| {
            for machine in &mut data.machines {
                if !machine.ready {
                    mark(machine, EndReason::Unusable);
                } else if now >= machine.planned_end_ms()
                    && machine.rescue_until_ms.is_none()
                    && holds.contains(&machine.id)
                {
                    machine.rescue_until_ms = Some(now + RESCUE_MS);
                }
            }
        });
    }

    /// Record that a VM ends, before any call to the vendor.
    pub fn request_end(&self, machine_id: &str, reason: EndReason) -> Result<(), ComputeError> {
        self.ledger.update_machine(machine_id, |machine| mark(machine, reason))
    }

    /// CPV-FR-PUVF: the VMs of a stream end. The timer waits until they are
    /// idle.
    pub fn request_stream_end(&self, project_key: &str, stream_key: &str, reason: EndReason) {
        let _ = self.ledger.change(|data| {
            for machine in &mut data.machines {
                if machine.project_key == project_key && machine.stream_key == stream_key {
                    mark(machine, reason);
                }
            }
        });
    }

    /// Mark the end of a VM, then destroy it. A failure stays on the record,
    /// and the timer tries again.
    pub async fn end(
        &self,
        machine_id: &str,
        reason: EndReason,
        adapter: Arc<dyn ComputeProvider>,
    ) -> Result<(), ComputeError> {
        self.request_end(machine_id, reason)?;
        let ended = self.destroy(machine_id, adapter).await;
        if let Err(error) = &ended {
            self.note_failed_end(machine_id, error);
        }
        ended
    }

    pub(in crate::compute) fn note_failed_end(&self, machine_id: &str, error: &ComputeError) {
        log_failed("compute machine could not be destroyed", machine_id, error);
        let _ = self.ledger.update_machine(machine_id, |machine| {
            if let Some(end) = &mut machine.end {
                end.tries = end.tries.saturating_add(1);
                end.failure = Some(error.code.to_string());
            }
        });
    }

    /// CPV-FR-SDMQ: forget a VM that the application cannot reach any more,
    /// because the vendor rejects the token or needs a new sign-in. The VM can still exist.
    pub fn forget_unreachable(&self, machine_id: &str) -> Result<(), ComputeError> {
        let Some(machine) = self.ledger.machine(machine_id) else { return Ok(()) };
        let failure = machine.end.and_then(|end| end.failure);
        if !is_forgettable(failure.as_deref()) {
            return Err(ComputeError::new(
                ERR_PROVIDER_IN_USE,
                "Destroy this VM. Its record goes when the vendor confirms the delete.",
            ));
        }
        log_info(
            "compute machine record removed by the author",
            machine_id,
            failure.as_deref().unwrap_or_default(),
        );
        self.forget(machine_id)
    }

    /// Why the VM must end now, if it must.
    fn due(&self, machine: &MachineRecord) -> Option<EndReason> {
        let now = (self.now_ms)();
        let idle = self.is_idle(&machine.id);
        match &machine.end {
            Some(end) if idle || !end.reason.yields_to_a_turn() => return Some(end.reason),
            _ => {}
        }
        if now >= machine.lifetime_end_ms() {
            Some(EndReason::Lifetime)
        } else if idle && now >= machine.expires_at_ms() {
            Some(EndReason::Idle)
        } else {
            None
        }
    }

    /// CPV-FR-DEST / CPV-FR-GONE: destroy each VM whose time ended, and drop
    /// each record whose VM the vendor no longer holds. Gives whether a record
    /// changed.
    pub async fn reap(&self, providers: &[ProviderRecord]) -> bool {
        let machines = self.ledger.read().machines;
        join_all(machines.iter().map(|listed| self.reap_one(providers, listed)))
            .await
            .contains(&true)
    }

    async fn reap_one(&self, providers: &[ProviderRecord], listed: &MachineRecord) -> bool {
        let Some(provider) = providers.iter().find(|p| p.id == listed.provider_id) else {
            return false;
        };
        // A turn takes a VM under this lock, so none takes it while this pass
        // decides and destroys. A VM that a turn takes now, or that is made
        // now, waits for the next pass.
        let lock = self.stream_lock(&provider.id, &listed.project_key, &listed.stream_key);
        let Ok(_held) = lock.try_lock() else { return false };
        let Some(machine) = self.ledger.machine(&listed.id) else { return false };
        let due = self.due(&machine);
        if self.is_busy(&machine.id) && due.is_none() {
            return false;
        }
        let adapter = match (self.registry.adapter(provider), due) {
            (Ok(adapter), _) => adapter,
            (Err(error), Some(reason)) => {
                let _ = self.request_end(&machine.id, reason);
                self.note_failed_end(&machine.id, &error);
                return true;
            }
            (Err(_), None) => return false,
        };
        if let Some(reason) = due {
            // A failed delete changed the record too.
            let _ = self.end(&machine.id, reason, adapter).await;
            return true;
        }
        let Some(id) = machine.vendor_id.clone() else { return false };
        match blocking(move || adapter.status(&id)).await {
            Ok(None) => self.forget(&machine.id).is_ok(),
            Ok(Some(vendor)) if !vendor.is_running() => self.note_powered_off(&machine.id),
            _ => false,
        }
    }

    /// Destroy every VM of one stream (CPV-FR-DEST).
    pub async fn destroy_stream(
        &self,
        providers: &[ProviderRecord],
        project_key: &str,
        stream_key: &str,
    ) {
        self.request_stream_end(project_key, stream_key, EndReason::Stream);
        let machines = self.ledger.read().machines;
        for machine in machines
            .into_iter()
            .filter(|m| m.project_key == project_key && m.stream_key == stream_key)
        {
            let Some(provider) = providers.iter().find(|p| p.id == machine.provider_id) else {
                continue;
            };
            match self.registry.adapter(provider) {
                Ok(adapter) => {
                    let _ = self.end(&machine.id, EndReason::Stream, adapter).await;
                }
                Err(error) => self.note_failed_end(&machine.id, &error),
            }
        }
    }
}

/// Set the reason of an end. A reason that takes the VM from a turn replaces
/// one that does not, and no other reason replaces the first one.
fn mark(machine: &mut MachineRecord, reason: EndReason) {
    match &mut machine.end {
        None => machine.end = Some(EndRequest { reason, tries: 0, failure: None }),
        Some(end) if end.reason.yields_to_a_turn() && !reason.yields_to_a_turn() => {
            end.reason = reason
        }
        Some(_) => {}
    }
}
