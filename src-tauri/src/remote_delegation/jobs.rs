//! The live remote tasks of one project: their records, the author's decisions,
//! the waits of a turn, and the threads that follow each task
//! (`RDG-remote-delegation.md`). Every change is written to the record under one
//! lock, so no reader sees an older state after a newer one.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};

use super::files::Outbound;
use crate::delegation::record::{self, DelegatedTask, DelegatedTaskState, Delegation};
use crate::delegation::remote::{MessageApproval, RemoteCause, RemoteMessage};
use crate::fs::RootFs;
use crate::notes::now_rfc3339;
use crate::remote_agents::operations::NoToken;

pub const ERR_DELEGATION_NOT_FOUND: &str = "delegation_not_found";
pub const ERR_TASK_NOT_FOUND: &str = "task_not_found";
pub const ERR_NO_APPROVAL_WAITS: &str = "no_approval_waits";

/// The times of a remote task. A test gives shorter ones.
#[derive(Clone, Copy, Debug)]
pub struct Timing {
    /// RDG-FR-KRDW: the longest `short` wait.
    pub short_wait: Duration,
    /// The first and the longest wait between two reads of a task.
    pub first_poll: Duration,
    pub max_poll: Duration,
    /// RDG-FR-SLGP.
    pub expiry: Duration,
    /// How fast a waiting thread sees a cancel.
    pub tick: Duration,
    /// RDG-FR-KRDW: how long a `background` call waits, after the send, for the
    /// id of each remote task.
    pub id_wait: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            short_wait: Duration::from_secs(30),
            first_poll: Duration::from_secs(1),
            max_poll: Duration::from_secs(30),
            expiry: Duration::from_secs(7 * 24 * 60 * 60),
            tick: Duration::from_millis(100),
            id_wait: Duration::from_secs(5),
        }
    }
}

/// What the jobs need of the application. A test gives its own.
pub trait Host: Send + Sync {
    /// RDG-FR-LNPJ: whether a message can be sent to this agent now.
    fn may_send(
        &self,
        address_id: &str,
        agent_key: &str,
        interface_url: &str,
    ) -> Result<(), NoToken>;
    /// The token for a request to `url`, or why there is none.
    fn token(&self, address_id: &str, url: &str) -> Result<Option<String>, NoToken>;
    /// A record changed. A surface gets `Delegation::public` of it.
    fn changed(&self, record: &Delegation);
    /// RDG-FR-AKXF: a message waits for the author.
    fn approval_waits(&self, record: &Delegation, task_id: &str);
    /// RDG-FR-GTAH: a background job settled.
    fn background_settled(&self, record: &Delegation, task_id: &str);
    /// A task failed, or a record could not be written.
    fn failed(&self, delegation_id: &str, task_id: &str, cause: RemoteCause);
    /// RDG-FR-ODDD: some returned files of a task are not kept.
    fn files_not_kept(&self, delegation_id: &str, task_id: &str, count: u32);
}

/// One task of one record.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct TaskRef {
    pub delegation_id: String,
    pub task_id: String,
}

impl TaskRef {
    pub fn new(delegation_id: &str, task_id: &str) -> Self {
        Self { delegation_id: delegation_id.into(), task_id: task_id.into() }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WaitMode {
    Wait,
    Short,
    Background,
}

/// Why a worker stops.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Stop {
    /// The project closed, or the task ended by itself.
    Closed,
    /// The task was cancelled, so the remote agent is told.
    Cancel,
    /// RDG-FR-SLGP.
    Expired,
}

/// A task that can change no more without the author or the agent.
pub fn is_settled(state: DelegatedTaskState) -> bool {
    state.is_terminal() || state == DelegatedTaskState::InputRequired
}

#[derive(Default)]
struct Control {
    /// The bytes of the message that is not sent yet (RDG-FR-EKQR).
    files: Vec<Outbound>,
    worker: bool,
}

#[derive(Default)]
struct Inner {
    store: Option<RootFs>,
    host: Option<Arc<dyn Host>>,
    records: BTreeMap<String, Delegation>,
    controls: BTreeMap<TaskRef, Control>,
    /// The settled background jobs that the input of each turn holds.
    shown: BTreeMap<String, Vec<TaskRef>>,
    /// A worker of an earlier opening of the project writes nothing.
    generation: u64,
}

pub(super) struct Shared {
    inner: Mutex<Inner>,
    changed: Condvar,
    pub(super) timing: Timing,
}

/// The jobs of the open projects, for the removal of a discussion.
static LIVE: Mutex<Vec<Weak<Shared>>> = Mutex::new(Vec::new());

/// RDG-FR-JEYM: a discussion of the store at `store` goes away.
pub fn discussion_removed(store: &Path, discussion_id: &str) {
    let live: Vec<Arc<Shared>> =
        LIVE.lock().unwrap_or_else(|e| e.into_inner()).iter().filter_map(Weak::upgrade).collect();
    for shared in live {
        shared.remove_discussion(store, discussion_id);
    }
}

pub struct RemoteJobs {
    shared: Arc<Shared>,
}

impl Default for RemoteJobs {
    fn default() -> Self {
        Self::new(Timing::default())
    }
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn task<'a>(inner: &'a Inner, at: &TaskRef) -> Option<(&'a Delegation, &'a DelegatedTask)> {
        let record = inner.records.get(&at.delegation_id)?;
        Some((record, record.task(&at.task_id)?))
    }

    fn check_locked(inner: &Inner, generation: u64, at: &TaskRef) -> Result<(), Stop> {
        if inner.generation != generation {
            return Err(Stop::Closed);
        }
        match Self::task(inner, at).map(|(_, task)| task.state) {
            None | Some(DelegatedTaskState::Cancelled | DelegatedTaskState::Refused) => {
                Err(Stop::Cancel)
            }
            Some(state) if state.is_terminal() => Err(Stop::Closed),
            Some(_) => Ok(()),
        }
    }

    pub(super) fn check(&self, generation: u64, at: &TaskRef) -> Result<(), Stop> {
        Self::check_locked(&self.lock(), generation, at)
    }

    /// The task and the discussion of it.
    pub(super) fn snapshot(
        &self,
        generation: u64,
        at: &TaskRef,
    ) -> Result<(DelegatedTask, String), Stop> {
        let inner = self.lock();
        Self::check_locked(&inner, generation, at)?;
        let (record, task) = Self::task(&inner, at).ok_or(Stop::Cancel)?;
        Ok((task.clone(), record.discussion_id.clone()))
    }

    pub(super) fn host(&self) -> Option<Arc<dyn Host>> {
        self.lock().host.clone()
    }

    pub(super) fn store(&self) -> Option<RootFs> {
        self.lock().store.clone()
    }

    pub(super) fn take_files(&self, at: &TaskRef) -> Vec<Outbound> {
        self.lock().controls.get_mut(at).map(|c| std::mem::take(&mut c.files)).unwrap_or_default()
    }

    /// Write the record, and tell the host after the lock is free. `false`
    /// where the record could not be written.
    fn publish(
        &self,
        inner: MutexGuard<'_, Inner>,
        delegation_id: &str,
        settled: Option<&str>,
    ) -> bool {
        let Some(record) = inner.records.get(delegation_id) else { return true };
        let written = inner.store.as_ref().is_none_or(|store| {
            !matches!(record::save(store, record), Err(e) if e != record::ERR_DISCUSSION_REMOVED)
        });
        let background = settled.filter(|id| {
            record.task(id).is_some_and(|t| {
                is_settled(t.state)
                    && t.remote.as_ref().is_some_and(|r| r.background && !r.reported)
            })
        });
        let copy = record.clone();
        let host = inner.host.clone();
        self.changed.notify_all();
        drop(inner);
        if let Some(host) = host {
            host.changed(&copy);
            if let Some(task_id) = background {
                host.background_settled(&copy, task_id);
            }
        }
        written
    }

    /// Change one task of a worker. A task that has ended does not change.
    pub(super) fn update(
        &self,
        generation: u64,
        at: &TaskRef,
        change: impl FnOnce(&mut DelegatedTask),
    ) -> Result<bool, Stop> {
        let mut inner = self.lock();
        Self::check_locked(&inner, generation, at)?;
        let task = inner
            .records
            .get_mut(&at.delegation_id)
            .and_then(|r| r.tasks.iter_mut().find(|t| t.id == at.task_id))
            .ok_or(Stop::Cancel)?;
        let was = task.state;
        change(task);
        if task.state.is_terminal() && task.ended_at.is_none() {
            task.ended_at = Some(now_rfc3339());
        }
        let settled = (was != task.state && is_settled(task.state)).then_some(at.task_id.as_str());
        Ok(self.publish(inner, &at.delegation_id, settled))
    }

    fn worker_done(&self, at: &TaskRef) {
        if let Some(control) = self.lock().controls.get_mut(at) {
            control.worker = false;
        }
    }

    fn remove_discussion(self: &Arc<Self>, store: &Path, discussion_id: &str) {
        let mut inner = self.lock();
        if inner.store.as_ref().is_none_or(|s| s.path() != store) {
            return;
        }
        let ids: Vec<String> = inner
            .records
            .values()
            .filter(|r| r.discussion_id == discussion_id)
            .map(|r| r.id.clone())
            .collect();
        let mut cancels = Vec::new();
        for id in ids {
            let Some(record) = inner.records.remove(&id) else { continue };
            for task in record.tasks.iter().filter(|t| !t.state.is_terminal()) {
                let at = TaskRef::new(&id, &task.id);
                if inner.controls.get(&at).is_none_or(|c| !c.worker) {
                    cancels.push(task.clone());
                }
            }
        }
        let host = inner.host.clone();
        self.changed.notify_all();
        drop(inner);
        if let Some(host) = host {
            for task in cancels {
                super::worker::cancel_remote(&host, task);
            }
        }
    }
}

impl RemoteJobs {
    pub fn new(timing: Timing) -> Self {
        let shared = Arc::new(Shared { inner: Mutex::default(), changed: Condvar::new(), timing });
        let mut live = LIVE.lock().unwrap_or_else(|e| e.into_inner());
        live.retain(|weak| weak.strong_count() > 0);
        live.push(Arc::downgrade(&shared));
        drop(live);
        Self { shared }
    }

    fn spawn_worker(&self, inner: &mut Inner, at: TaskRef) {
        inner.controls.entry(at.clone()).or_default().worker = true;
        let shared = self.shared.clone();
        let generation = inner.generation;
        crate::project_scope::context::thread_spawn(move || {
            super::worker::run(&shared, generation, &at);
            shared.worker_done(&at);
        });
    }

    fn attach(inner: &mut Inner, store: RootFs, host: Arc<dyn Host>) {
        inner.store = Some(store);
        inner.host = Some(host);
    }

    /// RDG-FR-IYBD: store a new record, then start its tasks. `files` holds the
    /// bytes of each task, in task order.
    pub fn start(
        &self,
        store: RootFs,
        host: Arc<dyn Host>,
        record: Delegation,
        files: Vec<Vec<Outbound>>,
    ) -> Result<(), String> {
        record::save(&store, &record)?;
        let copy = record.clone();
        let mut inner = self.shared.lock();
        Self::attach(&mut inner, store, host.clone());
        let id = record.id.clone();
        let tasks: Vec<String> = record.tasks.iter().map(|t| t.id.clone()).collect();
        inner.records.insert(id.clone(), record);
        for (task_id, files) in tasks.iter().zip(files) {
            let at = TaskRef::new(&id, task_id);
            inner.controls.entry(at.clone()).or_default().files = files;
            self.spawn_worker(&mut inner, at);
        }
        drop(inner);
        host.changed(&copy);
        for task in copy.tasks.iter().filter(|t| t.state == DelegatedTaskState::AwaitingApproval) {
            host.approval_waits(&copy, &task.id);
        }
        Ok(())
    }

    /// RDG-FR-CWLT: send one more message to a task that waits for input.
    pub fn answer(
        &self,
        at: &TaskRef,
        message: RemoteMessage,
        files: Vec<Outbound>,
    ) -> Result<(), String> {
        let mut inner = self.shared.lock();
        let task = inner
            .records
            .get_mut(&at.delegation_id)
            .and_then(|r| r.tasks.iter_mut().find(|t| t.id == at.task_id))
            .filter(|t| t.state == DelegatedTaskState::InputRequired)
            .ok_or_else(|| ERR_TASK_NOT_FOUND.to_string())?;
        let waits = message.approval == MessageApproval::Waiting;
        task.state =
            if waits { DelegatedTaskState::AwaitingApproval } else { DelegatedTaskState::Working };
        if let Some(remote) = task.remote.as_mut() {
            remote.background = false;
            remote.reported = false;
            // The task can settle again, and that gets a report of its own.
            if let Some(protocol) = remote.protocol.as_mut() {
                protocol.report_comment_id = None;
            }
            remote.messages.push(message);
        }
        inner.controls.entry(at.clone()).or_default().files = files;
        self.spawn_worker(&mut inner, at.clone());
        let copy = inner.records.get(&at.delegation_id).cloned();
        let host = inner.host.clone();
        if !self.shared.publish(inner, &at.delegation_id, None) {
            return Err("store_failed".to_string());
        }
        if let (true, Some(host), Some(record)) = (waits, host, copy) {
            host.approval_waits(&record, &at.task_id);
        }
        Ok(())
    }

    /// RDG-FR-OWRF: the author approves or refuses the waiting message.
    pub fn decide(&self, at: &TaskRef, approve: bool) -> Result<Delegation, String> {
        let mut inner = self.shared.lock();
        let record = inner
            .records
            .get_mut(&at.delegation_id)
            .ok_or_else(|| ERR_DELEGATION_NOT_FOUND.to_string())?;
        let task = record
            .tasks
            .iter_mut()
            .find(|t| t.id == at.task_id)
            .ok_or_else(|| ERR_TASK_NOT_FOUND.to_string())?;
        let waiting = task.state == DelegatedTaskState::AwaitingApproval;
        let message = task
            .remote
            .as_mut()
            .and_then(|r| r.messages.last_mut())
            .filter(|m| waiting && m.approval == MessageApproval::Waiting)
            .ok_or_else(|| ERR_NO_APPROVAL_WAITS.to_string())?;
        if approve {
            message.approval = MessageApproval::Approved;
            task.state = DelegatedTaskState::Working;
        } else {
            message.approval = MessageApproval::Refused;
            task.state = DelegatedTaskState::Refused;
            task.ended_at = Some(now_rfc3339());
        }
        let copy = record.clone();
        let settled = (!approve).then_some(at.task_id.as_str());
        self.shared.publish(inner, &at.delegation_id, settled);
        Ok(copy)
    }

    /// RDG-FR-DIBN: cancel one task, or each task that is not ended. `None`
    /// where the record is not one of these jobs.
    pub fn cancel(
        &self,
        delegation_id: &str,
        task_id: Option<&str>,
    ) -> Option<Result<Delegation, String>> {
        let mut inner = self.shared.lock();
        let record = inner.records.get(delegation_id)?;
        if task_id.is_some_and(|id| record.task(id).is_none()) {
            return Some(Err(ERR_TASK_NOT_FOUND.to_string()));
        }
        let selected: Vec<String> = record
            .tasks
            .iter()
            .filter(|t| task_id.is_none_or(|id| t.id == id) && !t.state.is_terminal())
            .map(|t| t.id.clone())
            .collect();
        let mut remote = Vec::new();
        for id in &selected {
            let at = TaskRef::new(delegation_id, id);
            let running = inner.controls.get(&at).is_some_and(|c| c.worker);
            let Some(task) = inner
                .records
                .get_mut(delegation_id)
                .and_then(|r| r.tasks.iter_mut().find(|t| &t.id == id))
            else {
                continue;
            };
            if !running {
                remote.push(task.clone());
            }
            task.state = DelegatedTaskState::Cancelled;
            task.ended_at = Some(now_rfc3339());
            if let Some(part) = task.remote.as_mut() {
                // The author knows of a cancel, so no comment reports it.
                part.reported = true;
            }
        }
        let copy = inner.records.get(delegation_id)?.clone();
        let host = inner.host.clone();
        self.shared.publish(inner, delegation_id, None);
        if let Some(host) = host {
            for task in remote {
                super::worker::cancel_remote(&host, task);
            }
        }
        Some(Ok(copy))
    }

    /// RDG-FR-KRDW, RDG-FR-MZUL: wait for the tasks of one call, then mark each
    /// task that still runs as a background job. The time of an approval wait
    /// does not count (RDG-FR-DAXM).
    pub fn wait(
        &self,
        refs: &[TaskRef],
        mode: WaitMode,
        limit: Duration,
        cancelled: &dyn Fn() -> bool,
    ) -> Vec<(TaskRef, DelegatedTask)> {
        let timing = self.shared.timing;
        let bound = match mode {
            WaitMode::Short => timing.short_wait.min(limit),
            WaitMode::Wait | WaitMode::Background => limit,
        };
        let mut waited = Duration::ZERO;
        let mut last = Instant::now();
        // When the message of each task had left.
        let mut all_sent: Option<Instant> = None;
        loop {
            // RDG-FR-NEIQ.
            if cancelled() {
                for at in refs {
                    let open = self.task(at).is_some_and(|t| !is_settled(t.state));
                    if open {
                        self.cancel(&at.delegation_id, Some(&at.task_id));
                    }
                }
                break;
            }
            let inner = self.shared.lock();
            let tasks: Vec<&DelegatedTask> =
                refs.iter().filter_map(|at| Shared::task(&inner, at).map(|(_, t)| t)).collect();
            let now = Instant::now();
            let sent = |t: &DelegatedTask| {
                t.remote
                    .as_ref()
                    .and_then(|r| r.messages.last())
                    .is_some_and(|m| m.sent_at.is_some())
            };
            let identified = |t: &DelegatedTask| {
                let protocol = t.remote.as_ref().and_then(|r| r.protocol.as_ref());
                protocol.is_some_and(|p| p.remote_task_id.is_some())
            };
            let left = tasks.iter().all(|t| is_settled(t.state) || sent(t));
            all_sent = left.then(|| all_sent.unwrap_or(now));
            // RDG-FR-KRDW: `background` waits for the send, and a short time for
            // the remote ids.
            let done = tasks.iter().all(|t| is_settled(t.state))
                || (mode == WaitMode::Background
                    && all_sent.is_some_and(|since| {
                        now - since >= timing.id_wait
                            || tasks.iter().all(|t| is_settled(t.state) || identified(t))
                    }));
            let approving = tasks.iter().any(|t| t.state == DelegatedTaskState::AwaitingApproval);
            if !approving {
                waited += now - last;
            }
            last = now;
            if done || (!approving && waited >= bound) {
                break;
            }
            let step = if approving { timing.tick } else { timing.tick.min(bound - waited) };
            drop(self.shared.changed.wait_timeout(inner, step));
        }
        self.hand_over(refs)
    }

    fn hand_over(&self, refs: &[TaskRef]) -> Vec<(TaskRef, DelegatedTask)> {
        let mut out = Vec::new();
        for at in refs {
            let mut inner = self.shared.lock();
            let Some(task) = inner
                .records
                .get_mut(&at.delegation_id)
                .and_then(|r| r.tasks.iter_mut().find(|t| t.id == at.task_id))
            else {
                continue;
            };
            let settled = is_settled(task.state);
            if let Some(remote) = task.remote.as_mut() {
                // The answer of the call reports a settled task.
                remote.reported |= settled;
                remote.background |= !settled;
            }
            out.push((at.clone(), task.clone()));
            self.shared.publish(inner, &at.delegation_id, None);
        }
        out
    }

    pub fn get(&self, delegation_id: &str) -> Option<Delegation> {
        self.shared.lock().records.get(delegation_id).cloned()
    }

    fn task(&self, at: &TaskRef) -> Option<DelegatedTask> {
        Shared::task(&self.shared.lock(), at).map(|(_, task)| task.clone())
    }

    fn select(
        &self,
        discussion_id: &str,
        keep: impl Fn(&DelegatedTask) -> bool,
    ) -> Vec<(TaskRef, DelegatedTask)> {
        let inner = self.shared.lock();
        inner
            .records
            .values()
            .filter(|r| r.discussion_id == discussion_id)
            .flat_map(|r| r.tasks.iter().map(move |t| (TaskRef::new(&r.id, &t.id), t)))
            .filter(|(_, t)| keep(t))
            .map(|(at, t)| (at, t.clone()))
            .collect()
    }

    /// The tasks of a discussion that wait for input (RDG-FR-JXKC).
    pub fn input_required(&self, discussion_id: &str) -> Vec<(TaskRef, DelegatedTask)> {
        self.select(discussion_id, |t| t.state == DelegatedTaskState::InputRequired)
    }

    /// RDG-FR-VOSD: the settled background jobs that no turn answered.
    pub fn unreported(&self, discussion_id: &str) -> Vec<(TaskRef, DelegatedTask)> {
        self.select(discussion_id, |t| {
            is_settled(t.state) && t.remote.as_ref().is_some_and(|r| r.background && !r.reported)
        })
    }

    fn change_remote(
        &self,
        refs: &[TaskRef],
        change: impl Fn(&mut crate::delegation::remote::RemoteTask),
    ) {
        for at in refs {
            let mut inner = self.shared.lock();
            let remote = inner
                .records
                .get_mut(&at.delegation_id)
                .and_then(|r| r.tasks.iter_mut().find(|t| t.id == at.task_id))
                .and_then(|t| t.remote.as_mut());
            let Some(remote) = remote else { continue };
            change(remote);
            self.shared.publish(inner, &at.delegation_id, None);
        }
    }

    pub fn mark_reported(&self, refs: &[TaskRef]) {
        self.change_remote(refs, |remote| remote.reported = true);
    }

    /// RDG-FR-VOSD: the input of `turn_id` holds these settled jobs.
    pub fn shown_to(&self, turn_id: &str, refs: Vec<TaskRef>) {
        self.shared.lock().shown.insert(turn_id.to_string(), refs);
    }

    /// The turn ended. Where it answered, its jobs are reported.
    pub fn turn_ended(&self, turn_id: &str, answered: bool) {
        let refs = self.shared.lock().shown.remove(turn_id);
        if let (true, Some(refs)) = (answered, refs) {
            self.mark_reported(&refs);
        }
    }

    pub fn set_report_comment(&self, refs: &[TaskRef], comment_id: &str) {
        self.change_remote(refs, |remote| {
            if let Some(protocol) = remote.protocol.as_mut() {
                protocol.report_comment_id = Some(comment_id.to_string());
            }
        });
    }

    /// RDG-FR-XCOV, RDG-FR-QHMS: take up the remote tasks of the store after a
    /// project opens. A message that was sent is never sent again.
    pub fn resume(&self, store: RootFs, host: Arc<dyn Host>) {
        let records = record::load_all(&store);
        let mut inner = self.shared.lock();
        inner.generation += 1;
        inner.records.clear();
        inner.controls.clear();
        Self::attach(&mut inner, store.clone(), host.clone());
        let mut follow = Vec::new();
        let mut report = BTreeSet::new();
        let mut changed: BTreeSet<String> = BTreeSet::new();
        for mut record in records {
            let mut keep = false;
            for task in &mut record.tasks {
                let before = task.clone();
                let Some(follows) = recover(task) else { continue };
                if *task != before {
                    changed.insert(record.id.clone());
                }
                let unreported = task
                    .remote
                    .as_ref()
                    .is_some_and(|r| r.background && !r.reported && is_settled(task.state));
                if follows {
                    follow.push(TaskRef::new(&record.id, &task.id));
                }
                if unreported {
                    report.insert(TaskRef::new(&record.id, &task.id));
                }
                keep |= !task.state.is_terminal() || unreported;
            }
            if changed.contains(&record.id) {
                if let Err(error) = record::save(&store, &record) {
                    if error != record::ERR_DISCUSSION_REMOVED {
                        for task in &record.tasks {
                            host.failed(&record.id, &task.id, RemoteCause::StoreFailed);
                        }
                    }
                }
            }
            if keep {
                inner.records.insert(record.id.clone(), record);
            }
        }
        for at in follow {
            self.spawn_worker(&mut inner, at);
        }
        let reports: Vec<(Delegation, String)> = report
            .iter()
            .filter_map(|at| {
                let record = inner.records.get(&at.delegation_id)?;
                Some((record.clone(), at.task_id.clone()))
            })
            .collect();
        drop(inner);
        for (record, task_id) in reports {
            host.background_settled(&record, &task_id);
        }
    }

    /// The project closes: each worker ends, and no task is cancelled.
    pub fn close(&self) {
        let mut inner = self.shared.lock();
        inner.generation += 1;
        inner.records.clear();
        inner.controls.clear();
        inner.shown.clear();
        inner.host = None;
        inner.store = None;
        self.shared.changed.notify_all();
    }

    /// The store that the jobs write to, when a project is attached.
    pub fn store_path(&self) -> Option<PathBuf> {
        self.shared.lock().store.as_ref().map(|s| s.path().to_path_buf())
    }
}

/// Bring one stored task to a state that can continue. `None` for a task that
/// is not remote. `true` where a worker follows it.
fn recover(task: &mut DelegatedTask) -> Option<bool> {
    let remote = task.remote.as_mut()?;
    if is_settled(task.state) {
        return Some(false);
    }
    let known_id = remote.protocol.as_ref().is_some_and(|p| p.remote_task_id.is_some());
    let sent = remote.messages.last().is_some_and(|m| m.sent_at.is_some());
    if !sent {
        if known_id {
            // An answer that was not sent is dropped, and the question stands.
            remote.messages.pop();
            task.state = DelegatedTaskState::InputRequired;
        } else {
            task.state = DelegatedTaskState::Interrupted;
            task.ended_at = Some(now_rfc3339());
        }
        return Some(false);
    }
    remote.background = true;
    if known_id {
        task.state = DelegatedTaskState::Working;
        return Some(true);
    }
    task.state = DelegatedTaskState::Failed;
    task.ended_at = Some(now_rfc3339());
    remote.cause = Some(RemoteCause::ConnectionLost);
    Some(false)
}
