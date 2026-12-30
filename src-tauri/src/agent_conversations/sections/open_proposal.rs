//! The open proposal at the end of `discussion_history`
//! (`AGC-agent-conversations.md` AGC-FR-EPNB, AGC-FR-TCCV).
//!
//! The author names a change by its place ("the second change"), and the
//! agent maps that place to a hunk id for `decide_task_changes` or
//! `decide_prompt_changes`. So the history ends with every hunk of the open
//! proposal, in proposal order, each with its id, its place, its stored state,
//! and a bounded excerpt of its text.

use super::*;

/// AGC-FR-EPNB: the bound on each excerpt, in characters.
pub(in crate::agent_conversations) const OPEN_PROPOSAL_EXCERPT_MAX_CHARS: usize = 200;

/// One hunk of the open proposal, as the rendering reads it.
struct OpenHunk {
    id: String,
    state: &'static str,
    withdrawn: bool,
    before: String,
    after: String,
    /// AGC-FR-DKHT: the kind of a diagram hunk, named so the agent updates it
    /// with the diagram tool. `None` for a text hunk.
    diagram: Option<&'static str>,
}

/// AGC-FR-TCCV: the open proposal of the target, read through
/// `read_proposal_changes` (DCP-FR-HNWD) on a task target and through
/// `read_prompt_proposal_changes` (PCP-FR-LQLT) on an artifact target. Both
/// reads run no reconciliation and write nothing (CVL-FR-09).
fn open_hunks(roots: Roots<'_>, target: &DiscussionTarget) -> Option<(String, Vec<OpenHunk>)> {
    match target {
        DiscussionTarget::Task { task_id } => {
            let open = crate::task_proposals::pending_for(roots.synthesis, task_id)?;
            let proposal = crate::task_proposals::read_proposal_changes(roots.synthesis, task_id)
                .ok()?
                .into_iter()
                .find(|proposal| proposal.id == open.id)?;
            let hunks = proposal.changes.into_iter().map(open_hunk).collect();
            Some((proposal.path, hunks))
        }
        DiscussionTarget::Artifact { artifact_id } => {
            let open = crate::prompt_proposals::pending_for(roots.store, artifact_id)?;
            let proposal = crate::prompt_proposals::read_prompt_proposal_changes(
                roots.worktree,
                roots.store,
                &open.id,
            )?;
            let hunks =
                proposal.changes.into_iter().map(|c| open_hunk(prompt_change_view(c))).collect();
            Some((proposal.path, hunks))
        }
        // CVL-FR-EAIL: a document has no proposal.
        DiscussionTarget::Note { .. }
        | DiscussionTarget::Map
        | DiscussionTarget::Project
        | DiscussionTarget::Document { .. }
        | DiscussionTarget::Factory { .. } => None,
        // CEP-FR-XXMW: the change's pending proposal, each hunk with its path.
        DiscussionTarget::Change { stream_id, change } => {
            let open =
                crate::change_proposals::pending_change_proposal(roots.store, stream_id, change)?;
            let proposal =
                crate::change_proposals::read_change_proposal_changes(roots.store, &open.id)?;
            let hunks =
                proposal.changes.into_iter().map(|c| open_hunk(change_hunk_view(c))).collect();
            Some((change_label(change), hunks))
        }
    }
}

fn open_hunk(change: crate::task_proposals::ProposalChange) -> OpenHunk {
    use crate::task_proposals::hunks::HunkState;
    // AGC-FR-EPNB: the **stored** state, so a held hunk reads as discussing.
    let state = match change.state {
        HunkState::Pending => "pending",
        HunkState::Accepted => "accepted",
        HunkState::Rejected => "rejected",
        HunkState::Discussing => "discussing",
        HunkState::Withdrawn => "withdrawn",
    };
    OpenHunk {
        id: change.id,
        state,
        withdrawn: change.state == HunkState::Withdrawn,
        before: change.before,
        after: change.after,
        diagram: change.diagram.then(|| kind_label(change.kind, true)),
    }
}

/// AGC-FR-EPNB: at most 200 characters of one text, on one line.
fn bounded_excerpt(text: &str) -> String {
    let folded = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if folded.chars().count() <= OPEN_PROPOSAL_EXCERPT_MAX_CHARS {
        return format!("\"{folded}\"");
    }
    let kept: String = folded.chars().take(OPEN_PROPOSAL_EXCERPT_MAX_CHARS - 1).collect();
    format!("\"{kept}…\"")
}

/// AGC-FR-EPNB: the text that ends `discussion_history`, or `None` where the
/// target holds no open proposal.
///
/// The place is counted from 1 over the hunks that are not withdrawn, as the
/// review counter counts (DCR-FR-11, DDC-FR-MDCX). A withdrawn hunk is listed
/// with no place.
///
/// AGC-FR-MATQ: the text has at most `max_chars` characters. The
/// hunks stand in proposal order while they fit, and a line that counts the
/// rest ends the text. The opening line always stands.
pub(in crate::agent_conversations) fn open_proposal_text_within(
    roots: Roots<'_>,
    target: &DiscussionTarget,
    max_chars: usize,
) -> Option<String> {
    let (path, hunks) = open_hunks(roots, target)?;
    Some(rendered(&path, hunks, max_chars))
}

/// AGC-FR-KSWV: the most proposals that the Dashboard conversation carries into a
/// turn.
const CARRIED_PROPOSALS: usize = 3;

/// AGC-FR-KSWV: the files with an open proposal that a comment of the Dashboard
/// conversation holds, the newest first.
pub(in crate::agent_conversations) fn carried_proposals(
    roots: Roots<'_>,
    thread: &Discussion,
) -> Vec<DiscussionTarget> {
    let mut open: Vec<DiscussionTarget> = Vec::new();
    if !thread.is_floor() {
        return open;
    }
    let mut seen = std::collections::HashSet::new();
    let attachments = thread.comments.iter().rev().flat_map(|c| c.attachments.iter().rev());
    for attachment in attachments {
        let comments::Attachment::PromptProposal { proposal_id, artifact_id, .. } = attachment
        else {
            continue;
        };
        if !seen.insert(proposal_id) {
            continue;
        }
        let pending = crate::prompt_proposals::pending_for(roots.store, artifact_id);
        if pending.is_some_and(|p| p.id == *proposal_id) {
            open.push(DiscussionTarget::Artifact { artifact_id: artifact_id.clone() });
        }
        if open.len() == CARRIED_PROPOSALS {
            break;
        }
    }
    open
}

/// AGC-FR-EPNB, AGC-FR-KSWV: the open proposals of `targets`, together in at most
/// `max_chars` characters. Each one gets an equal part of what is left.
pub(in crate::agent_conversations) fn open_proposals_text_within(
    roots: Roots<'_>,
    targets: &[DiscussionTarget],
    max_chars: usize,
) -> Option<String> {
    let mut text = String::new();
    for (index, target) in targets.iter().enumerate() {
        let left = max_chars.saturating_sub(text.chars().count());
        let share = left / (targets.len() - index);
        text.extend(open_proposal_text_within(roots, target, share));
    }
    (!text.is_empty()).then_some(text)
}

fn rendered(path: &str, hunks: Vec<OpenHunk>, max_chars: usize) -> String {
    let mut text = format!(
        "\nThe open proposal to {path}, every edit in proposal order. When the author names an edit by its place, it is the edit with that place:\n"
    );
    let total = hunks.len();
    let mut place = 0;
    for (index, hunk) in hunks.into_iter().enumerate() {
        let mut line = if hunk.withdrawn {
            format!("  no place — id {} — {}", hunk.id, hunk.state)
        } else {
            format!("  place {} — id {} — {}", place + 1, hunk.id, hunk.state)
        };
        // AGC-FR-DKHT: a diagram hunk names its kind.
        if let Some(label) = hunk.diagram {
            line.push_str(&format!(" — {label}"));
        }
        if !hunk.before.is_empty() {
            line.push_str(&format!(" — changes: {}", bounded_excerpt(&hunk.before)));
        }
        if !hunk.after.is_empty() {
            line.push_str(&format!(" — offers: {}", bounded_excerpt(&hunk.after)));
        }
        line.push('\n');
        // The room of the closing count stays free while a hunk is still left
        // after this one.
        let rest = total - index - 1;
        let reserve = if rest > 0 { more_changes_line(rest).chars().count() } else { 0 };
        let used = text.chars().count();
        if used.saturating_add(line.chars().count()).saturating_add(reserve) > max_chars {
            text.push_str(&more_changes_line(total - index));
            return text;
        }
        if !hunk.withdrawn {
            place += 1;
        }
        text.push_str(&line);
    }
    text
}

/// AGC-FR-MATQ: the line that counts the hunks a bounded proposal left out.
fn more_changes_line(count: usize) -> String {
    format!("  …and {count} more edits.\n")
}

#[cfg(test)]
mod tests;
