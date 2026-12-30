//! A fake seam of the orchestrator for the tests: runs and task branches in
//! memory, with each call recorded.

use std::collections::HashMap;
use std::sync::Mutex;

use serde_json::json;
use tauri::{AppHandle, Runtime};

use super::effects::{FactoryEffects, TaskBranch};
use super::status::RunFact;
use crate::delivery::github::tests::fake::Harness;
use crate::delivery::settings::{DeliverySettings, DeliverySourceChoice};
use crate::factory::FactoryError;
use crate::graduation::GraduationRunState;

#[derive(Default)]
pub struct FakeEffects {
    pub runs: Mutex<HashMap<String, RunFact>>,
    pub calls: Mutex<Vec<String>>,
    pub streams: Mutex<Vec<String>>,
    pub refuse_start: Mutex<Option<String>>,
    /// FMR-FR-FQVU: the refusal of the next merges.
    pub refuse_merge: Mutex<Option<String>>,
    /// FOR-FR-EHHU: how many times the base was read from the remote.
    pub refreshes: Mutex<usize>,
    /// FOR-FR-HZAK: the slots of the project; `None` is no limit.
    pub slots: Mutex<Option<usize>>,
    /// FOR-FR-EXTD: each item and branch that got its waiting edits, with the count
    /// of the runs that stood then.
    pub written: Mutex<Vec<(String, String, usize)>>,
}

impl FakeEffects {
    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }

    fn call(&self, text: String) {
        self.calls.lock().unwrap().push(text);
    }

    pub fn set_run(&self, run_id: &str, state: GraduationRunState) {
        self.runs.lock().unwrap().entry(run_id.to_string()).or_default().state = state;
    }

    fn new_run(&self, stream_id: &str) -> Result<String, FactoryError> {
        if let Some(code) = self.refuse_start.lock().unwrap().clone() {
            return Err(FactoryError::passed_on(&code));
        }
        let mut runs = self.runs.lock().unwrap();
        let count = runs.len();
        let id = format!("run-{}", count + 1);
        runs.insert(
            id.clone(),
            RunFact {
                state: GraduationRunState::Queued,
                stream_id: stream_id.to_string(),
                updated_at: format!("2026-01-01T00:00:{count:02}Z"),
                ..RunFact::default()
            },
        );
        Ok(id)
    }

    fn new_sent_back_run(&self, stream_id: &str) -> Result<String, FactoryError> {
        let id = self.new_run(stream_id)?;
        self.runs.lock().unwrap().get_mut(&id).unwrap().sent_back = true;
        Ok(id)
    }
}

impl<R: Runtime> FactoryEffects<R> for FakeEffects {
    fn runs(&self, _app: &AppHandle<R>) -> HashMap<String, RunFact> {
        self.runs.lock().unwrap().clone()
    }

    fn create_task_branch(
        &self,
        _app: &AppHandle<R>,
        item_id: &str,
    ) -> Result<TaskBranch, FactoryError> {
        let mut streams = self.streams.lock().unwrap();
        let id = format!("s-{item_id}-{}", streams.len() + 1);
        streams.push(id.clone());
        self.call(format!("branch {item_id}"));
        Ok(TaskBranch { stream_id: id, branch: format!("factory-{item_id}") })
    }

    fn write_waiting_edits(&self, _app: &AppHandle<R>, item_id: &str, stream_id: &str) {
        let runs = self.runs.lock().unwrap().len();
        self.written.lock().unwrap().push((item_id.into(), stream_id.into(), runs));
    }

    fn stream_exists(&self, _app: &AppHandle<R>, stream_id: &str) -> bool {
        self.streams.lock().unwrap().iter().any(|s| s == stream_id)
    }

    fn start_task_run(
        &self,
        _app: &AppHandle<R>,
        task_id: &str,
        stream_id: &str,
        openspec_change: Option<&str>,
    ) -> Result<String, FactoryError> {
        match openspec_change {
            Some(change) => self.call(format!("task {task_id} on {stream_id} as {change}")),
            None => self.call(format!("task {task_id} on {stream_id}")),
        }
        self.new_run(stream_id)
    }

    fn start_change_run(
        &self,
        _app: &AppHandle<R>,
        stream_id: &str,
        change: &str,
    ) -> Result<String, FactoryError> {
        self.call(format!("change {change} on {stream_id}"));
        self.new_run(stream_id)
    }

    fn remove_task_branch(&self, _app: &AppHandle<R>, stream_id: &str) -> Result<(), FactoryError> {
        self.call(format!("remove {stream_id}"));
        self.streams.lock().unwrap().retain(|s| s != stream_id);
        Ok(())
    }

    fn refresh_base(&self, _app: &AppHandle<R>) {
        *self.refreshes.lock().unwrap() += 1;
    }

    fn has_free_slot(&self, _app: &AppHandle<R>) -> bool {
        use GraduationRunState as S;
        let runs = self.runs.lock().unwrap();
        let held = runs
            .values()
            .filter(|r| !matches!(r.state, S::Completed | S::Waiting | S::Failed | S::Discarded))
            .count();
        self.slots.lock().unwrap().is_none_or(|slots| held < slots)
    }

    fn discard_run(&self, _app: &AppHandle<R>, run_id: &str) -> Result<(), FactoryError> {
        self.call(format!("discard {run_id}"));
        self.set_run(run_id, GraduationRunState::Discarded);
        Ok(())
    }

    fn send_back_run(
        &self,
        _app: &AppHandle<R>,
        run_id: &str,
        instruction: &str,
    ) -> Result<String, FactoryError> {
        self.call(format!("send back {run_id}: {instruction}"));
        let stream_id = self.runs.lock().unwrap()[run_id].stream_id.clone();
        self.new_sent_back_run(&stream_id)
    }

    fn merge_pull_request(
        &self,
        _app: &AppHandle<R>,
        run_id: &str,
        head: &str,
    ) -> Result<(), FactoryError> {
        self.call(format!("merge {run_id} at {head}"));
        if let Some(refusal) = self.refuse_merge.lock().unwrap().clone() {
            return Err(FactoryError::passed_on(&refusal));
        }
        let mut runs = self.runs.lock().unwrap();
        if let Some(held) = runs.get_mut(run_id).and_then(|run| run.pull_request.as_mut()) {
            held.state = crate::graduation::PullRequestState::Merged;
        }
        Ok(())
    }

    fn restart_sent_back_run(
        &self,
        _app: &AppHandle<R>,
        run_id: &str,
        stream_id: &str,
    ) -> Result<String, FactoryError> {
        self.call(format!("send back again {run_id} on {stream_id}"));
        self.new_sent_back_run(stream_id)
    }
}

/// The Flow plan of the tests: milestone `m1` (release `1.0`) holds feature
/// `f1` with tasks `t1` and `t2`; `t2` waits on `t1`; defect `d1` stands
/// alone.
pub fn plan_body() -> serde_json::Value {
    json!({ "version": 3, "name": "Plan", "items": [
        { "id": "m1", "kind": "milestone", "name": "M1", "release": "1.0" },
        { "id": "f1", "kind": "feature", "name": "Secret feature", "parentId": "m1",
          "hld": ["A-1"], "artifactIds": ["stories/f1.md"] },
        { "id": "t1", "kind": "task", "name": "T1", "parentId": "f1" },
        { "id": "t2", "kind": "task", "name": "T2", "parentId": "f1" },
        { "id": "d1", "kind": "defect", "name": "D1" }
    ], "edges": [ { "id": "e1", "from": "t1", "to": "t2", "type": "blocks" } ] })
}

pub const FLOW: &str = ".synthesis/plan.flow";

/// FOR-FR-HUXS: make the empty folder of each OpenSpec change in `names`, so
/// that a link to it is not refused. An empty folder hashes as no file.
pub fn openspec_changes(h: &Harness, names: &[&str]) {
    for name in names {
        h.make_dir(&format!("openspec/changes/{name}"));
    }
}

/// A harness whose delivery source is the Flow plan of the tests. The
/// OpenSpec changes `c-t1`, `c-t2`, and `c-d1` exist.
pub fn flow_harness() -> Harness {
    let h = Harness::new();
    h.write(FLOW, &plan_body().to_string());
    h.write("stories/f1.md", "Given a story\n");
    openspec_changes(&h, &["c-t1", "c-t2", "c-d1"]);
    h.save_delivery_settings(&DeliverySettings {
        source: DeliverySourceChoice::plan(),
        ..DeliverySettings::default()
    });
    h
}
