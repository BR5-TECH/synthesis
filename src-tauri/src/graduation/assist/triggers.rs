//! What one read of a pull request asks for, and why a run waits
//! (`AWK-assisted-work.md` AWK-FR-JXCD, AWK-FR-MPSU, AWK-FR-DZHY). Pure logic.

use super::super::*;

/// AWK-FR-JXCD, AWK-FR-MPSU: the triggers of one read, each with its key.
///
/// AWK-FR-QRUZ: a review is never one of them.
pub(super) fn triggers_of(read: &PullRequestRead) -> Vec<AssistTrigger> {
    let mut triggers = Vec::new();
    let mut add = |kind, key| triggers.push(AssistTrigger { kind, key });
    // AWK-FR-AGWF: one attempt takes all failures, so it waits for the rest.
    for check in read.failed_checks.iter().filter(|_| !read.running_checks) {
        add(AssistTriggerKind::FailedCheck, format!("check:{}:{}", read.head_sha, check.name));
    }
    if read.mergeable == Some(false) {
        add(AssistTriggerKind::Conflict, format!("conflict:{}:{}", read.head_sha, read.target_tip));
    }
    if read.behind {
        add(AssistTriggerKind::BaseMoved, format!("base:{}:{}", read.head_sha, read.target_tip));
    }
    triggers
}

/// AWK-FR-MPSU: the triggers that started no attempt yet.
pub(super) fn new_triggers(read: &PullRequestRead, handled: &[String]) -> Vec<AssistTrigger> {
    triggers_of(read).into_iter().filter(|t| !handled.contains(&t.key)).collect()
}

/// FMR-FR-RXVB: what assisted work repairs now, or can still repair with no act
/// of the author.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Repairs {
    /// An attempt works.
    pub(crate) works: bool,
    pub(crate) check: bool,
    pub(crate) conflict: bool,
    pub(crate) behind: bool,
}

/// FMR-FR-RXVB: a cause counts where an attempt repairs it, or where a new
/// attempt can start for it: assistance is on, attempts are left, and its
/// trigger started none yet. A check that still runs delays the start for a
/// failed check (AWK-FR-AGWF).
pub(crate) fn repairs_of(run: &GraduationRun) -> Repairs {
    let Some(assist) = run.assist.as_ref() else { return Repairs::default() };
    let attempt = assist.attempt.as_ref().filter(|a| a.ending.is_none());
    let mut kinds: Vec<AssistTriggerKind> =
        attempt.map(|a| a.triggers.iter().map(|t| t.kind).collect()).unwrap_or_default();
    let can_start = assist.mode == AssistMode::On && assist.attempts_used < assist.attempt_limit;
    if let Some(read) = assist.read.as_ref().filter(|_| can_start) {
        // The same read with no running check names each check that will start one.
        let settled = PullRequestRead { running_checks: false, ..read.clone() };
        kinds.extend(new_triggers(&settled, &assist.handled_keys).into_iter().map(|t| t.kind));
    }
    let has = |kind| kinds.contains(&kind);
    Repairs {
        works: attempt.is_some(),
        check: has(AssistTriggerKind::FailedCheck),
        conflict: has(AssistTriggerKind::Conflict),
        behind: has(AssistTriggerKind::BaseMoved),
    }
}

/// AWK-FR-DZHY: why a run with no attempt waits, from the last read.
pub(super) fn wait_reason_of(read: &PullRequestRead) -> AssistWaitReason {
    if !read.failed_checks.is_empty() {
        AssistWaitReason::CheckFailed
    } else if read.mergeable == Some(false) {
        AssistWaitReason::HasConflict
    } else if read.changes_requested {
        AssistWaitReason::ChangesRequested
    } else if read.author_checks {
        AssistWaitReason::CheckNeedsAuthor
    } else if read.pending_checks {
        AssistWaitReason::WaitsForChecks
    } else if read.unreadable_checks {
        AssistWaitReason::ChecksUnreadable
    } else if read.behind {
        AssistWaitReason::BranchBehind
    } else if read.blocked && read.approvals == 0 {
        AssistWaitReason::WaitsForReview
    } else {
        AssistWaitReason::WaitsForMerge
    }
}

/// AWK-FR-DZHY: why a run waits. A current attempt is named first, except a clean
/// update, on which no agent works.
pub(super) fn wait_reason(run: &GraduationRun) -> AssistWaitReason {
    if let Some(attempt) = run.attempt().filter(|a| a.ending.is_none() && !a.clean_update) {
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

    // AWK-FR-JXCD, AWK-FR-MPSU, AWK-FR-RNQB, AWK-FR-DZHY, AWK-FR-QRUZ,
    // AWK-FR-AGWF, AWK-FR-EABR, AWK-FR-ABAJ: which states of a
    // read ask for work, with which keys, and why the run then waits.
    #[test]
    fn a_read_names_its_triggers_their_keys_and_the_wait_reason() {
        use AssistWaitReason as W;
        let failed = || vec![check("a"), check("b")];
        let both = vec!["check:h:a", "check:h:b"];
        let cases: Vec<(PullRequestRead, Vec<&str>, W)> = vec![
            (read(), vec![], W::WaitsForMerge),
            (PullRequestRead { pending_checks: true, ..read() }, vec![], W::WaitsForChecks),
            (PullRequestRead { mergeable: None, ..read() }, vec![], W::WaitsForMerge),
            (PullRequestRead { blocked: true, ..read() }, vec![], W::WaitsForReview),
            (PullRequestRead { blocked: true, approvals: 1, ..read() }, vec![], W::WaitsForMerge),
            (PullRequestRead { failed_checks: failed(), ..read() }, both.clone(), W::CheckFailed),
            // A pending commit status does not delay the attempt.
            (
                PullRequestRead { failed_checks: failed(), pending_checks: true, ..read() },
                both,
                W::CheckFailed,
            ),
            (
                PullRequestRead {
                    failed_checks: failed(),
                    pending_checks: true,
                    running_checks: true,
                    ..read()
                },
                vec![],
                W::CheckFailed,
            ),
            (PullRequestRead { author_checks: true, ..read() }, vec![], W::CheckNeedsAuthor),
            (PullRequestRead { unreadable_checks: true, ..read() }, vec![], W::ChecksUnreadable),
            (
                PullRequestRead { unreadable_checks: true, blocked: true, ..read() },
                vec![],
                W::ChecksUnreadable,
            ),
            (
                PullRequestRead { mergeable: Some(false), behind: true, ..read() },
                vec!["conflict:h:t", "base:h:t"],
                W::HasConflict,
            ),
            (PullRequestRead { behind: true, ..read() }, vec!["base:h:t"], W::BranchBehind),
            (PullRequestRead { changes_requested: true, ..read() }, vec![], W::ChangesRequested),
            // A check that runs delays the failed checks alone.
            (
                PullRequestRead {
                    failed_checks: failed(),
                    running_checks: true,
                    mergeable: Some(false),
                    ..read()
                },
                vec!["conflict:h:t"],
                W::CheckFailed,
            ),
            // AWK-FR-ABAJ, AWK-FR-DZHY: the order of the reasons.
            (
                PullRequestRead { unreadable_checks: true, failed_checks: failed(), ..read() },
                vec!["check:h:a", "check:h:b"],
                W::CheckFailed,
            ),
            (
                PullRequestRead { unreadable_checks: true, pending_checks: true, ..read() },
                vec![],
                W::WaitsForChecks,
            ),
            (
                PullRequestRead { author_checks: true, pending_checks: true, ..read() },
                vec![],
                W::CheckNeedsAuthor,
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

    // AWK-FR-DZHY: the current attempt is named first, except a clean update, else
    // what the read shows.
    #[test]
    fn a_current_attempt_names_the_wait_reason() {
        use AssistTriggerKind::{BaseMoved, Conflict, FailedCheck};
        use AssistWaitReason as W;
        use GraduationRunState::{Queued, Working};
        let shown = PullRequestRead { pending_checks: true, ..read() };
        let stopped = Some(AssistActionKind::Stopped);
        for (state, kinds, prepared, clean_update, ending, expected) in [
            (Queued, vec![FailedCheck], false, false, None, W::WaitsForAgent),
            (Working, vec![Conflict, FailedCheck], true, false, None, W::AgentFixingCheck),
            (Working, vec![BaseMoved, Conflict], true, false, None, W::AgentFixingConflict),
            (Queued, vec![BaseMoved], true, false, None, W::AgentUpdatingBranch),
            (Queued, vec![BaseMoved], true, true, None, W::WaitsForChecks),
            (Working, vec![BaseMoved], true, false, stopped, W::WaitsForChecks),
        ] {
            let mut run = GraduationRun::new_for_test("g1", "d1", "2026-11-10T09:00:00Z");
            assert_eq!(wait_reason(&run), W::CreatingPullRequest);
            run.state = state;
            run.pull_request = Some(RunPullRequest {
                number: 7,
                url: String::new(),
                state: PullRequestState::Open,
                head: "h".into(),
                base: "main".into(),
                created_at: String::new(),
                state_checked_at: String::new(),
            });
            let assist = run.assist.get_or_insert_default();
            assist.read = Some(shown.clone());
            let trigger = |kind| AssistTrigger { kind, key: String::new() };
            let triggers = kinds.into_iter().map(trigger).collect();
            assist.attempt = Some(AssistAttempt {
                triggers,
                prepared,
                clean_update,
                ending,
                ..Default::default()
            });
            assert_eq!(wait_reason(&run), expected);
        }
    }
}
