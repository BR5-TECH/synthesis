//! View image tool (`VIM-view-image-tool.md`): one image of a document, shown to
//! the model of the turn as image input.
//!
//! A tool result holds text alone, because not every provider takes an image in
//! one. So the tool puts the image into the [`TurnImages`] of its turn, and the
//! loop adds it to the exchange after the results of the round (CVL-FR-ONOG).

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use base64::Engine as _;
use serde::{Deserialize, Serialize};

use super::{
    log_tool_refusal_with, log_tool_success, require_open_project, FixedKind, ToolRefusal,
};
use crate::document_images::{self as images, ImageFile, Place, TextImage, Unseen};
use crate::log_fields;
use crate::logging::{LogBuffer, BUFFER};
use crate::project_scope::ProjectStores;

#[cfg(test)]
mod tests;

/// VIM-FR-PPVO.
pub const NAME: &str = "view_image";

pub const DESCRIPTION: &str = "See one image of a document. A document that you read can have images, and the list after its text names them. Use this when what an image shows matters for your answer. Give the document, and the image as the list names it. The image comes to you in the next message. It stays in the conversation for the rest of this turn, so ask only for the images that you need. This tool cannot load an image from a web address, and it cannot open an image that no document refers to.";

const DOCUMENT_DESCRIPTION: &str = "The document that has the image: the path that you gave to read_file, the id that you gave to get_document, or the id that you gave to read_task.";

const IMAGE_DESCRIPTION: &str = "The image as the document or its list of images names it. For example: 'images/login.png' or 'image-3fa9c1d2'.";

/// VIM-FR-FSWQ: the most images that one turn shows.
pub const TURN_IMAGES: usize = 10;

const fn refusal(
    kind: FixedKind,
    message: &'static str,
    code: &'static str,
    retryable: bool,
) -> ToolRefusal {
    ToolRefusal::Fixed { kind, message, code, retryable }
}

const BLANK: ToolRefusal = refusal(
    FixedKind::InvalidArgs,
    "Give the document and the image. Both must have a value.",
    "blank_argument",
    true,
);
const NOT_IN_DOCUMENT: ToolRefusal = refusal(
    FixedKind::NotFound,
    "That document has no such image. Read the document again and give the image as its list of images names it.",
    "image_not_in_document",
    true,
);
const NO_IMAGE_INPUT: ToolRefusal = refusal(
    FixedKind::Other,
    "The model of this turn does not accept images, so no image can be shown. Work from the text, and say that you did not see the image.",
    "no_image_input",
    false,
);
const LIMIT: ToolRefusal = refusal(
    FixedKind::Other,
    "This turn has shown 10 images, which is the most. Work with what you have seen.",
    "image_limit",
    false,
);

/// VIM-FR-HVMI: the refusal of an image that is not visible.
fn not_visible(unseen: Unseen) -> ToolRefusal {
    let message = match unseen {
        Unseen::Web => "That image cannot be shown: web address, not loaded.",
        Unseen::Outside => "That image cannot be shown: outside the project.",
        Unseen::Missing => "That image cannot be shown: no such file.",
        Unseen::TooLarge => "That image cannot be shown: too large.",
        Unseen::Unsupported => "That image cannot be shown: not a supported image type.",
    };
    refusal(FixedKind::Other, message, unseen.code(), false)
}

/// One image that waits for the end of its round.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShownImage {
    /// The line before the image, which names it and its document.
    pub context: String,
    pub media_type: String,
    /// Base64 of the bytes.
    pub data: String,
}

/// The images of one turn: whether its model accepts any, and those that the
/// loop has not added to the exchange yet.
#[derive(Default)]
pub struct TurnImages {
    accepts: AtomicBool,
    shown: AtomicUsize,
    waiting: Mutex<Vec<ShownImage>>,
}

impl TurnImages {
    /// AGC-FR-36: the capability of the endpoint, known when the turn starts.
    pub fn set_accepts(&self, accepts: bool) {
        self.accepts.store(accepts, Ordering::SeqCst);
    }

    pub fn accepts(&self) -> bool {
        self.accepts.load(Ordering::SeqCst)
    }

    /// The images since the last call of this function, in order.
    pub fn take(&self) -> Vec<ShownImage> {
        std::mem::take(&mut *self.waiting.lock().unwrap_or_else(|e| e.into_inner()))
    }

    fn add(&self, image: ShownImage) {
        self.shown.fetch_add(1, Ordering::SeqCst);
        self.waiting.lock().unwrap_or_else(|e| e.into_inner()).push(image);
    }

    fn is_full(&self) -> bool {
        self.shown.load(Ordering::SeqCst) >= TURN_IMAGES
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct ViewImageArgs {
    pub document: String,
    pub image: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ViewImageOutput {
    pub shown: bool,
    pub media_type: String,
    pub bytes: usize,
}

/// TLC-FR-06.
pub fn parameters() -> serde_json::Value {
    serde_json::json!({
        "type": "object",
        "properties": {
            "document": { "type": "string", "description": DOCUMENT_DESCRIPTION },
            "image": { "type": "string", "description": IMAGE_DESCRIPTION },
        },
        "required": ["document", "image"],
    })
}

/// VIM-FR-AZWK, VIM-FR-HVMI: the image `name` of `text`, with the line that
/// names it.
pub fn image_in(
    text: &str,
    place: Option<&Place<'_>>,
    name: &str,
) -> Result<(TextImage, ImageFile), ToolRefusal> {
    let reduced = images::reduce(text);
    let name = name.trim();
    let same = |image: &TextImage| {
        image.destination.trim() == name
            || image.name() == name
            || image.destination.trim().trim_start_matches("./") == name.trim_start_matches("./")
    };
    let named = images::images_of(&reduced.text).into_iter().find(same).or_else(|| {
        // An embedded image can stand outside an image reference.
        let id = images::id_in(name).filter(|id| reduced.embedded.contains_key(id))?;
        Some(TextImage { destination: String::new(), id: Some(id), alt: String::new(), end: 0 })
    });
    let image = named.ok_or(NOT_IN_DOCUMENT)?;
    let file = image.read(&reduced, place).map_err(not_visible)?;
    Ok((image, file))
}

/// VIM-FR-PPVO: `view_image` as a `rig` portable tool of one turn.
pub struct ViewImageTool<R: tauri::Runtime> {
    app: tauri::AppHandle<R>,
    session: String,
    input_files: Vec<String>,
    turn: Arc<TurnImages>,
    buffer: &'static LogBuffer,
}

impl<R: tauri::Runtime> ViewImageTool<R> {
    pub fn new(
        app: tauri::AppHandle<R>,
        session: impl Into<String>,
        input_files: Vec<String>,
        turn: Arc<TurnImages>,
    ) -> Self {
        ViewImageTool { app, session: session.into(), input_files, turn, buffer: &BUFFER }
    }

    /// The same tool, reporting into `buffer`.
    #[cfg(test)]
    fn with_buffer(mut self, buffer: &'static LogBuffer) -> Self {
        self.buffer = buffer;
        self
    }

    fn view(&self, args: &ViewImageArgs) -> Result<ViewImageOutput, ToolRefusal> {
        require_open_project(&self.app)?;
        // VIM-FR-JJOB: before any file is read.
        if !self.turn.accepts() {
            return Err(NO_IMAGE_INPUT);
        }
        let document = args.document.trim();
        if document.is_empty() || args.image.trim().is_empty() {
            return Err(BLANK);
        }
        if self.turn.is_full() {
            return Err(LIMIT);
        }
        let (image, file) = self.find(document, &args.image)?;
        let output = ViewImageOutput {
            shown: true,
            media_type: file.media_type.to_string(),
            bytes: file.bytes.len(),
        };
        self.turn.add(ShownImage {
            context: format!("[view_image: {} of {document}]", image.title()),
            media_type: output.media_type.clone(),
            data: base64::engine::general_purpose::STANDARD.encode(file.bytes),
        });
        Ok(output)
    }

    /// VIM-FR-DAQZ: the image in the text that `document` names, read on the
    /// terms of the read tool that takes the same value.
    fn find(&self, document: &str, name: &str) -> Result<(TextImage, ImageFile), ToolRefusal> {
        if crate::comments::is_document_id(document) {
            return self.find_in_reference(document, name);
        }
        let stored = super::require_stored_root(&self.app, &self.session)?;
        match crate::tasks::read_task_prompt(&stored, document) {
            Ok(task) => {
                let place = super::task_read::place_of(&stored, &task.task.id);
                return image_in(&task.content, place.as_ref(), name);
            }
            Err(error) => {
                if let Some(refusal) = super::task_read::refusal_of_known_task(&error) {
                    return Err(refusal);
                }
            }
        }
        let session = super::require_project_root(&self.app, &self.session)?;
        let (path, text) =
            super::file_read::text_of(session.access(), &stored, &self.input_files, document)?;
        let place = super::file_read::place_of(session.access(), &stored, &path);
        image_in(&text, Some(&place), name)
    }

    fn find_in_reference(
        &self,
        id: &str,
        name: &str,
    ) -> Result<(TextImage, ImageFile), ToolRefusal> {
        let collection = self
            .app
            .try_project_store::<crate::documents::DocumentsCollection>()
            .filter(|collection| collection.is_open())
            .ok_or(ToolRefusal::NoProjectOpen)?;
        let fs = crate::fs::project_fs_state(&self.app).ok_or(ToolRefusal::NoProjectOpen)?;
        let root = require_open_project(&self.app)?.root_fs().ok_or(ToolRefusal::NoProjectOpen)?;
        let (entry, text) = super::document_get::text_of(&collection, &fs, &self.app, id)?;
        let place = super::document_get::place_of(&root, &entry);
        image_in(&text, place.as_ref(), name)
    }

    /// VIM-FR-QCRX: the whole call with its record, which names no document and no
    /// image.
    fn run(&self, args: ViewImageArgs) -> Result<ViewImageOutput, ToolRefusal> {
        let outcome = self.view(&args);
        match &outcome {
            Ok(output) => log_tool_success(
                &self.app,
                self.buffer,
                NAME,
                log_fields! { "mediaType" => &output.media_type, "bytes" => output.bytes },
            ),
            Err(refusal) => {
                log_tool_refusal_with(&self.app, self.buffer, NAME, refusal, log_fields! {})
            }
        }
        outcome
    }
}

impl<R: tauri::Runtime> rig::tool::PortableTool for ViewImageTool<R> {
    const NAME: &'static str = NAME;

    type Args = ViewImageArgs;
    type Output = ViewImageOutput;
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
