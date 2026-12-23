//! What one read of a pull request asks for, and why a run waits
//! (`AWK-assisted-work.md` AWK-FR-JXCD, AWK-FR-MPSU, AWK-FR-DZHY). Pure logic.

use super::super::*;

/// AWK-FR-JXCD, AWK-FR-MPSU: the triggers of one read, each with its key.
///
/// A pending check, a passing check, an unknown mergeability and an approval are
/// no trigger.
pub(super) fn triggers_of(read: &PullRequestRead) -> Vec<AssistTrigger> {
    let mut triggers = Vec::new();
    let mut add = |kind, key| triggers.push(AssistTrigger { kind, key });
    for check in &read.failed_checks {
        add(AssistTriggerKind::FailedCheck, format!("check:{}:{}", read.head_sha, check.name));
    }
    if read.mergeable == Some(false) {
        add(AssistTriggerKind::Conflict, format!("conflict:{}:{}", read.head_sha, read.target_tip));
    }
    if read.behind {
        add(AssistTriggerKind::BaseMoved, format!("base:{}", read.target_tip));
    }
    for change in &read.requested_changes {
        add(AssistTriggerKind::ChangesRequested, format!("review:{}", change.review_id));
    }
    triggers
}

/// AWK-FR-MPSU: the triggers that started no attempt yet.
pub(super) fn new_triggers(read: &PullRequestRead, handled: &[String]) -> Vec<AssistTrigger> {
    triggers_of(read).into_iter().filter(|t| !handled.contains(&t.key)).collect()
}

/// AWK-FR-DZHY: why a run with no attempt waits, from the last read.
pub(super) fn wait_reason_of(read: &PullRequestRead) -> AssistWaitReason {
    if !read.failed_checks.is_empty() {
        AssistWaitReason::CheckFailed
    } else if read.mergeable == Some(false) {
        AssistWaitReason::HasConflict
    } else if !read.requested_changes.is_empty() {
        AssistWaitReason::ChangesRequested
    } else if read.pending_checks {
        AssistWaitReason::WaitsForChecks
    } else if read.blocked && read.approvals == 0 {
        AssistWaitReason::WaitsForReview
    } else {
        AssistWaitReason::WaitsForMerge
    }
}

/// AWK-FR-DZHY: why a run waits. A current attempt is named first.
pub(super) fn wait_reason(run: &GraduationRun) -> AssistWaitReason {
    if let Some(attempt) = run.attempt().filter(|a| a.ending.is_none()) {
        return attempt_reason(run.state, attempt);
    }
    if run.pull_request.is_none() {
        return AssistWaitReason::CreatingPullRequest;
    }
    run.assist
        .as_ref()
        .and_then(|assist| assist.read.as_ref())
        .map(wait_reason_of)
        .unwrap_or(AssistWaitReason::WaitsForMerge)
}

fn attempt_reason(state: GraduationRunState, attempt: &AssistAttempt) -> AssistWaitReason {
    if state == GraduationRunState::Queued && !attempt.prepared {
        return AssistWaitReason::WaitsForAgent;
    }
    let has = |kind| attempt.triggers.iter().any(|t| t.kind == kind);
    if has(AssistTriggerKind::FailedCheck) {
        AssistWaitReason::AgentFixingCheck
    } else if has(AssistTriggerKind::Conflict) {
        AssistWaitReason::AgentFixingConflict
    } else if has(AssistTriggerKind::ChangesRequested) {
        AssistWaitReason::AgentFixingReview
    } else {
        AssistWaitReason::AgentUpdatingBranch
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read() -> PullRequestRead {
        PullRequestRead {
            head_sha: "h".into(),
            target_tip: "t".into(),
            mergeable: Some(true),
            ..Default::default()
        }
    }

    fn check(name: &str) -> FailedCheck {
        FailedCheck { name: name.into(), ..Default::default() }
    }

    fn change(review_id: u64) -> RequestedChange {
        RequestedChange { review_id, author: "r".into() }
    }

    // AWK-FR-JXCD, AWK-FR-MPSU, AWK-FR-RNQB, AWK-FR-DZHY: which states of a
    // read ask for work, with which keys, and why the run then waits.
    #[test]
    fn a_read_names_its_triggers_their_keys_and_the_wait_reason() {
        use AssistWaitReason as W;
        let cases: Vec<(PullRequestRead, Vec<&str>, W)> = vec![
            (read(), vec![], W::WaitsForMerge),
            (PullRequestRead { pending_checks: true, ..read() }, vec![], W::WaitsForChecks),
            (PullRequestRead { mergeable: None, ..read() }, vec![], W::WaitsForMerge),
            (PullRequestRead { blocked: true, ..read() }, vec![], W::WaitsForReview),
            (PullRequestRead { blocked: true, approvals: 1, ..read() }, vec![], W::WaitsForMerge),
            (
                PullRequestRead { failed_checks: vec![check("a"), check("b")], ..read() },
                vec!["check:h:a", "check:h:b"],
                W::CheckFailed,
            ),
            (
                PullRequestRead { mergeable: Some(false), behind: true, ..read() },
                vec!["conflict:h:t", "base:t"],
                W::HasConflict,
            ),
            (PullRequestRead { behind: true, ..read() }, vec!["base:t"], W::WaitsForMerge),
            (
                PullRequestRead { requested_changes: vec![change(7)], ..read() },
                vec!["review:7"],
                W::ChangesRequested,
            ),
        ];
        for (read, keys, reason) in cases {
            let found: Vec<String> = triggers_of(&read).into_iter().map(|t| t.key).collect();
            assert_eq!(found, keys, "{read:?}");
            assert_eq!(wait_reason_of(&read), reason, "{read:?}");
            // AWK-FR-MPSU: a key that started an attempt starts none again.
            assert!(new_triggers(&read, &found).is_empty(), "{read:?}");
        }
    }
}
