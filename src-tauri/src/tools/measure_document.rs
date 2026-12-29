//! Measure document tool (`MDT-measure-document-tool.md`).
//!
//! The tool an agent reaches for before it decides to read a whole document.
//! It returns the size of a project file or of a task's prompt — lines,
//! characters, and an estimate of tokens — with the size limit for documents in
//! this conversation and whether the document is above it. It returns no text.
//!
//! The estimate is the rule the conversation loop uses for its own budget
//! (CVL-FR-PGII), so the size an agent reads here and the size the discussion
//! surface shows the author agree.

use serde::{Deserialize, Serialize};

use super::{
    bounded_argument, log_tool_refusal_with, log_tool_success, require_project_root,
    require_stored_root, ToolRefusal, MEASURE_NOT_ONE_TARGET,
};
use crate::agent_conversations::{above_limit, DocumentBudget, DocumentSize};
use crate::fs::FsError;
use crate::log_fields;
use crate::logging::{LogBuffer, BUFFER};

#[cfg(test)]
mod tests;

// ---------------------------------------------------------------------------
// The contract surface (MDT contract surface)
// ---------------------------------------------------------------------------

/// MDT-FR-DRFB.
pub const NAME: &str = "measure_document";

/// MDT-FR-YFZQ: the fixed text the model reads, compiled into the binary.
pub const DESCRIPTION: &str = "Measure the size of a project file or of a task's prompt without reading it. Use this before you decide to read a whole document: it tells you how many lines and characters the document holds, an estimate of how many tokens it takes, and whether it is above the size limit for documents in this conversation. Pass `path` for a project file or `task_id` for a task, not both. The token count is an estimate, not an exact count. When the document is above the limit, do not read it whole: read only the parts you need, with `offset` and `limit`. It returns no text of the document and changes nothing.";

const PATH_DESCRIPTION: &str = "The project-relative path of a file to measure, exactly as it was reported to you. Leave it out when you pass `task_id`.";

const TASK_ID_DESCRIPTION: &str =
    "The ID of a task to measure; its current prompt is measured. Leave it out when you pass `path`.";

/// The arguments, as the model composed them. Unknown fields are ignored
/// (TLC-FR-07), and a blank value counts as absent.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct MeasureDocumentArgs {
    #[serde(default)]
    pub path: Option<String>,
    /// The aliases are the earlier names of the argument, which a stored call of
    /// an earlier turn carries (PVC-FR-SQAF). The schema does not show them.
    #[serde(
        default,
        alias = "taskId",
        alias = "change_id",
        alias = "changeId",
        alias = "draft_id",
        alias = "draftId"
    )]
    pub task_id: Option<String>,
}

/// TLC-FR-06: the JSON Schema for [`MeasureDocumentArgs`].
pub fn parameters() -> serde_json::Value {
    serde_json::json!({
        "type": "object",
        "properties": {
            "path": { "type": "string", "description": PATH_DESCRIPTION },
            "task_id": { "type": "string", "description": TASK_ID_DESCRIPTION },
        },
        // MDT-FR-OTUZ: exactly one is needed, which no schema keyword states,
        // so neither is listed as required.
        "required": [],
    })
}

/// MDT-FR-PPCH: the five fields and nothing else.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MeasureDocumentOutput {
    pub lines: u64,
    pub characters: u64,
    /// MDT-FR-QYLP: an estimate, never a provider-reported value.
    pub estimated_tokens: u64,
    /// MDT-FR-CTKN: never absent, as the window is always known.
    pub limit_tokens: u64,
    /// MDT-FR-FHWP.
    pub above_limit: bool,
}

// ---------------------------------------------------------------------------
// The call
// ---------------------------------------------------------------------------

/// The one target a call names (MDT-FR-OTUZ).
enum Target<'a> {
    Path(&'a str),
    Task(&'a str),
}

fn present(value: &Option<String>) -> Option<&str> {
    value.as_deref().map(str::trim).filter(|v| !v.is_empty())
}

fn target_of(args: &MeasureDocumentArgs) -> Result<Target<'_>, ToolRefusal> {
    match (present(&args.path), present(&args.task_id)) {
        (Some(path), None) => Ok(Target::Path(path)),
        (None, Some(id)) => Ok(Target::Task(id)),
        _ => Err(ToolRefusal::InvalidArguments(MEASURE_NOT_ONE_TARGET)),
    }
}

/// MDT-FR-TWVZ, MDT-FR-VHHI: the read failures in this tool's terms. A path
/// that names nothing, or names somewhere this tool does not reach, is one
/// more path to correct.
fn file_refusal(error: FsError) -> ToolRefusal {
    match error {
        FsError::Utf8 { .. } | FsError::Io(_) => ToolRefusal::MeasureUnreadable,
        // MDT-FR-KFPP: a file over the limit of the bounded read.
        FsError::TooLarge { .. } => super::file_read::too_large_refusal(MEASURE_TOO_LARGE),
        _ => ToolRefusal::MeasureFileNotFound,
    }
}

/// MDT-FR-KFPP: the words of the too-large refusal.
const MEASURE_TOO_LARGE: &str = "That file is larger than 64 MiB, which is the most this tool reads. It is far above the size limit for documents.";

/// MDT-FR-TWVZ: the text of a project file.
fn file_text(
    root: &crate::fs::RootFs,
    types: &crate::fs::RootFs,
    input_files: &[String],
    path: &str,
) -> Result<String, ToolRefusal> {
    let absolute = super::file_read::resolve(root.path(), path)
        .map_err(|_| ToolRefusal::MeasureFileNotFound)?;
    // MDT-FR-TWVZ: only a regular file is measured. A FIFO, a socket, or a
    // device is refused before anything opens it, and the bounded read checks
    // the opened entry again, so the call never blocks on it.
    match root.file_info(&absolute).map_err(file_refusal)?.kind {
        crate::fs::EntryKind::Dir | crate::fs::EntryKind::Other => {
            return Err(ToolRefusal::MeasureFileNotFound)
        }
        // MDT-FR-UYKC: the rule of `read_file`, so that an agent measures no
        // file that it cannot read.
        crate::fs::EntryKind::File => {
            super::readable::require_readable(types, &absolute, input_files)?
        }
        crate::fs::EntryKind::Symlink => {}
    }
    // MDT-FR-KFPP: at most 64 MiB of it.
    super::file_read::read_regular_text(root.access(), &absolute).map_err(file_refusal)
}

/// MDT-FR-TVWI: the live prompt of a task, on the terms of `read_task`.
fn task_text(root: &crate::fs::RootFs, task_id: &str) -> Result<String, ToolRefusal> {
    crate::tasks::read_task_prompt(root, task_id).map(|d| d.content).map_err(|error| {
        match error.as_str() {
            crate::tasks::ERR_NOT_SINGLE_FILE => ToolRefusal::MeasureTaskInconsistent,
            crate::tasks::ERR_PROMPT_UNREADABLE => ToolRefusal::MeasureUnreadable,
            _ => ToolRefusal::TaskNotFound,
        }
    })
}

/// MDT-FR-LWAK … MDT-FR-FHWP: measure the one target against `budget`.
///
/// `root` is the root of the agent session. `stored` is the application's own
/// root, which holds the tasks and tells whether a file is a readable one
/// (MDT-FR-UYKC), and `input_files` the files whose text the input of the turn holds.
pub fn measure(
    root: &crate::fs::RootFs,
    stored: &crate::fs::RootFs,
    input_files: &[String],
    args: &MeasureDocumentArgs,
    budget: &DocumentBudget,
) -> Result<MeasureDocumentOutput, ToolRefusal> {
    let text = match target_of(args)? {
        Target::Path(path) => file_text(root, stored, input_files, path)?,
        // SBS-FR-VOTB: a change is not in the reach of the session.
        Target::Task(id) => task_text(stored, id)?,
    };
    // MDT-FR-YSUB: the text that the read tools give.
    let size = DocumentSize::of(&crate::document_images::reduce(&text).text);
    let limit_tokens = budget.limit_tokens();
    Ok(MeasureDocumentOutput {
        lines: size.lines,
        characters: size.characters,
        estimated_tokens: size.estimated_tokens,
        limit_tokens,
        above_limit: above_limit(Some(&size), limit_tokens),
    })
}

// ---------------------------------------------------------------------------
// Logging (MDT-FR-DAVA)
// ---------------------------------------------------------------------------

/// MDT-FR-DAVA: how long a target argument may be before a record carries only
/// its head.
const LOGGED_TARGET_LIMIT: usize = 512;

/// MDT-FR-DAVA: the target argument the model composed, bounded. Never any
/// text of the document.
fn logged_target(args: &MeasureDocumentArgs) -> crate::logging::Fields {
    let bound = |value: &Option<String>| {
        value.as_deref().map(|v| bounded_argument(v, LOGGED_TARGET_LIMIT)).unwrap_or_default()
    };
    log_fields! { "path" => bound(&args.path), "task_id" => bound(&args.task_id) }
}

// ---------------------------------------------------------------------------
// The tool (TLC-FR-01)
// ---------------------------------------------------------------------------

/// MDT-FR-DRFB, MDT-FR-EEFA: `measure_document` as a `rig` portable tool,
/// constructed per turn with that turn's window and percent. No argument names
/// either, so a model cannot state a larger limit for itself.
pub struct MeasureDocumentTool<R: tauri::Runtime> {
    app: tauri::AppHandle<R>,
    session: String,
    input_files: Vec<String>,
    budget: DocumentBudget,
    buffer: &'static LogBuffer,
}

impl<R: tauri::Runtime> MeasureDocumentTool<R> {
    /// TLC-FR-15, TLC-FR-19: this tool's own constructor.
    pub fn new(
        app: tauri::AppHandle<R>,
        session: impl Into<String>,
        budget: DocumentBudget,
    ) -> Self {
        MeasureDocumentTool {
            app,
            session: session.into(),
            input_files: Vec::new(),
            budget,
            buffer: &BUFFER,
        }
    }

    /// MDT-FR-UYKC, RFT-FR-GPAX: the same tool in a turn with these input files.
    pub(crate) fn with_input_files(mut self, input_files: Vec<String>) -> Self {
        self.input_files = input_files;
        self
    }

    /// The same tool, reporting into `buffer`.
    #[cfg(test)]
    pub fn with_buffer(
        app: tauri::AppHandle<R>,
        session: impl Into<String>,
        budget: DocumentBudget,
        buffer: &'static LogBuffer,
    ) -> Self {
        MeasureDocumentTool {
            app,
            session: session.into(),
            input_files: Vec::new(),
            budget,
            buffer,
        }
    }

    /// The whole call, with its logging (TLC-FR-14, MDT-FR-DAVA).
    fn run(&self, args: MeasureDocumentArgs) -> Result<MeasureDocumentOutput, ToolRefusal> {
        // MDT-FR-OPKM: no project, nothing to measure.
        let outcome = require_project_root(&self.app, &self.session).and_then(|root| {
            let stored = require_stored_root(&self.app, &self.session)?;
            measure(&root, &stored, &self.input_files, &args, &self.budget)
        });
        match &outcome {
            Ok(output) => {
                let mut fields = logged_target(&args);
                fields.extend(log_fields! { "estimated_tokens" => output.estimated_tokens });
                log_tool_success(&self.app, self.buffer, NAME, fields)
            }
            Err(refusal) => {
                log_tool_refusal_with(&self.app, self.buffer, NAME, refusal, logged_target(&args))
            }
        }
        outcome
    }
}

impl<R: tauri::Runtime> rig::tool::PortableTool for MeasureDocumentTool<R> {
    const NAME: &'static str = NAME;

    type Args = MeasureDocumentArgs;
    type Output = MeasureDocumentOutput;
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
        // MDT-FR-CGXO: answers from disk as it stands and waits on nothing.
        std::future::ready(self.run(arguments))
    }
}
