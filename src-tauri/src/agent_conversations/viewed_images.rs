//! The images that `view_image` gave to a turn, in its exchange
//! (CVL-FR-ONOG, ERP-FR-LMMT).

use crate::tools::view_image::TurnImages;
use rig::completion::message::UserContent;
use rig::completion::Message;

/// ERP-FR-LMMT: the line in the place of an image that a replay does not hold.
pub(super) const IMAGE_NOT_KEPT: &str =
    "[This image is not kept. Call view_image again if you need it.]";

/// CVL-FR-ONOG: append the images of the round as one user message, each one
/// after the line that names it. Not every provider takes an image inside a
/// tool result.
pub(super) fn append(images: &TurnImages, exchange: &mut Vec<Message>) {
    let shown = images.take();
    if shown.is_empty() {
        return;
    }
    let mut content = Vec::with_capacity(shown.len() * 2);
    for image in shown {
        let media_type = super::rig_messages::rig_image_media_type(&image.media_type);
        content.push(UserContent::text(image.context));
        content.push(UserContent::image_base64(image.data, media_type, None));
    }
    exchange.push(Message::User { content });
}

/// ERP-FR-LMMT: the rounds with a line in the place of each image.
pub(super) fn without_images(rounds: Vec<Message>) -> Vec<Message> {
    with_line_for_images(rounds, IMAGE_NOT_KEPT)
}

/// The messages with `line` in the place of each image.
pub(super) fn with_line_for_images(mut rounds: Vec<Message>, line: &str) -> Vec<Message> {
    for message in &mut rounds {
        let Message::User { content } = message else { continue };
        for part in content.iter_mut() {
            if matches!(part, UserContent::Image(_)) {
                *part = UserContent::text(line);
            }
        }
    }
    rounds
}
