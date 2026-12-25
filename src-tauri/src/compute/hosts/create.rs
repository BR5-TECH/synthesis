//! The creation of a cloud host: its record, its VM, and its setup
//! (CLH-FR-ICXF .. CLH-FR-BUPP). The caller installs the service of the
//! environment, and deletes a host whose creation fails.

use std::collections::BTreeMap;
use std::sync::Arc;

use super::store::Work;
use super::{offers, setup as scripts, HostRecord, HostState, Offer, Phase};
use crate::agentic::SecretString;
use crate::compute::cloud_init;
use crate::compute::manager::{blocking, cancelled, label_value, ComputeManager, PROVISION_TRIES};
use crate::compute::provider::{
    ComputeProvider, MachineRequest, Purpose, LABEL_HOST, LABEL_HOST_OWNER,
};
use crate::compute::registry::{ProviderKind, ProviderRecord, SshAuth};
use crate::compute::setup;
use crate::compute::shell::{self, Input, Shell};
use crate::compute::ssh::{SignIn, SshTarget};
use crate::compute::{
    keys, ComputeError, ERR_PROVIDER_INVALID, ERR_PROVISIONING_FAILED, ERR_STORE, ERR_VAULT,
};
use crate::global_settings::GlobalSettingsStore;

/// No name of a VM of a run starts so.
const NAME_PREFIX: &str = "synthesis-host-";
const LONGEST_NAME: usize = 100;
/// CLH-FR-DKQG: what a log record holds in place of the name of the VM.
pub(super) const NO_NAME: &str = "cloud host";

fn vault() -> ComputeError {
    ComputeError::new(ERR_VAULT, "The system keychain is not available.")
}

impl ComputeManager {
    /// The adapter of the provider as it made this host.
    pub(super) fn host_adapter(
        &self,
        settings: &GlobalSettingsStore,
        host: &HostRecord,
    ) -> Result<(ProviderRecord, Arc<dyn ComputeProvider>), ComputeError> {
        let provider = self.registry.get(settings, &host.provider_id)?;
        let adapter = self.registry.adapter(&offers::provider_for(&provider, &host.offer)?)?;
        Ok((provider, adapter))
    }

    /// Write the record of a new host, with the price that the author confirmed.
    /// No VM is there yet.
    pub async fn begin_host(
        &self,
        settings: &GlobalSettingsStore,
        provider_id: &str,
        offer: Offer,
        name: &str,
    ) -> Result<HostRecord, ComputeError> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > LONGEST_NAME {
            return Err(ComputeError::new(ERR_PROVIDER_INVALID, "Enter a name for the host."));
        }
        // CLH-FR-ICXF.
        if !self.hosts.durable || !self.ledger.durable {
            return Err(ComputeError::new(
                ERR_STORE,
                "The application cannot record a VM on this computer, so it creates none. Check the free disk space and the rights of the application data folder, then start the application again.",
            ));
        }
        let provider = self.registry.get(settings, provider_id)?;
        self.check_price(&provider, &offer).await?;
        let host = HostRecord {
            id: format!("{NAME_PREFIX}{}", label_value(&crate::notes::new_note_id())),
            name: name.to_string(),
            provider_id: provider.id.clone(),
            idle_stop: super::stops_when_idle(provider.kind),
            offer,
            created_at_ms: (self.now_ms)(),
            ..Default::default()
        };
        self.hosts.change(|data| data.hosts.push(host.clone()))?;
        self.log_host(provider.kind, "create", None);
        Ok(host)
    }

    /// Show that this process makes the host, until the answer goes.
    pub fn creates_host(&self, id: &str) -> Work<'_> {
        self.hosts.work(id, HostState::Creating)
    }

    /// Make the VM and its SSH host, or go on where an earlier try stopped
    /// (CLH-FR-BUPP).
    pub async fn build_host(
        &self,
        settings: &GlobalSettingsStore,
        id: &str,
    ) -> Result<HostRecord, ComputeError> {
        let signal = self.hosts.cancel_signal(id);
        let stopped = || signal.is_cancelled();
        let turn = self.hosts.turn(id);
        let _one = turn.lock().await;
        let host = self.hosts.get(id)?;
        let (provider, adapter) = self.host_adapter(settings, &host)?;
        self.hosts.show(id, Phase::CreateVm, None);
        let vendor_id = match &host.vendor_id {
            Some(vendor_id) => vendor_id.clone(),
            None => {
                let made = self.make_vm(&adapter, &host).await?;
                self.hosts.update(id, |host| host.vendor_id = Some(made.clone()))?;
                made
            }
        };
        if stopped() {
            return Err(cancelled());
        }
        let (address, _) = self.bring_up(&adapter, &vendor_id, &stopped, &|| {}).await?;
        let mut host = self.hosts.update(id, |host| host.address = Some(address))?;
        self.hosts.note_power(id, Some(super::Power::Running), (self.now_ms)());
        self.hosts.show(id, Phase::SetUp, None);
        let report = |detail: &str| self.hosts.show(id, Phase::SetUp, Some(detail));
        if !host.prepared {
            let shell = self
                .first_connection(&stopped, NO_NAME, &self.creation_target(&host, "root")?)
                .await?;
            host = self.prepare(&shell, host, &stopped, &report).await?;
        }
        let target = self.creation_target(&host, scripts::HOST_USER)?;
        let shell = self.first_connection(&stopped, NO_NAME, &target).await?;
        shell::check(shell.as_ref(), scripts::LOCK_ROOT, Input::None, "end of the root login")
            .await?;
        setup::verify(shell.as_ref(), &stopped, &report, setup::VERIFY_HOST).await?;
        // CLH-FR-EHCZ.
        self.registry.put_cloud_host(settings, ssh_host_of(&host, &target))?;
        self.log_host(provider.kind, "set_up", None);
        Ok(host)
    }

    /// The vendor id of the VM: of the one that an earlier try made, or of a new one.
    async fn make_vm(
        &self,
        adapter: &Arc<dyn ComputeProvider>,
        host: &HostRecord,
    ) -> Result<String, ComputeError> {
        let (finder, name) = (adapter.clone(), host.id.clone());
        // The record holds the host key that the VM of this name shows.
        if let Some(found) = blocking(move || finder.find(&name)).await? {
            return Ok(found.vendor_id);
        }
        let client = keys::generate(&host.id)?;
        let boot = keys::generate("synthesis-bootstrap")?;
        let fingerprint = keys::fingerprint_of_line(&boot.public)?;
        self.registry
            .secrets
            .set(&host.ssh_host(), client.private.expose())
            .map_err(|_| vault())?;
        self.hosts.update(&host.id, |host| {
            (host.host_fingerprint, host.asked) = (Some(fingerprint), true);
        })?;
        let request = Arc::new(MachineRequest {
            purpose: Purpose::Host,
            name: host.id.clone(),
            // CLH-FR-ESOH.
            labels: BTreeMap::from([
                (LABEL_HOST.to_string(), host.id.clone()),
                (LABEL_HOST_OWNER.to_string(), self.ledger.owner.clone()),
            ]),
            user_data: cloud_init::host_user_data(&boot),
            public_key: client.public,
        });
        let mut tries = 1;
        loop {
            let (adapter, request) = (adapter.clone(), request.clone());
            match blocking(move || adapter.provision(&request)).await {
                Ok(vendor) => return Ok(vendor.vendor_id),
                // The name makes a second try give the same VM (CPV-FR-IDEM).
                Err(error) if error.code == ERR_PROVISIONING_FAILED && tries < PROVISION_TRIES => {
                    tokio::time::sleep(self.timing.retry_delay * tries).await;
                    tries += 1;
                }
                Err(error) => return Err(error),
            }
        }
    }

    /// The work of `root`: the own host key, the tools, and the user.
    async fn prepare(
        &self,
        shell: &Shell,
        host: HostRecord,
        stopped: &(dyn Fn() -> bool + Sync),
        report: &(dyn Fn(&str) + Sync),
    ) -> Result<HostRecord, ComputeError> {
        let fingerprint = Self::rotate_host_key(shell).await?;
        let host = self.hosts.update(&host.id, |host| host.host_fingerprint = Some(fingerprint))?;
        setup::install(shell.as_ref(), stopped, report, setup::INSTALL_TOOLS).await?;
        let private = self.registry.secret(&host.ssh_host())?;
        let public = keys::decode(private.expose(), None)?.public_key().to_openssh();
        let public = public.map_err(|_| {
            ComputeError::new(ERR_PROVIDER_INVALID, "The key of the host is not readable.")
        })?;
        let script = scripts::prepare(&public, host.idle_stop);
        setup::install(shell.as_ref(), stopped, report, &script).await?;
        self.hosts.update(&host.id, |host| host.prepared = true)
    }

    /// The VM before its SSH host is there.
    fn creation_target(&self, host: &HostRecord, user: &str) -> Result<SshTarget, ComputeError> {
        let key: SecretString = self.registry.secret(&host.ssh_host())?;
        Ok(SshTarget {
            host: host.address.clone().unwrap_or_default(),
            port: 22,
            user: user.to_string(),
            sign_in: SignIn::Key { private: Arc::new(key), passphrase: None },
            jump: None,
            proxy_command: None,
            fingerprint: host.host_fingerprint.clone(),
        })
    }

    /// The service of the environment answered, so the host is complete.
    pub fn finish_host(&self, id: &str, environment: &str) -> Result<HostRecord, ComputeError> {
        let host = self.hosts.update(id, |host| {
            host.environment = Some(environment.to_string());
            host.ready = true;
        })?;
        match host.end {
            // The author deleted it in this moment.
            Some(_) => Err(cancelled()),
            None => Ok(host),
        }
    }
}

/// CLH-FR-EHCZ.
fn ssh_host_of(host: &HostRecord, target: &SshTarget) -> ProviderRecord {
    ProviderRecord {
        id: host.ssh_host(),
        label: host.name.clone(),
        kind: ProviderKind::Ssh,
        host: target.host.clone(),
        port: target.port,
        user: target.user.clone(),
        auth: SshAuth::StoredKey,
        host_fingerprint: target.fingerprint.clone(),
        ..Default::default()
    }
}
