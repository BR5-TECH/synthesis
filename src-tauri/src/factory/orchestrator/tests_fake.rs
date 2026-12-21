//! A fake seam of the orchestrator for the tests: runs, task branches, and
//! merges in memory, with each call recorded.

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
use crate::streams::{MemberPointer, MemberWrite, StreamMergePublication, StreamMergeResult};

#[derive(Default)]
pub struct FakeEffects {
    pub runs: Mutex<HashMap<String, RunFact>>,
    pub calls: Mutex<Vec<String>>,
    pub streams: Mutex<Vec<String>>,
    pub merge: Mutex<Option<Result<StreamMergeResult, FactoryError>>>,
    pub refuse_start: Mutex<Option<String>>,
    /// FOR-FR-CIIC: the planned writes; one main write `main` where unset.
    pub plan: Mutex<Option<Vec<MemberWrite>>>,
    /// GSM-FR-CVLN: the refusal of the write check, where set.
    pub check: Mutex<Option<FactoryError>>,
    /// GSM-FR-ANVO: the refusal of a member merge, by repository.
    pub member_refusals: Mutex<HashMap<String, FactoryError>>,
    /// FOR-FR-CIIC: for each member write and main merge, whether the merge
    /// lock of the project was held when it ran.
    pub merge_locked: Mutex<Vec<bool>>,
}

/// One planned write of the fake.
pub fn write(repository: &str, parent: Option<&str>, merged: Option<&str>) -> MemberWrite {
    MemberWrite {
        repository: repository.to_string(),
        parent: parent.map(str::to_string),
        branch: "main".to_string(),
        files: Some(1),
        target: format!("target-{repository}"),
        merged: merged.map(str::to_string),
        depth: repository.split('/').filter(|s| !s.is_empty()).count(),
    }
}

impl FakeEffects {
    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }

    fn call(&self, text: String) {
        self.calls.lock().unwrap().push(text);
    }

    /// Record whether the merge lock of the project is held now.
    fn note_merge_lock<R: Runtime>(&self, app: &AppHandle<R>) {
        let key = super::store::home(app).map(|h| h.project_key).unwrap_or_default();
        let held = super::store::merge_lock_for(&key).try_lock().is_err();
        self.merge_locked.lock().unwrap().push(held);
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

    fn stream_exists(&self, _app: &AppHandle<R>, stream_id: &str) -> bool {
        self.streams.lock().unwrap().iter().any(|s| s == stream_id)
    }

    fn start_draft_run(
        &self,
        _app: &AppHandle<R>,
        draft_id: &str,
        stream_id: &str,
        openspec_change: Option<&str>,
    ) -> Result<String, FactoryError> {
        match openspec_change {
            Some(change) => self.call(format!("draft {draft_id} on {stream_id} as {change}")),
            None => self.call(format!("draft {draft_id} on {stream_id}")),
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

    fn plan_merge(
        &self,
        _app: &AppHandle<R>,
        _stream_id: &str,
    ) -> Result<Vec<MemberWrite>, FactoryError> {
        Ok(self.plan.lock().unwrap().clone().unwrap_or_else(|| vec![write("", None, None)]))
    }

    fn check_merge_writes(
        &self,
        _app: &AppHandle<R>,
        _stream_id: &str,
        writes: &[MemberWrite],
    ) -> Result<(), FactoryError> {
        let pending: Vec<&str> =
            writes.iter().filter(|w| w.merged.is_none()).map(|w| w.repository.as_str()).collect();
        self.call(format!("check [{}]", pending.join(",")));
        self.check.lock().unwrap().clone().map_or(Ok(()), Err)
    }

    fn merge_member(
        &self,
        _app: &AppHandle<R>,
        _stream_id: &str,
        write: &MemberWrite,
        pointers: &[MemberPointer],
    ) -> Result<String, FactoryError> {
        let inner: Vec<String> = pointers
            .iter()
            .filter(|p| p.parent == write.repository)
            .map(|p| format!("{}={}", p.repository, p.commit))
            .collect();
        self.call(format!("member {} [{}]", write.repository, inner.join(",")));
        self.note_merge_lock(_app);
        match self.member_refusals.lock().unwrap().get(&write.repository) {
            Some(e) => Err(e.clone()),
            None => Ok(format!("merged-{}", write.repository)),
        }
    }

    fn merge(
        &self,
        _app: &AppHandle<R>,
        stream_id: &str,
        publication: StreamMergePublication,
        pointers: &[MemberPointer],
    ) -> Result<StreamMergeResult, FactoryError> {
        let kind = match publication {
            StreamMergePublication::Commit { .. } => "commit",
            StreamMergePublication::Uncommitted => "uncommitted",
        };
        let direct: Vec<String> = pointers
            .iter()
            .filter(|p| p.parent.is_empty())
            .map(|p| format!("{}={}", p.repository, p.commit))
            .collect();
        if !direct.is_empty() {
            self.call(format!("pointers [{}]", direct.join(",")));
        }
        self.call(format!("merge {stream_id} {kind}"));
        self.note_merge_lock(_app);
        self.merge.lock().unwrap().clone().unwrap_or(Ok(StreamMergeResult::NothingToMerge))
    }

    fn remove_task_branch(&self, _app: &AppHandle<R>, stream_id: &str) -> Result<(), FactoryError> {
        self.call(format!("remove {stream_id}"));
        self.streams.lock().unwrap().retain(|s| s != stream_id);
        Ok(())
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

pub const FLOW: &str = "plans/delivery.flow";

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
        source: DeliverySourceChoice::File { flow_id: FLOW.into() },
        ..DeliverySettings::default()
    });
    h
}
