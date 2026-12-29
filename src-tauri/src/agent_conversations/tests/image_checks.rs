//! The stored image check of a Custom model decides what a turn sends
//! (`AGC-agent-conversations.md` AGC-FR-14, `AAP-ai-api-integrations.md`
//! AAP-FR-VKMX, AAP-FR-HNRT).

use super::images::{encoded, open_task_discussion, task_with_two_embedded_images};
use super::*;
use crate::project_settings::ai_image_checks::{
    save_ai_image_check, ImageCheckResult, ModelImageCheck,
};

/// A turn of a plain agent on the Custom provider, whose model `m` declares no
/// image input, with `stored` in the project-local store. Returns whether the
/// endpoint took images, the image count of the request, and the omitted flag.
fn custom_turn(stored: Option<bool>) -> (bool, usize, bool) {
    use rig::completion::message::UserContent;

    let h = Harness::new(vec![Ok("Answered.".into())]);
    h.mount();
    let (task_id, first, _) = task_with_two_embedded_images(&h);
    h.seed_second_provider("custom");
    if let Some(images_enabled) = stored {
        save_ai_image_check(
            &h.root(),
            &ModelImageCheck {
                provider: "custom".into(),
                base_url: "https://provider.example/v1".into(),
                model_id: "m".into(),
                result: ImageCheckResult::Supported,
                checked_at: "2026-12-01T10:00:00Z".into(),
                images_enabled,
            },
        )
        .expect("stored");
    }
    h.create_plain_agent("arch");
    let discussion = open_task_discussion(&h, &task_id, "@arch what does this say?");
    let dispatched = h
        .dispatch("arch", ConversationOrigin::of(&discussion), &discussion.comments[0].id)
        .expect("dispatched");
    let terminal = wait_for_terminal(&h, &dispatched.id);
    assert_eq!(terminal.state, AgentTurnState::Delivered);

    let (_, endpoint) = h.seam.requests().into_iter().next().expect("one call");
    assert_eq!(endpoint.provider, "custom");
    let exchange = h.seam.exchanges();
    let rig::completion::Message::User { content } = &exchange[0][0] else {
        panic!("the input is a user message");
    };
    let images = content.iter().filter(|c| matches!(c, UserContent::Image(_))).count();
    let wire = format!("{exchange:?}");
    assert_eq!(wire.contains(&encoded(&first)), images > 0);
    (endpoint.accepts_image_input, images, terminal.images_omitted)
}

// AGC-FR-14, AAP-FR-VKMX: a `supported` check of the open project makes the
// turn carry its pictures.
#[test]
fn a_supported_check_makes_the_turn_carry_its_pictures() {
    assert_eq!(custom_turn(Some(true)), (true, 2, false));
}

// AGC-FR-14, AAP-FR-HNRT: images stopped by the author give the text-only
// request.
#[test]
fn images_stopped_give_the_text_only_request() {
    assert_eq!(custom_turn(Some(false)), (false, 0, true));
}

// AGC-FR-14, AAP-FR-VKMX, AAP-FR-35: with no check and no declaration, images are on.
#[test]
fn no_check_and_no_declaration_send_the_pictures() {
    assert_eq!(custom_turn(None), (true, 2, false));
}
