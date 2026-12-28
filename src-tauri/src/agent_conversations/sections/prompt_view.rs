//! A prompt proposal's hunk in the shape a task's hunk renders from
//! (`AGC-agent-conversations.md` AGC-FR-DKHT).

/// AGC-FR-DKHT: a prompt proposal's hunk in the shape a task's renders from,
/// so the two read identically in a turn's input.
pub(in crate::agent_conversations) fn prompt_change_view(
    change: crate::prompt_proposals::PromptProposalChange,
) -> crate::task_proposals::ProposalChange {
    use crate::prompt_proposals::HunkState as Prompt;
    use crate::task_proposals::hunks::HunkState as Task;
    crate::task_proposals::ProposalChange {
        id: change.id,
        kind: change.kind,
        state: match change.state {
            Prompt::Pending => Task::Pending,
            Prompt::Accepted => Task::Accepted,
            Prompt::Rejected => Task::Rejected,
            Prompt::Discussing => Task::Discussing,
            Prompt::Withdrawn => Task::Withdrawn,
        },
        before: change.before,
        after: change.after,
        diagram: change.diagram,
    }
}
