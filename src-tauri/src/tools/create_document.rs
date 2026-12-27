//! Create document tool (`CDT-create-document-tool.md`).
//!
//! The tool an agent uses to make a new file of the project for a document: an
//! HLD, a guide, a decision record. It makes the file, with its text or empty,
//! and the turn goes on. It never touches a file that exists, so nothing of the
//! author is lost, and a later change of the text is a proposal as for each
//! other document. The rules are few on purpose: where the document stands and
//! how it is named is a matter of the project and not of this tool.

use serde::{Deserialize, Deserializer, Serialize};

use super::propose_prompt_changes::is_project_relative;
use super::refusals::FixedKind;
use super::{
    bounded_argument, log_tool_refusal_with, log_tool_success, require_open_project, ToolRefusal,
};
use crate::agent_conversations::OwnedRoots;
use crate::diagram_source::{broken_in_file, broken_lines};
use crate::fs::{CreateMode, FsError, RootFs};
use crate::log_fields;
use crate::logging::{LogBuffer, BUFFER};
use crate::scanning::{self, ArtifactType, Scope};

#[cfg(test)]
mod tests;

/// CDT-FR-QMZE.
pub const NAME: &str = "create_document";

/// CDT-FR-QMZE: the fixed text the model reads.
pub const DESCRIPTION: &str = "Create a new file of the project for a document, such as a high-level design, a guide, or a decision record. Use it when the author wants a document that does not exist yet. Give the text in `content` when you have it. Leave `content` out to create an empty file, and offer the text as edits after that. Load the `mermaid` or the `calm` skill before you write a diagram: a document with a diagram that does not draw is refused, with the error. Pass `hld` as true for a high-level design file: a project can have one for the whole system, or one for each component. The path can be in any folder, and missing folders are made. It never changes a file that exists: for that one, offer edits. Your turn goes on after this call: tell the author the path, and what is still open in the text.";

const PATH_DESCRIPTION: &str =
    "The project-relative path of the new file, for example `docs/HLD.md` or `server/docs/HLD.md`.";
const CONTENT_DESCRIPTION: &str =
    "The complete text of the document. Leave it out to create an empty file.";
const HLD_DESCRIPTION: &str =
    "True when the document is a high-level design file. The project then reads its features. Leave it out for each other document.";

/// How much of `path` reaches a log record.
const PATH_LOG_CHARS: usize = 200;

/// The arguments, as the model composed them (TLC-FR-07).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct CreateDocumentArgs {
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub content: Option<String>,
    #[serde(default, deserialize_with = "flag")]
    pub hld: bool,
}

/// `null` reads as false (TLC-FR-07).
fn flag<'de, D: Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
    Ok(Option::<bool>::deserialize(deserializer)?.unwrap_or_default())
}

/// TLC-FR-08.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CreateDocumentOutput {
    pub created: bool,
    pub path: String,
}

/// TLC-FR-06.
pub fn parameters() -> serde_json::Value {
    serde_json::json!({
        "type": "object",
        "properties": {
            "path": { "type": "string", "description": PATH_DESCRIPTION },
            "content": { "type": "string", "description": CONTENT_DESCRIPTION },
            "hld": { "type": "boolean", "description": HLD_DESCRIPTION },
        },
        "required": ["path"],
    })
}

/// CDT-FR-WNAY: a path that is not in the project.
const BAD_PATH: ToolRefusal = ToolRefusal::Fixed {
    kind: FixedKind::InvalidArgs,
    message: "Give a path inside the project, for example `docs/HLD.md`.",
    code: "bad_path",
    retryable: true,
};
/// CDT-FR-WNAY: a file or a folder stands there.
const EXISTS: ToolRefusal = ToolRefusal::Fixed {
    kind: FixedKind::InvalidArgs,
    message: "Something with this path exists already, and this tool changes nothing that exists. Offer edits of that document, or give another path.",
    code: "already_exists",
    retryable: true,
};
/// CDT-FR-WNAY: the write failed.
const NOT_CREATED: ToolRefusal = ToolRefusal::NotRecordedWith("The document could not be created.");

/// `create_document` as a `rig` portable tool. It holds no flag that ends a turn
/// (CDT-FR-RCUJ), and it runs no check of the main branch, because it commits
/// nothing (CDT-FR-KVBD).
pub struct CreateDocumentTool<R: tauri::Runtime> {
    app: tauri::AppHandle<R>,
    roots: OwnedRoots,
    buffer: &'static LogBuffer,
}

/// CDT-FR-WNAY: a path of the project outside the folder with the data of the
/// application. `FsAccess` refuses the Git metadata itself (FSA-FR-MJWX).
fn is_document_path(path: &str) -> bool {
    let first = path.split(['/', '\\']).next().unwrap_or_default();
    let is_own = first.trim_end_matches(['.', ' ']).eq_ignore_ascii_case(".synthesis");
    is_project_relative(path) && !is_own
}

/// CDT-FR-GVTB: make the file with its text. It fails where something stands at
/// the path, and it leaves nothing after another failure.
fn write_new(root: &RootFs, path: &str, content: &str) -> Result<(), ToolRefusal> {
    root.create_file(path, CreateMode::Exclusive).map_err(|error| match error {
        FsError::AlreadyExists { .. } => EXISTS,
        FsError::GitMetadata { .. } => BAD_PATH,
        _ => NOT_CREATED,
    })?;
    if content.is_empty() {
        return Ok(());
    }
    let text = crate::project_settings::line_endings_for(root).normalize(content);
    root.write_text_atomic(path, &text).map_err(|_| {
        let _ = root.delete_under(root.path(), path, false);
        NOT_CREATED
    })
}

impl<R: tauri::Runtime> CreateDocumentTool<R> {
    pub fn new(app: tauri::AppHandle<R>, roots: OwnedRoots) -> Self {
        CreateDocumentTool { app, roots, buffer: &BUFFER }
    }

    /// CDT-FR-LSHO: what the project takes the file for. An HLD file goes into
    /// the HLD files of the settings. Another file gets the type of a document
    /// where nothing gives it a type, so that its text can be edited here.
    fn classify(&self, path: &str, hld: bool) -> Result<(), ()> {
        let root = &self.roots.worktree;
        if hld {
            return crate::factory::settings::add_hld_file(&self.app, self.buffer, path)
                .map_err(|_| ());
        }
        if crate::artifacts::resolved_type(root, path).is_some() {
            return Ok(());
        }
        scanning::assign(root, path, ArtifactType::Doc, Scope::File).map_err(|_| ())
    }

    fn create(&self, args: &CreateDocumentArgs) -> Result<CreateDocumentOutput, ToolRefusal> {
        require_open_project(&self.app)?;
        let path = args.path.trim().trim_start_matches("./");
        if !is_document_path(path) {
            return Err(BAD_PATH);
        }
        let content = args.content.as_deref().unwrap_or_default();
        // CDT-FR-WWNK.
        let broken = broken_in_file(path, content);
        if !broken.is_empty() {
            return Err(ToolRefusal::BrokenDiagram {
                place: "document",
                lines: broken_lines(&broken),
            });
        }
        let root = &self.roots.worktree;
        write_new(root, path, content)?;
        self.classify(path, args.hld).map_err(|()| {
            let _ = root.delete_under(root.path(), path, false);
            NOT_CREATED
        })?;
        Ok(CreateDocumentOutput { created: true, path: path.to_string() })
    }

    /// CDT-FR-EXNI: the whole call with its log record, which holds no text of the
    /// document.
    fn run(&self, args: CreateDocumentArgs) -> Result<CreateDocumentOutput, ToolRefusal> {
        let fields = log_fields! {
            "path" => bounded_argument(&args.path, PATH_LOG_CHARS),
            "chars" => args.content.as_deref().map_or(0, |text| text.chars().count()),
            "hld" => args.hld,
        };
        let outcome = self.create(&args);
        match &outcome {
            Ok(_) => log_tool_success(&self.app, self.buffer, NAME, fields),
            Err(refusal) => log_tool_refusal_with(&self.app, self.buffer, NAME, refusal, fields),
        }
        outcome
    }
}

impl<R: tauri::Runtime> rig::tool::PortableTool for CreateDocumentTool<R> {
    const NAME: &'static str = NAME;

    type Args = CreateDocumentArgs;
    type Output = CreateDocumentOutput;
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
        std::future::ready(self.run(arguments))
    }
}
