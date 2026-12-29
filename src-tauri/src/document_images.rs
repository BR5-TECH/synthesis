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
};
pub use place::{ImageFile, Place, Unseen};
pub use reduced::{holds_mark, id_in, reduce, Embedded, Reduced};

/// Whether a path names a Markdown document, whose image references are read.
pub fn is_markdown(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    [".md", ".markdown", ".mdx"].iter().any(|end| lower.ends_with(end))
}

#[cfg(test)]
pub(crate) mod tests;
