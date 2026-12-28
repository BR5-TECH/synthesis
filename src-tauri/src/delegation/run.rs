//! The live state of one delegation that runs. Every change is written to the
//! record and announced, in one lock, so no reader sees an older state after a
//! newer one.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use super::record::{
    self, DelegatedTask, DelegatedTaskState, DelegatedToolCall, Delegation, TaskFailure,
};
use crate::conversation::work::Tally;
use crate::fs::RootFs;
use crate::notes::now_rfc3339;

/// Receives each changed record, for the event of DLG-FR-FXKB.
pub type Announce = Box<dyn Fn(&Delegation) + Send + Sync>;

/// Receives the record that could not be written, and the error of the write.
pub type WriteFailed = Box<dyn Fn(&Delegation, &str) + Send + Sync>;

/// A call that still runs when its task ends was abandoned, so it failed.
fn fail_running_calls(task: &mut DelegatedTask) {
    for call in task.tool_calls.iter_mut().filter(|c| c.state == "running") {
        call.state = "failed".into();
    }
}

pub struct DelegationRun {
    inner: Mutex<Inner>,
    changed: Condvar,
    store: RootFs,
    announce: Announce,
    write_failed: WriteFailed,
}

struct Inner {
    record: Delegation,
    /// The instant each working task started, and the longest time that it can take.
    deadlines: HashMap<String, (Instant, Duration)>,
    /// The turn that runs each task.
    turns: HashMap<String, String>,
    /// How long each task that worked took.
    durations: HashMap<String, Duration>,
    /// The tasks whose own turn reported the end.
    ended_by_turn: HashSet<String>,
    /// LWK-FR-CPQH: what the turn of each task used.
    tallies: HashMap<String, Arc<Tally>>,
}

impl DelegationRun {
    /// DLG-FR-FYYP: the record is stored before any task starts.
    pub fn start(
        record: Delegation,
        store: RootFs,
        announce: Announce,
        write_failed: WriteFailed,
    ) -> Result<Self, String> {
        record::save(&store, &record)?;
        announce(&record);
        let inner = Inner {
            record,
            deadlines: HashMap::new(),
            turns: HashMap::new(),
            durations: HashMap::new(),
            ended_by_turn: HashSet::new(),
            tallies: HashMap::new(),
        };
        Ok(Self {
            inner: Mutex::new(inner),
            changed: Condvar::new(),
            store,
            announce,
            write_failed,
        })
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Write and announce the record. A failed write is not fatal: the live
    /// state is what the card shows until the application closes.
    fn publish(&self, inner: &Inner) {
        if let Err(error) = record::save(&self.store, &inner.record) {
            (self.write_failed)(&inner.record, &error);
        }
        (self.announce)(&inner.record);
        self.changed.notify_all();
    }

    pub fn id(&self) -> String {
        self.lock().record.id.clone()
    }

    pub fn snapshot(&self) -> Delegation {
        self.lock().record.clone()
    }

    pub fn all_ended(&self) -> bool {
        self.lock().record.all_ended()
    }

    /// A queued task starts to work now, with the time limit `limit` (DLG-FR-UWZI).
    /// Its turn ends itself at the limit where it has nothing to report, and the
    /// record waits for the closing time too (DLG-FR-GIZG).
    /// Answers `false` for a task that has ended.
    pub fn begin(&self, task_id: &str, limit: Duration) -> bool {
        let inner = &mut *self.lock();
        let Some(task) = inner.record.tasks.iter_mut().find(|t| t.id == task_id) else {
            return false;
        };
        if task.state != DelegatedTaskState::Queued {
            return false;
        }
        task.state = DelegatedTaskState::Working;
        task.started_at = Some(now_rfc3339());
        let longest = limit + crate::agent_conversations::closing_time(limit, true);
        inner.deadlines.insert(task_id.to_string(), (Instant::now(), longest));
        self.publish(inner);
        true
    }

    /// Record how something other than the turn of a task ended it: a cancel,
    /// the time limit, or a failed start. The first end stands (DLG-FR-PQVP).
    pub fn end(
        &self,
        task_id: &str,
        state: DelegatedTaskState,
        failure: Option<TaskFailure>,
        result: Option<String>,
    ) -> bool {
        self.end_task(task_id, state, failure, result, false)
    }

    /// The turn of the task reports its own end, so nothing has to stop it.
    pub fn end_by_turn(
        &self,
        task_id: &str,
        state: DelegatedTaskState,
        failure: Option<TaskFailure>,
        result: Option<String>,
    ) -> bool {
        self.end_task(task_id, state, failure, result, true)
    }

    fn end_task(
        &self,
        task_id: &str,
        state: DelegatedTaskState,
        failure: Option<TaskFailure>,
        result: Option<String>,
        by_turn: bool,
    ) -> bool {
        let inner = &mut *self.lock();
        let Some(task) = inner.record.tasks.iter_mut().find(|t| t.id == task_id) else {
            return false;
        };
        if task.state.is_terminal() {
            return false;
        }
        task.state = state;
        task.failure = failure;
        task.result = result;
        task.ended_at = Some(now_rfc3339());
        fail_running_calls(task);
        if let Some((started, _)) = inner.deadlines.remove(task_id) {
            inner.durations.insert(task_id.to_string(), started.elapsed());
        }
        if by_turn {
            inner.ended_by_turn.insert(task_id.to_string());
        }
        self.publish(inner);
        true
    }

    /// Whether the task ended and its own turn did not report the end. The turn
    /// of such a task has to be stopped.
    pub fn ended_from_outside(&self, task_id: &str) -> bool {
        let inner = self.lock();
        inner.record.task(task_id).is_some_and(|t| t.state.is_terminal())
            && !inner.ended_by_turn.contains(task_id)
    }

    /// LWK-FR-CPQH: the counts of the turn of a task, which that turn fills.
    pub fn tally_of(&self, task_id: &str) -> Arc<Tally> {
        Arc::clone(self.lock().tallies.entry(task_id.to_string()).or_default())
    }

    /// How long the task worked, where it did and has ended.
    pub fn duration_of(&self, task_id: &str) -> Option<Duration> {
        self.lock().durations.get(task_id).copied()
    }

    /// DLG-FR-PIGN: every task that is not ended is interrupted.
    pub fn interrupt(&self) {
        let inner = &mut *self.lock();
        if inner.record.all_ended() {
            return;
        }
        let ended = now_rfc3339();
        for task in inner.record.tasks.iter_mut().filter(|t| !t.state.is_terminal()) {
            task.state = DelegatedTaskState::Interrupted;
            task.ended_at = Some(ended.clone());
            fail_running_calls(task);
        }
        for (task_id, (started, _)) in inner.deadlines.drain() {
            inner.durations.insert(task_id, started.elapsed());
        }
        self.publish(inner);
    }

    /// The working tasks whose time limit and closing time have passed.
    pub fn overdue(&self) -> Vec<String> {
        self.overdue_at(Instant::now())
    }

    fn overdue_at(&self, now: Instant) -> Vec<String> {
        self.lock()
            .deadlines
            .iter()
            .filter(|(_, (started, longest))| now.saturating_duration_since(*started) >= *longest)
            .map(|(id, _)| id.clone())
            .collect()
    }

    /// Replace the tool calls of a task, and publish when they changed.
    pub fn set_tool_calls(&self, task_id: &str, calls: Vec<DelegatedToolCall>) {
        let inner = &mut *self.lock();
        let Some(task) = inner.record.tasks.iter_mut().find(|t| t.id == task_id) else {
            return;
        };
        if task.tool_calls == calls {
            return;
        }
        task.tool_calls = calls;
        if task.state.is_terminal() {
            fail_running_calls(task);
        }
        self.publish(inner);
    }

    pub fn bind_turn(&self, task_id: &str, turn_id: &str) {
        self.lock().turns.insert(task_id.to_string(), turn_id.to_string());
    }

    pub fn turn_of(&self, task_id: &str) -> Option<String> {
        self.lock().turns.get(task_id).cloned()
    }

    /// Wait for a change, or for `limit`.
    pub fn wait(&self, limit: Duration) {
        let inner = self.lock();
        drop(self.changed.wait_timeout(inner, limit).unwrap_or_else(|e| e.into_inner()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run() -> (tempfile::TempDir, DelegationRun) {
        let dir = tempfile::tempdir().unwrap();
        let store = RootFs::for_root(dir.path());
        let record = Delegation {
            id: "d1".into(),
            discussion_id: "c".into(),
            turn_id: "turn-1".into(),
            coordinator: "lead".into(),
            created_at: now_rfc3339(),
            tasks: vec![
                DelegatedTask::queued("a".into(), "arch".into(), "A".into()),
                DelegatedTask::queued("b".into(), "sec".into(), "B".into()),
            ],
        };
        let run =
            DelegationRun::start(record, store, Box::new(|_| {}), Box::new(|_, _| {})).unwrap();
        (dir, run)
    }

    // DLG-FR-PQVP, DLG-FR-PIGN: an ended task never changes, and an interrupt
    // ends every other task as interrupted.
    #[test]
    fn the_first_end_of_a_task_stands() {
        let (_dir, run) = run();
        assert!(run.begin("a", Duration::from_secs(60)));
        assert!(run.end("a", DelegatedTaskState::Cancelled, None, None));
        assert!(!run.end("a", DelegatedTaskState::Done, None, Some("late".into())));
        assert!(!run.begin("a", Duration::from_secs(60)));
        run.interrupt();
        let states: Vec<_> = run.snapshot().tasks.iter().map(|t| t.state).collect();
        assert_eq!(states, [DelegatedTaskState::Cancelled, DelegatedTaskState::Interrupted]);
    }

    // DLG-FR-PQVP, DLG-FR-KWYI: only a task that something other than its own
    // turn ended has a turn to stop.
    #[test]
    fn only_a_task_ended_from_outside_has_a_turn_to_stop() {
        let (_dir, run) = run();
        assert!(!run.ended_from_outside("a"));
        assert!(run.end_by_turn(
            "a",
            DelegatedTaskState::Failed,
            Some(TaskFailure::ModelFailed),
            None
        ));
        assert!(run.end("b", DelegatedTaskState::Cancelled, None, None));
        assert!(!run.end_by_turn("b", DelegatedTaskState::Done, None, None));
        assert_eq!(["a", "b"].map(|id| run.ended_from_outside(id)), [false, true]);
    }

    // DLG-FR-RWCA: a run whose discussion was removed writes its
    // record no more, and reports the refused write.
    #[test]
    fn a_run_of_a_removed_discussion_writes_no_record() {
        let dir = tempfile::tempdir().unwrap();
        let store = RootFs::for_root(dir.path());
        let errors = std::sync::Arc::new(Mutex::new(Vec::new()));
        let seen = std::sync::Arc::clone(&errors);
        let record = Delegation {
            id: "d1".into(),
            discussion_id: "c".into(),
            turn_id: "turn-1".into(),
            coordinator: "lead".into(),
            created_at: now_rfc3339(),
            tasks: vec![DelegatedTask::queued("a".into(), "arch".into(), "A".into())],
        };
        let run = DelegationRun::start(
            record,
            store.clone(),
            Box::new(|_| {}),
            Box::new(move |_, error| seen.lock().unwrap().push(error.to_string())),
        )
        .unwrap();
        record::remove_discussion(&store, "c").unwrap();
        run.end("a", DelegatedTaskState::Done, None, Some("result".into()));
        assert!(!dir.path().join("delegations/c").exists());
        assert_eq!(*errors.lock().unwrap(), [record::ERR_DISCUSSION_REMOVED]);
    }

    // DLG-FR-GIZG: a working task is overdue only after its limit and its closing time.
    #[test]
    fn only_a_task_past_its_limit_and_closing_time_is_overdue() {
        let (_dir, run) = run();
        run.begin("a", Duration::ZERO);
        run.begin("b", Duration::from_secs(600));
        assert_eq!(run.overdue(), ["a".to_string()]);
        let after = |secs| run.overdue_at(Instant::now() + Duration::from_secs(secs)).len();
        assert_eq!((after(610), after(910)), (1, 2));
    }
}
