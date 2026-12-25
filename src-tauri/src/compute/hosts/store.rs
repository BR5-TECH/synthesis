//! The records of the cloud hosts, in a store of their own (CLH-FR-ICXF), and
//! what this process knows of each one now. The store holds no secret.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

use super::offers::PriceLists;
use super::strays::Stray;
use super::{CloudHost, HostFailure, HostState, Need, Offer, Phase};
use crate::compute::provider::Power;
use crate::compute::registry::cloud_host_ssh_id;
use crate::compute::{ComputeError, ERR_PROVIDER_MISSING, ERR_STORE};
use crate::fs::{Lock, RootFs};

/// CLH-FR-QMTU: the time for the first project of a new VM.
const UNUSED_MS: u64 = 30 * 60_000;
pub const HOSTS_FILE: &str = "compute-hosts.json";
/// The copy of a store that could not be understood.
const DAMAGED_FILE: &str = "compute-hosts.damaged.json";
/// How long a VM can take to come to the list of its vendor.
const LATE_MS: u64 = 15 * 60_000;
const LOCK_FILE: &str = "compute-hosts.lock";
/// One file for each host that a process works on. The system frees it when the
/// process ends.
const WORK_FOLDER: &str = "compute-hosts-work";

/// CLH-FR-AHML: the author deleted the host, and the vendor did not confirm it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct HostEnd {
    pub tries: u32,
    pub failure: Option<HostFailure>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct HostRecord {
    /// The name of the VM at the vendor, which is unique.
    pub id: String,
    /// The name that the author gave.
    pub name: String,
    pub provider_id: String,
    pub vendor_id: Option<String>,
    pub address: Option<String>,
    pub host_fingerprint: Option<String>,
    pub offer: Offer,
    pub environment: Option<String>,
    /// CLH-FR-NVHE: what the author wants.
    pub idle_stop: bool,
    /// The VM was stopped when the author changed `idle_stop`.
    pub idle_stop_waits: bool,
    /// The user of the service is there, so `root` is not necessary any more.
    pub prepared: bool,
    /// The creation came to its end.
    pub ready: bool,
    /// A create call went to the vendor. Before it, there is no VM to delete.
    pub asked: bool,
    pub created_at_ms: u64,
    pub stopped_at_ms: Option<u64>,
    /// CLH-FR-PFCG.
    pub gone: bool,
    /// CLH-FR-ZLJS: the size that a change goes to.
    pub resizing: Option<Offer>,
    /// The vendor accepted that change, so the disk is larger.
    pub resized: bool,
    pub end: Option<HostEnd>,
    /// CLH-FR-QMTU: a project of this laptop was there.
    pub used: bool,
}

impl HostRecord {
    /// CLH-FR-EHCZ: the id of its SSH host.
    pub fn ssh_host(&self) -> String {
        cloud_host_ssh_id(&self.id)
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct HostsData {
    pub hosts: Vec<HostRecord>,
    /// CLH-FR-RACB: the last need of the author for each project.
    pub needs: BTreeMap<String, Need>,
}

/// What this process knows of one host.
#[derive(Default)]
struct Live {
    power: Option<Power>,
    seen_at_ms: u64,
    /// The operation of this process.
    doing: Option<HostState>,
    phase: Option<Phase>,
    detail: Option<String>,
    cancel: CancellationToken,
    /// One operation at a time.
    turn: Arc<tokio::sync::Mutex<()>>,
}

pub struct Hosts {
    /// CLH-FR-ICXF: whether a VM can be recorded here.
    pub durable: bool,
    store: Option<(RootFs, PathBuf)>,
    memory: Mutex<HostsData>,
    live: Mutex<HashMap<String, Live>>,
    pub(super) prices: PriceLists,
    pub(super) strays: Mutex<Vec<Stray>>,
    scan_due: AtomicBool,
    /// A VM can come to the list of the vendor until this time.
    scan_until_ms: AtomicU64,
    listener: OnceLock<Box<dyn Fn() + Send + Sync>>,
}

/// In memory, for a test.
impl Default for Hosts {
    fn default() -> Self {
        Self {
            durable: true,
            store: None,
            memory: Default::default(),
            live: Default::default(),
            prices: Default::default(),
            strays: Default::default(),
            scan_due: AtomicBool::new(true),
            scan_until_ms: AtomicU64::new(0),
            listener: OnceLock::new(),
        }
    }
}

fn lock<T>(held: &Mutex<T>) -> MutexGuard<'_, T> {
    held.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn store_error(error: impl std::fmt::Display) -> ComputeError {
    ComputeError::new(ERR_STORE, format!("The record of the cloud hosts was not saved: {error}"))
}

fn damaged(error: &serde_json::Error) {
    crate::logging::log_error(
        &crate::logging::Unpublished,
        &crate::logging::BUFFER,
        &[crate::logging::Domain::Backend],
        "the store of the cloud hosts could not be read",
        // The message of the error can quote a value of the file.
        crate::log_fields! { "line" => error.line(), "column" => error.column() },
    );
}

/// This process works on a host until this goes.
pub struct Work<'a> {
    hosts: &'a Hosts,
    id: String,
    _file: Option<Lock>,
}

impl Drop for Work<'_> {
    fn drop(&mut self) {
        self.hosts.with_live(&self.id, |live| {
            (live.doing, live.phase, live.detail) = (None, None, None);
        });
        self.hosts.changed();
    }
}

impl Hosts {
    pub fn not_durable() -> Self {
        Self { durable: false, ..Default::default() }
    }

    pub fn open(dir: &Path) -> Result<Self, ComputeError> {
        let access = crate::fs::FsAccess::builder().allow_root(dir).build().map_err(store_error)?;
        let fs = RootFs::new(dir.to_path_buf(), Arc::new(access));
        let hosts = Self { store: Some((fs, dir.to_path_buf())), ..Default::default() };
        hosts.load()?;
        Ok(hosts)
    }

    /// Tell each change of a host to `listener`.
    pub fn listen(&self, listener: impl Fn() + Send + Sync + 'static) {
        let _ = self.listener.set(Box::new(listener));
    }

    pub fn changed(&self) {
        if let Some(listener) = self.listener.get() {
            listener();
        }
    }

    /// The file can have the records of another application with this folder.
    fn load(&self) -> Result<HostsData, ComputeError> {
        let Some((fs, dir)) = &self.store else { return Ok(lock(&self.memory).clone()) };
        let path = dir.join(HOSTS_FILE);
        match fs.read_text(&path) {
            Ok(text) => Ok(serde_json::from_str(&text).unwrap_or_else(|error| {
                damaged(&error);
                // The scan of CLH-FR-RXVQ shows what the vendor holds.
                // An earlier copy stays, because it can hold the only names of VMs.
                let copy =
                    format!("{}-{DAMAGED_FILE}", &crate::fs::sha256_bytes(text.as_bytes())[..8]);
                let _ = fs.write_text_atomic(dir.join(copy), &text);
                HostsData::default()
            })),
            Err(error) if fs.exists(&path) => Err(store_error(error)),
            Err(_) => Ok(HostsData::default()),
        }
    }

    pub fn read(&self) -> HostsData {
        self.load().unwrap_or_else(|error| {
            crate::logging::log_error(
                &crate::logging::Unpublished,
                &crate::logging::BUFFER,
                &[crate::logging::Domain::Backend],
                "the store of the cloud hosts was not read",
                crate::log_fields! { "outcome" => error.code },
            );
            HostsData::default()
        })
    }

    /// Change the store: read it again and write it under one lock, so that two
    /// applications lose no record.
    pub fn change<T>(&self, apply: impl FnOnce(&mut HostsData) -> T) -> Result<T, ComputeError> {
        self.write(apply).inspect_err(|error| {
            crate::logging::log_error(
                &crate::logging::Unpublished,
                &crate::logging::BUFFER,
                &[crate::logging::Domain::Backend],
                "the store of the cloud hosts was not written",
                crate::log_fields! { "outcome" => error.code },
            );
        })
    }

    fn write<T>(&self, apply: impl FnOnce(&mut HostsData) -> T) -> Result<T, ComputeError> {
        let mut memory = lock(&self.memory);
        let _file = match &self.store {
            Some((_, dir)) => Some(Lock::exclusive(&dir.join(LOCK_FILE)).map_err(store_error)?),
            None => None,
        };
        let before = match &self.store {
            // `load` reads the file, and never the memory that is locked here.
            Some(_) => self.load()?,
            None => memory.clone(),
        };
        let mut next = before;
        let answer = apply(&mut next);
        if let Some((fs, dir)) = &self.store {
            let text = serde_json::to_string_pretty(&next).map_err(store_error)?;
            fs.write_text_atomic(dir.join(HOSTS_FILE), &text).map_err(store_error)?;
        } else {
            *memory = next;
        }
        Ok(answer)
    }

    /// As [`Self::find`], but a store that cannot be read is no answer.
    pub fn look(&self, id: &str) -> Result<Option<HostRecord>, ComputeError> {
        Ok(self.load()?.hosts.into_iter().find(|host| host.id == id))
    }

    pub fn find(&self, id: &str) -> Option<HostRecord> {
        self.read().hosts.into_iter().find(|host| host.id == id)
    }

    pub fn get(&self, id: &str) -> Result<HostRecord, ComputeError> {
        self.find(id).ok_or_else(|| {
            ComputeError::new(ERR_PROVIDER_MISSING, "This cloud host is not known any more.")
        })
    }

    /// The hosts of a provider (CLH-FR-MCDX).
    pub fn of_provider(&self, id: &str) -> Vec<HostRecord> {
        self.read().hosts.into_iter().filter(|host| host.provider_id == id).collect()
    }

    /// The cloud host whose SSH host this is.
    pub fn of_ssh_host(&self, ssh_host: &str) -> Option<HostRecord> {
        self.read().hosts.into_iter().find(|host| host.ssh_host() == ssh_host)
    }

    pub fn of_environment(&self, environment: &str) -> Option<HostRecord> {
        let of = |host: &HostRecord| host.environment.as_deref() == Some(environment);
        self.read().hosts.into_iter().find(of)
    }

    /// Change one record. A record that went does not come back.
    pub fn update(
        &self,
        id: &str,
        apply: impl FnOnce(&mut HostRecord),
    ) -> Result<HostRecord, ComputeError> {
        let changed = self.change(|data| {
            let host = data.hosts.iter_mut().find(|host| host.id == id)?;
            apply(host);
            Some(host.clone())
        })?;
        self.changed();
        changed.ok_or_else(|| {
            ComputeError::new(ERR_PROVIDER_MISSING, "This cloud host is not known any more.")
        })
    }

    pub fn remove(&self, id: &str) -> Result<(), ComputeError> {
        self.change(|data| data.hosts.retain(|host| host.id != id))?;
        lock(&self.live).remove(id);
        if let Some((fs, dir)) = &self.store {
            let _ = fs.delete_under(dir, Path::new(WORK_FOLDER).join(id), false);
        }
        self.changed();
        Ok(())
    }

    // ---- What this process knows ----------------------------------------------

    fn with_live<T>(&self, id: &str, change: impl FnOnce(&mut Live) -> T) -> T {
        change(lock(&self.live).entry(id.to_string()).or_default())
    }

    /// One operation of a host at a time, in this process.
    pub fn turn(&self, id: &str) -> Arc<tokio::sync::Mutex<()>> {
        self.with_live(id, |live| live.turn.clone())
    }

    fn work_file(&self, id: &str) -> Option<PathBuf> {
        self.store.as_ref().map(|(_, dir)| dir.join(WORK_FOLDER).join(id))
    }

    /// Start an operation that a surface shows, also one of another application.
    pub fn work(&self, id: &str, doing: HostState) -> Work<'_> {
        let file = self.work_file(id).and_then(|path| Lock::shared(&path).ok().flatten());
        self.with_live(id, |live| live.doing = Some(doing));
        self.changed();
        Work { hosts: self, id: id.to_string(), _file: file }
    }

    pub fn show(&self, id: &str, phase: Phase, detail: Option<&str>) {
        self.with_live(id, |live| {
            live.phase = Some(phase);
            live.detail = detail.map(str::to_string);
        });
        self.changed();
    }

    /// The signal that ends the creation of a host.
    pub fn cancel_signal(&self, id: &str) -> CancellationToken {
        self.with_live(id, |live| live.cancel.clone())
    }

    pub fn power(&self, id: &str) -> Option<Power> {
        self.with_live(id, |live| live.power)
    }

    pub fn seen_at_ms(&self, id: &str) -> u64 {
        self.with_live(id, |live| live.seen_at_ms)
    }

    /// Note what the vendor said of the VM. `None` where it did not answer.
    pub fn note_power(&self, id: &str, power: Option<Power>, now_ms: u64) {
        let before = self.with_live(id, |live| {
            live.seen_at_ms = now_ms;
            std::mem::replace(&mut live.power, power)
        });
        if before == power {
            return;
        }
        let stopped = power == Some(Power::Stopped);
        let is_new = |host: &HostRecord| match power {
            Some(_) => host.stopped_at_ms.is_some() != stopped || host.gone,
            None => false,
        };
        match self.find(id).filter(is_new) {
            Some(_) => {
                let _ = self.update(id, |host| {
                    host.stopped_at_ms = stopped.then(|| host.stopped_at_ms.unwrap_or(now_ms));
                    host.gone = false;
                });
            }
            None => self.changed(),
        }
    }

    /// CLH-FR-PFCG.
    pub fn note_gone(&self, id: &str, now_ms: u64) {
        self.with_live(id, |live| (live.power, live.seen_at_ms) = (None, now_ms));
        if self.find(id).is_some_and(|host| !host.gone) {
            let _ = self.update(id, |host| host.gone = true);
        }
    }

    /// Whether some application works on the host now.
    pub fn is_worked_on(&self, id: &str) -> bool {
        self.with_live(id, |live| live.doing.is_some())
            || self.work_file(id).is_some_and(|path| Lock::is_held(&path))
    }

    /// Whether another application with this folder works on the host.
    pub fn is_worked_on_elsewhere(&self, id: &str) -> bool {
        self.with_live(id, |live| live.doing.is_none())
            && self.work_file(id).is_some_and(|path| Lock::is_held(&path))
    }

    /// CLH-FR-RXVQ: look for the VMs with no record soon.
    pub fn ask_scan(&self) {
        self.scan_due.store(true, Ordering::SeqCst);
    }

    /// The answer to a create call was lost, and the vendor does not list the VM.
    /// It can come to the list later, and then it must not cost with nobody knowing.
    pub fn scan_for_late(&self, now_ms: u64) {
        self.scan_until_ms.store(now_ms + LATE_MS, Ordering::SeqCst);
    }

    pub fn take_scan(&self, now_ms: u64) -> bool {
        self.scan_due.swap(false, Ordering::SeqCst)
            || now_ms < self.scan_until_ms.load(Ordering::SeqCst)
    }

    pub fn state(&self, host: &HostRecord) -> HostState {
        let (doing, power) = self.with_live(&host.id, |live| (live.doing, live.power));
        match (doing, power) {
            _ if host.end.is_some() => HostState::Deleting,
            (Some(doing), _) => doing,
            _ if !host.ready => match self.is_worked_on(&host.id) {
                true => HostState::Creating,
                false => HostState::Incomplete,
            },
            _ if host.gone => HostState::Gone,
            _ if host.resizing.is_some() && self.is_worked_on(&host.id) => HostState::Resizing,
            (None, Some(power)) => power.into(),
            (None, None) => HostState::Unknown,
        }
    }

    /// CLH-FR-QMTU: a window or a move has a project in `environment`.
    pub fn note_use(&self, environment: &str) {
        let is_new = |host: &HostRecord| {
            !host.used && host.ready && host.environment.as_deref() == Some(environment)
        };
        if let Some(host) = self.read().hosts.into_iter().find(is_new) {
            let _ = self.update(&host.id, |host| host.used = true);
        }
    }

    /// CLH-FR-QMTU: the VMs that can cost and that the author possibly forgot.
    pub fn unused(&self, now_ms: u64) -> Vec<HostRecord> {
        let is_unused = |host: &HostRecord| match self.state(host) {
            // Before the create call, there is no VM.
            HostState::Incomplete => host.asked,
            HostState::Running | HostState::Unknown => {
                !host.used && now_ms >= host.created_at_ms + UNUSED_MS
            }
            _ => false,
        };
        self.read().hosts.into_iter().filter(is_unused).collect()
    }

    pub fn view(&self, host: HostRecord) -> CloudHost {
        let state = self.state(&host);
        let (phase, detail) = self.with_live(&host.id, |live| (live.phase, live.detail.clone()));
        CloudHost {
            state,
            phase,
            detail,
            failure: host.end.and_then(|end| end.failure),
            id: host.id,
            name: host.name,
            provider_id: host.provider_id,
            environment: host.environment,
            offer: host.offer,
            idle_stop: host.idle_stop,
            stopped_at: host.stopped_at_ms,
            unrecorded: false,
        }
    }

    /// Each host, and each VM with no record (CLH-FR-RXVQ).
    pub fn views(&self) -> Vec<CloudHost> {
        let known = self.read().hosts;
        let strays = lock(&self.strays).clone();
        let strays = strays.into_iter().filter(|stray| !known.iter().any(|h| h.id == stray.id()));
        let strays: Vec<CloudHost> = strays.map(CloudHost::from).collect();
        known.into_iter().map(|host| self.view(host)).chain(strays).collect()
    }
}
