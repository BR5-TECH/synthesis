//! The discussion tools of an external agent
//! (`XDT-external-discussion-tools.md`).
//!
//! An external agent has no conversation in the application. With these four
//! tools it finds or opens a discussion, posts in it, and reads what the author
//! decided. Only a connection grant serves them.

use std::sync::Arc;

use rig::tool::{ToolErrorKind, ToolExecutionError};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, Runtime};

use super::{log_tool_success, TOOL_DOMAINS};
use crate::agent_conversations::OwnedRoots;
use crate::comments::{self, Discussion, DiscussionTarget, FactorySurface, Participant, Stamp};
use crate::external_agents::proposal_states::{ProposalView, Standings};
use crate::log_fields;
use crate::logging::{self, LogSink, BUFFER};

pub const LIST_DISCUSSIONS: &str = "list_discussions";
pub const READ_DISCUSSION: &str = "read_discussion";
pub const OPEN_DISCUSSION: &str = "open_discussion";
pub const POST_COMMENT: &str = "post_comment";
/// XDT-FR-MVVA.
pub const NAMES: [&str; 4] = [LIST_DISCUSSIONS, READ_DISCUSSION, OPEN_DISCUSSION, POST_COMMENT];
/// XDT-FR-MVVA: the two that change nothing.
pub const READ_ONLY: [&str; 2] = [LIST_DISCUSSIONS, READ_DISCUSSION];

/// XDT-FR-WMED: the most discussions of one answer.
const MAX_LISTED: usize = 50;
/// XDT-FR-WMED: the most characters of a title.
const MAX_TITLE: usize = 120;
/// XDT-FR-AQNE: the most characters of a comment.
const MAX_COMMENT: usize = 20_000;

/// XDT contract surface `Target`. `note` and `document` are in answers alone.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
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
    /// XDT-FR-OARS: in answers alone.
    Project,
    Factory {
        surface: FactorySurface,
        #[serde(default, skip_serializing_if = "Option::is_none")]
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

impl From<Target> for DiscussionTarget {
    fn from(target: Target) -> Self {
        match target {
            Target::Change { change_id } => DiscussionTarget::Draft { draft_id: change_id },
            Target::Artifact { path } => DiscussionTarget::Artifact { artifact_id: path },
            Target::OpenspecChange { stream_id, change } => {
                DiscussionTarget::Change { stream_id, change }
            }
            Target::Map => DiscussionTarget::Map,
            Target::Project => DiscussionTarget::Project,
            Target::Factory { surface, subject } => DiscussionTarget::Factory { surface, subject },
            Target::Note { note_id } => DiscussionTarget::Note { note_id },
            Target::Document { document_id } => DiscussionTarget::Document { document_id },
        }
    }
}

/// The refusals of the group: a stable code for the log and a fixed text.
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
    "No discussion has this id, or it is resolved and takes no comment. List the discussions, or open one.",
);
const UNKNOWN_COMMENT: Refusal = refusal(
    "unknown_comment",
    ToolErrorKind::NotFound,
    "The discussion has no comment with this `after_comment_id`. Read the discussion without it.",
);
const BAD_COMMENT: Refusal = refusal(
    "bad_comment",
    ToolErrorKind::InvalidArgs,
    "The comment is blank or longer than 20,000 characters. Send a text between these limits.",
);
const NO_CHANGE: Refusal = refusal(
    "unknown_target",
    ToolErrorKind::NotFound,
    "The project has no change with this `change_id`. Find one with `search_changes`.",
);
const NO_ARTIFACT: Refusal = refusal(
    "unknown_target",
    ToolErrorKind::NotFound,
    "The project has no file at this `path`. Give a path relative to the project root.",
);
const NO_OPENSPEC_CHANGE: Refusal = refusal(
    "unknown_target",
    ToolErrorKind::NotFound,
    "The project has no OpenSpec change with this `stream_id` and `change`.",
);
const NO_SURFACE: Refusal = refusal(
    "unknown_target",
    ToolErrorKind::InvalidArgs,
    "The `subject` does not match the `surface`. `floor`, `roadmap`, `batch`, and `reconcile` take none, and each other surface takes the id of its item or run.",
);
const NOT_OPENED_HERE: Refusal = refusal(
    "unknown_target",
    ToolErrorKind::InvalidArgs,
    "This tool opens no discussion about a note or a document.",
);
const NOT_SAVED: Refusal =
    refusal("not_saved", ToolErrorKind::Other, "The discussion could not be written.");

fn check_text(text: &str) -> Result<(), Refusal> {
    match !text.trim().is_empty() && text.chars().count() <= MAX_COMMENT {
        true => Ok(()),
        false => Err(BAD_COMMENT),
    }
}

/// XDT-FR-WMED: the discussions that are open and about a whole target, the
/// newest comment first, up to the limit of one answer.
fn newest_first<'a>(
    all: impl Iterator<Item = &'a Discussion>,
    target: Option<&Target>,
) -> ListOutput {
    let mut discussions: Vec<Listed> = all
        .filter(|d| !d.resolved && d.fragment_target.is_none())
        .map(Listed::from)
        .filter(|listed| target.is_none_or(|target| *target == listed.target))
        .collect();
    discussions.sort_by(|a, b| b.newest_comment_at.cmp(&a.newest_comment_at));
    let left_out = discussions.len().saturating_sub(MAX_LISTED);
    discussions.truncate(MAX_LISTED);
    ListOutput { discussions, left_out }
}

/// What every tool of the group holds.
struct Base<R: Runtime> {
    app: AppHandle<R>,
    roots: OwnedRoots,
    author: Participant,
}

impl<R: Runtime> Base<R>
where
    AppHandle<R>: LogSink + Clone + Send + Sync + 'static,
{
    fn discussion(&self, id: &str) -> Result<Discussion, Refusal> {
        comments::read_discussion_by_id(&self.roots.store, &self.roots.worktree, id)
            .ok_or(UNKNOWN_DISCUSSION)
    }

    /// XDT-FR-AQNE, XDT-FR-XMUW: append one comment. Nothing reads the text for
    /// a nickname, so no turn starts.
    fn post(&self, discussion: &Discussion, text: String) -> Result<String, Refusal> {
        let id = crate::notes::new_note_id();
        let at = crate::notes::now_rfc3339();
        let appended = comments::append_agent_comment_with(
            &self.roots.store,
            discussion.log_ref(),
            &discussion.id,
            id.clone(),
            text,
            Vec::new(),
            Stamp { by: &self.author, at: &at },
        )
        .map_err(|error| match error.as_str() {
            comments::ERR_DISCUSSION_RESOLVED => UNKNOWN_DISCUSSION,
            _ => NOT_SAVED,
        })?;
        comments::emit_discussion_changed(&self.app, &appended);
        Ok(id)
    }

    fn open(&self, args: OpenArgs) -> Result<OpenOutput, Refusal> {
        if let Some(text) = &args.comment {
            check_text(text)?;
        }
        let target = DiscussionTarget::from(args.target);
        let store = &self.roots.store;
        let at = crate::notes::now_rfc3339();
        let stamp = Stamp { by: &self.author, at: &at };
        let opened = match &target {
            DiscussionTarget::Factory { .. } => {
                let current = crate::factory::discussions::open_impl(&self.app, &BUFFER, &target)
                    .map_err(|_| NO_SURFACE)?;
                if let Some(text) = args.comment {
                    self.post(&current, text)?;
                }
                return Ok(OpenOutput { discussion_id: current.id });
            }
            DiscussionTarget::Note { .. }
            | DiscussionTarget::Document { .. }
            | DiscussionTarget::Project => {
                return Err(NOT_OPENED_HERE);
            }
            DiscussionTarget::Map => {
                let body = args.comment.ok_or(BAD_COMMENT)?;
                let opening =
                    comments::Opening { body, attachments: Vec::new(), spoken_original: None };
                comments::open_map_discussion_in(store, None, opening, stamp)
                    .map(|write| write.discussion)
                    .map_err(|_| NOT_SAVED)?
            }
            _ => {
                if let Some((stream, change)) = target.change_owner() {
                    crate::change_proposals::require_change_owner(&self.app, stream, change)
                        .map_err(|_| NO_OPENSPEC_CHANGE)?;
                }
                let body = args.comment.ok_or(BAD_COMMENT)?;
                comments::open_discussion_in(
                    store,
                    &self.roots.worktree,
                    &target,
                    None,
                    body,
                    Vec::new(),
                    stamp,
                )
                .map_err(|error| match error.as_str() {
                    comments::ERR_DRAFT_NOT_FOUND => NO_CHANGE,
                    comments::ERR_ARTIFACT_NOT_FOUND => NO_ARTIFACT,
                    _ => NOT_SAVED,
                })?
            }
        };
        comments::emit_discussion_changed(&self.app, &opened);
        Ok(OpenOutput { discussion_id: opened.id })
    }

    fn list(&self, args: ListArgs) -> Result<ListOutput, Refusal> {
        let all = comments::list_all_discussions_in(&self.roots.store, &self.roots.worktree);
        let open = all.iter().map(|item| &item.discussion);
        Ok(newest_first(open, args.target.as_ref()))
    }

    fn read(&self, args: ReadArgs) -> Result<ReadOutput, Refusal> {
        let discussion = self.discussion(&args.discussion_id)?;
        // XDT-FR-DIOB.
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

/// XDT-FR-WMED.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct ListArgs {
    #[serde(default)]
    pub target: Option<Target>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Listed {
    pub id: String,
    pub target: Target,
    pub title: String,
    pub comments: usize,
    pub newest_comment_at: String,
}

impl From<&Discussion> for Listed {
    fn from(discussion: &Discussion) -> Self {
        let first = discussion.comments.first().map(|c| c.body.as_str()).unwrap_or_default();
        let line = first.lines().find(|line| !line.trim().is_empty()).unwrap_or_default();
        Listed {
            id: discussion.id.clone(),
            target: Target::from(&discussion.target),
            title: line.trim().chars().take(MAX_TITLE).collect(),
            comments: discussion.comments.len(),
            newest_comment_at: discussion
                .comments
                .last()
                .map_or_else(|| discussion.created_at.clone(), |c| c.created_at.clone()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ListOutput {
    pub discussions: Vec<Listed>,
    pub left_out: usize,
}

/// XDT-FR-IECV.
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

/// XDT-FR-SUFD.
#[derive(Clone, Debug, Deserialize)]
pub struct OpenArgs {
    pub target: Target,
    #[serde(default)]
    pub comment: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct OpenOutput {
    pub discussion_id: String,
}

/// XDT-FR-AQNE.
#[derive(Clone, Debug, Deserialize)]
pub struct PostArgs {
    pub discussion_id: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PostOutput {
    pub comment_id: String,
}

fn target_schema() -> Value {
    let field = |text: &str| json!({ "type": "string", "description": text });
    let surfaces: Vec<&str> = FactorySurface::ALL.iter().map(|surface| surface.as_str()).collect();
    json!({
        "type": "object",
        "description": "What the discussion is about. Give the fields of its `kind` alone.",
        "properties": {
            "kind": {
                "type": "string",
                "enum": ["change", "artifact", "openspec_change", "map", "factory"],
                "description": "`change`: a change of the project, with `change_id`. `artifact`: a file, with `path`. `openspec_change`: with `stream_id` and `change`. `map`: the delivery plan. `factory`: a Factory surface, with `surface` and `subject`."
            },
            "change_id": field("The id of the change."),
            "path": field("The path of the file, relative to the project root."),
            "stream_id": field("The id of the work stream of the OpenSpec change."),
            "change": field("The name of the OpenSpec change."),
            "surface": {
                "type": "string",
                "enum": surfaces,
                "description": "The Factory surface. `floor` is the Dashboard conversation, the one conversation of the project."
            },
            "subject": field("The plan item id for `feature` and `change_request`, the item id for `merge`, and the run id for `run` and `failure`. The other surfaces take none."),
        },
        "required": ["kind"],
    })
}

macro_rules! discussion_tool {
    ($tool:ident, $name:expr, $description:expr, $args:ty, $output:ty, $parameters:expr, $run:ident) => {
        pub struct $tool<R: Runtime>(Arc<Base<R>>);

        impl<R: Runtime> rig::tool::PortableTool for $tool<R>
        where
            AppHandle<R>: LogSink + Clone + Send + Sync + 'static,
        {
            const NAME: &'static str = $name;
            type Args = $args;
            type Output = $output;
            type Error = Refusal;

            fn description(&self) -> String {
                $description.to_string()
            }

            fn parameters(&self) -> Value {
                $parameters
            }

            fn map_error(&self, error: Refusal) -> ToolExecutionError {
                ToolExecutionError::new(error.kind, error.message)
                    .with_retryable(error != NOT_SAVED)
                    .with_code(error.code)
            }

            fn call(
                &self,
                arguments: $args,
            ) -> impl std::future::Future<Output = Result<$output, Refusal>> + Send {
                let outcome = self.0.$run(arguments);
                log_outcome(&self.0.app, $name, &outcome);
                std::future::ready(outcome)
            }
        }
    };
}

/// XDT-FR-OODZ.
fn log_outcome<R: Runtime, T>(app: &AppHandle<R>, tool: &'static str, outcome: &Result<T, Refusal>)
where
    AppHandle<R>: LogSink + Clone + Send + 'static,
{
    match outcome {
        Ok(_) => log_tool_success(app, &BUFFER, tool, log_fields! {}),
        Err(refusal) => logging::log_warn(
            app,
            &BUFFER,
            &TOOL_DOMAINS,
            "tool call refused",
            log_fields! {
                "tool" => tool, "reason" => refusal.code, "retryable" => *refusal != NOT_SAVED,
            },
        ),
    }
}

discussion_tool!(
    ListDiscussionsTool,
    LIST_DISCUSSIONS,
    "List the open discussions of the project, newest first, with what each one is about. Use it to continue a discussion in place of opening a second one.",
    ListArgs,
    ListOutput,
    json!({ "type": "object", "properties": { "target": target_schema() } }),
    list
);

discussion_tool!(
    ReadDiscussionTool,
    READ_DISCUSSION,
    "Read one discussion: its comments, and the state of each proposal in it. Use it to learn what the author decided about your proposals. The author decides when they want to, so a proposal can wait for a long time. A run start proposal is `closed` when its items are not ready any more: read the Factory state to see if the author started them.",
    ReadArgs,
    ReadOutput,
    json!({
        "type": "object",
        "properties": {
            "discussion_id": { "type": "string", "description": "The id of the discussion." },
            "after_comment_id": { "type": "string", "description": "Give only the comments after this one." },
        },
        "required": ["discussion_id"],
    }),
    read
);

discussion_tool!(
    OpenDiscussionTool,
    OPEN_DISCUSSION,
    "Open a discussion about a change, a file, an OpenSpec change, the Map, or a Factory surface, and get its id. You need an id for each tool that proposes something. It starts no agent.",
    OpenArgs,
    OpenOutput,
    json!({
        "type": "object",
        "properties": {
            "target": target_schema(),
            "comment": { "type": "string", "description": "The first comment, for the author to read. Required for each target except a Factory surface." },
        },
        "required": ["target"],
    }),
    open
);

impl<R: Runtime> Base<R>
where
    AppHandle<R>: LogSink + Clone + Send + Sync + 'static,
{
    fn comment(&self, args: PostArgs) -> Result<PostOutput, Refusal> {
        check_text(&args.text)?;
        let discussion = self.discussion(&args.discussion_id)?;
        Ok(PostOutput { comment_id: self.post(&discussion, args.text)? })
    }
}

discussion_tool!(
    PostCommentTool,
    POST_COMMENT,
    "Post a comment in a discussion for the author to read. It starts no agent, and you get no answer in the result.",
    PostArgs,
    PostOutput,
    json!({
        "type": "object",
        "properties": {
            "discussion_id": { "type": "string", "description": "The id of the discussion." },
            "text": { "type": "string", "description": "The comment, in Markdown." },
        },
        "required": ["discussion_id", "text"],
    }),
    comment
);

/// MRT-FR-JCTE: `read_discussion` for a turn of the application.
pub fn read_tool<R: Runtime>(
    app: &AppHandle<R>,
    roots: &OwnedRoots,
    author: &Participant,
) -> rig::tool::DynamicTool
where
    AppHandle<R>: LogSink + Clone + Send + Sync + 'static,
{
    let base = Base { app: app.clone(), roots: roots.clone(), author: author.clone() };
    crate::agent_conversations::tool_wiring::erase_tool(ReadDiscussionTool(Arc::new(base)))
}

/// XDT-FR-MVVA: the four tools of one caller.
pub fn tools<R: Runtime>(
    app: &AppHandle<R>,
    roots: &OwnedRoots,
    author: &Participant,
) -> Vec<rig::tool::DynamicTool>
where
    AppHandle<R>: LogSink + Clone + Send + Sync + 'static,
{
    use crate::agent_conversations::tool_wiring::erase_tool;
    let base = Arc::new(Base { app: app.clone(), roots: roots.clone(), author: author.clone() });
    vec![
        erase_tool(ListDiscussionsTool(Arc::clone(&base))),
        erase_tool(ReadDiscussionTool(Arc::clone(&base))),
        erase_tool(OpenDiscussionTool(Arc::clone(&base))),
        erase_tool(PostCommentTool(base)),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn discussion(at: usize, body: &str) -> Discussion {
        serde_json::from_value(json!({
            "id": format!("d{at:02}"),
            "target": { "kind": "map" },
            "comments": [{
                "id": "c", "body": body, "attachments": [], "quotes": [],
                "author": { "kind": "human", "login": "octo" },
                "createdAt": format!("2026-01-01T00:00:{at:02}Z"),
            }],
            "resolved": false,
            "createdAt": "2026-01-01T00:00:00Z",
            "updatedAt": "2026-01-01T00:00:00Z",
        }))
        .expect("a discussion")
    }

    // XDT-FR-WMED: the order, the limit, and what is left out.
    #[test]
    fn the_newest_open_discussions_come_first_up_to_the_limit() {
        let mut all: Vec<Discussion> = (0..53).map(|at| discussion(at, &"t".repeat(130))).collect();
        all[52].resolved = true;
        all[51].fragment_target = Some(crate::comments::FragmentTarget {
            owner: DiscussionTarget::Map,
            path: "a.md".into(),
            start: 0,
            end: 1,
            quote: "a".into(),
        });
        let listed = newest_first(all.iter(), None);
        assert_eq!((listed.discussions.len(), listed.left_out), (MAX_LISTED, 1));
        assert_eq!(listed.discussions[0].id, "d50");
        assert_eq!(listed.discussions[49].id, "d01");
        assert_eq!(listed.discussions[0].title.chars().count(), MAX_TITLE);
        assert!(newest_first(all.iter(), Some(&Target::Note { note_id: "n".into() }))
            .discussions
            .is_empty());
    }
}
