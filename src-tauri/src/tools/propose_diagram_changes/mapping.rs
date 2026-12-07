//! The refusals of the two proposal modules, in the terms of this tool
//! (PDM-FR-UITL, PDM-FR-BWOH, PDM-FR-RNUS).

use super::*;

/// PDM-FR-RNUS: which hunks of a call are additions, by place. The refusal of
/// a lost or an ambiguous anchor names `after_text` for an addition and
/// `before` for a change and a removal, so the model corrects the field it
/// sent.
pub(super) struct Additions(Vec<bool>);

impl Additions {
    pub(super) fn of_hunks(hunks: &[ProposedHunk]) -> Self {
        Additions(hunks.iter().map(|hunk| hunk.kind == HunkKind::Add).collect())
    }

    pub(super) fn of_entries(entries: &[UpdateEntry]) -> Self {
        Additions(
            entries
                .iter()
                .map(|entry| match entry {
                    UpdateEntry::Change { hunk, .. } | UpdateEntry::Add(hunk) => {
                        hunk.kind == HunkKind::Add
                    }
                    UpdateEntry::Withdraw { .. } => false,
                })
                .collect(),
        )
    }

    /// The message for the hunk at the one-based place `at`, for an anchor
    /// that the file does not hold.
    fn not_found(&self, at: usize) -> &'static str {
        if self.is_addition(at) {
            ADDITION_ANCHOR_NOT_FOUND
        } else {
            DIAGRAM_NOT_FOUND
        }
    }

    /// The same, for an anchor that the file holds more than once.
    fn not_unique(&self, at: usize) -> &'static str {
        if self.is_addition(at) {
            ADDITION_ANCHOR_NOT_UNIQUE
        } else {
            DIAGRAM_NOT_UNIQUE
        }
    }

    fn is_addition(&self, at: usize) -> bool {
        at.checked_sub(1).and_then(|index| self.0.get(index)).copied().unwrap_or(false)
    }
}

pub(super) fn draft_record_refusal(
    refusal: draft_proposals::RecordRefusal,
    additions: &Additions,
) -> ToolRefusal {
    use draft_proposals::RecordRefusal as R;
    let place = |message, at, of| ToolRefusal::InvalidDiagramAt { message, at, of };
    match refusal {
        R::ProposalPending => ToolRefusal::ProposalPending,
        R::PathMissing => ToolRefusal::ProposalPathMissing,
        R::NoChange => ToolRefusal::InvalidArguments(PROPOSAL_NO_CHANGE),
        R::NoHunks => ToolRefusal::InvalidArguments(PROPOSAL_NO_HUNKS),
        R::HunkAnchorLost { at, of } => place(additions.not_found(at), at, of),
        R::HunkAmbiguous { at, of } => place(additions.not_unique(at), at, of),
        R::HunkOverlap { at, of } => place(PROPOSAL_HUNKS_OVERLAP, at, of),
        // A diagram hunk is the change of a diagram, so the guard of the text
        // tools never refuses it (PDC-FR-JJTZ). Mapped for completeness.
        R::HunkInsideDiagram { at, of } => place(PROPOSAL_HUNKS_OVERLAP, at, of),
        R::HunkContextTooLong { at, of, side } => place(context_too_long(side), at, of),
        R::ThreadResolved => ToolRefusal::ProposalConversationResolved,
        R::NotRecorded => ToolRefusal::ProposalNotRecorded,
    }
}

pub(super) fn prompt_record_refusal(
    refusal: prompt_proposals::RecordRefusal,
    additions: &Additions,
) -> ToolRefusal {
    use prompt_proposals::RecordRefusal as R;
    let place = |message, at, of| ToolRefusal::InvalidDiagramAt { message, at, of };
    match refusal {
        R::ProposalPending => ToolRefusal::PromptProposalPending,
        R::ArtifactNotFound => ToolRefusal::PromptProposalPathMissing,
        R::NotAPromptArtifact => ToolRefusal::NotAPromptArtifact,
        R::NoChange => ToolRefusal::InvalidArguments(PROPOSAL_NO_CHANGE),
        R::NoHunks => ToolRefusal::InvalidArguments(PROPOSAL_NO_HUNKS),
        R::HunkAnchorLost { at, of } => place(additions.not_found(at), at, of),
        R::HunkAmbiguous { at, of } => place(additions.not_unique(at), at, of),
        R::HunkOverlap { at, of } => place(PROPOSAL_HUNKS_OVERLAP, at, of),
        // A diagram hunk is the change of a diagram, so the guard of the text
        // tools never refuses it (PDC-FR-JJTZ). Mapped for completeness.
        R::HunkInsideDiagram { at, of } => place(PROPOSAL_HUNKS_OVERLAP, at, of),
        R::HunkContextTooLong { at, of, side } => place(context_too_long(side), at, of),
        R::ThreadResolved => ToolRefusal::ProposalConversationResolved,
        R::NotRecorded => ToolRefusal::ProposalNotRecorded,
    }
}

/// PDM-FR-UITL: a join sends its hunks to the update path as `add` entries, and
/// a refusal of one of them is about a diagram change of `diagrams`. It names
/// that place, as a recording names it, and not the place of an update.
pub(super) fn as_diagram_place(refusal: ToolRefusal) -> ToolRefusal {
    match refusal {
        ToolRefusal::InvalidUpdateAt { message, at, of } => {
            ToolRefusal::InvalidDiagramAt { message, at, of }
        }
        other => other,
    }
}

/// The refusal of one entry of `updates`, with its place (PDM-FR-BWOH).
pub(super) fn entry_refusal(message: &'static str, at: usize, of: usize) -> ToolRefusal {
    ToolRefusal::InvalidUpdateAt { message, at, of }
}

pub(super) fn draft_update_refusal(
    refusal: draft_proposals::UpdateRefusal,
    additions: &Additions,
) -> ToolRefusal {
    use draft_proposals::UpdateRefusal as R;
    match refusal {
        R::NoOpenProposal => ToolRefusal::InvalidArguments(NO_OPEN_PROPOSAL),
        R::NoUpdates => ToolRefusal::InvalidArguments(UPDATE_NONE),
        R::PathMissing => ToolRefusal::ProposalPathMissing,
        R::HunkNotFound { at, of } => entry_refusal(UPDATE_NO_SUCH_CHANGE, at, of),
        R::HunkSubjectMismatch { at, of } => entry_refusal(CHANGE_IS_TEXT, at, of),
        R::HunkNotUpdatable { at, of } => entry_refusal(UPDATE_CHANGE_SETTLED, at, of),
        R::HunkNamedTwice { at, of } => entry_refusal(UPDATE_NAMED_TWICE, at, of),
        R::NoChange { at, of } => entry_refusal(PROPOSAL_NO_CHANGE, at, of),
        R::HunkAnchorLost { at, of } => entry_refusal(additions.not_found(at), at, of),
        R::HunkAmbiguous { at, of } => entry_refusal(additions.not_unique(at), at, of),
        R::HunkOverlap { at, of } => entry_refusal(PROPOSAL_HUNKS_OVERLAP, at, of),
        // As for a recording: never reached by a diagram hunk.
        R::HunkInsideDiagram { at, of } => entry_refusal(PROPOSAL_HUNKS_OVERLAP, at, of),
        R::HunkContextTooLong { at, of, side } => entry_refusal(context_too_long(side), at, of),
        R::ThreadResolved => ToolRefusal::ProposalConversationResolved,
        R::NotRecorded => ToolRefusal::ProposalNotRecorded,
    }
}

pub(super) fn prompt_update_refusal(
    refusal: prompt_proposals::UpdateRefusal,
    additions: &Additions,
) -> ToolRefusal {
    use prompt_proposals::UpdateRefusal as R;
    match refusal {
        R::NoOpenProposal => ToolRefusal::InvalidArguments(NO_OPEN_PROPOSAL),
        R::NoUpdates => ToolRefusal::InvalidArguments(UPDATE_NONE),
        R::ArtifactNotFound => ToolRefusal::PromptProposalPathMissing,
        R::NotAPromptArtifact => ToolRefusal::NotAPromptArtifact,
        R::HunkNotFound { at, of } => entry_refusal(UPDATE_NO_SUCH_CHANGE, at, of),
        R::HunkSubjectMismatch { at, of } => entry_refusal(CHANGE_IS_TEXT, at, of),
        R::HunkNotUpdatable { at, of } => entry_refusal(UPDATE_CHANGE_SETTLED, at, of),
        R::HunkNamedTwice { at, of } => entry_refusal(UPDATE_NAMED_TWICE, at, of),
        R::NoChange { at, of } => entry_refusal(PROPOSAL_NO_CHANGE, at, of),
        R::HunkAnchorLost { at, of } => entry_refusal(additions.not_found(at), at, of),
        R::HunkAmbiguous { at, of } => entry_refusal(additions.not_unique(at), at, of),
        R::HunkOverlap { at, of } => entry_refusal(PROPOSAL_HUNKS_OVERLAP, at, of),
        // As for a recording: never reached by a diagram hunk.
        R::HunkInsideDiagram { at, of } => entry_refusal(PROPOSAL_HUNKS_OVERLAP, at, of),
        R::HunkContextTooLong { at, of, side } => entry_refusal(context_too_long(side), at, of),
        R::ThreadResolved => ToolRefusal::ProposalConversationResolved,
        R::NotRecorded => ToolRefusal::ProposalNotRecorded,
    }
}
