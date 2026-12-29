//! The one model call of an image check (`AAP-ai-api-integrations.md`
//! AAP-FR-PWSH, AAP-FR-OFTU).
//!
//! The call goes through the completion seam that every conversation call
//! uses, with an input of one section that holds a short text and one small PNG
//! image. The caller reads the outcome and decides what it means.

use std::time::Duration;

use super::rig_messages::opening_exchange;
use super::{
    AgentRequest, CallFailure, CompletionSeam, InputImage, InputPart, InputSection,
    TAG_CURRENT_COMMENT,
};
use crate::ai_api::AiApiCall;

/// AAP-FR-OFTU: the time limit of the check call.
pub const IMAGE_CHECK_TIMEOUT: Duration = Duration::from_secs(60);
/// AAP-FR-OFTU: the output limit of the check call.
pub const IMAGE_CHECK_OUTPUT_LIMIT: u64 = 16;
/// AAP-FR-OFTU: the text of the check message.
pub const IMAGE_CHECK_PROMPT: &str = "Reply with OK.";
/// AAP-FR-OFTU: one blue 64×64 PNG, base64-encoded. Some endpoints refuse a
/// picture of a few pixels.
pub const IMAGE_CHECK_PNG: &str =
    "iVBORw0KGgoAAAANSUhEUgAAAEAAAABACAIAAAAlC+aJAAAAT0lEQVR42u3PQQkAAAgEsItjJhMbywi+hcEKLNXzWgQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQELgtZCaEttSk+KwAAAABJRU5ErkJggg==";

/// AAP-FR-OFTU: the request of the check: no tool, and one section that holds
/// the text and the image.
pub fn image_check_request() -> AgentRequest {
    let metadata = "[image: image/png, 64×64 test image]".to_string();
    AgentRequest {
        instructions: "This is a check that you can read an image.".to_string(),
        input: vec![InputSection {
            tag: TAG_CURRENT_COMMENT.to_string(),
            attributes: Vec::new(),
            body: format!("{IMAGE_CHECK_PROMPT}\n{metadata}"),
            truncated: false,
            parts: vec![
                InputPart::Text(IMAGE_CHECK_PROMPT.to_string()),
                InputPart::Image(InputImage {
                    data: IMAGE_CHECK_PNG.to_string(),
                    media_type: "image/png".to_string(),
                    // AAP-FR-OFTU: the message holds the prompt and the
                    // image only, so the image has no context text.
                    context: String::new(),
                    metadata,
                }),
            ],
        }],
        ..Default::default()
    }
}

/// AAP-FR-PWSH, AAP-FR-OFTU: send the check call. The caller gives the
/// endpoint with its output limit and its reasoning already set.
// Reason: `CallFailure` is the error of the whole completion seam.
#[allow(clippy::result_large_err)]
pub fn image_check_call(
    seam: &dyn CompletionSeam,
    endpoint: &AiApiCall,
) -> Result<(), CallFailure> {
    let request = image_check_request();
    let exchange = opening_exchange(&request, true);
    seam.complete(&request, &exchange, endpoint, IMAGE_CHECK_TIMEOUT).map(|_| ())
}
