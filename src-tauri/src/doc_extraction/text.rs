//! CMS-FR-HWQB, CMS-FR-TXNV, CMS-FR-PTKT: the text and the embedded images of
//! a plain text or Markdown file.
//!
//! The base64 of an embedded image never stays in the text: the reduced text
//! of `document_images` has a short mark in its place, and the image is an
//! item of its own after the reference that shows it.

use std::collections::HashSet;

use super::docx::{dimensions, png_preview};
use super::{ExtractError, RawImage, RawItem, MAX_DOCUMENT_IMAGES, MAX_TEXT_BYTES};
use crate::document_images::{images_of, marks_of, reduce, Embedded, MODEL_TYPES};

pub(super) fn parse(bytes: &[u8]) -> Result<Vec<RawItem>, ExtractError> {
    let whole = decode(bytes);
    // A file with a NUL character is a binary file with the name of a text.
    if whole.contains('\0') {
        return Err(ExtractError::Unreadable("text: a NUL character".to_string()));
    }
    let reduced = reduce(&whole);
    let text = reduced.text.as_str();
    // CMS-FR-LZZV: text above the largest limit is above every limit.
    if text.len() > MAX_TEXT_BYTES {
        return Err(ExtractError::TooLarge);
    }
    let mut items = Vec::new();
    let mut cursor = 0usize;
    for (index, (end, embedded)) in places(text, &reduced.embedded).into_iter().enumerate() {
        if end > cursor {
            items.push(RawItem::Text(text[cursor..end].to_string()));
            cursor = end;
        }
        items.push(RawItem::Image(image(embedded, index < MAX_DOCUMENT_IMAGES)));
    }
    if cursor < text.len() {
        items.push(RawItem::Text(text[cursor..].to_string()));
    }
    Ok(items)
}

/// CMS-FR-HWQB: the characters of the file. Bytes that do not decode become
/// U+FFFD, so an old file in another encoding stays readable.
fn decode(bytes: &[u8]) -> String {
    let utf16 = |rest: &[u8], unit: fn([u8; 2]) -> u16| {
        let (pairs, odd) = rest.as_chunks::<2>();
        let units: Vec<u16> = pairs.iter().map(|pair| unit(*pair)).collect();
        let mut text = String::from_utf16_lossy(&units);
        // Half a character at the end does not decode.
        if !odd.is_empty() {
            text.push(char::REPLACEMENT_CHARACTER);
        }
        text
    };
    match bytes {
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        [0xFF, 0xFE, rest @ ..] => utf16(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => utf16(rest, u16::from_be_bytes),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

/// CMS-FR-TXNV: each embedded image one time, with the offset in the reduced
/// text that it stands at, in the order of the text.
fn places<'r>(
    text: &str,
    embedded: &'r std::collections::HashMap<String, Embedded>,
) -> Vec<(usize, &'r Embedded)> {
    // Most files hold no image, and a large log needs no Markdown parse.
    if embedded.is_empty() {
        return Vec::new();
    }
    let mut seen: HashSet<String> = HashSet::new();
    let mut found = Vec::new();
    for shown in images_of(text) {
        let Some(id) = shown.id else { continue };
        let Some(image) = embedded.get(&id) else { continue };
        if seen.insert(id) {
            found.push((shown.end, image));
        }
    }
    // An image that no reference shows, such as one in an HTML tag.
    for (id, end) in marks_of(text) {
        let Some(image) = embedded.get(&id) else { continue };
        if seen.insert(id) {
            let line_end = text[end..].find('\n').map_or(text.len(), |at| end + at + 1);
            found.push((line_end, image));
        }
    }
    found.sort_by_key(|(end, _)| *end);
    found
}

/// CMS-FR-PTKT: an image in a type that a model accepts is sent as it is, and
/// another format that `image` decodes becomes a PNG. The others are metadata.
/// The size is never given, because no embedded image is too small
/// (CMS-FR-NHCE). An image past the cap is not decoded.
fn image(embedded: &Embedded, within_cap: bool) -> RawImage {
    let bytes = embedded.bytes().unwrap_or_default();
    // `image` can be built with no WebP decoder, so a WebP passes by its first
    // bytes alone.
    let passed = crate::task_assets::raster_type_of_bytes(&bytes)
        .filter(|kind| MODEL_TYPES.contains(kind))
        .filter(|kind| *kind == "image/webp" || dimensions(&bytes).is_some());
    let (media_type, data) = match passed {
        Some(kind) => (kind, within_cap.then_some(bytes)),
        None if dimensions(&bytes).is_none() => ("application/octet-stream", None),
        None => {
            let preview = within_cap.then(|| png_preview(&bytes)).flatten();
            ("image/png", preview.map(|(_, png)| png))
        }
    };
    RawImage { size: None, media_type: media_type.to_string(), data }
}
