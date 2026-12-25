//! FMR-FR-FWGM to FMR-FR-SBHQ: what keeps the pull request of a run from a
//! merge, from the run record and the last read of the watch alone. Pure: it
//! reads no file and contacts no network. A fact that is not known is a reason.

use crate::graduation::{
    repairs_of, BehaviorState, GraduationRun, PullRequestRead, PullRequestState, Repairs,
    ReviewOutcome,
};

use super::model::{MergeFinding, MergeReason as R, ReasonLine};

/// The words of `mergeable_state` with which GitHub lets a merge through.
/// `unstable` is a check that is not required, which the checks decide here.
const OPEN_WORDS: [&str; 3] = ["clean", "has_hooks", "unstable"];

pub fn finding_of(run: &GraduationRun) -> MergeFinding {
    let mut out = MergeFinding::default();
    let mut add = |code: R, detail: Option<String>| out.reasons.push(ReasonLine { code, detail });
    let held = match &run.pull_request {
        None => {
            add(R::NoPullRequest, None);
            return out;
        }
        Some(held) => held,
    };
    if held.state == PullRequestState::Closed {
        add(R::PullRequestClosed, None);
        return out;
    }
    // GRL-FR-VIAT: the newest pass with a verdict.
    let verdict = run.observability.passes.iter().rev().find_map(|pass| pass.verdict);
    if verdict != Some(ReviewOutcome::Ready) {
        add(R::ReviewNotReady, None);
    }
    let unclear = run.behaviors.iter().filter(|b| b.state == BehaviorState::NotClear).count();
    if unclear > 0 {
        add(R::BehaviorUnclear, Some(unclear.to_string()));
    }
    let assist = run.assist.as_ref();
    // FMR-FR-SBHQ: no read yet.
    let Some(read) = assist.and_then(|a| a.read.as_ref()) else {
        add(R::MergeabilityUnknown, None);
        return out;
    };
    let repairs = repairs_of(run);
    if repairs.works {
        add(R::AssistanceWorks, None);
    }
    reasons_of_read(read, repairs, &mut add);
    if run.pushed_head.as_deref() != Some(read.head_sha.as_str()) {
        add(R::HeadMoved, None);
    }
    out.head = Some(read.head_sha.clone()).filter(|head| !head.is_empty());
    out
}

fn reasons_of_read(
    read: &PullRequestRead,
    repairs: Repairs,
    add: &mut impl FnMut(R, Option<String>),
) {
    // FMR-FR-RXVB: what assisted work repairs is no act of the author.
    let repairable = |repaired: bool, code: R| if repaired { R::AssistanceWorks } else { code };
    let mut explained = false;
    if !read.failed_checks.is_empty() {
        let names: Vec<&str> = read.failed_checks.iter().map(|c| c.name.as_str()).collect();
        // A check name is the text of another application: one short line.
        let names: String = names
            .join(", ")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(200)
            .collect();
        add(repairable(repairs.check, R::CheckFailed), Some(names));
        explained = true;
    }
    // AWK-FR-EABR: a check that no change of the branch repairs.
    if read.author_checks {
        add(R::CheckFailed, None);
        explained = true;
    }
    if read.pending_checks || read.running_checks {
        add(R::ChecksPending, None);
        explained = true;
    }
    if read.unreadable_checks || read.checks_cut {
        add(R::ChecksUnreadable, None);
    } else if read.check_count == 0 {
        add(R::NoChecks, None);
    }
    if read.changes_requested {
        add(R::ChangesRequested, None);
        explained = true;
    }
    match read.mergeable {
        Some(false) => {
            add(repairable(repairs.conflict, R::Conflict), None);
            explained = true;
        }
        None => add(R::MergeabilityUnknown, None),
        Some(true) => {}
    }
    if read.behind {
        add(repairable(repairs.behind, R::BranchBehind), None);
        explained = true;
    }
    // GitHub blocks a merge also for a check or a review that a reason above
    // names, so the block is a reason of its own only where nothing explains it.
    let open = OPEN_WORDS.contains(&read.merge_state.as_str());
    if !open && !explained && read.mergeable == Some(true) {
        let unknown = matches!(read.merge_state.as_str(), "" | "unknown");
        add(if unknown { R::MergeabilityUnknown } else { R::BlockedByGithub }, None);
    }
}
