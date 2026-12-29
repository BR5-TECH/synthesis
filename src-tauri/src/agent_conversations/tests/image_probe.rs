//! The one model call of an image check (`AAP-ai-api-integrations.md`
//! AAP-FR-OFTU, AAP-FR-PWSH).

use super::*;
use std::sync::Mutex as StdMutex;
use std::time::Duration;

// AAP-FR-OFTU: one section with the text and then the PNG, and no tool.
#[test]
fn the_request_holds_the_text_and_the_image() {
    let request = image_check_request();
    assert!(request.tools.is_empty() && request.native_tools.is_empty());
    assert_eq!(request.input.len(), 1);
    match request.input[0].parts.as_slice() {
        [InputPart::Text(text), InputPart::Image(image)] => {
            assert_eq!(text, IMAGE_CHECK_PROMPT);
            assert_eq!(image.media_type, "image/png");
            assert_eq!(image.data, IMAGE_CHECK_PNG);
            assert_eq!(image.context, "", "the image has no context text");
        }
        other => panic!("{other:?}"),
    }
}

// AAP-FR-OFTU: the image is a good PNG of 64×64 pixels. A damaged one would turn images off
// for each model that sees them, so the whole picture is decoded.
#[test]
fn the_image_is_a_good_picture_of_64_pixels() {
    use base64::Engine as _;
    let bytes = base64::engine::general_purpose::STANDARD.decode(IMAGE_CHECK_PNG).unwrap();
    let picture = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
        .expect("a picture that decodes");
    assert_eq!((picture.width(), picture.height()), (64, 64));
}

struct Recording {
    outcome: Result<ModelReply, CallFailure>,
    seen: StdMutex<Vec<(AiApiCall, Duration)>>,
}

impl CompletionSeam for Recording {
    fn complete(
        &self,
        _request: &AgentRequest,
        _exchange: &[rig::completion::Message],
        endpoint: &AiApiCall,
        timeout: Duration,
    ) -> Result<ModelReply, CallFailure> {
        self.seen.lock().unwrap().push((endpoint.clone(), timeout));
        self.outcome.clone()
    }
}

fn endpoint() -> AiApiCall {
    AiApiCall {
        max_output_tokens: Some(IMAGE_CHECK_OUTPUT_LIMIT),
        context_size: crate::ai_api::DEFAULT_CONTEXT_SIZE,
        provider: "custom".into(),
        base_url: "https://gw.example.com".into(),
        api_key: Some("k".into()),
        model_id: Some("m".into()),
        reasoning: None,
        accepts_image_input: false,
        model_mode: None,
        turn_timeout_ms: Some(900_000),
    }
}

// AAP-FR-PWSH, AAP-FR-OFTU: the call passes the endpoint as it is, with the
// 60 s limit, and gives back the outcome with its status.
#[test]
fn the_call_passes_the_endpoint_and_returns_the_outcome() {
    let ok = Recording { outcome: Ok(ModelReply::default()), seen: StdMutex::new(Vec::new()) };
    assert_eq!(image_check_call(&ok, &endpoint()), Ok(()));
    assert_eq!(ok.seen.lock().unwrap().clone(), vec![(endpoint(), Duration::from_secs(60))]);

    let failure = CallFailure {
        status: Some(415),
        ..CallFailure::new(FAIL_INVALID_REQUEST, class::HTTP_STATUS)
    };
    let refused = Recording { outcome: Err(failure.clone()), seen: StdMutex::new(Vec::new()) };
    assert_eq!(image_check_call(&refused, &endpoint()), Err(failure));
}
