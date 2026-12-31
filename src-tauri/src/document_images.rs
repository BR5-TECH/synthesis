//! The images of a Markdown document (`DIM-document-images.md`): the image
//! files that a view draws, and the images that an agent sees or is told of.
//!
//! An image is read through a [`Place`] alone, which holds the root it can not
//! leave. Nothing here requests a web address (DIM-FR-VMHD, DIM-FR-RCDQ).

mod commands;
mod list;
mod place;
mod reduced;

pub use commands::*;
pub use list::{
    image_list, images_of, images_within, size_words, FoundImage, TextImage, LISTED_IMAGES,
    MODEL_TYPES,
};
pub use place::{ImageFile, Place, Unseen};
pub use reduced::{holds_mark, id_in, marks_of, reduce, Embedded, Reduced};

/// Whether a destination is a `data:` address of an image type that a view draws
/// (`documentImages.ts` has the same rule).
pub fn is_raster_data(destination: &str) -> bool {
    let lower = destination.trim().chars().take(24).collect::<String>().to_ascii_lowercase();
    lower.strip_prefix("data:image/").is_some_and(|rest| {
        let kind = rest.split([';', ',']).next().unwrap_or_default();
        rest.len() > kind.len()
            && ["png", "jpg", "jpeg", "gif", "webp", "bmp", "avif"].contains(&kind)
    })
}

/// Whether a path names a Markdown document, whose image references are read.
pub fn is_markdown(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    [".md", ".markdown", ".mdx"].iter().any(|end| lower.ends_with(end))
}

#[cfg(test)]
pub(crate) mod tests;
