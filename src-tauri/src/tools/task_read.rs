//! Read task tool (`RDT-read-task-tool.md`).
//!
//! The tool an agent reaches for once it knows which task it wants and needs
//! what that task currently says. It takes a task id and returns that
//! task's stable metadata together with the text of its current live prompt:
//! the whole of it, or the range of lines the agent asks for (RDT-FR-VQYO).
//!
//! ## Why an id and not a path
//!
//! A task's storage is private working material whose position on disk is a
//! fact about how tasks are filed rather than something a model should compose
//! — `.synthesis/drafts/<folder-path>/<task-id>/` (DRS-FR-01), where the folder
//! path is a fact only the tasks walk holds (DRS-FR-36). Addressing a task by
//! id is what keeps this tool from being a second `read_file` pointed at a
//! directory the model would have to guess its way into.
//!
//! ## Why the live prompt and nothing else
//!
//! The accepted history beside it records versions the author settled and moved
//! on from (`DHS-task-history.md`), and an agent handed a superseded version
//! would be reasoning about a task its author has already left behind. There is
//! no version selector, no entry id, and no path in this tool's schema, so no
//! argument a model composes reaches one (RDT-FR-04) — and the resolution it
//! delegates to reads `files/` alone (DRS-FR-38), so the exclusion holds in the
//! storage module rather than resting on this tool's restraint.
//!
//! ## Why the output is data rather than an unwrapped document
//!
//! TLC-FR-08 returns a document as text and wrapped in nothing, which is what
//! `read_file` does. This tool is the declared exception: a prompt without its
//! task's name and status is material the model cannot place, and the metadata
//! without the prompt is a row it cannot act on, so returning the document alone
//! would cost a second call for facts this one already resolved (RDT-FR-05).

use serde::{Deserialize, Serialize};
use std::sync::Arc;

use super::view_image::TurnImages;
use super::{
    bounded_argument, log_tool_refusal_with, log_tool_success, require_stored_root, ToolRefusal,
    TASK_ID_BLANK,
};
use crate::log_fields;
use crate::logging::{LogBuffer, BUFFER};
use crate::tasks::TaskStatus;

#[cfg(test)]
mod tests;

// ---------------------------------------------------------------------------
// The contract surface (RDT contract surface)
// ---------------------------------------------------------------------------

/// RDT-FR-01.
pub const NAME: &str = "read_task";

/// RDT-FR-02: the fixed text the model reads, compiled into the binary.
pub const DESCRIPTION: &str = "Read the text of a task: its current live prompt. Use this after `search_tasks` gives you a task ID, or when you already know that ID. Pass the task ID in `task_id`. The number of a plan issue and the id of a plan item are not task IDs: read those with `read_plan_issue`. It returns the task's stable metadata together with its full current prompt by default; pass `offset` and `limit` to read a range of lines instead, which is what you want for a prompt too large to be worth reading whole. A status of `graduated` means the task is implemented. Use the returned prompt path only as information, not as an argument to `read_file`. It never returns an accepted-history snapshot or another version, does not search for tasks, and changes nothing.";

const TASK_ID_DESCRIPTION: &str = "The task ID returned by `search_tasks` or otherwise already known. This is not a plan issue number, plan item ID, file path, prompt path, history-entry ID, or version selector.";

const OFFSET_DESCRIPTION: &str = "The first line of the prompt to return, counting from 0. Defaults to 0, the start of the prompt. Use it with `limit` to read part of a large prompt; an offset past the end of the prompt returns no text.";

const LIMIT_DESCRIPTION: &str = "How many lines to return, starting at `offset`. Defaults to the rest of the prompt. A value below 1 is treated as 1, and a value reaching past the end returns the lines that exist.";

/// The arguments, as the model composed them.
///
/// Unknown fields are ignored rather than rejected (TLC-FR-07). `offset` and
/// `limit` decode leniently and are clamped exactly as `read_file` clamps them
/// (RDT-FR-VQYO).
#[derive(Debug, Clone, Deserialize)]
pub struct ReadTaskArgs {
    /// The aliases are the earlier names of the argument, which a stored call of
    /// an earlier turn carries (PVC-FR-SQAF), and their camelCase spellings, on
    /// the terms of TLC-FR-07. The schema shows `task_id` alone. Without them
    /// serde fails the decode as a missing field, which never reaches this tool
    /// and so cannot even produce a clean `InvalidArgs`.
    #[serde(
        alias = "taskId",
        alias = "change_id",
        alias = "changeId",
        alias = "draft_id",
        alias = "draftId"
    )]
    pub task_id: String,
    #[serde(default, deserialize_with = "super::file_read::lenient_integer")]
    pub offset: Option<i64>,
    #[serde(default, deserialize_with = "super::file_read::lenient_integer")]
    pub limit: Option<i64>,
}

/// TLC-FR-06: the JSON Schema for [`ReadTaskArgs`].
///
/// Three parameters and no other: RDT-FR-04 turns on there being nothing here
/// a model could set to reach a version that is not the live one.
pub fn parameters() -> serde_json::Value {
    serde_json::json!({
        "type": "object",
        "properties": {
            "task_id": {
                "type": "string",
                "description": TASK_ID_DESCRIPTION,
            },
            "offset": {
                "type": "integer",
                "description": OFFSET_DESCRIPTION,
            },
            "limit": {
                "type": "integer",
                "description": LIMIT_DESCRIPTION,
            },
        },
        "required": ["task_id"],
    })
}

/// RDT-FR-05, RDT-FR-07: the structured record, carrying exactly the documented
/// five fields.
///
/// The task's `created_at`, `updated_at`, filed folder, build state,
/// pending-proposal flag, and graduation run are omitted: each is a fact about
/// how the author is managing the task rather than about what it says, and a
/// model can act on none of them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReadTaskOutput {
    /// PVC-FR-TKJW, RDT-FR-01.
    pub task_id: String,
    pub name: String,
    pub status: TaskStatus,
    /// RDT-FR-09: task-relative and informational, on the same terms
    /// `search_tasks` returns it. Not a path `read_file` resolves to this
    /// prompt.
    pub prompt_path: String,
    /// RDT-FR-06, RDT-FR-VQYO: the complete live prompt, or the requested
    /// lines of it. No ceiling, no truncation, no elision, and no summary.
    pub content: String,
    /// RDT-FR-IDKC: the image list of `content`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub images: Option<String>,
}

// ---------------------------------------------------------------------------
// The call
// ---------------------------------------------------------------------------

/// RDT-FR-03, RDT-FR-04: the task resolved through the storage module at the
/// moment of the call, and its live prompt read from that task's own `files/`.
///
/// Consults no index, so a successful read reflects the newest persisted live
/// prompt even while the tasks index is still catching up — the freshness
/// `search_tasks` does not share.
///
/// RDT-FR-IDKC: `accepts` is whether the model of the turn accepts images, and
/// `None` where the turn has no `view_image`.
pub fn read_in_turn(
    root: &crate::fs::RootFs,
    args: &ReadTaskArgs,
    accepts: Option<bool>,
) -> Result<ReadTaskOutput, ToolRefusal> {
    // RDT-FR-11: a blank id names no task and is the model's own to correct.
    // Checked before resolution so the refusal says which mistake was made
    // rather than reporting a task that does not exist.
    if args.task_id.trim().is_empty() {
        return Err(ToolRefusal::InvalidArguments(TASK_ID_BLANK));
    }
    // Trimmed, because a model that padded an id meant the id (TLC-FR-07).
    let resolved = crate::tasks::read_task_prompt(root, args.task_id.trim())
        .map_err(|error| refusal_for(&error))?;
    // RDT-FR-VQYO: the range has the meaning `read_file` gives it. RDT-FR-ANEC:
    // the metadata does not change with the range.
    let (offset, limit) = super::file_read::normalize_range(args.offset, args.limit);
    let reduced = crate::document_images::reduce(&resolved.content);
    let content = super::file_read::slice_lines(&reduced.text, offset, limit);
    let place = place_of(root, &resolved.task.id);
    let images = crate::document_images::image_list(content, &reduced, place.as_ref(), accepts);
    Ok(ReadTaskOutput {
        task_id: resolved.task.id,
        name: resolved.task.name,
        status: resolved.task.status,
        prompt_path: resolved.prompt_path,
        content: content.to_string(),
        images,
    })
}

/// [`read_in_turn`] in a turn with no `view_image`.
#[cfg(test)]
pub fn read(root: &crate::fs::RootFs, args: &ReadTaskArgs) -> Result<ReadTaskOutput, ToolRefusal> {
    read_in_turn(root, args, None)
}

/// VIM-FR-HVMI: where the image references of the prompt of a task resolve.
pub(crate) fn place_of<'a>(
    root: &'a crate::fs::RootFs,
    task_id: &str,
) -> Option<crate::document_images::Place<'a>> {
    let assets = crate::tasks::task_assets_dir(root, task_id).ok()?;
    Some(crate::document_images::Place::of_task(root.access(), assets))
}

/// VIM-FR-DAQZ: the refusal of a task that is there and cannot be read. `None` for
/// a value that names no task.
pub(crate) fn refusal_of_known_task(error: &str) -> Option<ToolRefusal> {
    Some(refusal_for(error)).filter(|refusal| !matches!(refusal, ToolRefusal::TaskNotFound))
}

/// The storage module's typed failures in this tool's terms (RDT-FR-12,
/// RDT-FR-13, RDT-FR-18).
///
/// Each is matched on the constant `crate::tasks` publishes for it rather than
/// on a substring of a message, so a reworded error cannot silently change which
/// refusal a model gets. What remains — an id naming no task, an id that is not
/// well-formed, a record that cannot be read — is the same thing from the
/// model's side: no task it can reach answers to what it sent, and a different
/// id is what would help.
fn refusal_for(error: &str) -> ToolRefusal {
    match error {
        crate::tasks::ERR_NOT_SINGLE_FILE => ToolRefusal::TaskInconsistent,
        // RDT-FR-18: the task resolved and its prompt would not read. Told
        // apart from the two above because the model's id was *right*, and a
        // "no such task" here would send it searching for one it already had.
        crate::tasks::ERR_PROMPT_UNREADABLE => ToolRefusal::TaskPromptUnreadable,
        _ => ToolRefusal::TaskNotFound,
    }
}

// ---------------------------------------------------------------------------
// Logging (RDT-FR-17)
// ---------------------------------------------------------------------------

/// RDT-FR-17: how long a `task_id` may be before a record carries only its
/// head.
///
/// A real task id is nowhere near it, so the bound costs a genuine call nothing
/// and only clips the pathological one — see [`bounded_argument`] for why an
/// unbounded argument would cost the record the tool name and the reason.
const LOGGED_TASK_ID_LIMIT: usize = 512;

/// RDT-FR-17: the `task_id` as the model composed it, bounded.
///
/// Verbatim otherwise — untrimmed — because the point of the field is to say
/// which task the model asked for, and the trimmed form answers a slightly
/// different question.
fn logged_task_id(task_id: &str) -> String {
    bounded_argument(task_id, LOGGED_TASK_ID_LIMIT)
}

// ---------------------------------------------------------------------------
// The tool (TLC-FR-01)
// ---------------------------------------------------------------------------

/// RDT-FR-01: `read_task` as a `rig` portable tool.
///
/// Holds the app handle rather than a root, so a project opened after the tool
/// was constructed is visible to it and one closed since is not (TLC-FR-15).
/// Unlike `propose_task_edits`, nothing binds this tool to a conversation or
/// to a task: it reads any task the worktree holds from any origin kind, and
/// it changes nothing, so there is no effect that could land somewhere the model
/// did not intend (CVL-FR-08). `session` names the agent session of the
/// turn: the tool answers only while it is open. The read runs through the
/// application's own root ([`super::require_stored_root`]).
pub struct TaskReadTool<R: tauri::Runtime> {
    app: tauri::AppHandle<R>,
    session: String,
    images: Option<Arc<TurnImages>>,
    buffer: &'static LogBuffer,
}

impl<R: tauri::Runtime> TaskReadTool<R> {
    /// TLC-FR-19: this tool's own constructor. A caller attaches it by name.
    pub fn new(app: tauri::AppHandle<R>, session: impl Into<String>) -> Self {
        TaskReadTool { app, session: session.into(), images: None, buffer: &BUFFER }
    }

    /// DIM-FR-DXSM: the same tool in a turn with `view_image`.
    pub(crate) fn with_images(mut self, images: Option<Arc<TurnImages>>) -> Self {
        self.images = images;
        self
    }

    /// The same tool, reporting into `buffer`.
    #[cfg(test)]
    pub fn with_buffer(
        app: tauri::AppHandle<R>,
        session: impl Into<String>,
        buffer: &'static LogBuffer,
    ) -> Self {
        TaskReadTool { app, session: session.into(), images: None, buffer }
    }

    /// The whole call, with its logging (TLC-FR-14, RDT-FR-17).
    fn run(&self, args: ReadTaskArgs) -> Result<ReadTaskOutput, ToolRefusal> {
        // RDT-FR-14: no project, no worktree to resolve a task in, so the
        // shared refusal rather than an attempt against nothing.
        let accepts = self.images.as_ref().map(|turn| turn.accepts());
        let outcome = require_stored_root(&self.app, &self.session)
            .and_then(|root| read_in_turn(&root, &args, accepts));
        match &outcome {
            // RDT-FR-17: the id asked for and the size of what came back. Not
            // the prompt, not the name, not the status, not the prompt path —
            // the prompt is the author's own unpublished material and the rest
            // are fields this call returned, none of which anything downstream
            // would redact.
            Ok(output) => log_tool_success(
                &self.app,
                self.buffer,
                NAME,
                log_fields! {
                    "task_id" => logged_task_id(&args.task_id),
                    "bytes" => output.content.len(),
                },
            ),
            // Which task was refused is the whole of what a model needs to
            // correct, and a refused id is one no read ever reached.
            Err(refusal) => log_tool_refusal_with(
                &self.app,
                self.buffer,
                NAME,
                refusal,
                log_fields! { "task_id" => logged_task_id(&args.task_id) },
            ),
        }
        outcome
    }
}

impl<R: tauri::Runtime> rig::tool::PortableTool for TaskReadTool<R> {
    const NAME: &'static str = NAME;

    type Args = ReadTaskArgs;
    /// RDT-FR-05: a record rather than a bare `String`, which is the declared
    /// data-with-document case of TLC-FR-08 — the metadata and the prompt cannot
    /// be acted on apart.
    type Output = ReadTaskOutput;
    type Error = ToolRefusal;

    fn description(&self) -> String {
        DESCRIPTION.to_string()
    }

    fn parameters(&self) -> serde_json::Value {
        parameters()
    }

    fn map_error(&self, error: Self::Error) -> rig::tool::ToolExecutionError {
        error.to_execution_error()
    }

    fn call(
        &self,
        arguments: Self::Args,
    ) -> impl std::future::Future<Output = Result<Self::Output, Self::Error>> + Send {
        // RDT-FR-15: answers from the filesystem as it stands, consulting no
        // index, no scan, and no watcher, so it resolves before the future is
        // ever polled.
        std::future::ready(self.run(arguments))
    }
}
