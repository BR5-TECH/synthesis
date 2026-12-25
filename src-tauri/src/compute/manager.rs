//! The life of each machine: acquire, connect, and destroy (CPV-FR-RECD ..
//! CPV-FR-GONE). `lifetime` ends the machines, `survey` reads their state, and
//! `orphans` finds those with no record.

mod lifetime;
mod orphans;
mod survey;

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use sha2::{Digest, Sha256};

pub use self::lifetime::{is_forgettable, ENDS_AFTER_TRIES};
use self::orphans::Scan;
pub use self::orphans::{Orphan, Owner};
pub use self::survey::MachineState;
use self::survey::Observed;
use super::cloud_init::{self, ROTATE_HOST_KEY};
use super::ledger::{EndReason, Ledger, MachineRecord};
use super::provider::{
    ComputeProvider, MachineRequest, PriceQuote, LABEL_ENDS, LABEL_MANAGED, LABEL_OWNER,
    LABEL_PROJECT, LABEL_STREAM,
};
use super::registry::{ProviderRecord, Registry, SshAuth};
use super::setup;
use super::shell::{self, Input, Shell, ShellFuture};
use super::ssh::{self, Automatic, SignIn, SshTarget};
use super::{
    keys, ComputeError, ERR_CANCELLED, ERR_HOST_KEY_UNCONFIRMED, ERR_MACHINE_DESTROYED,
    ERR_MACHINE_LIMIT, ERR_NOT_READY, ERR_PROVIDER_INVALID, ERR_PROVISIONING_FAILED, ERR_SPEND,
    ERR_STORE, ERR_VAULT,
};
use crate::agentic::SecretString;
use crate::github_tokens::SecretStore;

/// How the one SSH path reaches a machine. A test substitutes it.
pub trait Connector: Send + Sync {
    fn connect<'a>(&'a self, target: &'a SshTarget)
        -> ShellFuture<'a, Result<Shell, ComputeError>>;
}

/// The production path.
pub struct SshConnector;

impl Connector for SshConnector {
    fn connect<'a>(
        &'a self,
        target: &'a SshTarget,
    ) -> ShellFuture<'a, Result<Shell, ComputeError>> {
        Box::pin(async move {
            match ssh::connect(target).await {
                Ok(shell) => Ok(Arc::new(shell) as Shell),
                Err((error, _)) => Err(error),
            }
        })
    }
}

/// How long a new VM has to answer, and how the retries are spaced.
#[derive(Clone, Copy)]
pub struct Timing {
    pub ready_limit: Duration,
    pub ssh_limit: Duration,
    /// The pause before a new try of a transient provisioning failure.
    pub retry_delay: Duration,
    /// One connection try to a VM that starts, and the pause after it. A VM
    /// with no network yet answers nothing, so a try is short.
    pub connect_try: Duration,
    pub connect_pause: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            ready_limit: Duration::from_secs(300),
            ssh_limit: Duration::from_secs(300),
            retry_delay: Duration::from_secs(5),
            connect_try: Duration::from_secs(5),
            connect_pause: Duration::from_secs(1),
        }
    }
}

/// REX-FR-REST: the tries of one transient provisioning failure.
pub const PROVISION_TRIES: u32 = 3;

/// The machine a turn runs on.
#[derive(Clone)]
pub struct Lease {
    pub machine_id: String,
    pub provider_id: String,
    pub provider_label: String,
    pub provisioned: bool,
    pub target: SshTarget,
    pub shell: Shell,
}

/// Who asks for a machine, and who hears about the wait.
pub struct Request<'a> {
    pub provider: &'a ProviderRecord,
    pub project_key: &'a str,
    pub stream_key: &'a str,
    pub stream_name: &'a str,
    pub cancelled: &'a (dyn Fn() -> bool + Sync),
    /// Called with `provisioning` or `connecting`, and a sentence.
    pub phase: &'a (dyn Fn(&str, &str) + Sync),
}

pub struct ComputeManager {
    pub ledger: Arc<Ledger>,
    pub registry: Registry,
    pub machine_secrets: Arc<dyn SecretStore>,
    pub connector: Arc<dyn Connector>,
    pub timing: Timing,
    pub now_ms: fn() -> u64,
    /// The turns that run on each machine.
    busy: Mutex<HashMap<String, u32>>,
    /// The lock of each stream. An acquisition and the expiry check take it,
    /// so one stream gets one VM, and no turn takes a VM that ends.
    streams: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    /// The maximum number of VMs is checked and used in one step.
    counting: Mutex<()>,
    /// CPV-FR-VEWK: what the last check of each VM found.
    observed: Mutex<HashMap<String, Observed>>,
    /// CPV-FR-ORPH: what the last scan found.
    scan: Mutex<Scan>,
    /// EXP-FR-ASID.
    pub aside: super::set_aside::SetAsides,
}

pub fn system_now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// The time limit of one short script on a VM.
const STEP_LIMIT: Duration = Duration::from_secs(60);

fn cancelled() -> ComputeError {
    ComputeError::new(ERR_CANCELLED, "The turn was cancelled.")
}

/// REX-FR-UREN: what the author reads where the edits are lost with the VM.
pub fn edits_lost() -> ComputeError {
    ComputeError::new(
        ERR_MACHINE_DESTROYED,
        "The VM that held the edits of the last turn is gone, so those edits are lost. Use Continue to run the turn again on a new VM.",
    )
}

/// A label value of the vendor: a short digest, so no project path leaves.
pub fn label_value(text: &str) -> String {
    let digest = Sha256::digest(text.as_bytes());
    digest.iter().take(8).map(|b| format!("{b:02x}")).collect()
}

fn record_log(level: crate::logging::LogLevel, message: &str, fields: crate::logging::Fields) {
    crate::logging::log(
        &crate::logging::Unpublished,
        &crate::logging::BUFFER,
        level,
        &[crate::logging::Domain::Backend, crate::logging::Domain::Remote],
        message,
        fields,
    );
}

pub(super) fn log_info(message: &str, machine: &str, outcome: &str) {
    record_log(
        crate::logging::LogLevel::Info,
        message,
        crate::log_fields! { "machine" => machine, "outcome" => outcome },
    );
}

fn log_failed(message: &str, machine: &str, error: &ComputeError) {
    record_log(
        crate::logging::LogLevel::Warn,
        message,
        crate::log_fields! { "machine" => machine, "outcome" => error.code },
    );
}

pub(super) async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, ComputeError> + Send + 'static,
) -> Result<T, ComputeError> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|_| ComputeError::new(ERR_PROVISIONING_FAILED, "The vendor call did not end."))?
}

impl ComputeManager {
    pub fn new(
        ledger: Arc<Ledger>,
        registry: Registry,
        machine_secrets: Arc<dyn SecretStore>,
        connector: Arc<dyn Connector>,
    ) -> Self {
        Self {
            ledger,
            registry,
            machine_secrets,
            connector,
            timing: Timing::default(),
            now_ms: system_now_ms,
            busy: Mutex::new(HashMap::new()),
            streams: Mutex::default(),
            counting: Mutex::default(),
            observed: Mutex::default(),
            scan: Mutex::default(),
            aside: Default::default(),
        }
    }

    pub fn mark_busy(&self, machine_id: &str) {
        *self
            .busy
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .entry(machine_id.into())
            .or_default() += 1;
    }

    /// Give back one turn of a machine.
    pub fn release(&self, machine_id: &str) {
        let mut busy = self.busy.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(count) = busy.get_mut(machine_id) {
            *count = count.saturating_sub(1);
            if *count == 0 {
                busy.remove(machine_id);
            }
        }
        drop(busy);
        self.touch(machine_id);
    }

    /// CPV-FR-IDLE: start the idle time of a VM from now.
    pub fn touch(&self, machine_id: &str) {
        let now = (self.now_ms)();
        let _ = self.ledger.change(|data| {
            if let Some(machine) = data.machines.iter_mut().find(|m| m.id == machine_id) {
                machine.last_used_ms = now;
            }
        });
    }

    /// Whether a turn of this process runs on the machine.
    pub fn is_busy(&self, machine_id: &str) -> bool {
        self.busy.lock().unwrap_or_else(|p| p.into_inner()).contains_key(machine_id)
    }

    /// CPV-FR-IDLE: whether a turn runs on the machine, or a result or edits
    /// on it are not here. The ledger says the second, so it also holds where
    /// the VM does not answer and where no process of the application reads
    /// the turn. A turn session that the ledger does not know counts too
    /// (CPV-FR-VEWK).
    pub fn is_idle(&self, machine_id: &str) -> bool {
        !self.is_busy(machine_id) && !self.holds_work(machine_id)
    }

    /// Whether a turn session runs there, or left a result or edits there.
    pub fn holds_work(&self, machine_id: &str) -> bool {
        self.holds_results(machine_id) || self.runs_unknown_turn(machine_id)
    }

    pub fn holds_results(&self, machine_id: &str) -> bool {
        let sessions = self.ledger.read().sessions;
        sessions.iter().any(|s| s.machine_id == machine_id && s.holds_machine())
    }

    /// REX-FR-UREN: whether the machine holds edits that are lost with it.
    pub fn holds_edits(&self, machine_id: &str) -> bool {
        let sessions = self.ledger.read().sessions;
        sessions.iter().any(|s| s.machine_id == machine_id && s.holds_edits())
    }

    /// When the VM ends if nothing changes: at the end of its idle time, or at
    /// the end of its lifetime where it is not idle.
    pub fn ends_at_ms(&self, machine: &MachineRecord) -> u64 {
        if self.is_idle(&machine.id) {
            machine.expires_at_ms()
        } else {
            machine.lifetime_end_ms()
        }
    }

    fn stream_lock(
        &self,
        provider_id: &str,
        project_key: &str,
        stream_key: &str,
    ) -> Arc<tokio::sync::Mutex<()>> {
        let key = [provider_id, project_key, stream_key].join("\u{1f}");
        self.streams
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .entry(key)
            .or_default()
            .clone()
    }

    /// The SSH target of a provisioned VM.
    fn vm_target(&self, machine: &MachineRecord) -> Result<SshTarget, ComputeError> {
        let key = self
            .machine_secrets
            .get(&machine.id)
            .map_err(|_| ComputeError::new(ERR_VAULT, "The system keychain is not available."))?
            .ok_or_else(|| {
                ComputeError::new(ERR_VAULT, "The key of this VM is gone. Destroy the VM.")
            })?;
        Ok(SshTarget {
            host: machine.address.clone().unwrap_or_default(),
            port: 22,
            user: "root".to_string(),
            sign_in: SignIn::Key { private: Arc::new(SecretString::new(key)), passphrase: None },
            jump: None,
            proxy_command: None,
            fingerprint: machine.host_fingerprint.clone(),
        })
    }

    /// The SSH target of a host the author already has.
    pub fn host_target(&self, provider: &ProviderRecord) -> Result<SshTarget, ComputeError> {
        self.host_target_after(provider, 0)
    }

    /// `jumps` counts the hosts before this one, so that a ring of jump hosts
    /// ends.
    fn host_target_after(
        &self,
        provider: &ProviderRecord,
        jumps: u32,
    ) -> Result<SshTarget, ComputeError> {
        let with_key = |private: SecretString| {
            let passphrase = self.registry.passphrase(&provider.id)?.map(Arc::new);
            Ok(SignIn::Key { private: Arc::new(private), passphrase })
        };
        let sign_in = match provider.auth {
            SshAuth::StoredKey => with_key(self.registry.secret(&provider.id)?)?,
            SshAuth::KeyFile => with_key(keys::read_file(&provider.key_path)?)?,
            SshAuth::Automatic => SignIn::Automatic(Arc::new(Automatic {
                own_file: Some(provider.key_path.clone()).filter(|path| !path.is_empty()),
                uses_agent: true,
                files: crate::git::fetch::ssh_key_candidates()
                    .into_iter()
                    .map(|path| path.to_string_lossy().into_owned())
                    .collect(),
                passphrase: self.registry.passphrase(&provider.id)?,
            })),
            SshAuth::Agent => SignIn::Agent,
            SshAuth::Tailscale => SignIn::Tailscale,
        };
        let jump = match &provider.jump_host_id {
            None => None,
            Some(id) => {
                let host = self.registry.jump_host(id).filter(|_| jumps < 4).ok_or_else(|| {
                    ComputeError::new(
                        ERR_PROVIDER_INVALID,
                        "The jump host of this SSH host is not usable. Edit the host.",
                    )
                })?;
                Some(Arc::new(self.host_target_after(&host, jumps + 1)?))
            }
        };
        Ok(SshTarget {
            host: provider.host.clone(),
            port: provider.port,
            user: provider.user.clone(),
            sign_in,
            jump,
            proxy_command: provider.proxy_command.clone(),
            fingerprint: provider.host_fingerprint.clone(),
        })
    }

    /// The machine of one turn: the host, or the VM of the stream. It is busy
    /// until the caller calls [`ComputeManager::release`].
    pub async fn acquire(&self, request: &Request<'_>) -> Result<Lease, ComputeError> {
        let provider = request.provider;
        if provider.kind.provisions() {
            let adapter = self.registry.adapter(provider)?;
            // One VM per stream: two turns of a stream wait for each other,
            // and no other run waits.
            let lock = self.stream_lock(&provider.id, request.project_key, request.stream_key);
            let wait = lock.lock();
            tokio::pin!(wait);
            let _one = loop {
                tokio::select! {
                    guard = &mut wait => break guard,
                    () = tokio::time::sleep(Duration::from_millis(100)) => {
                        if (request.cancelled)() {
                            return Err(cancelled());
                        }
                    }
                }
            };
            return self.acquire_vm(request, adapter).await;
        }
        (request.phase)("connecting", &format!("Connecting to {}", provider.label));
        if provider.host_fingerprint.is_none() {
            return Err(ComputeError::new(
                ERR_HOST_KEY_UNCONFIRMED,
                "Confirm the host key fingerprint in Global settings, in the Compute section.",
            ));
        }
        let target = self.host_target(provider)?;
        let shell = self.connector.connect(&target).await?;
        self.mark_busy(&format!("host-{}", provider.id));
        Ok(Lease {
            machine_id: format!("host-{}", provider.id),
            provider_id: provider.id.clone(),
            provider_label: provider.label.clone(),
            provisioned: false,
            target,
            shell,
        })
    }

    /// A connection to a machine that the application holds: a VM of the
    /// ledger, or the host of a provider.
    pub async fn shell_of(
        &self,
        machine_id: &str,
        provider: &ProviderRecord,
    ) -> Result<Shell, ComputeError> {
        let target = match self.ledger.machine(machine_id) {
            Some(machine) => self.vm_target(&machine)?,
            None => self.host_target(provider)?,
        };
        self.connector.connect(&target).await
    }

    fn lease_of(
        &self,
        provider: &ProviderRecord,
        machine: &MachineRecord,
        target: SshTarget,
        shell: Shell,
    ) -> Lease {
        Lease {
            machine_id: machine.id.clone(),
            provider_id: provider.id.clone(),
            provider_label: provider.label.clone(),
            provisioned: true,
            target,
            shell,
        }
    }

    /// CPV-FR-STRM: the VM of the stream, or a new one.
    async fn acquire_vm(
        &self,
        request: &Request<'_>,
        adapter: Arc<dyn ComputeProvider>,
    ) -> Result<Lease, ComputeError> {
        let held = self.ledger.read().machines.into_iter().find(|m| {
            m.provider_id == request.provider.id
                && m.project_key == request.project_key
                && m.stream_key == request.stream_key
        });
        if let Some(machine) = held {
            // Busy from here, so the timer does not end it under this turn.
            self.mark_busy(&machine.id);
            match self.reuse(request, &adapter, &machine).await {
                Ok(Some(lease)) => {
                    // CPV-FR-FRJR: the turn came before the delete.
                    return self
                        .ledger
                        .update_machine(&machine.id, |held| held.end = None)
                        .map(|()| lease)
                        .inspect_err(|_| self.release(&machine.id));
                }
                Ok(None) => self.release(&machine.id),
                Err(error) => {
                    self.release(&machine.id);
                    return Err(error);
                }
            }
            // A VM that is gone, stopped, too old, or half made is replaced.
            let edits = self.holds_edits(&machine.id);
            self.end(&machine.id, EndReason::Unusable, adapter.clone()).await?;
            // REX-FR-UREN: the author hears of the lost edits before a new VM.
            if edits {
                return Err(edits_lost());
            }
        }
        let mut tries = 1;
        loop {
            match self.provision(request, adapter.clone()).await {
                Err(error) if error.is_transient() && tries < PROVISION_TRIES => {
                    log_failed("compute provisioning tried again", &request.provider.id, &error);
                    tokio::time::sleep(self.timing.retry_delay * tries).await;
                    tries += 1;
                }
                other => return other,
            }
        }
    }

    /// The lease of a held VM, or `None` where it cannot be used.
    async fn reuse(
        &self,
        request: &Request<'_>,
        adapter: &Arc<dyn ComputeProvider>,
        machine: &MachineRecord,
    ) -> Result<Option<Lease>, ComputeError> {
        // CPV-FR-FRJR: the author, the stream, or the lifetime ended this one.
        if machine.end.as_ref().is_some_and(|end| !end.reason.yields_to_a_turn()) {
            return Ok(None);
        }
        let status = match machine.vendor_id.clone() {
            Some(id) => {
                let adapter = adapter.clone();
                blocking(move || adapter.status(&id)).await?
            }
            None => None,
        };
        let Some(vendor) = status else { return Ok(None) };
        let now = (self.now_ms)();
        // CPV-FR-WTWS: the rescue time is only for what the VM still holds.
        let rescued = now < machine.lifetime_end_ms() && self.holds_results(&machine.id);
        if !machine.ready || (now >= machine.planned_end_ms() && !rescued) {
            return Ok(None);
        }
        // The watchdog can have powered off a VM whose turn result is not
        // here yet. It starts again, so the result is not lost.
        if !vendor.running && !self.holds_results(&machine.id) {
            return Ok(None);
        }
        let mut target = self.vm_target(machine)?;
        // AWP-FR-SKVD. The connection can still work where this fails, and
        // where it does not, this failure is the reason.
        let allowed = self.allow_access(adapter.clone()).await;
        let shell = if vendor.running {
            (request.phase)("connecting", &format!("Connecting to the VM {}", machine.id));
            let connected = self.connector.connect(&target).await;
            match (connected, allowed) {
                (Err(_), Err(error)) => return Err(error),
                (connected, _) => connected?,
            }
        } else {
            (request.phase)("provisioning", &format!("Starting the VM {}", machine.id));
            let (starting, id) = (adapter.clone(), vendor.vendor_id);
            let started = id.clone();
            blocking(move || starting.start(&started)).await?;
            // CPV-FR-MNHZ: the vendor can give another address.
            let address = self.wait_ready(request, adapter.clone(), id).await?;
            self.ledger.update_machine(&machine.id, |held| held.address = Some(address.clone()))?;
            target.host = address;
            self.first_connection(request, &machine.id, &target).await?
        };
        // The watchdog must see the application before its next look.
        self.beat(machine, shell.as_ref()).await?;
        Ok(Some(self.lease_of(request.provider, machine, target, shell)))
    }

    /// CPV-FR-PORT: let this computer through the firewall of the vendor.
    async fn allow_access(&self, adapter: Arc<dyn ComputeProvider>) -> Result<bool, ComputeError> {
        let owner = self.ledger.owner.clone();
        blocking(move || adapter.allow_access(&owner)).await
    }

    /// What refuses a new VM before any call to the vendor, or its price.
    pub fn may_provision(&self, provider: &ProviderRecord) -> Result<PriceQuote, ComputeError> {
        // CPV-FR-DSNX.
        if !self.ledger.durable {
            return Err(ComputeError::new(
                ERR_STORE,
                "The application cannot record a VM on this computer, so it creates none. Check the free disk space and the rights of the application data folder, then start the application again.",
            ));
        }
        self.below_the_maximum(provider)?;
        provider.confirmed_price.clone().ok_or_else(|| {
            let place = match provider.sized_by_project {
                // MSZ-FR-EMUD.
                true => {
                    "of the VM size of this project in Project settings, in the Execution section"
                }
                false => "and the limits in Global settings, in the Compute section",
            };
            ComputeError::new(ERR_SPEND, format!("Confirm the price {place}."))
        })
    }

    fn below_the_maximum(&self, provider: &ProviderRecord) -> Result<(), ComputeError> {
        let machines = self.ledger.read().machines;
        let held = machines.iter().filter(|m| m.provider_id == provider.id).count();
        if held < provider.max_machines as usize {
            return Ok(());
        }
        Err(ComputeError::new(
            ERR_MACHINE_LIMIT,
            format!(
                "The provider already holds {held} VMs, its maximum. Destroy one, or raise the maximum."
            ),
        ))
    }

    async fn provision(
        &self,
        request: &Request<'_>,
        adapter: Arc<dyn ComputeProvider>,
    ) -> Result<Lease, ComputeError> {
        let provider = request.provider;
        let price = self.may_provision(provider)?;
        if (request.cancelled)() {
            return Err(cancelled());
        }
        // CPV-FR-LIMT: the count and the new record are one step for all
        // streams. No await runs while it holds.
        let counting = self.counting.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        self.below_the_maximum(provider)?;
        (request.phase)("provisioning", "Creating a VM");
        let id = format!("synth-{}", label_value(&crate::notes::new_note_id()));
        let client = keys::generate(&id)?;
        let host = keys::generate("synthesis-bootstrap")?;
        let host_fingerprint = keys::fingerprint_of_line(&host.public)?;
        self.machine_secrets
            .set(&id, client.private.expose())
            .map_err(|_| ComputeError::new(ERR_VAULT, "The system keychain is not available."))?;
        // CPV-FR-RECD: the record names the VM before the vendor can make it.
        let now = (self.now_ms)();
        let mut machine = MachineRecord {
            id: id.clone(),
            provider_id: provider.id.clone(),
            server_type: provider.server_type.clone(),
            project_key: request.project_key.to_string(),
            stream_key: request.stream_key.to_string(),
            stream_name: request.stream_name.to_string(),
            host_fingerprint: Some(host_fingerprint),
            hourly: price.hourly,
            currency: price.currency,
            idle_minutes: provider.idle_timeout_minutes,
            lifetime_minutes: provider.max_lifetime_minutes,
            created_at_ms: now,
            last_used_ms: now,
            ..Default::default()
        };
        self.ledger.change(|data| data.machines.push(machine.clone()))?;
        drop(counting);
        self.mark_busy(&id);
        let outcome =
            self.boot(request, adapter.clone(), &mut machine, &client.public, &host).await;
        match outcome {
            Ok((target, shell)) => {
                log_info("compute machine provisioned", &id, "ok");
                Ok(self.lease_of(provider, &machine, target, shell))
            }
            Err(error) => {
                self.release(&id);
                log_failed("compute provisioning failed", &id, &error);
                // CPV-FR-FAIL: nothing that was made stays.
                let _ = self.end(&id, EndReason::Unusable, adapter).await;
                Err(error)
            }
        }
    }

    async fn boot(
        &self,
        request: &Request<'_>,
        adapter: Arc<dyn ComputeProvider>,
        machine: &mut MachineRecord,
        public_key: &str,
        host: &keys::KeyPair,
    ) -> Result<(SshTarget, Shell), ComputeError> {
        let labels = BTreeMap::from([
            (LABEL_MANAGED.to_string(), "true".to_string()),
            (LABEL_PROJECT.to_string(), label_value(&machine.project_key)),
            (LABEL_STREAM.to_string(), label_value(&machine.stream_key)),
            (LABEL_OWNER.to_string(), self.ledger.owner.clone()),
            (LABEL_ENDS.to_string(), (machine.planned_end_ms() / 1000).to_string()),
        ]);
        let create = MachineRequest {
            name: machine.id.clone(),
            labels,
            user_data: cloud_init::user_data(host, machine.idle_minutes, machine.lifetime_minutes),
            public_key: public_key.to_string(),
        };
        let vendor = {
            let adapter = adapter.clone();
            blocking(move || adapter.provision(&create)).await?
        };
        machine.vendor_id = Some(vendor.vendor_id.clone());
        if let Err(error) = self.put_held(machine) {
            // The record went during the create call, so nothing else names
            // this VM.
            let id = vendor.vendor_id.clone();
            blocking(move || adapter.destroy(&id)).await?;
            return Err(error);
        }
        (request.phase)("provisioning", "Waiting for the VM to start");
        let address = self.wait_ready(request, adapter.clone(), vendor.vendor_id.clone()).await?;
        machine.address = Some(address);
        self.put_held(machine)?;
        (request.phase)("connecting", "Waiting for SSH");
        let mut target = self.vm_target(machine)?;
        let shell = self.first_connection(request, &machine.id, &target).await?;
        // CPV-FR-ROTA: the injected key is replaced over this connection.
        let rotate = shell::check(shell.as_ref(), ROTATE_HOST_KEY, Input::None, "host key");
        let rotated = tokio::time::timeout(STEP_LIMIT, rotate)
            .await
            .map_err(|_| ComputeError::new(ERR_NOT_READY, "The VM did not answer in time."))??;
        let fingerprint = keys::fingerprint_of_line(&rotated.text())?;
        machine.host_fingerprint = Some(fingerprint.clone());
        self.put_held(machine)?;
        target.fingerprint = Some(fingerprint);
        // CPV-FR-JHUQ: only a complete VM is ready.
        setup::complete(shell.as_ref(), request.cancelled, &|detail| {
            (request.phase)("provisioning", detail)
        })
        .await?;
        machine.ready = true;
        self.put_held(machine)?;
        Ok((target, shell))
    }

    /// Wait until the vendor says that the VM runs, or until a cancel.
    async fn wait_ready(
        &self,
        request: &Request<'_>,
        adapter: Arc<dyn ComputeProvider>,
        vendor_id: String,
    ) -> Result<String, ComputeError> {
        let limit = self.timing.ready_limit;
        // The blocking wait sees a cancel through this flag.
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let seen = stop.clone();
        let wait = blocking(move || {
            let cancelled = || seen.load(std::sync::atomic::Ordering::SeqCst);
            adapter.wait_ready(&vendor_id, &cancelled, limit)
        });
        tokio::pin!(wait);
        loop {
            tokio::select! {
                answer = &mut wait => return answer,
                _ = tokio::time::sleep(Duration::from_millis(100)) => {
                    if (request.cancelled)() {
                        stop.store(true, std::sync::atomic::Ordering::SeqCst);
                    }
                }
            }
        }
    }

    /// The SSH server of a new VM answers some time after the VM runs.
    async fn first_connection(
        &self,
        request: &Request<'_>,
        machine_id: &str,
        target: &SshTarget,
    ) -> Result<Shell, ComputeError> {
        let started = tokio::time::Instant::now();
        loop {
            if (request.cancelled)() {
                return Err(cancelled());
            }
            let tried =
                tokio::time::timeout(self.timing.connect_try, self.connector.connect(target))
                    .await
                    .unwrap_or_else(|_| {
                        Err(ComputeError::new(ERR_NOT_READY, "The VM did not answer SSH yet."))
                    });
            match tried {
                Ok(shell) => return Ok(shell),
                Err(error) if started.elapsed() >= self.timing.ssh_limit => {
                    log_failed("compute first connection failed", machine_id, &error);
                    return Err(ComputeError::new(
                        ERR_NOT_READY,
                        "The VM did not answer SSH in time. Use Continue to try again.",
                    ));
                }
                Err(_) => tokio::time::sleep(self.timing.connect_pause).await,
            }
        }
    }

    /// Write the record of a VM that is being made. The author can destroy it
    /// meanwhile. A record that went does not come back then.
    fn put_held(&self, machine: &MachineRecord) -> Result<(), ComputeError> {
        let mut held = false;
        self.ledger.update_machine(&machine.id, |record| {
            let end = record.end.take();
            held = end.as_ref().is_none_or(|end| end.reason.yields_to_a_turn());
            *record = MachineRecord { end, ..machine.clone() };
        })?;
        match held {
            true => Ok(()),
            false => Err(ComputeError::new(
                ERR_MACHINE_DESTROYED,
                "The VM was destroyed while it was made. Use Continue to make a new one.",
            )),
        }
    }

    /// Destroy a VM at the vendor, then remove its record and its key. A
    /// record whose create call had no answer is found by its name.
    pub async fn destroy(
        &self,
        machine_id: &str,
        adapter: Arc<dyn ComputeProvider>,
    ) -> Result<(), ComputeError> {
        let Some(machine) = self.ledger.machine(machine_id) else {
            return Ok(());
        };
        let name = machine.id.clone();
        let vendor_id = machine.vendor_id.clone();
        let being_made = self.is_busy(machine_id);
        blocking(move || {
            let id = match vendor_id {
                Some(id) => Some(id),
                None => adapter.find(&name)?.map(|found| found.vendor_id),
            };
            match id {
                Some(id) => adapter.destroy(&id),
                // The create call has no answer yet, and it can still make the
                // VM. The record stays, so that the VM is found.
                None if being_made => Err(ComputeError::new(
                    ERR_NOT_READY,
                    "The VM is still being made. The application destroys it when the vendor answers.",
                )),
                None => Ok(()),
            }
        })
        .await?;
        self.forget(machine_id)?;
        log_info("compute machine destroyed", machine_id, "ok");
        Ok(())
    }

    /// Remove the record, the key, and the sessions of a VM that is gone. A
    /// session with edits stays as lost, until the author heard of it
    /// (REX-FR-UREN).
    pub(super) fn forget(&self, machine_id: &str) -> Result<(), ComputeError> {
        let _ = self.machine_secrets.delete(machine_id);
        self.observations().remove(machine_id);
        self.ledger.change(|data| {
            data.machines.retain(|m| m.id != machine_id);
            data.sessions.retain_mut(|s| {
                if s.machine_id != machine_id {
                    return true;
                }
                s.lost = s.holds_edits();
                s.lost
            });
        })
    }

    /// CPV-FR-GONE: forget a VM that the vendor no longer holds. Gives whether
    /// it was gone.
    pub async fn forget_if_gone(&self, machine_id: &str, provider: &ProviderRecord) -> bool {
        let Some(machine) = self.ledger.machine(machine_id) else {
            return true;
        };
        let (Some(id), Ok(adapter)) = (machine.vendor_id, self.registry.adapter(provider)) else {
            return false;
        };
        let gone = matches!(blocking(move || adapter.status(&id)).await, Ok(None));
        gone && self.forget(machine_id).is_ok()
    }
}
