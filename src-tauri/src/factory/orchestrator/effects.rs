//! What the orchestrator asks of the other modules: the run states of
//! `GRD-graduation.md`, the task branches and their merge through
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
use crate::streams::{MemberPointer, MemberWrite, StreamMergePublication, StreamMergeResult};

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

    /// Whether the work stream still exists.
    fn stream_exists(&self, app: &AppHandle<R>, stream_id: &str) -> bool;

    /// FOR-FR-XJBO: `start_graduation` for a draft. `openspec_change` is the
    /// change name of an ad-hoc item (FOR-FR-AIUJ). Answers the run id.
    fn start_draft_run(
        &self,
        app: &AppHandle<R>,
        draft_id: &str,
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

    /// FOR-FR-CIIC, GSM-FR-CVLN: the main branch writes of a merge of the
    /// stream, in merge order, the main repository last. It writes nothing.
    fn plan_merge(
        &self,
        app: &AppHandle<R>,
        stream_id: &str,
    ) -> Result<Vec<MemberWrite>, FactoryError>;

    /// GSM-FR-CVLN: the main branch write check of each write that is not
    /// merged, before the first write.
    fn check_merge_writes(
        &self,
        app: &AppHandle<R>,
        stream_id: &str,
        writes: &[MemberWrite],
    ) -> Result<(), FactoryError>;

    /// GSM-FR-ANVO: merge one submodule write. Answers the commit of its
    /// branch after the merge.
    fn merge_member(
        &self,
        app: &AppHandle<R>,
        stream_id: &str,
        write: &MemberWrite,
        pointers: &[MemberPointer],
    ) -> Result<String, FactoryError>;

    /// FOR-FR-FASX: `merge_work_stream` with its main branch write check. The
    /// merge records the pointer of each member that merged first.
    fn merge(
        &self,
        app: &AppHandle<R>,
        stream_id: &str,
        publication: StreamMergePublication,
        pointers: &[MemberPointer],
    ) -> Result<StreamMergeResult, FactoryError>;

    /// FOR-FR-OANR: remove the task branch.
    fn remove_task_branch(&self, app: &AppHandle<R>, stream_id: &str) -> Result<(), FactoryError>;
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
        stream_id: run.stream_id.clone(),
        is_merge: run.is_merge(),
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
        proof_saved: run.proof.state == crate::graduation::ProofState::Saved,
        pass: run.pass(),
        phase: phase_of(run),
        proof: match run.proof.state {
            crate::graduation::ProofState::Saved => Some(ProofMark::Attached),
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
        // FOR-FR-EHHU: no base branch is named, so the stream is made from
        // the head of the branch of the active worktree.
        let stream = crate::streams::create_work_stream(
            app.clone(),
            branch_name(item_id),
            None,
            Some(true),
            key(),
        )
        .map_err(|e| FactoryError::passed_on(&e))?;
        Ok(TaskBranch { stream_id: stream.id, branch: stream.branch })
    }

    fn stream_exists(&self, app: &AppHandle<R>, stream_id: &str) -> bool {
        crate::streams::stream_by_id(app, stream_id).is_some()
    }

    fn start_draft_run(
        &self,
        app: &AppHandle<R>,
        draft_id: &str,
        stream_id: &str,
        openspec_change: Option<&str>,
    ) -> Result<String, FactoryError> {
        // A new task branch holds no standing work, so the run keeps it as it is.
        crate::graduation::start_graduation(
            app.clone(),
            draft_id.to_string(),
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

    fn plan_merge(
        &self,
        app: &AppHandle<R>,
        stream_id: &str,
    ) -> Result<Vec<MemberWrite>, FactoryError> {
        crate::streams::plan_stream_merge(app, stream_id).map_err(|e| FactoryError::passed_on(&e))
    }

    fn check_merge_writes(
        &self,
        app: &AppHandle<R>,
        stream_id: &str,
        writes: &[MemberWrite],
    ) -> Result<(), FactoryError> {
        crate::streams::check_stream_merge_writes(app, stream_id, writes)
            .map_err(|e| FactoryError::passed_on(&e))
    }

    fn merge_member(
        &self,
        app: &AppHandle<R>,
        stream_id: &str,
        write: &MemberWrite,
        pointers: &[MemberPointer],
    ) -> Result<String, FactoryError> {
        crate::streams::merge_stream_member(app, stream_id, write, pointers)
            .map_err(|e| FactoryError::passed_on(&e))
    }

    fn merge(
        &self,
        app: &AppHandle<R>,
        stream_id: &str,
        publication: StreamMergePublication,
        pointers: &[MemberPointer],
    ) -> Result<StreamMergeResult, FactoryError> {
        // GSM-FR-ANVO: the main repository records the members directly
        // inside it; a deeper member is recorded by its own parent.
        let direct: Vec<(String, git2::Oid)> = pointers
            .iter()
            .filter(|p| p.parent.is_empty())
            .filter_map(|p| git2::Oid::from_str(&p.commit).ok().map(|c| (p.repository.clone(), c)))
            .collect();
        crate::streams::merge_work_stream_pointed(app, stream_id, publication, &direct)
            .map_err(refusal)
    }

    fn remove_task_branch(&self, app: &AppHandle<R>, stream_id: &str) -> Result<(), FactoryError> {
        crate::streams::delete_work_stream(app.clone(), stream_id.to_string(), true, false, key())
            .map_err(|e| FactoryError::passed_on(&e))
    }
}
