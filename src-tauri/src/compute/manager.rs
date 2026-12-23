//! The life of each machine: acquire, connect, heartbeat, expire, destroy,
//! and the orphan scan (CPV-FR-RECD .. CPV-FR-GONE).

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use sha2::{Digest, Sha256};

use super::cloud_init::{self, HEARTBEAT_FILE, ROTATE_HOST_KEY};
use super::ledger::{Ledger, MachineRecord};
use super::provider::{
    ComputeProvider, MachineRequest, VendorMachine, LABEL_MANAGED, LABEL_PROJECT, LABEL_STREAM,
};
use super::registry::{ProviderRecord, Registry};
use super::shell::{self, Input, RemoteShell, Shell, ShellFuture};
use super::ssh::{self, SshTarget};
use super::{
    keys, ComputeError, ERR_CANCELLED, ERR_HOST_KEY_UNCONFIRMED, ERR_MACHINE_DESTROYED,
    ERR_MACHINE_LIMIT, ERR_NOT_READY, ERR_PROVISIONING_FAILED, ERR_SPEND, ERR_VAULT,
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
    pub retry_delay: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            ready_limit: Duration::from_secs(300),
            ssh_limit: Duration::from_secs(300),
            retry_delay: Duration::from_secs(5),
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

fn log_info(message: &str, machine: &str, outcome: &str) {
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

async fn blocking<T: Send + 'static>(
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
    /// the turn.
    pub fn is_idle(&self, machine_id: &str) -> bool {
        !self.is_busy(machine_id) && !self.holds_results(machine_id)
    }

    fn holds_results(&self, machine_id: &str) -> bool {
        let sessions = self.ledger.read().sessions;
        sessions.iter().any(|s| s.machine_id == machine_id && s.holds_machine())
    }

    /// REX-FR-UREN: whether the machine holds edits that are lost with it.
    fn holds_edits(&self, machine_id: &str) -> bool {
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
            private_key: Arc::new(SecretString::new(key)),
            passphrase: None,
            fingerprint: machine.host_fingerprint.clone(),
        })
    }

    /// The SSH target of a host the author already has.
    pub fn host_target(&self, provider: &ProviderRecord) -> Result<SshTarget, ComputeError> {
        Ok(SshTarget {
            host: provider.host.clone(),
            port: provider.port,
            user: provider.user.clone(),
            private_key: Arc::new(self.registry.secret(&provider.id)?),
            passphrase: self.registry.passphrase(&provider.id)?.map(Arc::new),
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
                Ok(Some(lease)) => return Ok(lease),
                Ok(None) => self.release(&machine.id),
                Err(error) => {
                    self.release(&machine.id);
                    return Err(error);
                }
            }
            // A VM that is gone, stopped, too old, or half made is replaced.
            let edits = self.holds_edits(&machine.id);
            self.destroy(&machine.id, adapter.clone()).await?;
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
        let status = match machine.vendor_id.clone() {
            Some(id) => {
                let adapter = adapter.clone();
                blocking(move || adapter.status(&id)).await?
            }
            None => None,
        };
        let Some(vendor) = status else { return Ok(None) };
        if !machine.ready || (self.now_ms)() >= machine.lifetime_end_ms() {
            return Ok(None);
        }
        // The watchdog can have powered off a VM whose turn result is not
        // here yet. It starts again, so the result is not lost.
        if !vendor.running && !self.holds_results(&machine.id) {
            return Ok(None);
        }
        let target = self.vm_target(machine)?;
        let shell = if vendor.running {
            (request.phase)("connecting", &format!("Connecting to the VM {}", machine.id));
            self.connector.connect(&target).await?
        } else {
            (request.phase)("provisioning", &format!("Starting the VM {}", machine.id));
            let (starting, id) = (adapter.clone(), vendor.vendor_id);
            let started = id.clone();
            blocking(move || starting.start(&started)).await?;
            self.wait_ready(request, adapter.clone(), id).await?;
            self.first_connection(request, &machine.id, &target).await?
        };
        // The watchdog must see the application before its next look.
        self.beat(machine, shell.as_ref()).await?;
        Ok(Some(self.lease_of(request.provider, machine, target, shell)))
    }

    async fn provision(
        &self,
        request: &Request<'_>,
        adapter: Arc<dyn ComputeProvider>,
    ) -> Result<Lease, ComputeError> {
        let provider = request.provider;
        let price = provider.confirmed_price.clone().ok_or_else(|| {
            ComputeError::new(
                ERR_SPEND,
                "Confirm the price and the limits in Global settings, in the Compute section.",
            )
        })?;
        if (request.cancelled)() {
            return Err(cancelled());
        }
        // CPV-FR-LIMT: the count and the new record are one step for all
        // streams. No await runs while it holds.
        let counting = self.counting.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let held =
            self.ledger.read().machines.iter().filter(|m| m.provider_id == provider.id).count();
        if held >= provider.max_machines as usize {
            return Err(ComputeError::new(
                ERR_MACHINE_LIMIT,
                format!(
                    "The provider already holds {held} VMs, its maximum. Destroy one, or raise the maximum."
                ),
            ));
        }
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
        self.put(&machine)?;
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
                if let Err(left) = self.destroy(&id, adapter).await {
                    log_failed("compute machine could not be destroyed", &id, &left);
                }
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
        self.put(machine)?;
        (request.phase)("provisioning", "Waiting for the VM to start");
        let address = self.wait_ready(request, adapter.clone(), vendor.vendor_id.clone()).await?;
        machine.address = Some(address);
        self.put(machine)?;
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
        machine.ready = true;
        self.put(machine)?;
        target.fingerprint = Some(fingerprint);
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
            match self.connector.connect(target).await {
                Ok(shell) => return Ok(shell),
                Err(error) if started.elapsed() >= self.timing.ssh_limit => {
                    log_failed("compute first connection failed", machine_id, &error);
                    return Err(ComputeError::new(
                        ERR_NOT_READY,
                        "The VM did not answer SSH in time. Use Continue to try again.",
                    ));
                }
                Err(_) => tokio::time::sleep(self.timing.retry_delay).await,
            }
        }
    }

    fn put(&self, machine: &MachineRecord) -> Result<(), ComputeError> {
        self.ledger.change(|data| {
            data.machines.retain(|m| m.id != machine.id);
            data.machines.push(machine.clone());
        })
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
        blocking(move || {
            let id = match vendor_id {
                Some(id) => Some(id),
                None => adapter.find(&name)?.map(|found| found.vendor_id),
            };
            match id {
                Some(id) => adapter.destroy(&id),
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
    fn forget(&self, machine_id: &str) -> Result<(), ComputeError> {
        let _ = self.machine_secrets.delete(machine_id);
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

    async fn beat(
        &self,
        machine: &MachineRecord,
        shell: &dyn RemoteShell,
    ) -> Result<(), ComputeError> {
        let script = format!("touch {HEARTBEAT_FILE}");
        let touch = shell::check(shell, &script, Input::None, "heartbeat");
        tokio::time::timeout(STEP_LIMIT, touch)
            .await
            .map_err(|_| {
                ComputeError::new(ERR_NOT_READY, format!("{} did not answer.", machine.id))
            })?
            .map(|_| ())
    }

    /// Write the heartbeat of each held VM (CPV-FR-HBEA).
    pub async fn heartbeat(&self) {
        for machine in self.ledger.read().machines.into_iter().filter(|m| m.ready) {
            let outcome = async {
                let shell = self.connector.connect(&self.vm_target(&machine)?).await?;
                self.beat(&machine, shell.as_ref()).await
            }
            .await;
            if let Err(error) = outcome {
                log_failed("compute heartbeat failed", &machine.id, &error);
            }
        }
    }

    /// CPV-FR-DEST / CPV-FR-GONE: destroy each VM whose time ended, and drop
    /// each record whose VM the vendor no longer holds.
    pub async fn reap(&self, providers: &[ProviderRecord]) -> bool {
        let mut changed = false;
        for listed in self.ledger.read().machines {
            let Some(provider) = providers.iter().find(|p| p.id == listed.provider_id) else {
                continue;
            };
            // A turn takes a VM under this lock, so none takes it while this
            // pass decides and destroys. A VM that a turn takes now, or that is
            // made now, waits for the next pass.
            let lock = self.stream_lock(&provider.id, &listed.project_key, &listed.stream_key);
            let Ok(_held) = lock.try_lock() else { continue };
            let Some(machine) = self.ledger.machine(&listed.id) else { continue };
            let now = (self.now_ms)();
            let expired = now >= machine.lifetime_end_ms()
                || (self.is_idle(&machine.id) && now >= machine.expires_at_ms());
            if self.is_busy(&machine.id) && !expired {
                continue;
            }
            let Ok(adapter) = self.registry.adapter(provider) else { continue };
            let gone = match (&machine.vendor_id, expired) {
                (Some(id), false) => {
                    let (adapter, id) = (adapter.clone(), id.clone());
                    matches!(blocking(move || adapter.status(&id)).await, Ok(None))
                }
                _ => false,
            };
            if gone {
                changed |= self.forget(&machine.id).is_ok();
            } else if expired {
                match self.destroy(&machine.id, adapter).await {
                    Ok(()) => changed = true,
                    Err(error) => log_failed("compute expiry failed", &machine.id, &error),
                }
            }
        }
        changed
    }

    /// CPV-FR-ORPH: the labelled VMs of each provider with no ledger record.
    pub async fn orphans(
        &self,
        providers: &[ProviderRecord],
    ) -> Vec<(ProviderRecord, VendorMachine)> {
        let mut found = Vec::new();
        for provider in providers.iter().filter(|p| p.kind.provisions()) {
            let listed = match self.registry.adapter(provider) {
                Ok(adapter) => blocking(move || adapter.list()).await,
                Err(error) => Err(error),
            };
            match listed {
                Ok(machines) => {
                    let known = self.ledger.read().machines;
                    found.extend(
                        machines
                            .into_iter()
                            .filter(|m| !known.iter().any(|k| k.id == m.name))
                            .map(|m| (provider.clone(), m)),
                    );
                }
                Err(error) => log_failed("compute orphan scan failed", &provider.id, &error),
            }
        }
        found
    }

    /// Destroy every VM of one stream (CPV-FR-DEST).
    pub async fn destroy_stream(
        &self,
        providers: &[ProviderRecord],
        project_key: &str,
        stream_key: &str,
    ) {
        let machines = self.ledger.read().machines;
        for machine in machines
            .into_iter()
            .filter(|m| m.project_key == project_key && m.stream_key == stream_key)
        {
            let Some(provider) = providers.iter().find(|p| p.id == machine.provider_id) else {
                continue;
            };
            let Ok(adapter) = self.registry.adapter(provider) else { continue };
            if let Err(error) = self.destroy(&machine.id, adapter).await {
                log_failed("compute stream cleanup failed", &machine.id, &error);
            }
        }
    }
}
