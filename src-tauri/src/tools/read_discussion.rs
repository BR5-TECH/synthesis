//! `read_discussion` (`MRT-memory-tools.md` MRT-FR-JCTE to MRT-FR-NJWT): an agent
//! reads another discussion of the project, and what the author decided there.

pub mod proposal_states;

#[cfg(test)]
mod tests;

use rig::tool::{ToolErrorKind, ToolExecutionError};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, Runtime};

use self::proposal_states::{ProposalView, Standings};
use super::{log_tool_success, TOOL_DOMAINS};
use crate::agent_conversations::OwnedRoots;
use crate::comments::{self, DiscussionTarget, FactorySurface, Participant};
use crate::log_fields;
use crate::logging::{self, LogSink, BUFFER};

pub const READ_DISCUSSION: &str = "read_discussion";

/// MRT contract surface `Target`: what a discussion is about.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Target {
    Change {
        change_id: String,
    },
    Artifact {
        path: String,
    },
    OpenspecChange {
        stream_id: String,
        change: String,
    },
    Map,
    Project,
    Factory {
        surface: FactorySurface,
        #[serde(skip_serializing_if = "Option::is_none")]
        subject: Option<String>,
    },
    Note {
        note_id: String,
    },
    Document {
        document_id: String,
    },
}

impl From<&DiscussionTarget> for Target {
    fn from(target: &DiscussionTarget) -> Self {
        match target.clone() {
            DiscussionTarget::Draft { draft_id } => Target::Change { change_id: draft_id },
            DiscussionTarget::Artifact { artifact_id } => Target::Artifact { path: artifact_id },
            DiscussionTarget::Change { stream_id, change } => {
                Target::OpenspecChange { stream_id, change }
            }
            DiscussionTarget::Map => Target::Map,
            DiscussionTarget::Project => Target::Project,
            DiscussionTarget::Factory { surface, subject } => Target::Factory { surface, subject },
            DiscussionTarget::Note { note_id } => Target::Note { note_id },
            DiscussionTarget::Document { document_id } => Target::Document { document_id },
        }
    }
}

/// The refusals of the tool: a stable code for the log and a fixed text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub code: &'static str,
    message: &'static str,
    kind: ToolErrorKind,
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.message)
    }
}

impl std::error::Error for Refusal {}

const fn refusal(code: &'static str, kind: ToolErrorKind, message: &'static str) -> Refusal {
    Refusal { code, message, kind }
}

const UNKNOWN_DISCUSSION: Refusal = refusal(
    "unknown_discussion",
    ToolErrorKind::NotFound,
    "No discussion has this id.",
);
const UNKNOWN_COMMENT: Refusal = refusal(
    "unknown_comment",
    ToolErrorKind::NotFound,
    "The discussion has no comment with this `after_comment_id`. Read the discussion without it.",
);
/// The tool, for the agent of one turn.
pub struct ReadDiscussionTool<R: Runtime> {
    app: AppHandle<R>,
    roots: OwnedRoots,
}

impl<R: Runtime> ReadDiscussionTool<R>
where
    AppHandle<R>: LogSink + Clone + Send + Sync + 'static,
{
    fn read(&self, args: ReadArgs) -> Result<ReadOutput, Refusal> {
        let discussion = comments::read_discussion_by_id(
            &self.roots.store,
            &self.roots.worktree,
            &args.discussion_id,
        )
        .ok_or(UNKNOWN_DISCUSSION)?;
        // MRT-FR-DIOB.
        let from = match &args.after_comment_id {
            Some(after) => {
                let at = discussion.comments.iter().position(|c| c.id == *after);
                at.ok_or(UNKNOWN_COMMENT)? + 1
            }
            None => 0,
        };
        let standings = Standings::of(&self.app, &self.roots, &discussion);
        let read = discussion.comments[from..].iter().map(|comment| {
            let (proposals, attachments) = standings.read(comment);
            let (author, author_kind) = match &comment.author {
                Participant::Agent { handle, .. } => (handle.clone(), "agent"),
                Participant::Human { login, .. } => (login.clone(), "person"),
            };
            CommentView {
                id: comment.id.clone(),
                author,
                author_kind,
                created_at: comment.created_at.clone(),
                text: comment.body.clone(),
                proposals,
                attachments,
            }
        });
        Ok(ReadOutput {
            comments: read.collect(),
            target: Target::from(&discussion.target),
            resolved: discussion.resolved,
            id: discussion.id.clone(),
        })
    }
}

/// MRT-FR-IECV.
#[derive(Clone, Debug, Deserialize)]
pub struct ReadArgs {
    pub discussion_id: String,
    #[serde(default)]
    pub after_comment_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CommentView {
    pub id: String,
    pub author: String,
    pub author_kind: &'static str,
    pub created_at: String,
    pub text: String,
    pub proposals: Vec<ProposalView>,
    pub attachments: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ReadOutput {
    pub id: String,
    pub target: Target,
    pub resolved: bool,
    pub comments: Vec<CommentView>,
}

impl<R: Runtime> rig::tool::PortableTool for ReadDiscussionTool<R>
where
    AppHandle<R>: LogSink + Clone + Send + Sync + 'static,
{
    const NAME: &'static str = READ_DISCUSSION;
    type Args = ReadArgs;
    type Output = ReadOutput;
    type Error = Refusal;

    fn description(&self) -> String {
        "Read one discussion: its comments, and the state of each proposal in it. Use it to learn what the author decided about your proposals. The author decides when they want to, so a proposal can wait for a long time. A run start proposal is `closed` when its items are not ready any more: read the Factory state to see if the author started them.".to_string()
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "discussion_id": { "type": "string", "description": "The id of the discussion." },
                "after_comment_id": { "type": "string", "description": "Give only the comments after this one." },
            },
            "required": ["discussion_id"],
        })
    }

    fn map_error(&self, error: Refusal) -> ToolExecutionError {
        ToolExecutionError::new(error.kind, error.message)
            .with_retryable(true)
            .with_code(error.code)
    }

    fn call(
        &self,
        arguments: ReadArgs,
    ) -> impl std::future::Future<Output = Result<ReadOutput, Refusal>> + Send {
        let outcome = self.read(arguments);
        // MRT-FR-OKCL.
        match &outcome {
            Ok(_) => log_tool_success(&self.app, &BUFFER, READ_DISCUSSION, log_fields! {}),
            Err(refusal) => logging::log_warn(
                &self.app,
                &BUFFER,
                &TOOL_DOMAINS,
                "tool call refused",
                log_fields! {
                    "tool" => READ_DISCUSSION, "reason" => refusal.code, "retryable" => true,
                },
            ),
        }
        std::future::ready(outcome)
    }
}

/// MRT-FR-JCTE: `read_discussion` for a turn of the application.
pub fn read_tool<R: Runtime>(app: &AppHandle<R>, roots: &OwnedRoots) -> rig::tool::DynamicTool
where
    AppHandle<R>: LogSink + Clone + Send + Sync + 'static,
{
    let tool = ReadDiscussionTool { app: app.clone(), roots: roots.clone() };
    crate::agent_conversations::tool_wiring::erase_tool(tool)
}
