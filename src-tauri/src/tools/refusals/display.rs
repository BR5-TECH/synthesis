//! The message of each refusal, as the model reads it (TLC-FR-09).
//!
//! The text is the tool's own: plain sentences that name the cause and the
//! correction. A message carries a value from the model only where the spec of
//! the tool asks for it, and then bounded.

use super::*;

impl std::fmt::Display for ToolRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ToolRefusal::NoProjectOpen => f.write_str(NO_PROJECT_OPEN),
            ToolRefusal::InvalidArguments(message) => f.write_str(message),
            ToolRefusal::InvalidArgumentsAt { message, at, of } => {
                write!(f, "Edit {at} of {of}: {message}")
            }
            // PPC-FR-TOFM: the path is the model's own, bounded, so that it knows
            // which entry of `documents` to correct.
            ToolRefusal::InDocument { path, refusal } => {
                let path: String = path.chars().take(200).collect();
                write!(f, "`{path}`: {refusal}")
            }
            ToolRefusal::InvalidUpdateAt { message, at, of } => {
                write!(f, "Update {at} of {of}: {message}")
            }
            ToolRefusal::InvalidDiagramAt { message, at, of } => {
                write!(f, "Diagram edit {at} of {of}: {message}")
            }
            ToolRefusal::InvalidSurface { rule, component_id, property, expected } => {
                let bound = |text: &str| text.chars().take(100).collect::<String>();
                write!(f, "The panel is not valid: {rule}")?;
                if let Some(id) = component_id {
                    write!(f, " at component `{}`", bound(id))?;
                }
                if let Some(property) = property.as_deref().filter(|p| !p.is_empty()) {
                    write!(f, ", property `{}`", bound(property))?;
                }
                write!(f, ". Expected {expected}. Fix it and call again.")
            }
            ToolRefusal::BrokenDiagram { place, lines } => write!(
                f,
                "A diagram in the {place} does not draw.\n{lines}\nCorrect it, or leave it out, and call again."
            ),
            ToolRefusal::NotValidMermaid { error, at, of, update } => {
                let place = if *update { "Update" } else { "Diagram edit" };
                write!(
                    f,
                    "{place} {at} of {of}: The new source is not valid Mermaid. The parser says: {error} Correct the source and call again."
                )
            }
            ToolRefusal::NotValidCalm { error, at, of, update } => {
                let place = if *update { "Update" } else { "Diagram edit" };
                write!(
                    f,
                    "{place} {at} of {of}: The new source is not a CALM document. {error} Correct the source and call again."
                )
            }
            // The number is the position this application assigned, in the order
            // the model wrote its questions — not a value it supplied.
            ToolRefusal::InvalidQuestion(message, position) => {
                write!(f, "{message} This is question {position} of the set you sent.")
            }
            ToolRefusal::SkillNotFound => f.write_str(SKILL_NOT_FOUND),
            ToolRefusal::SkillNameNotUnique => f.write_str(SKILL_NAME_NOT_UNIQUE),
            ToolRefusal::SkillUnreadable => f.write_str(SKILL_UNREADABLE),
            ToolRefusal::SkillFileNotFound => f.write_str(SKILL_FILE_NOT_FOUND),
            ToolRefusal::PathOutsideProject => f.write_str(PATH_OUTSIDE_PROJECT),
            ToolRefusal::PathThroughLink => f.write_str(PATH_THROUGH_LINK),
            ToolRefusal::FileNotFound => f.write_str(FILE_NOT_FOUND),
            ToolRefusal::PathIsFolder => f.write_str(PATH_IS_FOLDER),
            ToolRefusal::FileNotText => f.write_str(FILE_NOT_TEXT),
            ToolRefusal::ConversationResolved => f.write_str(CONVERSATION_RESOLVED),
            ToolRefusal::QuestionNotPosted => f.write_str(QUESTION_NOT_POSTED),
            ToolRefusal::QuestionSetPendingForComment => {
                f.write_str(QUESTION_SET_PENDING_FOR_COMMENT)
            }
            ToolRefusal::QuestionSetAlreadyPending => f.write_str(QUESTION_SET_ALREADY_PENDING),
            ToolRefusal::QuestionSetConversationResolved => {
                f.write_str(QUESTION_SET_CONVERSATION_RESOLVED)
            }
            ToolRefusal::QuestionSetNotRecorded => f.write_str(QUESTION_SET_NOT_RECORDED),
            ToolRefusal::NotADraftConversation => f.write_str(NOT_A_DRAFT_CONVERSATION),
            ToolRefusal::ProposalPathMissing => f.write_str(PROPOSAL_PATH_MISSING),
            ToolRefusal::ProposalPending => f.write_str(PROPOSAL_PENDING),
            ToolRefusal::ProposalConversationResolved => {
                f.write_str(PROPOSAL_CONVERSATION_RESOLVED)
            }
            ToolRefusal::ProposalNotRecorded => f.write_str(PROPOSAL_NOT_RECORDED),
            ToolRefusal::NotAnArtifactConversation => f.write_str(NOT_AN_ARTIFACT_CONVERSATION),
            ToolRefusal::NotADocumentConversation => f.write_str(NOT_A_DOCUMENT_CONVERSATION),
            ToolRefusal::PromptProposalPathMissing => f.write_str(PROMPT_PROPOSAL_PATH_MISSING),
            ToolRefusal::NotAPromptArtifact => f.write_str(NOT_A_PROMPT_ARTIFACT),
            // PPC-FR-RSDW: the path is the model's own, bounded, so that it
            // knows which file to stop proposing text changes against.
            ToolRefusal::ArchitectureFile(path) => {
                let path: String = path.chars().take(200).collect();
                write!(
                    f,
                    "`{path}` is an architecture file: one CALM diagram in whole. A text change can not reach it. Propose its changes with `propose_diagram_changes`, in a call of its own."
                )
            }
            ToolRefusal::PromptProposalPending => f.write_str(PROMPT_PROPOSAL_PENDING),
            ToolRefusal::DraftNotFound => f.write_str(DRAFT_NOT_FOUND),
            ToolRefusal::DocumentNotFound => f.write_str(DOCUMENT_NOT_FOUND),
            ToolRefusal::DocumentUnavailable => f.write_str(DOCUMENT_UNAVAILABLE),
            ToolRefusal::DocumentNoText => f.write_str(DOCUMENT_NO_TEXT),
            ToolRefusal::DraftInconsistent => f.write_str(DRAFT_INCONSISTENT),
            ToolRefusal::DraftPromptUnreadable => f.write_str(DRAFT_PROMPT_UNREADABLE),
            ToolRefusal::MeasureFileNotFound => f.write_str(MEASURE_FILE_NOT_FOUND),
            ToolRefusal::MeasureDraftInconsistent => f.write_str(MEASURE_DRAFT_INCONSISTENT),
            ToolRefusal::MeasureUnreadable => f.write_str(MEASURE_UNREADABLE),
            ToolRefusal::GraduationPathOutside => f.write_str(GRADUATION_PATH_OUTSIDE),
            ToolRefusal::GraduationFileNotFound => f.write_str(GRADUATION_FILE_NOT_FOUND),
            ToolRefusal::GraduationWorkingCopyUnavailable => {
                f.write_str(GRADUATION_WORKING_COPY_UNAVAILABLE)
            }
            ToolRefusal::NotEscalatableNow => f.write_str(NOT_ESCALATABLE_NOW),
            ToolRefusal::AlreadyEscalated => f.write_str(ALREADY_ESCALATED),
            ToolRefusal::Denied { message, .. }
            | ToolRefusal::Fixed { message, .. }
            | ToolRefusal::NotRecordedWith(message)
            | ToolRefusal::NotFoundWith(message) => f.write_str(message),
            // Every word after the fixed opening comes from `Ecosystem`, whose
            // four spellings are compiled in — so this sentence carries no path,
            // no skill name, and nothing the model sent (TLC-FR-09).
            ToolRefusal::SkillAmbiguous(ecosystems) => {
                f.write_str(SKILL_AMBIGUOUS)?;
                for (i, ecosystem) in ecosystems.iter().enumerate() {
                    if i > 0 {
                        f.write_str(", ")?;
                    }
                    f.write_str(ecosystem.as_str())?;
                }
                f.write_str(".")
            }
        }
    }
}
