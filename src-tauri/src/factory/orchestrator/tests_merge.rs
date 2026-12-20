//! The tests of the merge writes (`FOR-factory-orchestrator.md` FOR-FR-CIIC,
//! FOR-FR-UXLQ, FOR-FR-HWCT; `GSM-git-submodules.md` GSM-FR-CVLN,
//! GSM-FR-ANVO, GSM-FR-PQHS), the latest run (FOR-FR-YIZH), and the overlaps
//! of a preview (FOR-FR-TNQM), with a fake seam.

use super::merge::merge_impl;
use super::model::{MergeOutcome, MergePublication, MergeWriteState, ProofMark, RunPhase};
use super::ops_control::{get_state_impl, preview_impl};
use super::ops_items::{approve_impl, link_change_request_impl};
use super::start::start_factory_runs_impl;
use super::store::{home, load};
use super::tests_fake::{flow_harness, write, FakeEffects, FLOW};
use crate::delivery::github::tests::fake::Harness;
use crate::factory::hld::ChangeRequestRef;
use crate::factory::FactoryError;
use crate::graduation::GraduationRunState as S;
use crate::logging::BUFFER;
use crate::streams::StreamMergeResult;

fn rev(h: &Harness, fx: &FakeEffects) -> String {
    get_state_impl(&h.handle(), &BUFFER, fx).unwrap().plan_revision
}

/// Approve the plan, start `t1`, and complete its run, so `t1` waits for a
/// merge on the task branch `s-t1-1`.
fn awaiting_merge(h: &Harness, fx: &FakeEffects) {
    let app = h.handle();
    for id in ["t1", "t2", "d1"] {
        let cr = ChangeRequestRef::Openspec { change: format!("c-{id}") };
        link_change_request_impl(&app, &BUFFER, fx, id, cr).unwrap();
    }
    for id in ["f1", "t1", "t2", "d1"] {
        approve_impl(&app, &BUFFER, fx, id, &rev(h, fx)).unwrap();
    }
    start_factory_runs_impl(&app, &BUFFER, fx, vec!["t1".into()], vec![]).unwrap();
    fx.set_run("run-1", S::Completed);
}

fn merged_commit() -> Option<Result<StreamMergeResult, FactoryError>> {
    Some(Ok(StreamMergeResult::Merged {
        merged_paths: vec![],
        commit: Some("abc".into()),
        archived: vec![],
    }))
}

fn guard_refusal(repository: &str) -> FactoryError {
    let guard = serde_json::json!({
        "branch": "main", "isDefault": true, "protection": "unprotected",
        "isMain": true, "confirmed": false, "repository": repository,
    });
    FactoryError::passed_on(&format!("main_branch_write_unconfirmed: {guard}"))
}

fn states(writes: &[super::model::MergeWrite]) -> Vec<(&str, MergeWriteState)> {
    writes.iter().map(|w| (w.repository.as_str(), w.state)).collect()
}

// GSM-FR-CVLN, GSM-FR-ANVO, FOR-FR-CIIC: a merge checks every branch before
// its first write, merges the deepest member first, gives each parent the
// pointers of its members, merges the main repository last, and answers one
// write row for each branch in merge order.
#[test]
fn a_submodule_merge_writes_the_members_first_and_answers_each_write() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    awaiting_merge(&h, &fx);
    *fx.plan.lock().unwrap() = Some(vec![
        write("lib/inner", Some("lib"), None),
        write("lib", Some(""), None),
        write("", None, None),
    ]);
    *fx.merge.lock().unwrap() = merged_commit();
    let outcome = merge_impl(&h.handle(), &BUFFER, &fx, "t1", MergePublication::Commit).unwrap();
    let MergeOutcome::Merged { writes, .. } = &outcome else { panic!("merged") };
    assert_eq!(
        states(writes),
        [
            ("lib/inner", MergeWriteState::Merged),
            ("lib", MergeWriteState::Merged),
            ("", MergeWriteState::Merged)
        ]
    );
    let calls = fx.calls();
    let from = calls.iter().position(|c| c.starts_with("check")).unwrap();
    assert_eq!(
        calls[from..],
        [
            "check [lib/inner,lib,]".to_string(),
            "member lib/inner []".into(),
            "member lib [lib/inner=merged-lib/inner]".into(),
            "pointers [lib=merged-lib]".into(),
            "merge s-t1-1 commit".into(),
            "remove s-t1-1".into(),
        ]
    );
    let wire = serde_json::to_value(&outcome).unwrap();
    assert_eq!(wire["writes"][0]["repository"], "lib/inner");
    assert_eq!(wire["writes"][2]["state"], "merged");
    assert!(wire["writes"][2]["reason"].is_null());
}

// FOR-FR-UXLQ, FOR-FR-CIIC, MBW-FR-YSMC: a refused write check carries the
// guard of the branch and the writes, and writes nothing. After the author
// confirms, the same call merges and skips each write that is merged.
#[test]
fn a_refused_check_carries_the_guard_and_a_retry_skips_merged_writes() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    awaiting_merge(&h, &fx);
    *fx.plan.lock().unwrap() = Some(vec![write("lib", Some(""), None), write("", None, None)]);
    *fx.check.lock().unwrap() = Some(guard_refusal("lib"));
    let app = h.handle();
    let err = merge_impl(&app, &BUFFER, &fx, "t1", MergePublication::Commit).unwrap_err();
    assert_eq!(err.code, "main_branch_write_unconfirmed");
    assert_eq!(err.guard().unwrap().repository.as_deref(), Some("lib"));
    let writes = err.writes().unwrap().to_vec();
    assert_eq!(
        states(&writes),
        [("lib", MergeWriteState::Pending), ("", MergeWriteState::Pending)]
    );
    assert!(!fx.calls().iter().any(|c| c.starts_with("member") || c.starts_with("merge")));
    let wire = serde_json::to_value(&err).unwrap();
    assert_eq!(wire["guard"]["isMain"], true);
    assert_eq!(wire["guard"]["repository"], "lib");
    assert_eq!(wire["writes"][0]["state"], "pending");

    *fx.check.lock().unwrap() = None;
    *fx.plan.lock().unwrap() =
        Some(vec![write("lib", Some(""), Some("lib-head")), write("", None, None)]);
    *fx.merge.lock().unwrap() = merged_commit();
    let outcome = merge_impl(&app, &BUFFER, &fx, "t1", MergePublication::Commit).unwrap();
    let MergeOutcome::Merged { writes, .. } = outcome else { panic!("merged") };
    assert_eq!(states(&writes), [("lib", MergeWriteState::Merged), ("", MergeWriteState::Merged)]);
    assert!(!fx.calls().iter().any(|c| c.starts_with("member")), "a merged write is skipped");
    assert!(fx.calls().contains(&"pointers [lib=lib-head]".to_string()));
}

// GSM-FR-PQHS, FOR-FR-CIIC: a failure after the first write stops the merge.
// The member that merged stays merged, the failed write keeps its reason, the
// rest stays pending, and the item still waits for a merge.
#[test]
fn a_failure_after_the_first_write_stops_and_keeps_what_merged() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    awaiting_merge(&h, &fx);
    *fx.plan.lock().unwrap() =
        Some(vec![write("a", Some(""), None), write("b", Some(""), None), write("", None, None)]);
    fx.member_refusals
        .lock()
        .unwrap()
        .insert("b".into(), FactoryError::passed_on("member_conflict: b"));
    let app = h.handle();
    let err = merge_impl(&app, &BUFFER, &fx, "t1", MergePublication::Commit).unwrap_err();
    assert_eq!(err.code, "member_conflict");
    let writes = err.writes().unwrap().to_vec();
    assert_eq!(
        states(&writes),
        [
            ("a", MergeWriteState::Merged),
            ("b", MergeWriteState::Failed),
            ("", MergeWriteState::Pending)
        ]
    );
    assert_eq!(writes[1].reason.as_deref(), Some("member_conflict: b"));
    assert!(!fx.calls().iter().any(|c| c.starts_with("merge ")));
    let state = get_state_impl(&app, &BUFFER, &fx).unwrap();
    let t1 = state.items.iter().find(|i| i.item_id == "t1").unwrap();
    assert_eq!(t1.status, super::model::ItemStatus::AwaitingMerge);
}

// FOR-FR-CIIC: a refusal of the main merge carries the writes, with the main
// write `failed` and its reason. A refusal before the plan carries no write.
#[test]
fn a_refused_main_merge_carries_the_failed_write() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    let app = h.handle();
    let early = merge_impl(&app, &BUFFER, &fx, "t1", MergePublication::Commit).unwrap_err();
    assert_eq!(early.writes(), Some(&[][..]));
    awaiting_merge(&h, &fx);
    *fx.merge.lock().unwrap() = Some(Err(FactoryError::passed_on("base_dirty: a.txt")));
    let err = merge_impl(&app, &BUFFER, &fx, "t1", MergePublication::Commit).unwrap_err();
    let writes = err.writes().unwrap().to_vec();
    assert_eq!(states(&writes), [("", MergeWriteState::Failed)]);
    assert_eq!(writes[0].reason.as_deref(), Some("base_dirty: a.txt"));
}

// FOR-FR-HWCT: `nothing_to_merge` records the item as merged with no merge
// commit, and removes the task branch.
#[test]
fn nothing_to_merge_records_the_item_as_merged() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    awaiting_merge(&h, &fx);
    let app = h.handle();
    let outcome = merge_impl(&app, &BUFFER, &fx, "t1", MergePublication::Commit).unwrap();
    let MergeOutcome::NothingToMerge { writes } = outcome else { panic!("nothing to merge") };
    assert_eq!(states(&writes), [("", MergeWriteState::Merged)]);
    assert!(fx.calls().contains(&"remove s-t1-1".to_string()));
    let record = load(&home(&app).unwrap()).unwrap().task("t1").cloned().unwrap();
    assert!(record.merged && record.merge_commit.is_none() && record.branch.is_none());
    let state = get_state_impl(&app, &BUFFER, &fx).unwrap();
    let t1 = state.items.iter().find(|i| i.item_id == "t1").unwrap();
    assert_eq!(t1.status, super::model::ItemStatus::Merged);
}

// FOR-FR-YIZH: each task and defect carries its latest run with its state,
// pass, phase, and proof state; an item with no run and a feature carry none.
#[test]
fn each_task_carries_its_latest_run() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    awaiting_merge(&h, &fx);
    {
        let mut runs = fx.runs.lock().unwrap();
        let run = runs.get_mut("run-1").unwrap();
        run.state = S::Reviewing;
        run.pass = 2;
        run.phase = RunPhase::Review;
        run.proof = Some(ProofMark::Attached);
    }
    let state = get_state_impl(&h.handle(), &BUFFER, &fx).unwrap();
    let item = |id: &str| state.items.iter().find(|i| i.item_id == id).unwrap().clone();
    let latest = item("t1").latest_run.unwrap();
    assert_eq!(latest.run_id, "run-1");
    assert_eq!((latest.state, latest.pass, latest.phase), (S::Reviewing, 2, RunPhase::Review));
    assert_eq!(latest.proof, Some(ProofMark::Attached));
    assert!(item("t2").latest_run.is_none() && item("f1").latest_run.is_none());
    let wire = serde_json::to_value(&state).unwrap();
    let t1 = &wire["items"][1];
    assert_eq!(t1["latestRun"]["runId"], "run-1");
    assert_eq!(t1["latestRun"]["state"], "reviewing");
    assert_eq!(t1["latestRun"]["phase"], "review");
    assert_eq!(t1["latestRun"]["proof"], "attached");
    assert!(wire["items"][2]["latestRun"].is_null());
}

// FOR-FR-TNQM: a preview returns every overlap of the plan after the change,
// so a preview of an empty change returns the overlaps of the current plan
// and no added or removed overlap.
#[test]
fn an_empty_preview_returns_the_current_overlaps() {
    let h = flow_harness();
    let mut body = super::tests_fake::plan_body();
    body["items"][2]["footprint"] = serde_json::json!(["src/"]);
    body["items"][4]["footprint"] = serde_json::json!(["src/a.rs"]);
    h.write(FLOW, &body.to_string());
    let fx = FakeEffects::default();
    let preview = preview_impl(&h.handle(), &BUFFER, &fx, vec![]).unwrap();
    assert_eq!(preview.overlaps.len(), 1, "t1 and d1 change the same area");
    assert!(preview.added_overlaps.is_empty() && preview.removed_overlaps.is_empty());
    let wire = serde_json::to_value(&preview).unwrap();
    assert_eq!(wire["overlaps"].as_array().unwrap().len(), 1);
}

// FOR-FR-YIZH: the phase of a run comes from its state where the state names
// it; otherwise a proof step that waits or ran makes it `proof`, and the
// review stage `review`.
#[test]
fn the_phase_of_a_run() {
    use super::effects::phase_from;
    use crate::graduation::{GraduationVisualStage as V, ProofState as P};
    assert_eq!(phase_from(S::Working, P::Off, V::Working), RunPhase::Work);
    assert_eq!(phase_from(S::Reviewing, P::Off, V::Review), RunPhase::Review);
    assert_eq!(phase_from(S::Proving, P::Running, V::Done), RunPhase::Proof);
    assert_eq!(phase_from(S::Interrupted, P::Running, V::Done), RunPhase::Proof);
    assert_eq!(phase_from(S::AwaitingAuthor, P::Off, V::Review), RunPhase::Review);
    assert_eq!(phase_from(S::Failed, P::Off, V::Working), RunPhase::Work);
    assert_eq!(phase_from(S::Completed, P::Missing, V::Done), RunPhase::Proof);
}
