//! The VMs at a vendor with no record here (CPV-FR-ORPH, CPV-FR-VIOW,
//! CPV-FR-ZSIQ).

use serde::Serialize;

use super::{blocking, log_failed, log_info, ComputeManager};
use crate::compute::provider::{Purpose, VendorMachine, LABEL_ENDS, LABEL_OWNER};
use crate::compute::registry::ProviderRecord;
use crate::compute::ComputeError;

/// CPV-FR-VIOW: how long after its end the application destroys an orphan.
const ORPHAN_GRACE_MS: u64 = 60 * 60_000;

/// Which installation made a VM.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Owner {
    This,
    Other,
    Unknown,
}

#[derive(Clone, Debug)]
pub struct Orphan {
    pub provider: ProviderRecord,
    pub machine: VendorMachine,
    pub owner: Owner,
    pub ends_at_ms: Option<u64>,
}

/// What the last scan left, and what the scans of this process destroyed.
#[derive(Clone, Debug, Default)]
pub(super) struct Scan {
    found: Vec<Orphan>,
    destroyed: Vec<Orphan>,
}

impl ComputeManager {
    /// CPV-FR-ORPH: the labelled VMs of each provider with no ledger record.
    pub async fn orphans(&self, providers: &[ProviderRecord]) -> Vec<Orphan> {
        let mut found = Vec::new();
        let mut answered = Vec::new();
        for provider in providers.iter().filter(|p| p.kind.provisions()) {
            let listed = match self.registry.adapter(provider) {
                Ok(adapter) => blocking(move || adapter.list(Purpose::Run)).await,
                Err(error) => Err(error),
            };
            match listed {
                Ok(machines) => {
                    answered.push(provider.id.clone());
                    let known = self.ledger.read().machines;
                    for machine in machines {
                        if !known.iter().any(|k| k.id == machine.name)
                            && self.still_there(provider, &machine).await
                        {
                            found.push(self.orphan_of(provider, machine));
                        }
                    }
                }
                Err(error) => log_failed("compute orphan scan failed", &provider.id, &error),
            }
        }
        // A provider that was not asked, or gave no answer, keeps its orphans.
        let mut scan = self.scan.lock().unwrap_or_else(|p| p.into_inner());
        scan.found.retain(|orphan| !answered.contains(&orphan.provider.id));
        scan.found.extend(found.iter().cloned());
        drop(scan);
        found
    }

    /// A VM that this process destroyed between the list and the ledger read
    /// is no orphan.
    async fn still_there(&self, provider: &ProviderRecord, machine: &VendorMachine) -> bool {
        let Ok(adapter) = self.registry.adapter(provider) else { return true };
        let id = machine.vendor_id.clone();
        !matches!(blocking(move || adapter.status(&id)).await, Ok(None))
    }

    fn orphan_of(&self, provider: &ProviderRecord, machine: VendorMachine) -> Orphan {
        let owner = match machine.labels.get(LABEL_OWNER) {
            Some(owner) if *owner == self.ledger.owner => Owner::This,
            Some(_) => Owner::Other,
            None => Owner::Unknown,
        };
        let ends = machine.labels.get(LABEL_ENDS).and_then(|text| text.parse::<u64>().ok());
        Orphan {
            provider: provider.clone(),
            machine,
            owner,
            ends_at_ms: ends.map(|seconds| seconds.saturating_mul(1000)),
        }
    }

    /// CPV-FR-VIOW, CPV-FR-ZSIQ: the scan of a start and of each hour. It
    /// destroys only what this installation made and whose time is over.
    pub async fn sweep(&self, providers: &[ProviderRecord]) {
        let now = (self.now_ms)();
        for orphan in self.orphans(providers).await {
            let over =
                orphan.ends_at_ms.is_some_and(|ends| now > ends.saturating_add(ORPHAN_GRACE_MS));
            if orphan.owner != Owner::This || !over {
                continue;
            }
            match self.destroy_orphan(&orphan).await {
                Ok(()) => {
                    log_info("compute orphan destroyed", &orphan.machine.name, "ok");
                    let mut scan = self.scan.lock().unwrap_or_else(|p| p.into_inner());
                    scan.destroyed.push(orphan);
                }
                Err(error) => {
                    log_failed("compute orphan not destroyed", &orphan.machine.name, &error)
                }
            }
        }
        for provider in providers.iter().filter(|p| p.kind.provisions()) {
            let Ok(adapter) = self.registry.adapter(provider) else { continue };
            let ledger = self.ledger.clone();
            let removed = blocking(move || {
                // A key is in use from the record of its VM until it is ready.
                let in_use = |name: &str| ledger.machine(name).is_some_and(|m| !m.ready);
                adapter.remove_left_keys(Purpose::Run, &ledger.owner, &in_use)
            });
            if let Err(error) = removed.await {
                log_failed("compute key scan failed", &provider.id, &error);
            }
        }
    }

    /// Destroy one orphan at the vendor.
    pub async fn destroy_orphan(&self, orphan: &Orphan) -> Result<(), ComputeError> {
        let adapter = self.registry.adapter(&orphan.provider)?;
        let id = orphan.machine.vendor_id.clone();
        blocking(move || adapter.destroy(&id)).await?;
        let mut scan = self.scan.lock().unwrap_or_else(|p| p.into_inner());
        scan.found.retain(|found| found.machine.vendor_id != orphan.machine.vendor_id);
        Ok(())
    }

    /// The orphans that the last scan left, and those that the scans of this
    /// process destroyed.
    pub fn scanned_orphans(&self) -> (Vec<Orphan>, Vec<Orphan>) {
        let scan = self.scan.lock().unwrap_or_else(|p| p.into_inner());
        (scan.found.clone(), scan.destroyed.clone())
    }
}
