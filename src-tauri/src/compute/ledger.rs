//! The durable record of each machine the application holds and of each turn
//! session that is not read (CPV-FR-RECD, REX-FR-REAT). It holds no secret.

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use serde::{Deserialize, Serialize};

use super::folders::HostFolder;
use super::{ComputeError, ERR_STORE};
use crate::fs::RootFs;

pub const LEDGER_FILE: &str = "compute-machines.json";
/// The id of this installation, apart from the ledger, so that a damaged
/// ledger does not make strangers of the VMs of this installation.
const OWNER_FILE: &str = "compute-installation";
/// The copy of a ledger that could not be understood.
const DAMAGED_FILE: &str = "compute-machines.damaged.json";

/// CPV-FR-FRJR: why a VM ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EndReason {
    /// CPV-FR-PUVF.
    RunEnded,
    Idle,
    /// CPV-FR-HZUP.
    Quit,
    Lifetime,
    Stream,
    Author,
    /// It is half made, stopped, or too old, so no turn can use it.
    Unusable,
}

impl EndReason {
    /// Whether a turn that takes the VM first keeps it.
    pub fn yields_to_a_turn(self) -> bool {
        matches!(self, Self::RunEnded | Self::Idle | Self::Quit)
    }
}

/// CPV-FR-FRJR: the end of a VM that the vendor did not confirm yet.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EndRequest {
    pub reason: EndReason,
    /// The deletes that failed.
    #[serde(default)]
    pub tries: u32,
    /// The code of the last failure.
    #[serde(default)]
    pub failure: Option<String>,
}

/// One provisioned VM.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MachineRecord {
    /// The unique machine name, which is the machine id of the application.
    pub id: String,
    pub provider_id: String,
    pub vendor_id: Option<String>,
    /// MSZ-FR-TUEF: the VM keeps it. Empty in a record of an earlier version.
    pub server_type: String,
    pub project_key: String,
    pub stream_key: String,
    /// The name of the stream at provisioning, for the machine list.
    pub stream_name: String,
    pub address: Option<String>,
    pub host_fingerprint: Option<String>,
    /// The machine passed its first connection.
    pub ready: bool,
    pub hourly: f64,
    pub currency: String,
    pub idle_minutes: u32,
    pub lifetime_minutes: u32,
    pub created_at_ms: u64,
    pub last_used_ms: u64,
    /// CPV-FR-FRJR.
    pub end: Option<EndRequest>,
    /// CPV-FR-WTWS: the end of the rescue time.
    pub rescue_until_ms: Option<u64>,
}

impl MachineRecord {
    /// CPV-FR-DEST: the instant the VM ends where no turn starts again.
    pub fn expires_at_ms(&self) -> u64 {
        let idle = self.last_used_ms + u64::from(self.idle_minutes) * 60_000;
        idle.min(self.lifetime_end_ms())
    }

    /// The end of the maximum lifetime, with no rescue time.
    pub fn planned_end_ms(&self) -> u64 {
        self.created_at_ms + u64::from(self.lifetime_minutes) * 60_000
    }

    /// The instant at which the VM ends in each case.
    pub fn lifetime_end_ms(&self) -> u64 {
        self.planned_end_ms().max(self.rescue_until_ms.unwrap_or_default())
    }
}

/// One turn that runs or ran on a machine and whose result is not read.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SessionRecord {
    pub project_key: String,
    pub run_id: String,
    /// `work`, `review`, and so on.
    pub part: String,
    pub provider_id: String,
    pub machine_id: String,
    pub stream_key: String,
    /// The `tmux` session name.
    pub session: String,
    /// The turn folder on the machine.
    pub dir: String,
    /// The snapshot commit of the exchange, where the turn has one.
    pub base_commit: String,
    pub branch: String,
    pub repository_url: String,
    /// The session id the executor gave the vendor for this turn.
    pub vendor_session_id: String,
    /// The bytes of each stream the run already holds (REX-FR-LIVE).
    pub stdout_offset: u64,
    pub stderr_offset: u64,
    pub tunnel_port: Option<u16>,
    /// The session was started, so a later turn attaches to it.
    pub started: bool,
    /// The change set of this session is in the execution directory, so a
    /// later turn does not apply it again.
    pub applied: bool,
    /// REX-FR-KILL: the session must end, and the machine did not answer yet.
    pub kill_pending: bool,
    /// REX-FR-PVYF: the session was stopped, or ended without a result, and
    /// its edits are not on this computer.
    pub collect_pending: bool,
    /// The turn of the session changes files of the execution directory.
    pub work: bool,
    /// REX-FR-UREN: the machine is gone with the edits, and the next turn of
    /// the run says so.
    pub lost: bool,
    /// REX-FR-PVYF: the turns that did not start because the edits of the
    /// session did not come back.
    pub failed_returns: u32,
    /// REX-FR-SIDE: the files of the run folders that went to the machine.
    pub side_files: Vec<String>,
}

impl SessionRecord {
    /// CPV-FR-IDLE: whether the machine holds a result or edits that the
    /// application did not bring back.
    pub fn holds_machine(&self) -> bool {
        !self.lost && (self.collect_pending || (self.started && !self.kill_pending))
    }

    /// Whether the machine can hold edits of the session that are not here.
    pub fn holds_edits(&self) -> bool {
        self.work && !self.applied && (self.lost || self.holds_machine())
    }

    fn same_turn(&self, other: &SessionRecord) -> bool {
        self.project_key == other.project_key
            && self.run_id == other.run_id
            && self.part == other.part
    }
}

/// EXP-FR-BACK: the run that stopped because its executor could not serve.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct StoppedRun {
    pub run_id: String,
    /// The code of the failure.
    pub code: String,
    /// The stops of the run on this executor in a row.
    pub tries: u32,
}

/// EXP-FR-KEEP: the executor of one queue.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Placement {
    pub project_key: String,
    pub queue_key: String,
    /// `None` is the machine that holds the project.
    pub provider_id: Option<String>,
    pub stopped: Option<StoppedRun>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LedgerData {
    pub machines: Vec<MachineRecord>,
    pub sessions: Vec<SessionRecord>,
    /// REX-FR-LKAA: the stream folders on the hosts of the author.
    pub folders: Vec<HostFolder>,
    pub placements: Vec<Placement>,
}

pub struct Ledger {
    /// CPV-FR-LABL: the id of this installation.
    pub owner: String,
    /// CPV-FR-DSNX: whether a VM can be recorded here.
    pub durable: bool,
    store: Option<(RootFs, PathBuf)>,
    data: Mutex<LedgerData>,
}

impl Ledger {
    pub fn in_memory() -> Self {
        Self {
            owner: "in-memory".to_string(),
            durable: true,
            store: None,
            data: Mutex::new(LedgerData::default()),
        }
    }

    /// The stand-in for a ledger that cannot be opened. It takes no VM.
    pub fn not_durable() -> Self {
        Self { durable: false, ..Self::in_memory() }
    }

    /// The ledger in the folder `dir`. A file that exists and does not read is an
    /// error, so nothing overwrites it. A file that makes no sense is kept
    /// under another name, and the orphan scan shows what the vendor holds.
    pub fn open(dir: &std::path::Path) -> Result<Self, ComputeError> {
        let access = crate::fs::FsAccess::builder().allow_root(dir).build().map_err(store_error)?;
        let fs = RootFs::new(dir.to_path_buf(), std::sync::Arc::new(access));
        let owner_path = dir.join(OWNER_FILE);
        let owner = match fs.read_text(&owner_path) {
            Ok(text) if !text.trim().is_empty() => text.trim().to_string(),
            _ => {
                let owner = super::manager::label_value(&crate::notes::new_note_id());
                fs.write_text_atomic(&owner_path, &owner).map_err(store_error)?;
                owner
            }
        };
        let path = dir.join(LEDGER_FILE);
        let data = match fs.read_text(&path) {
            Ok(text) => serde_json::from_str(&text).unwrap_or_else(|error| {
                crate::logging::log_error(
                    &crate::logging::Unpublished,
                    &crate::logging::BUFFER,
                    &[crate::logging::Domain::Backend],
                    "compute ledger could not be read",
                    // The message of the error can quote a value of the file.
                    crate::log_fields! { "line" => error.line(), "column" => error.column() },
                );
                let _ = fs.write_text_atomic(dir.join(DAMAGED_FILE), &text);
                LedgerData::default()
            }),
            Err(error) if fs.exists(&path) => return Err(store_error(error)),
            Err(_) => LedgerData::default(),
        };
        Ok(Self { owner, durable: true, store: Some((fs, path)), data: Mutex::new(data) })
    }

    fn lock(&self) -> MutexGuard<'_, LedgerData> {
        self.data.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn read(&self) -> LedgerData {
        self.lock().clone()
    }

    /// Change the ledger and write it before the change takes effect for
    /// another reader.
    pub fn change<T>(&self, apply: impl FnOnce(&mut LedgerData) -> T) -> Result<T, ComputeError> {
        let mut data = self.lock();
        let mut next = data.clone();
        let answer = apply(&mut next);
        if let Some((fs, path)) = &self.store {
            let text = serde_json::to_string_pretty(&next).map_err(store_error)?;
            fs.write_text_atomic(path, &text).map_err(store_error)?;
        }
        *data = next;
        Ok(answer)
    }

    /// Change the record of a VM, where the ledger still holds one.
    pub fn update_machine(
        &self,
        id: &str,
        apply: impl FnOnce(&mut MachineRecord),
    ) -> Result<(), ComputeError> {
        self.change(|data| data.machines.iter_mut().find(|m| m.id == id).map(apply)).map(|_| ())
    }

    pub fn machine(&self, id: &str) -> Option<MachineRecord> {
        self.lock().machines.iter().find(|m| m.id == id).cloned()
    }

    /// EXP-FR-KEEP.
    pub fn placement(&self, project_key: &str, queue_key: &str) -> Option<Placement> {
        let data = self.lock();
        let of_queue = |p: &&Placement| p.project_key == project_key && p.queue_key == queue_key;
        data.placements.iter().find(of_queue).cloned()
    }

    /// Give the queue its executor. A placement that stands is not written
    /// again.
    pub fn place(&self, placement: Placement) -> Result<(), ComputeError> {
        let (project_key, queue_key) = (&placement.project_key, &placement.queue_key);
        if self.placement(project_key, queue_key).as_ref() == Some(&placement) {
            return Ok(());
        }
        self.change(|data| {
            data.placements.retain(|p| {
                p.project_key != placement.project_key || p.queue_key != placement.queue_key
            });
            data.placements.push(placement);
        })
    }

    /// The session of a turn that is not given up.
    pub fn session(&self, project_key: &str, run_id: &str, part: &str) -> Option<SessionRecord> {
        self.lock()
            .sessions
            .iter()
            .find(|s| {
                s.project_key == project_key
                    && s.run_id == run_id
                    && s.part == part
                    && !s.kill_pending
            })
            .cloned()
    }

    pub fn sessions_of_run(&self, project_key: &str, run_id: &str) -> Vec<SessionRecord> {
        self.lock()
            .sessions
            .iter()
            .filter(|s| s.project_key == project_key && s.run_id == run_id)
            .cloned()
            .collect()
    }

    pub fn put_session(&self, record: SessionRecord) -> Result<(), ComputeError> {
        self.put_session_of(record, false)
    }

    /// Write a session record. Where `needs_machine` is set and the ledger
    /// holds no machine of the record, the VM was destroyed and nothing is
    /// written.
    pub fn put_session_of(
        &self,
        record: SessionRecord,
        needs_machine: bool,
    ) -> Result<(), ComputeError> {
        self.change(|data| {
            if needs_machine && !data.machines.iter().any(|m| m.id == record.machine_id) {
                return;
            }
            // A session that must still end keeps its record, so that it does.
            data.sessions.retain(|s| {
                (s.kill_pending || !s.same_turn(&record)) && s.session != record.session
            });
            data.sessions.push(record);
        })
    }

    /// Change the record of a session, where the ledger still holds one.
    pub fn update_session(&self, record: &SessionRecord) -> Result<(), ComputeError> {
        self.change(|data| {
            if let Some(held) = data.sessions.iter_mut().find(|s| s.session == record.session) {
                // Only the destroy of a VM knows that its edits are lost.
                let lost = held.lost;
                *held = record.clone();
                held.lost |= lost;
            }
        })
    }

    pub fn remove_session(&self, session: &str) -> Result<(), ComputeError> {
        self.change(|data| data.sessions.retain(|s| s.session != session))
    }
}

fn store_error(error: impl std::fmt::Display) -> ComputeError {
    ComputeError::new(ERR_STORE, format!("The machine record could not be saved: {error}"))
}
