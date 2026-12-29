//! The images of a file or a reference document under discussion
//! (AGC-FR-MOQP, AGC-FR-YLNR, AGC-FR-FYVS).

use super::*;
use crate::document_images::{images_of, size_words, Place, Reduced};
use base64::Engine as _;

/// AGC-FR-MOQP: the most image parts of one document.
pub(super) const DOCUMENT_IMAGES: usize = 20;

/// AGC-FR-MOQP, AGC-FR-YLNR: the parts of `text`, a part of the text of
/// `reduced`: each image after its first reference, which stays in the text.
pub(super) fn image_parts(
    text: &str,
    prefix: &str,
    suffix: &str,
    reduced: &Reduced,
    place: Option<&Place<'_>>,
) -> Vec<InputPart> {
    let mut parts = Vec::new();
    let mut prose = prefix.to_string();
    let (mut cursor, mut shown) = (0usize, 0usize);
    for image in images_of(text) {
        let Some(before) = text.get(cursor..image.end) else { continue };
        prose.push_str(before);
        cursor = image.end;
        let title = image.title();
        if shown == DOCUMENT_IMAGES {
            prose.push_str(&match image.look(reduced, place) {
                Ok(_) => format!(" [image: {title}, not shown here. See it with view_image.]"),
                Err(unseen) => format!(" [image: {title}, not shown: {}]", unseen.reason()),
            });
            continue;
        }
        match image.read(reduced, place) {
            Ok(file) => {
                shown += 1;
                let size = size_words(file.bytes.len() as u64);
                parts.push(InputPart::Text(std::mem::take(&mut prose)));
                parts.push(InputPart::Image(InputImage {
                    data: base64::engine::general_purpose::STANDARD.encode(&file.bytes),
                    media_type: file.media_type.to_string(),
                    context: format!(" [image: {title}]"),
                    metadata: format!(" [image: {title} ({}, {size}), not shown]", file.media_type),
                }));
            }
            Err(unseen) => {
                prose.push_str(&format!(" [image: {title}, not shown: {}]", unseen.reason()))
            }
        }
    }
    prose.push_str(&text[cursor..]);
    prose.push_str(suffix);
    parts.push(InputPart::Text(prose));
    parts
}
