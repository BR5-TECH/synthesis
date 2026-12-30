//! What the orchestrator asks of the other modules: the run states of
//! `GRD-graduation.md`, the task branches through
//! `WKS-work-streams.md`, and the starts of `GRD-graduation.md` and
//! `OCR-openspec-change-runs.md`.
//!
//! One seam, so a test drives the orchestrator with no Git repository and no
//! agent. [`LiveEffects`] is the application's.

use std::collections::HashMap;

use tauri::{AppHandle, Runtime};

use crate::factory::FactoryError;
use crate::graduation::{GraduationRun, GraduationRunState, StandingWork};
use crate::project_scope::ProjectKey;

use super::model::{ProofMark, RunPhase};
use super::status::RunFact;

/// FOR-FR-EHHU: a task branch that a start made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskBranch {
    pub stream_id: String,
    pub branch: String,
}

/// The seam of the orchestrator.
pub trait FactoryEffects<R: Runtime>: Send + Sync {
    /// The run states of the project, by run id.
    fn runs(&self, app: &AppHandle<R>) -> HashMap<String, RunFact>;

    /// FOR-FR-EHHU: a temporary work stream for the item, made from the head
    /// of the base branch.
    fn create_task_branch(
        &self,
        app: &AppHandle<R>,
        item_id: &str,
    ) -> Result<TaskBranch, FactoryError>;

    /// FOR-FR-EXTD: write each accepted edit that waits for the item to its branch.
    fn write_waiting_edits(&self, _app: &AppHandle<R>, _item_id: &str, _stream_id: &str) {}

    /// Whether the work stream still exists.
    fn stream_exists(&self, app: &AppHandle<R>, stream_id: &str) -> bool;

    /// FOR-FR-XJBO: `start_graduation` for a task. `openspec_change` is the
    /// change name of an ad-hoc item (FOR-FR-AIUJ). Answers the run id.
    fn start_task_run(
        &self,
        app: &AppHandle<R>,
        task_id: &str,
        stream_id: &str,
        openspec_change: Option<&str>,
    ) -> Result<String, FactoryError>;

    /// FOR-FR-XJBO: the apply run of an OpenSpec change. Answers the run id.
    fn start_change_run(
        &self,
        app: &AppHandle<R>,
        stream_id: &str,
        change: &str,
    ) -> Result<String, FactoryError>;

    /// FOR-FR-OANR: remove the task branch.
    fn remove_task_branch(&self, app: &AppHandle<R>, stream_id: &str) -> Result<(), FactoryError>;

    /// FOR-FR-EHHU, WKS-FR-ZKRD: read the base branch from the remote.
    fn refresh_base(&self, app: &AppHandle<R>);

    /// FOR-FR-HZAK: whether a new run would work at once.
    fn has_free_slot(&self, app: &AppHandle<R>) -> bool;

    /// FOR-FR-EMCT: discard a run that a restart replaces.
    fn discard_run(&self, app: &AppHandle<R>, run_id: &str) -> Result<(), FactoryError>;

    /// FOR-FR-KDSM: a run that corrects the completed run `run_id` with the
    /// text of the author. Answers the run id.
    fn send_back_run(
        &self,
        app: &AppHandle<R>,
        run_id: &str,
        instruction: &str,
    ) -> Result<String, FactoryError>;

    /// FMR-FR-VQLT, FMR-FR-LFBJ: merge the pull request of the run where its
    /// head is `head`, and read its state.
    fn merge_pull_request(
        &self,
        app: &AppHandle<R>,
        run_id: &str,
        head: &str,
    ) -> Result<(), FactoryError>;

    /// FOR-FR-NZEI: a discarded send-back run again, with the same text.
    /// Answers the run id.
    fn restart_sent_back_run(
        &self,
        app: &AppHandle<R>,
        run_id: &str,
        stream_id: &str,
    ) -> Result<String, FactoryError>;
}

/// GRL-FR-XBUE: a run in `awaiting_author` that rests on a spent pass budget,
/// on the terms of `continue_graduation_run`.
fn rests_on_budget(run: &GraduationRun) -> bool {
    run.state == GraduationRunState::AwaitingAuthor
        && run.escalation.is_none()
        && run.blocker.is_none()
        && run.rest.is_none()
        && run.pass_budget_spent(0)
}

/// The fact of one run record.
pub fn fact_of(run: &GraduationRun) -> RunFact {
    RunFact {
        state: run.state,
        budget_spent: rests_on_budget(run),
        updated_at: run.updated_at.clone(),
        restarted_from: run.restarted_from_run_id.clone(),
        sent_back: run.sent_back_from_run_id.is_some(),
        stream_id: run.stream_id.clone(),
        is_merge: run.is_merge(),
        pull_request: run.pull_request.clone(),
        asked_by: run.escalation.as_ref().and_then(|e| e.resume.as_ref()?.vendor.clone()),
        asked_at: run.escalation.as_ref().map(|e| e.raised_at.clone()),
        review_verdict: run.observability.passes.iter().rev().find_map(|pass| pass.verdict).map(
            |verdict| match verdict {
                crate::graduation::ReviewOutcome::Ready => "ready".to_string(),
                crate::graduation::ReviewOutcome::Revise => "revise".to_string(),
            },
        ),
        review_count: run.observability.passes.iter().filter(|p| p.verdict.is_some()).count()
            as u32,
        merge: crate::factory::merge_rule::finding::finding_of(run),
        proof_saved: run.proof.is_stored(),
        pass: run.pass(),
        phase: phase_of(run),
        proof: match run.proof.state {
            crate::graduation::ProofState::Saved if run.proof.is_stored() => {
                Some(ProofMark::Attached)
            }
            crate::graduation::ProofState::Missing => Some(ProofMark::Missing),
            _ => None,
        },
    }
}

/// FOR-FR-YIZH: the phase of a run. The state names it while the run is in
/// its review or its proof step. Otherwise the proof step that waits or ran
/// makes it `proof`, the review stage of the record makes it `review`, and
/// every other run is in its work phase.
pub fn phase_of(run: &GraduationRun) -> RunPhase {
    phase_from(run.state, run.proof.state, run.observability.current_stage)
}

/// FOR-FR-YIZH: [`phase_of`] on the three facts that decide it.
pub fn phase_from(
    state: GraduationRunState,
    proof: crate::graduation::ProofState,
    stage: crate::graduation::GraduationVisualStage,
) -> RunPhase {
    use crate::graduation::{GraduationVisualStage as V, ProofState as P};
    match state {
        GraduationRunState::Proving => return RunPhase::Proof,
        GraduationRunState::Reviewing => return RunPhase::Review,
        GraduationRunState::Working | GraduationRunState::Queued => return RunPhase::Work,
        _ => {}
    }
    if proof != P::Off {
        return RunPhase::Proof;
    }
    match stage {
        V::Review | V::Done => RunPhase::Review,
        V::Queued | V::Working => RunPhase::Work,
    }
}

fn key() -> ProjectKey {
    ProjectKey(crate::project_scope::context::current().unwrap_or_default())
}

/// The name of a task branch: unique, so a branch that outlived an earlier
/// stream never refuses the start.
fn branch_name(item_id: &str) -> String {
    let token = format!("{:x}", crate::stamp::unique_nanos());
    let tail = &token[token.len().saturating_sub(6)..];
    format!("factory-{item_id}-{tail}")
}

fn refusal(reason: crate::openspec::Refusal) -> FactoryError {
    FactoryError::passed_on(&reason.to_string())
}

/// The application's effects.
pub struct LiveEffects;

impl<R: Runtime> FactoryEffects<R> for LiveEffects {
    fn write_waiting_edits(&self, app: &AppHandle<R>, item_id: &str, stream_id: &str) {
        crate::prompt_proposals::write_waiting_edits(app, item_id, stream_id);
    }

    fn runs(&self, app: &AppHandle<R>) -> HashMap<String, RunFact> {
        crate::graduation::project_queue(app)
            .map(|q| q.runs.iter().map(|r| (r.id.clone(), fact_of(r))).collect())
            .unwrap_or_default()
    }

    fn create_task_branch(
        &self,
        app: &AppHandle<R>,
        item_id: &str,
    ) -> Result<TaskBranch, FactoryError> {
        // FOR-FR-EHHU: the stream is made from the newest head of the branch
        // of the active worktree.
        let stream = crate::streams::create_task_stream(app, branch_name(item_id))
            .map_err(|e| FactoryError::passed_on(&e))?;
        Ok(TaskBranch { stream_id: stream.id, branch: stream.branch })
    }

    fn stream_exists(&self, app: &AppHandle<R>, stream_id: &str) -> bool {
        crate::streams::stream_by_id(app, stream_id).is_some()
    }

    fn start_task_run(
        &self,
        app: &AppHandle<R>,
        task_id: &str,
        stream_id: &str,
        openspec_change: Option<&str>,
    ) -> Result<String, FactoryError> {
        // A new task branch holds no standing work. A restart keeps the work that
        // the earlier run left on the branch.
        crate::graduation::start_graduation(
            app.clone(),
            task_id.to_string(),
            stream_id.to_string(),
            StandingWork::Keep,
            None,
            openspec_change.map(str::to_string),
            key(),
        )
        .map(|run| run.id)
        .map_err(refusal)
    }

    fn start_change_run(
        &self,
        app: &AppHandle<R>,
        stream_id: &str,
        change: &str,
    ) -> Result<String, FactoryError> {
        crate::graduation::start_change_apply_in_process(app, stream_id, change)
            .map(|run| run.id)
            .map_err(refusal)
    }

    fn remove_task_branch(&self, app: &AppHandle<R>, stream_id: &str) -> Result<(), FactoryError> {
        crate::streams::delete_work_stream(app.clone(), stream_id.to_string(), true, false, key())
            .map_err(|e| FactoryError::passed_on(&e))
    }

    fn refresh_base(&self, app: &AppHandle<R>) {
        crate::streams::refresh_task_base(app);
    }

    fn has_free_slot(&self, app: &AppHandle<R>) -> bool {
        crate::graduation::has_free_slot(app)
    }

    fn discard_run(&self, app: &AppHandle<R>, run_id: &str) -> Result<(), FactoryError> {
        crate::graduation::discard_run_in_process(app, run_id.to_string())
            .map(|_| ())
            .map_err(|e| FactoryError::passed_on(&e))
    }

    fn send_back_run(
        &self,
        app: &AppHandle<R>,
        run_id: &str,
        instruction: &str,
    ) -> Result<String, FactoryError> {
        crate::graduation::start_send_back_run(app, run_id, instruction)
            .map(|run| run.id)
            .map_err(|e| FactoryError::passed_on(&e))
    }

    fn merge_pull_request(
        &self,
        app: &AppHandle<R>,
        run_id: &str,
        head: &str,
    ) -> Result<(), FactoryError> {
        crate::graduation::merge_run_pull_request(app, run_id, head)
            .map_err(|e| FactoryError::passed_on(&e))
    }

    fn restart_sent_back_run(
        &self,
        app: &AppHandle<R>,
        run_id: &str,
        stream_id: &str,
    ) -> Result<String, FactoryError> {
        crate::graduation::restart_graduation_run(
            app.clone(),
            run_id.to_string(),
            stream_id.to_string(),
            StandingWork::Keep,
            None,
            key(),
        )
        .map(|run| run.id)
        .map_err(|e| FactoryError::passed_on(&e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graduation::{ProofRecord, ProofState};

    // FOR-FR-YIZH: the fact of a run names a proof as attached only where a
    // task holds it.
    #[test]
    fn a_proof_is_attached_only_where_a_task_holds_it() {
        let task = || Some("d1".to_string());
        let rows = [
            (ProofRecord::saved("d1", 10), true, Some(ProofMark::Attached)),
            (ProofRecord::of_state(ProofState::Saved, None), false, None),
            (ProofRecord::missing(task(), "turn_failed"), false, Some(ProofMark::Missing)),
            (ProofRecord::of_state(ProofState::Running, task()), false, None),
        ];
        for (proof, saved, mark) in rows {
            let mut run = GraduationRun::new_for_test("g1", "d1", "2026-12-01T09:00:00Z");
            run.proof = proof.clone();

            let fact = fact_of(&run);

            assert_eq!((fact.proof_saved, fact.proof), (saved, mark), "{proof:?}");
        }
    }
}
