//! The life of a cloud host: its start before a connection, its stop, another
//! size, and its end, which only the author asks for (CLH-FR-XNHI ..
//! CLH-FR-AHML).

use std::sync::Arc;
use std::time::Duration;

use futures_util::future::join_all;

use super::create::NO_NAME;
use super::{setup as scripts, HostFailure, HostRecord, HostState, Offer};
use crate::compute::manager::{blocking, log_failed, ComputeManager};
use crate::compute::provider::{ComputeProvider, Power, Purpose, Resize};
use crate::compute::registry::{ProviderKind, ProviderRecord};
use crate::compute::shell::{self, Input};
use crate::compute::{
    ComputeError, ERR_MACHINE_DESTROYED, ERR_NOT_READY, ERR_PROVIDER_INVALID, ERR_PROVIDER_IN_USE,
};
use crate::global_settings::GlobalSettingsStore;
use crate::logging::{self, Domain, BUFFER};

/// How long a change of the power can take.
const POWER_LIMIT: Duration = Duration::from_secs(300);
/// A state of the vendor that is older is read again.
const FRESH_MS: u64 = 10_000;

/// What stands before a connection.
#[derive(Debug, PartialEq)]
pub enum Woken {
    /// The VM runs, and it lets this computer in.
    Ready,
    /// The vendor did not say it. The VM can still answer SSH, and where it does
    /// not, this is the reason.
    NotKnown(ComputeError),
}

fn gone() -> ComputeError {
    ComputeError::new(
        ERR_MACHINE_DESTROYED,
        "The vendor does not have the VM of this environment any more. Remove its record in the settings of the environments.",
    )
}

fn being_deleted() -> ComputeError {
    ComputeError::new(ERR_MACHINE_DESTROYED, "This cloud host is being deleted.")
}

/// Read the state of a VM until it is one that `settled` accepts. The last state
/// where the time ends.
fn wait_for(
    adapter: &dyn ComputeProvider,
    vendor_id: &str,
    limit: Duration,
    settled: impl Fn(Power) -> bool,
) -> Result<Option<Power>, ComputeError> {
    let started = std::time::Instant::now();
    loop {
        let power = adapter.status(vendor_id)?.map(|vendor| vendor.power);
        if power.is_none_or(&settled) || started.elapsed() >= limit {
            return Ok(power);
        }
        std::thread::sleep(adapter.poll());
    }
}

impl ComputeManager {
    /// CLH-FR-DKQG: the kind, the operation, and a code.
    pub(super) fn log_host(&self, kind: ProviderKind, operation: &str, failure: Option<&str>) {
        logging::log_info(
            &logging::Unpublished,
            &BUFFER,
            &[Domain::Backend, Domain::Remote],
            "cloud host operation",
            crate::log_fields! {
                "kind" => format!("{kind:?}"), "operation" => operation,
                "outcome" => failure.unwrap_or("ok")
            },
        );
    }

    fn noted<T>(
        &self,
        kind: ProviderKind,
        operation: &str,
        done: Result<T, ComputeError>,
    ) -> Result<T, ComputeError> {
        self.log_host(kind, operation, done.as_ref().err().map(|error| error.code));
        done
    }

    /// Power a VM on where it is off, let this computer in, and wait for its
    /// address. Gives whether the VM started now.
    pub(super) async fn bring_up(
        &self,
        adapter: &Arc<dyn ComputeProvider>,
        vendor_id: &str,
        cancelled: &(dyn Fn() -> bool + Sync),
        starting: &(dyn Fn() + Sync),
    ) -> Result<(String, bool), ComputeError> {
        let read =
            |adapter: Arc<dyn ComputeProvider>, id: String| blocking(move || adapter.status(&id));
        let vendor = read(adapter.clone(), vendor_id.to_string()).await?.ok_or_else(gone)?;
        // AWP-FR-SKVD.
        self.allow_access(Purpose::Host, adapter.clone()).await?;
        if let (true, Some(address)) = (vendor.is_running(), vendor.address) {
            return Ok((address, false));
        }
        starting();
        let (starter, id) = (adapter.clone(), vendor_id.to_string());
        blocking(move || {
            let on_its_way = |power| power != Power::Stopping;
            let settled = match vendor.power {
                Power::Stopping => wait_for(&*starter, &id, POWER_LIMIT, on_its_way)?,
                power => Some(power),
            };
            match settled {
                None => Err(gone()),
                Some(Power::Stopped) => starter.start(&id),
                Some(Power::Stopping) => Err(ComputeError::new(
                    ERR_NOT_READY,
                    "The VM still stops. The application tries again.",
                )),
                Some(Power::Starting | Power::Running) => Ok(()),
            }
        })
        .await?;
        let address = self.wait_ready(cancelled, adapter.clone(), vendor_id.to_string()).await?;
        Ok((address, true))
    }

    /// CLH-FR-RSKV: before a connection. `starting` is called where the VM must
    /// start first.
    pub async fn wake_host(
        &self,
        settings: &GlobalSettingsStore,
        id: &str,
        starting: &(dyn Fn() + Sync),
    ) -> Result<Woken, ComputeError> {
        let turn = self.hosts.turn(id);
        if turn.try_lock().is_err() {
            // A start, a stop, or a change of the size is in progress.
            starting();
        }
        let _one = turn.lock().await;
        let host = self.hosts.get(id)?;
        if host.end.is_some() {
            return Err(being_deleted());
        }
        let Some(vendor_id) = host.vendor_id.clone() else { return Err(gone()) };
        let began = std::sync::Mutex::new(None);
        let begins = || {
            starting();
            let work = self.hosts.work(id, HostState::Starting);
            *began.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(work);
        };
        let (kind, up) = match self.host_adapter(settings, &host) {
            Ok((provider, adapter)) => {
                let up = self.bring_up(&adapter, &vendor_id, &|| false, &begins).await;
                (provider.kind, up)
            }
            Err(error) => (ProviderKind::default(), Err(error)),
        };
        let now = (self.now_ms)();
        let (address, started) = match up {
            Ok(up) => up,
            Err(error) if error.code == ERR_MACHINE_DESTROYED => {
                self.hosts.note_gone(id, now);
                return self.noted(kind, "start", Err(error));
            }
            Err(error) => {
                let tried = began.lock().unwrap_or_else(|p| p.into_inner()).is_some();
                self.log_host(kind, "start", Some(error.code));
                let is_off = tried || self.hosts.power(id) == Some(Power::Stopped);
                return if is_off { Err(error) } else { Ok(Woken::NotKnown(error)) };
            }
        };
        self.hosts.note_power(id, Some(Power::Running), now);
        self.moved_to(settings, &host, &address)?;
        if started {
            self.log_host(kind, "start", None);
            self.after_start(settings, id).await?;
        }
        Ok(Woken::Ready)
    }

    /// CLH-FR-RSKV: the vendor can give another address with each start.
    fn moved_to(
        &self,
        settings: &GlobalSettingsStore,
        host: &HostRecord,
        address: &str,
    ) -> Result<(), ComputeError> {
        if host.address.as_deref() != Some(address) {
            self.hosts.update(&host.id, |host| host.address = Some(address.to_string()))?;
        }
        let ssh_host = self.registry.get(settings, &host.ssh_host())?;
        if ssh_host.host != address {
            self.registry.update(settings, &ssh_host.id, |record| {
                record.host = address.to_string();
            })?;
        }
        Ok(())
    }

    /// The SSH server answers some time after the VM runs. Then the VM hears what
    /// the author changed while it was off.
    async fn after_start(
        &self,
        settings: &GlobalSettingsStore,
        id: &str,
    ) -> Result<(), ComputeError> {
        let host = self.hosts.get(id)?;
        let target = self.host_target(&self.registry.get(settings, &host.ssh_host())?)?;
        let shell = self.first_connection(&|| false, NO_NAME, &target).await.map_err(|_| {
            ComputeError::new(
                ERR_NOT_READY,
                "The VM started and does not answer SSH yet. The application tries again.",
            )
        })?;
        if host.idle_stop_waits {
            let script = scripts::switch_idle_stop(host.idle_stop);
            // The VM is usable without it, and the next start tries again.
            if shell::check(shell.as_ref(), &script, Input::None, "idle stop").await.is_ok() {
                self.hosts.update(id, |host| host.idle_stop_waits = false)?;
            }
        }
        Ok(())
    }

    /// The start that the author asks for.
    pub async fn start_host(
        &self,
        settings: &GlobalSettingsStore,
        id: &str,
    ) -> Result<(), ComputeError> {
        match self.wake_host(settings, id, &|| {}).await? {
            Woken::Ready => Ok(()),
            Woken::NotKnown(error) => Err(error),
        }
    }

    /// Stop a VM and wait until it is off.
    async fn power_off(
        &self,
        adapter: &Arc<dyn ComputeProvider>,
        vendor_id: &str,
    ) -> Result<(), ComputeError> {
        let (adapter, id) = (adapter.clone(), vendor_id.to_string());
        let limit = self.timing.stop_limit;
        blocking(move || {
            for force in [false, true] {
                match adapter.status(&id)?.map(|vendor| vendor.power) {
                    None => return Err(gone()),
                    Some(Power::Stopped) => return Ok(()),
                    Some(Power::Stopping) if !force => {}
                    Some(_) => adapter.stop(&id, force)?,
                }
                match wait_for(&*adapter, &id, limit, |power| power == Power::Stopped)? {
                    None => return Err(gone()),
                    Some(Power::Stopped) => return Ok(()),
                    Some(_) => {}
                }
            }
            Err(ComputeError::new(ERR_NOT_READY, "The VM did not stop in time. Try again."))
        })
        .await
    }

    /// The caller asked the author where work runs there (CLH-FR-XIFK).
    pub async fn stop_host(
        &self,
        settings: &GlobalSettingsStore,
        id: &str,
    ) -> Result<(), ComputeError> {
        let turn = self.hosts.turn(id);
        let _one = turn.lock().await;
        let host = self.usable(id)?;
        let (provider, adapter) = self.host_adapter(settings, &host)?;
        let _work = self.hosts.work(id, HostState::Stopping);
        let stopped = self.power_off(&adapter, host.vendor_id.as_deref().unwrap_or_default()).await;
        self.note_result(id, Power::Stopped, &stopped);
        self.noted(provider.kind, "stop", stopped)
    }

    fn note_result(&self, id: &str, power: Power, done: &Result<(), ComputeError>) {
        let now = (self.now_ms)();
        match done {
            Ok(()) => self.hosts.note_power(id, Some(power), now),
            Err(error) if error.code == ERR_MACHINE_DESTROYED => self.hosts.note_gone(id, now),
            Err(_) => {}
        }
    }

    /// A host that is complete and that nobody deletes.
    fn usable(&self, id: &str) -> Result<HostRecord, ComputeError> {
        let host = self.hosts.get(id)?;
        match (&host.end, host.ready) {
            (Some(_), _) => Err(being_deleted()),
            (None, true) => Ok(host),
            (None, false) => Err(ComputeError::new(
                ERR_NOT_READY,
                "The creation of this cloud host did not end. Continue it, or delete the VM.",
            )),
        }
    }

    /// CLH-FR-ZLJS.
    pub async fn resize_host(
        &self,
        settings: &GlobalSettingsStore,
        id: &str,
        offer: Offer,
    ) -> Result<(), ComputeError> {
        let turn = self.hosts.turn(id);
        let _one = turn.lock().await;
        let host = self.usable(id)?;
        let before = host.offer.clone();
        let refused = |message: &str| Err(ComputeError::new(ERR_PROVIDER_INVALID, message));
        if offer.location != before.location || offer.architecture != before.architecture {
            return refused("A cloud host keeps its location and its processor architecture.");
        }
        if offer.disk_gb < before.disk_gb {
            return refused("A disk cannot become smaller.");
        }
        let (provider, adapter) = self.host_adapter(settings, &host)?;
        self.check_price(&provider, &offer).await?;
        let vendor_id = host.vendor_id.clone().unwrap_or_default();
        let _work = self.hosts.work(id, HostState::Resizing);
        self.hosts.update(id, |host| host.resizing = Some(offer.clone()))?;
        let changed = self.change_size(&adapter, id, &vendor_id, &before, &offer).await;
        let up = match &changed {
            Ok(address) => Ok(address.clone()),
            Err(error) if error.code == ERR_MACHINE_DESTROYED => Err(error.clone()),
            Err(_) => {
                self.back_to(&adapter, &vendor_id, &before, &offer).await;
                let up = self.bring_up(&adapter, &vendor_id, &|| false, &|| {}).await;
                up.map(|(address, _)| address)
            }
        };
        match &changed {
            Ok(_) => {
                self.hosts.update(id, |host| {
                    (host.offer, host.resizing, host.resized) = (offer, None, false);
                })?;
            }
            // The VM says what it has.
            Err(_) => {
                let (reader, vm) = (adapter.clone(), vendor_id.clone());
                let has = blocking(move || reader.status(&vm)).await.ok().flatten();
                let has = has.and_then(|vendor| vendor.server_type);
                self.settle_size(&provider, &self.hosts.get(id)?, has.as_deref()).await;
            }
        }
        if let Ok(address) = &up {
            self.hosts.note_power(id, Some(Power::Running), (self.now_ms)());
            self.moved_to(settings, &host, address)?;
            let _ = self.after_start(settings, id).await;
        }
        self.noted(provider.kind, "resize", changed.map(|_| ()))
    }

    async fn change_size(
        &self,
        adapter: &Arc<dyn ComputeProvider>,
        id: &str,
        vendor_id: &str,
        before: &Offer,
        offer: &Offer,
    ) -> Result<String, ComputeError> {
        self.power_off(adapter, vendor_id).await?;
        let size = Resize {
            server_type: offer.server_type.clone(),
            disk_gb: (offer.disk_gb > before.disk_gb).then_some(offer.disk_gb),
        };
        let (changer, vm) = (adapter.clone(), vendor_id.to_string());
        blocking(move || changer.resize(&vm, &size)).await?;
        self.hosts.update(id, |host| host.resized = true)?;
        Ok(self.bring_up(adapter, vendor_id, &|| false, &|| {}).await?.0)
    }

    /// CLH-FR-ZLJS: give the VM its earlier type. Where that fails, the VM keeps
    /// the type that it has.
    async fn back_to(
        &self,
        adapter: &Arc<dyn ComputeProvider>,
        vendor_id: &str,
        before: &Offer,
        offer: &Offer,
    ) {
        // The vendor can have started it, and it did not stop at all otherwise.
        let is_off = self.power_off(adapter, vendor_id).await.is_ok();
        if !is_off || before.server_type == offer.server_type {
            return;
        }
        let size = Resize { server_type: before.server_type.clone(), disk_gb: None };
        let (changer, vm) = (adapter.clone(), vendor_id.to_string());
        if let Err(error) = blocking(move || changer.resize(&vm, &size)).await {
            log_failed("cloud host kept its new type", NO_NAME, &error);
        }
    }

    /// The machine with a disk of another size.
    async fn with_disk(&self, provider: &ProviderRecord, before: Offer, disk_gb: u32) -> Offer {
        if before.disk_gb == disk_gb {
            return before;
        }
        let priced =
            self.offer_of_machine(provider, &before.server_type, &before.location, Some(disk_gb));
        priced.await.unwrap_or(Offer { disk_gb, ..before })
    }

    /// CLH-FR-NVHE: turn the stop of an idle VM on or off.
    pub async fn set_host_idle_stop(
        &self,
        settings: &GlobalSettingsStore,
        id: &str,
        on: bool,
    ) -> Result<(), ComputeError> {
        let turn = self.hosts.turn(id);
        let _one = turn.lock().await;
        let host = self.usable(id)?;
        let provider = self.registry.get(settings, &host.provider_id)?;
        if !super::stops_when_idle(provider.kind) {
            return Err(ComputeError::new(
                ERR_PROVIDER_INVALID,
                "A stopped VM of this vendor costs the same, so it does not stop by itself.",
            ));
        }
        self.look_at_host(settings, &host).await;
        let is_off = self.hosts.power(id) == Some(Power::Stopped);
        if !is_off {
            let target = self.host_target(&self.registry.get(settings, &host.ssh_host())?)?;
            let shell = self.connector.connect(&target).await?;
            let script = scripts::switch_idle_stop(on);
            shell::check(shell.as_ref(), &script, Input::None, "idle stop").await?;
        }
        self.hosts.update(id, |host| (host.idle_stop, host.idle_stop_waits) = (on, is_off))?;
        self.log_host(provider.kind, if on { "idle_stop_on" } else { "idle_stop_off" }, None);
        Ok(())
    }

    /// CLH-FR-AHML: from here nothing starts or uses the host, and a creation that
    /// is in progress ends.
    pub fn end_host(&self, id: &str) -> Result<(), ComputeError> {
        if self.hosts.look(id)?.is_none() {
            return Ok(());
        }
        self.hosts.cancel_signal(id).cancel();
        self.hosts
            .update(id, |host| host.end = Some(host.end.take().unwrap_or_default()))
            .map(|_| ())
    }

    /// CLH-FR-AHML: delete the VM now. Where that fails, the timer tries again.
    pub async fn delete_host(
        &self,
        settings: &GlobalSettingsStore,
        id: &str,
    ) -> Result<(), ComputeError> {
        if let Some(stray) = self.stray(id) {
            return self.delete_stray(settings, &stray).await;
        }
        self.end_host(id)?;
        self.try_delete(settings, id).await
    }

    async fn try_delete(
        &self,
        settings: &GlobalSettingsStore,
        id: &str,
    ) -> Result<(), ComputeError> {
        let turn = self.hosts.turn(id);
        let _one = turn.lock().await;
        let Some(host) = self.hosts.look(id)? else { return Ok(()) };
        if self.hosts.is_worked_on_elsewhere(id) {
            return Err(ComputeError::new(
                ERR_NOT_READY,
                "Another window of the application makes this VM. It is deleted after that.",
            ));
        }
        if !host.asked {
            return self.drop_host(settings, &host);
        }
        let (kind, deleted) = match self.host_adapter(settings, &host) {
            Ok((provider, adapter)) => {
                let (name, vendor_id) = (host.id.clone(), host.vendor_id.clone());
                let deleted = blocking(move || {
                    let found = match vendor_id {
                        Some(id) => Some(id),
                        // The create call had no answer.
                        None => adapter.find(&name)?.map(|found| found.vendor_id),
                    };
                    match found {
                        Some(id) => adapter.destroy(&id).map(|()| true),
                        None => Ok(false),
                    }
                });
                let deleted = deleted.await;
                if matches!(deleted, Ok(false)) {
                    self.hosts.scan_for_late((self.now_ms)());
                }
                (provider.kind, deleted.map(|_| ()))
            }
            Err(error) => (ProviderKind::default(), Err(error)),
        };
        if let Err(error) = &deleted {
            let failure = HostFailure::from(error);
            let _ = self.hosts.update(id, |host| {
                let tries = host.end.as_ref().map_or(0, |end| end.tries).saturating_add(1);
                host.end = Some(super::store::HostEnd { tries, failure: Some(failure) });
            });
        }
        self.noted(kind, "delete", deleted)?;
        self.drop_host(settings, &host)
    }

    fn drop_host(
        &self,
        settings: &GlobalSettingsStore,
        host: &HostRecord,
    ) -> Result<(), ComputeError> {
        self.registry.remove(settings, &host.ssh_host())?;
        self.hosts.remove(&host.id)
    }

    /// CLH-FR-PFCG: whether the vendor does not hold the VM any more. A VM that is
    /// there is a refusal, because only a delete ends its cost. `false` where
    /// there is no record.
    pub async fn is_host_gone(
        &self,
        settings: &GlobalSettingsStore,
        id: &str,
    ) -> Result<bool, ComputeError> {
        let Some(host) = self.hosts.find(id) else { return Ok(false) };
        self.look_at_host(settings, &host).await;
        match self.hosts.get(id)?.gone {
            true => Ok(true),
            false => Err(ComputeError::new(
                ERR_PROVIDER_IN_USE,
                "The vendor still holds this VM, or it does not answer. Delete the VM.",
            )),
        }
    }

    /// Remove the record of a host that [`Self::is_host_gone`] accepted.
    pub fn forget_host(
        &self,
        settings: &GlobalSettingsStore,
        id: &str,
    ) -> Result<(), ComputeError> {
        let Some(host) = self.hosts.find(id) else { return Ok(()) };
        self.log_host(ProviderKind::default(), "forget", None);
        self.drop_host(settings, &host)
    }

    /// Read the state of one VM at the vendor.
    async fn look_at_host(&self, settings: &GlobalSettingsStore, host: &HostRecord) {
        let Some(vendor_id) = host.vendor_id.clone() else { return };
        let read = match self.host_adapter(settings, host) {
            Ok((provider, adapter)) => {
                blocking(move || Ok((provider, adapter.status(&vendor_id)?))).await
            }
            Err(error) => Err(error),
        };
        let now = (self.now_ms)();
        let known = self.hosts.power(&host.id).is_some();
        match read {
            Ok((_, None)) => self.hosts.note_gone(&host.id, now),
            Ok((provider, Some(vendor))) => {
                self.hosts.note_power(&host.id, Some(vendor.power), now);
                if !self.hosts.is_worked_on(&host.id) {
                    self.settle_size(&provider, host, vendor.server_type.as_deref()).await;
                }
            }
            Err(error) => {
                // One record for a cause that stays, and not one each minute.
                if known {
                    log_failed("cloud host state is not known", NO_NAME, &error);
                }
                self.hosts.note_power(&host.id, None, now);
            }
        }
    }

    /// A change of the size did not come to its end, because it failed or because
    /// the application ended. The VM says which type it has. Its disk grew where
    /// the vendor accepted the change.
    async fn settle_size(
        &self,
        provider: &ProviderRecord,
        host: &HostRecord,
        server_type: Option<&str>,
    ) {
        let Some(next) = host.resizing.clone() else { return };
        let before = host.offer.clone();
        let is_fixed = provider.kind.facts().is_some_and(|facts| facts.disk_rules.is_none());
        let is_next = server_type == Some(next.server_type.as_str());
        let held = match (is_next, host.resized) {
            (true, true) => next,
            (true, false) if before.server_type == next.server_type => before,
            (true, false) if is_fixed => next,
            (true, false) => self.with_disk(provider, next, before.disk_gb).await,
            (false, true) if !is_fixed => self.with_disk(provider, before, next.disk_gb).await,
            (false, _) => before,
        };
        let _ = self.hosts.update(&host.id, |host| {
            (host.offer, host.resizing, host.resized) = (held, None, false);
        });
    }

    /// Read the state of each VM that this process did not see a short time ago.
    pub async fn look_at_hosts(&self, settings: &GlobalSettingsStore) {
        let now = (self.now_ms)();
        let hosts = self.hosts.read().hosts;
        let old = hosts.iter().filter(|host| {
            host.ready
                && host.end.is_none()
                && now.saturating_sub(self.hosts.seen_at_ms(&host.id)) >= FRESH_MS
                && !self.hosts.is_worked_on(&host.id)
        });
        join_all(old.map(|host| self.look_at_host(settings, host))).await;
    }

    /// One pass of the timer: each VM that the author deleted, and the state of
    /// the others.
    pub async fn tick_hosts(&self, settings: &GlobalSettingsStore) {
        let hosts = self.hosts.read().hosts;
        let ended = hosts.iter().filter(|host| host.end.is_some());
        join_all(ended.map(|host| self.try_delete(settings, &host.id))).await;
        self.look_at_hosts(settings).await;
    }

    /// CLH-FR-RACB, CLH-FR-CRYV: keep the need for the next host of the project.
    pub fn note_need(&self, project: &str, need: super::Need) {
        let _ = self.hosts.change(|data| data.needs.insert(project.to_string(), need));
    }
}
