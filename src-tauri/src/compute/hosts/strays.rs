//! The VMs of cloud hosts with no record here, for example after a loss of the
//! store (CLH-FR-RXVQ). Only the author deletes one.

use std::collections::BTreeSet;

use super::{CloudHost, HostState, Offer};
use crate::compute::manager::{blocking, log_failed, ComputeManager};
use crate::compute::provider::{Purpose, VendorMachine, LABEL_HOST_OWNER};
use crate::compute::registry::ProviderRecord;
use crate::compute::ComputeError;
use crate::global_settings::GlobalSettingsStore;

#[derive(Clone, Debug, PartialEq)]
pub struct Stray {
    provider_id: String,
    machine: VendorMachine,
    /// With no currency where the vendor gives no price for it.
    offer: Offer,
}

impl Stray {
    /// The name of the VM, which is the id of the record that is lost.
    pub fn id(&self) -> &str {
        &self.machine.name
    }
}

impl From<Stray> for CloudHost {
    fn from(stray: Stray) -> Self {
        CloudHost {
            id: stray.machine.name.clone(),
            name: stray.machine.name.clone(),
            provider_id: stray.provider_id,
            environment: None,
            state: HostState::from(stray.machine.power),
            offer: stray.offer,
            idle_stop: false,
            stopped_at: None,
            phase: None,
            detail: None,
            failure: None,
            unrecorded: true,
        }
    }
}

impl ComputeManager {
    /// Where a cloud host of the provider can be: its own location, the first one
    /// of each area (CLH-FR-BFTK), and those of the hosts that are known.
    fn host_locations(&self, provider: &ProviderRecord) -> BTreeSet<String> {
        let firsts = provider.kind.facts().into_iter().flat_map(|facts| facts.areas);
        let firsts = firsts.filter_map(|area| area.locations.first().map(|name| name.to_string()));
        let known = self.hosts.of_provider(&provider.id).into_iter().map(|h| h.offer.location);
        firsts.chain(known).chain([provider.location.clone()]).collect()
    }

    /// CLH-FR-RXVQ: look at each provider for the VMs of this installation that
    /// have no record. A place that does not answer keeps those of the scan before.
    /// Gives whether each place answered.
    pub async fn scan_hosts(&self, providers: &[ProviderRecord]) -> bool {
        let mut found: Vec<Stray> = Vec::new();
        let mut complete = true;
        let before = self.strays().clone();
        for provider in providers.iter().filter(|provider| provider.kind.provisions()) {
            for location in self.host_locations(provider) {
                let listed = match self.registry.adapter(&provider.clone().at(&location)) {
                    Ok(adapter) => blocking(move || adapter.list(Purpose::Host)).await,
                    Err(error) => Err(error),
                };
                let listed = match listed {
                    Ok(listed) => listed,
                    Err(error) => {
                        log_failed("cloud host scan failed", &provider.id, &error);
                        complete = false;
                        let kept = before.iter().filter(|stray| {
                            stray.provider_id == provider.id && stray.offer.location == location
                        });
                        found.extend(kept.cloned());
                        continue;
                    }
                };
                // The records after the list: a host that is made now has one.
                let known = self.hosts.read().hosts;
                for machine in listed {
                    let ours = machine.labels.get(LABEL_HOST_OWNER) == Some(&self.ledger.owner);
                    // A vendor can list each location in one answer.
                    let is_new = !known.iter().any(|host| host.id == machine.name)
                        && !found.iter().any(|stray| stray.machine.vendor_id == machine.vendor_id);
                    if ours && is_new {
                        found.push(self.stray_of(provider, &location, machine).await);
                    }
                }
            }
            self.sweep_host_keys(provider).await;
        }
        *self.strays() = found;
        self.hosts.changed();
        complete
    }

    async fn stray_of(
        &self,
        provider: &ProviderRecord,
        listed_in: &str,
        machine: VendorMachine,
    ) -> Stray {
        let location = machine.location.clone().unwrap_or_else(|| listed_in.to_string());
        let server_type = machine.server_type.clone().unwrap_or_default();
        let offer = self.offer_of_machine(provider, &server_type, &location, None).await;
        let offer = offer.unwrap_or(Offer { server_type, location, ..Default::default() });
        Stray { provider_id: provider.id.clone(), machine, offer }
    }

    /// CPV-FR-ZSIQ, for the keys of cloud hosts: one is in use until its VM is
    /// complete.
    async fn sweep_host_keys(&self, provider: &ProviderRecord) {
        let Ok(adapter) = self.registry.adapter(provider) else { return };
        let owner = self.ledger.owner.clone();
        let making: Vec<String> =
            self.hosts.read().hosts.into_iter().filter(|h| !h.ready).map(|h| h.id).collect();
        let removed = blocking(move || {
            let in_use = |name: &str| making.iter().any(|id| id == name);
            adapter.remove_left_keys(Purpose::Host, &owner, &in_use)
        });
        if let Err(error) = removed.await {
            log_failed("cloud host key scan failed", &provider.id, &error);
        }
    }

    fn strays(&self) -> std::sync::MutexGuard<'_, Vec<Stray>> {
        self.hosts.strays.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// A VM with no record that the last scan found.
    pub(super) fn stray(&self, id: &str) -> Option<Stray> {
        if self.hosts.find(id).is_some() {
            return None;
        }
        self.strays().iter().find(|stray| stray.id() == id).cloned()
    }

    pub(super) async fn delete_stray(
        &self,
        settings: &GlobalSettingsStore,
        stray: &Stray,
    ) -> Result<(), ComputeError> {
        let provider = self.registry.get(settings, &stray.provider_id)?;
        let adapter = self.registry.adapter(&provider.clone().at(&stray.offer.location))?;
        let vendor_id = stray.machine.vendor_id.clone();
        let deleted = blocking(move || adapter.destroy(&vendor_id)).await;
        self.log_host(provider.kind, "delete_unrecorded", deleted.as_ref().err().map(|e| e.code));
        deleted?;
        self.strays().retain(|held| held.machine.vendor_id != stray.machine.vendor_id);
        self.hosts.changed();
        Ok(())
    }
}
