//! How a run record starts: the target branch of its stream, and the state a
//! fresh enqueue leaves it in.

use super::*;

/// RPR-FR-DKQQ, RPR-FR-UDHT, RPR-FR-TRNZ: the branch a run of `stream` targets.
///
/// A run that joins a stream takes the `base_branch` of that stream, so every
/// run of one stream ends in one pull request target. A stream a start creates
/// takes the active worktree's branch as its `base_branch` (WKS-FR-PWNR), and
/// the creation refuses a detached worktree with `base_branch_required`. A
/// stream record that holds no branch gives the typed `target_branch_required`,
/// and the caller creates no run.
pub(crate) fn require_target_branch(stream: &crate::streams::WorkStream) -> Result<String, String> {
    let branch = stream.base_branch.trim();
    if branch.is_empty() {
        return Err(ERR_TARGET_BRANCH_REQUIRED.to_string());
    }
    Ok(branch.to_string())
}

pub(crate) fn new_run(
    project_key: &str,
    stream: &crate::streams::WorkStream,
    input: CapturedGraduationInput,
    standing_work: StandingWork,
    standing_work_message: Option<String>,
) -> GraduationRun {
    let mut run = build_run(
        project_key,
        stream.id.clone(),
        stream.name.clone(),
        None,
        input,
        standing_work,
        standing_work_message,
    );
    // RPR-FR-SRXY: recorded here once, and no later checkout changes it.
    run.target_branch = require_target_branch(stream).ok();
    run
}

/// GRD-FR-PZAK / GRD-FR-BSNI: a run in the state a fresh enqueue leaves it in,
/// placed in a stream, in a pinned worktree, or both.
pub(crate) fn build_run(
    project_key: &str,
    stream_id: String,
    stream_name: String,
    direct_target: Option<DirectTarget>,
    input: CapturedGraduationInput,
    standing_work: StandingWork,
    standing_work_message: Option<String>,
) -> GraduationRun {
    let now = crate::notes::now_rfc3339();
    let mut observability = GraduationObservability::default();
    observability.stage_history.push(StageTransition {
        from: GraduationVisualStage::Queued,
        to: GraduationVisualStage::Queued,
        pass: 1,
        at: now.clone(),
        reason: StageReason::Enqueued,
    });
    GraduationRun {
        id: store::new_run_id(),
        stream_id,
        stream_name,
        direct_target,
        target_hold: None,
        project_key: project_key.to_string(),
        state: GraduationRunState::Queued,
        // GRD-FR-HQPD / GRD-FR-RJFC: recorded once, and read at the dispatch.
        standing_work,
        standing_work_message,
        target_branch: None,
        pull_request: None,
        pr_note: None,
        assist: None,
        standing_work_outcome: None,
        input,
        base_commit: None,
        commits: Vec::new(),
        // GRD-FR-TKUR: every run entering the queue starts eligible.
        auto_start: true,
        dispatched: false,
        archived: false,
        archived_at: None,
        work_turns: 0,
        review_turns: 0,
        turn_time_used_ms: 0,
        rest: None,
        logs: crate::graduation::logs::GraduationLogIndexes::default(),
        checkpoint: GraduationCheckpoint {
            // GRL-FR-ARPX: every run starts at its first pass.
            pass: 1,
            ..GraduationCheckpoint::default()
        },
        observability,
        escalation: None,
        remote: None,
        executor: None,
        steering: Vec::new(),
        live_turn: None,
        work_backend: None,
        pending_permissions: Vec::new(),
        agent_notes: Vec::new(),
        follow_ups: Vec::new(),
        blocker: None,
        interruption: None,
        restarted_from_run_id: None,
        sent_back_from_run_id: None,
        failure: None,
        merge: None,
        pr_summary: None,
        drift: None,
        openspec: None,
        run_summary: None,
        behaviors: Vec::new(),
        branch_updates: Vec::new(),
        pushed_head: None,
        landings: Vec::new(),
        reverts: Vec::new(),
        proof: ProofRecord::default(),
        stage_overrides: None,
        created_at: now.clone(),
        updated_at: now,
    }
}
