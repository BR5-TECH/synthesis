//! Where a run lives on disk, and how it is read back (GSU-FR-RJRF).

use super::*;
use crate::project_scope::ProjectStores;

/// GSU-FR-RJRF: a project's run order, under the store root.
const QUEUES_DIR: &str = "q";
/// GSU-FR-RJRF: every run's own directory, under the store root.
const RUNS_DIR: &str = "g";
const RUN_FILE: &str = "run.toml";
/// GRD storage: the run's two persisted log streams.
const LOGS_DIR: &str = "logs";
/// GRL-FR-YKRI: the name stem of a review turn's throwaway checkout.
pub(crate) const REVIEW_DIR: &str = "rv";
/// GRD-FR-KZPT: a merge run's own worktree.
const MERGE_DIR: &str = "mw";
/// OCR-FR-QUSP: a rework run's own worktree.
const REWORK_DIR: &str = "cw";
/// GRD-FR-TYVT: the name stem of a PR summary turn's disposable checkout.
pub(crate) const PR_SUMMARY_DIR: &str = "ps";
/// GRD-FR-PFSB: the name stem of the disposable checkout of a drift run.
pub(crate) const DRIFT_DIR: &str = "dr";
/// GRL-FR-BIQX: the number of hexadecimal digits in a checkout nonce.
const CHECKOUT_NONCE_LEN: usize = 8;

/// The persisted index of a project's run order.
///
/// It carries a summary of each run beside its id, so a reader that needs the
/// order, a task's lock, or a stream's queue depth opens one file rather than
/// every run record (WKS-FR-YBST).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueIndex {
    #[serde(default)]
    pub project_key: String,
    #[serde(default)]
    pub runs: Vec<QueueIndexEntry>,
}

/// One run, as the order's index summarises it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueIndexEntry {
    pub run_id: String,
    /// The stream the run names, or empty (GRD-FR-PZAK).
    pub stream_id: String,
    #[serde(rename = "draftId")]
    pub task_id: String,
    pub state: GraduationRunState,
    /// GRD-FR-OYPY: the pinned worktree of a direct run, or empty.
    #[serde(default)]
    pub worktree_path: String,
    /// GRD-FR-OYPY: a direct run that was dispatched and has not ended.
    #[serde(default)]
    pub dispatched_direct: bool,
    /// GRD-FR-MRNQ: a merge run, so a stream listing finds a stream's merge run
    /// from the index alone (WKS-FR-YBST).
    #[serde(default)]
    pub merge: bool,
    /// GRD-FR-JOFE: where the author filed the run, so a listing leaves an
    /// archived merge run out of a stream's row without opening the record.
    #[serde(default)]
    pub archived: bool,
    /// GRD-FR-BNTC: the run was dispatched before, so a `queued` run still holds
    /// its queue and its project slot.
    #[serde(default)]
    pub dispatched: bool,
    /// GRD-FR-KAKU: a PR summary run.
    #[serde(default)]
    pub pr_summary: bool,
    /// GRD-FR-HMDW: the head branch of a PR summary run, which names its queue.
    /// Empty on every other run.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub pr_head: String,
    /// GRD-FR-VVZH: a drift run.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub drift: bool,
    /// AWK-FR-FTYA, AWK-FR-YBNV, GRD-FR-DWAQ: the run holds no slot in a state
    /// that holds one.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub slot_free: bool,
    /// GRD-FR-DPQX: the work of the run is done (`GraduationRun::work_is_done`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub work_done: bool,
}

impl QueueIndexEntry {
    /// GRD-FR-ZVNO: the key of the queue this run belongs to.
    pub fn queue_key(&self) -> String {
        if self.drift {
            DRIFT_QUEUE_KEY.to_string()
        } else if self.pr_summary {
            pr_queue_key(&self.pr_head)
        } else if self.stream_id.is_empty() && !self.worktree_path.is_empty() {
            worktree_queue_key(&self.worktree_path)
        } else {
            self.stream_id.clone()
        }
    }

    /// See `GraduationRun::is_taskless`.
    pub fn is_taskless(&self) -> bool {
        self.pr_summary || self.drift
    }

    /// See `GraduationRun::failure_frees`.
    fn failure_frees(&self) -> bool {
        self.is_taskless() || self.merge
    }

    /// GRD-FR-BNTC: whether this run holds its queue (see
    /// `GraduationRun::holds_queue`).
    pub fn holds_queue(&self) -> bool {
        // GRD-FR-DWAQ: a drift run at rest holds nothing.
        (!self.drift || self.state.is_agent_work())
            && holds_queue_in(self.state, self.dispatched, self.failure_frees())
    }

    /// GRD-FR-KKKN: whether this run holds a project slot.
    pub fn holds_slot(&self) -> bool {
        // GRD-FR-DWAQ: an entry of an earlier build has no mark for a drift run at rest.
        (!self.drift || self.state.is_agent_work())
            && !self.slot_free
            && holds_slot_in(self.state, self.dispatched, self.failure_frees())
    }

    /// GRD-FR-DPQX: whether the work of the run is done. A record of an older
    /// build holds no flag, and its state answers.
    pub fn work_is_done(&self) -> bool {
        self.work_done || self.state.work_is_done()
    }
}

/// GSU-FR-RJRF: the one root this module writes under.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoreBase {
    /// `short_data_dir()` in the application.
    pub root: PathBuf,
}

impl StoreBase {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    /// A project's run order.
    pub fn queue_path(&self, project_key: &str) -> PathBuf {
        self.root.join(QUEUES_DIR).join(format!("{}.toml", sanitize_key(project_key)))
    }

    /// One run's own directory.
    pub fn home(&self, run_id: &str) -> PathBuf {
        self.root.join(RUNS_DIR).join(run_id)
    }

    /// One run's whole record.
    pub fn record(&self, run_id: &str) -> PathBuf {
        self.home(run_id).join(RUN_FILE)
    }

    /// GRD-FR-OSCG: the run's two persisted log streams.
    pub fn logs(&self, run_id: &str) -> PathBuf {
        self.home(run_id).join(LOGS_DIR)
    }

    /// GRL-FR-YKRI / GRL-FR-BIQX: the throwaway checkout one review turn
    /// stands in, named by that turn's own nonce.
    ///
    /// A checkout of the stream's revision that is removed when the turn ends,
    /// so the reviewer runs the project's own build and test commands without
    /// reaching the stream at all.
    pub fn review_checkout(&self, run_id: &str, nonce: &str) -> PathBuf {
        self.home(run_id).join(format!("{REVIEW_DIR}-{nonce}"))
    }

    /// GRD-FR-KZPT: the worktree a merge run reconciles its merge in.
    ///
    /// Seeded from the run's merge snapshot and owned by the run, so a work turn
    /// stands in it and neither live branch nor live worktree is written until
    /// the merge is applied.
    pub fn merge_worktree(&self, run_id: &str) -> PathBuf {
        self.home(run_id).join(MERGE_DIR)
    }

    /// OCR-FR-QUSP: the worktree a rework run revises its change in. Seeded
    /// from the stream branch head and the change folder of the stream's
    /// working copy, and owned by the run.
    pub fn rework_worktree(&self, run_id: &str) -> PathBuf {
        self.home(run_id).join(REWORK_DIR)
    }

    /// GRD-FR-TYVT / GRD-FR-XKGC: the disposable checkout one PR summary turn
    /// stands in, named by that turn's own nonce and detached at the run's
    /// pinned head tip.
    pub fn pr_summary_checkout(&self, run_id: &str, nonce: &str) -> PathBuf {
        self.home(run_id).join(format!("{PR_SUMMARY_DIR}-{nonce}"))
    }

    /// GRL-FR-PQLM: every directory under the run home that has the name of a
    /// checkout with the stem `stem`, the name without a nonce included.
    ///
    /// Only directories count, read through the guarded instance, so a link or
    /// a file of that name is never taken for a checkout. A run home that does
    /// not stand holds none.
    pub fn checkouts_under(&self, fs: &fsa::FsAccess, run_id: &str, stem: &str) -> Vec<PathBuf> {
        let home = self.home(run_id);
        let Ok(entries) = fs.list_dir(&home) else {
            return Vec::new();
        };
        entries
            .into_iter()
            .filter(|entry| {
                entry.kind == fsa::EntryKind::Dir && is_checkout_name(stem, &entry.name)
            })
            .map(|entry| home.join(entry.name))
            .collect()
    }
}

/// GRL-FR-BIQX: a new checkout nonce, 8 lowercase hexadecimal digits.
///
/// The digits come from a hasher with random keys, mixed with the clock, the
/// process, and a counter, so two draws in one process differ too.
pub fn new_checkout_nonce() -> String {
    use std::hash::{BuildHasher, Hasher};
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
    hasher.write_u128(nanos);
    hasher.write_u32(std::process::id());
    hasher.write_u64(COUNTER.fetch_add(1, Ordering::Relaxed));
    let digits = format!("{:016x}", hasher.finish());
    digits[..CHECKOUT_NONCE_LEN].to_string()
}

/// GRL-FR-PQLM: whether `name` is the name of a checkout with the stem `stem`:
/// the stem alone, or the stem, a dash, and a nonce of GRL-FR-BIQX.
pub fn is_checkout_name(stem: &str, name: &str) -> bool {
    let Some(rest) = name.strip_prefix(stem) else {
        return false;
    };
    if rest.is_empty() {
        return true;
    }
    rest.strip_prefix('-').is_some_and(|nonce| {
        nonce.len() == CHECKOUT_NONCE_LEN
            && nonce.chars().all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
    })
}

/// A project key reduced to one path-safe segment.
fn sanitize_key(key: &str) -> String {
    let mut out: String =
        key.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    while out.contains("--") {
        out = out.replace("--", "-");
    }
    out.trim_matches('-').to_string()
}

/// GRD-FR-VLFO: a run id, unique across projects, also for two runs made in
/// the same microsecond.
pub fn new_run_id() -> String {
    format!("g{:x}{:x}", crate::stamp::unique_nanos(), std::process::id())
}

/// GRD-FR-LGDV: read one run's record.
pub fn read_run_record(
    fs: &fsa::FsAccess,
    base: &StoreBase,
    run_id: &str,
) -> Result<GraduationRun, String> {
    fs.read_toml(base.record(run_id)).map_err(|e| e.to_string())
}

/// Write one run's record durably.
pub fn write_run_record(
    fs: &fsa::FsAccess,
    base: &StoreBase,
    run: &GraduationRun,
) -> Result<(), String> {
    let home = base.home(&run.id);
    if !fs.is_dir(&home) {
        fs.create_dir(&home).map_err(|e| e.to_string())?;
    }
    fs.write_toml_atomic(base.record(&run.id), run).map_err(|e| e.to_string())
}

/// GRD-FR-VLFO: the project's run order, for a reader that only shows it.
///
/// An order that cannot be read reads as empty here, and the failure is
/// recorded as a `WARN`. A caller that writes the order back uses
/// [`update_queue_index`], which refuses on such an order (GRD-FR-KYFJ).
pub fn read_queue_index(fs: &fsa::FsAccess, base: &StoreBase, project_key: &str) -> QueueIndex {
    try_read_queue_index(fs, base, project_key).unwrap_or_else(|error| {
        // No app handle reaches this reader, so the record goes into the
        // buffer without a publish. The Logs panel shows it with the next one.
        logging::log_warn(
            &logging::Unpublished,
            &BUFFER,
            &[Domain::Backend],
            "graduation read an unreadable run order as empty",
            log_fields! { "project_key" => project_key, "error" => error.to_string() },
        );
        QueueIndex { project_key: project_key.to_string(), runs: Vec::new() }
    })
}

/// GRD-FR-KYFJ: the one hold that every change of a run order takes, so two
/// read-modify-writes of one project's order never interleave.
static QUEUE_INDEX_HOLD: Mutex<()> = Mutex::new(());

/// GRD-FR-KYFJ: run `change` under [`QUEUE_INDEX_HOLD`], for a write of one
/// run record that does not change the order. Every write of a record takes
/// this hold, so a read and a write in `change` see no other write between.
pub fn with_record_hold<T>(change: impl FnOnce() -> T) -> T {
    let _hold = match QUEUE_INDEX_HOLD.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    change()
}

/// GRD-FR-KYFJ: change the project's run order under [`QUEUE_INDEX_HOLD`].
///
/// The order is read strictly: only an order that does not exist reads as
/// empty. An order that exists and cannot be read refuses the change. Then
/// `change` does not run, the file stays as it is, and an `ERROR` record names
/// the cause. When `change` returns an error, nothing is written either.
pub fn update_queue_index<R: tauri::Runtime, T>(
    app: &tauri::AppHandle<R>,
    fs: &fsa::FsAccess,
    base: &StoreBase,
    project_key: &str,
    change: impl FnOnce(&mut QueueIndex) -> Result<T, String>,
) -> Result<T, String> {
    let _hold = match QUEUE_INDEX_HOLD.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    let mut index = match try_read_queue_index(fs, base, project_key) {
        Ok(index) => index,
        Err(error) => {
            logging::log_error(
                app,
                &BUFFER,
                &[Domain::Backend],
                "graduation refused to change a run order it cannot read",
                log_fields! { "project_key" => project_key, "error" => error.to_string() },
            );
            return Err(format!("the run order cannot be read: {error}"));
        }
    };
    // The path of the write comes from the key, so a stored order that lost its
    // key is written back where it was read.
    index.project_key = project_key.to_string();
    let answer = change(&mut index)?;
    write_queue_index(fs, base, &index)?;
    Ok(answer)
}

/// WKS-FR-AUSI: the project's run order, or the reason it cannot be read. An
/// index that does not exist is an empty order. Any other failure is reported
/// rather than read as one, for a caller that acts on the absence of a run.
pub fn try_read_queue_index(
    fs: &fsa::FsAccess,
    base: &StoreBase,
    project_key: &str,
) -> fsa::FsResult<QueueIndex> {
    match fs.read_toml(base.queue_path(project_key)) {
        Err(fsa::FsError::NotFound { .. }) => {
            Ok(QueueIndex { project_key: project_key.to_string(), runs: Vec::new() })
        }
        read => read,
    }
}

/// Write the project's run order durably.
pub fn write_queue_index(
    fs: &fsa::FsAccess,
    base: &StoreBase,
    index: &QueueIndex,
) -> Result<(), String> {
    let path = base.queue_path(&index.project_key);
    if let Some(parent) = path.parent() {
        if !fs.is_dir(parent) {
            fs.create_dir(parent).map_err(|e| e.to_string())?;
        }
    }
    fs.write_toml_atomic(path, index).map_err(|e| e.to_string())
}

#[allow(dead_code)]
/// GRD-FR-GMTX: remove everything one run owns.
///
/// A run owns its record and its logs. It owns no branch and no working copy:
/// the stream outlives it.
pub fn remove_run_home(fs: &fsa::FsAccess, base: &StoreBase, run_id: &str) -> Result<(), String> {
    let dir = base.home(run_id);
    if fs.exists(&dir) {
        // FSA-FR-ZUCF: a run's home holds its review checkout, which the
        // review's own build and test commands write into.
        fs.delete_owned_tree(&dir).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// The guarded instance every read and write of this module goes through.
pub fn store_fs<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
) -> Result<Arc<fsa::FsAccess>, String> {
    fsa::ide_instance(app).ok_or_else(|| ERR_NO_PROJECT_OPEN.to_string())
}

/// The store root: `short_data_dir()`, or whatever root the managed state names.
pub fn store_base<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> Result<StoreBase, String> {
    if let Some(root) = app.try_project_store::<GraduationState>().and_then(|state| state.root()) {
        return Ok(StoreBase::new(root));
    }
    fsa::short_data_dir().map(StoreBase::new).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests;
