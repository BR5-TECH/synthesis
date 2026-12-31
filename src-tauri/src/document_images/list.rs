//! The images of a text, and the list of them that an agent reads
//! (DIM-FR-QWQX to DIM-FR-DXSM).

use super::{Embedded, ImageFile, Place, Reduced, Unseen};

/// DIM-FR-SBUW: the most images that a list names.
pub const LISTED_IMAGES: usize = 50;

/// The most characters of a destination or an alt text in a list.
const NAME_CHARS: usize = 200;

/// DIM-FR-JDRV: the types that a model accepts as image input.
pub const MODEL_TYPES: [&str; 4] = ["image/png", "image/jpeg", "image/gif", "image/webp"];

/// One image of a reduced text, at its first reference.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextImage {
    /// The destination, as the text has it.
    pub destination: String,
    /// The id of an embedded image.
    pub id: Option<String>,
    pub alt: String,
    /// The end of the first reference, in bytes of the reduced text.
    pub end: usize,
}

/// The type and the size of a visible image, or why it is not visible.
pub type FoundImage = Result<(&'static str, u64), Unseen>;

impl TextImage {
    /// How a list and `view_image` name the image.
    pub fn name(&self) -> String {
        match &self.id {
            Some(id) => format!("image-{id}"),
            None => one_line(&self.destination),
        }
    }

    /// The name with the alt text, where there is one.
    pub fn title(&self) -> String {
        match one_line(&self.alt) {
            alt if alt.is_empty() => self.name(),
            alt => format!("{} \"{alt}\"", self.name()),
        }
    }

    /// DIM-FR-JDRV, DIM-FR-RCDQ: whether an agent can see the image. `place` is
    /// `None` for a document outside the project.
    pub fn look(&self, reduced: &Reduced, place: Option<&Place<'_>>) -> FoundImage {
        let found = match self.embedded(reduced) {
            Some(embedded) => file_of(embedded).map(|f| (f.media_type, f.bytes.len() as u64)),
            None => self.at(place)?.look(&self.destination),
        }?;
        for_model(found.0).map(|_| found)
    }

    /// DIM-FR-JDRV: the bytes of the image, where an agent can see it.
    pub fn read(&self, reduced: &Reduced, place: Option<&Place<'_>>) -> Result<ImageFile, Unseen> {
        let file = match self.embedded(reduced) {
            Some(embedded) => file_of(embedded),
            None => self.at(place)?.read(&self.destination),
        }?;
        for_model(file.media_type).map(|_| file)
    }

    fn embedded<'r>(&self, reduced: &'r Reduced) -> Option<&'r Embedded> {
        self.id.as_ref().and_then(|id| reduced.embedded.get(id))
    }

    fn at<'p>(&self, place: Option<&'p Place<'p>>) -> Result<&'p Place<'p>, Unseen> {
        let lower = self.destination.trim().to_ascii_lowercase();
        let web = ["http:", "https:", "//"].iter().any(|start| lower.starts_with(start));
        place.ok_or(if web { Unseen::Web } else { Unseen::Outside })
    }
}

fn file_of(embedded: &Embedded) -> Result<ImageFile, Unseen> {
    let bytes = embedded.bytes().ok_or(Unseen::Unsupported)?;
    if bytes.len() as u64 > super::place::MAX_IMAGE_BYTES {
        return Err(Unseen::TooLarge);
    }
    let media_type = crate::task_assets::raster_type_of_bytes(&bytes).ok_or(Unseen::Unsupported)?;
    Ok(ImageFile { media_type, bytes })
}

fn for_model(media_type: &str) -> Result<(), Unseen> {
    MODEL_TYPES.contains(&media_type).then_some(()).ok_or(Unseen::Unsupported)
}

/// One line of at most [`NAME_CHARS`] characters.
fn one_line(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match line.chars().count() > NAME_CHARS {
        true => format!("{}…", line.chars().take(NAME_CHARS).collect::<String>()),
        false => line,
    }
}

/// DIM-FR-QWQX: the images of a reduced text, each one time, in order.
pub fn images_of(reduced_text: &str) -> Vec<TextImage> {
    images_within(reduced_text, 0..reduced_text.len())
}

/// The images with a reference in `range`. The whole text is read, because the
/// definition of a reference can stand outside the range.
pub fn images_within(reduced_text: &str, range: std::ops::Range<usize>) -> Vec<TextImage> {
    let mut seen = std::collections::HashSet::new();
    crate::task_assets::read_references(reduced_text)
        .images
        .into_iter()
        .filter(|used| used.start < range.end && used.end > range.start)
        .filter(|used| seen.insert(used.reference.clone()))
        .map(|used| TextImage {
            id: super::holds_mark(&used.reference).then(|| super::id_in(&used.reference)).flatten(),
            destination: used.reference,
            alt: used.alt,
            end: used.end,
        })
        .collect()
}

/// A size as an agent reads it.
pub fn size_words(bytes: u64) -> String {
    match bytes {
        0..=1023 => format!("{bytes} bytes"),
        1024..=1_048_575 => format!("{} KB", bytes / 1024),
        _ => format!("{:.1} MB", bytes as f64 / 1_048_576.0),
    }
}

/// Where `part`, a slice of `whole`, stands in it. `None` for an empty part.
fn range_of(whole: &str, part: &str) -> Option<std::ops::Range<usize>> {
    let start = (part.as_ptr() as usize).checked_sub(whole.as_ptr() as usize)?;
    (!part.is_empty() && start + part.len() <= whole.len()).then(|| start..start + part.len())
}

/// DIM-FR-SBUW, DIM-FR-DXSM: the image list of `text`, a slice of the text of
/// `reduced`. `accepts` is whether the model of the turn accepts images,
/// and `None` where the reader has no `view_image`.
pub fn image_list(
    text: &str,
    reduced: &Reduced,
    place: Option<&Place<'_>>,
    accepts: Option<bool>,
) -> Option<String> {
    let images = images_within(&reduced.text, range_of(&reduced.text, text)?);
    if images.is_empty() {
        return None;
    }
    let mut lines = vec![format!("[Images in this text: {}.", images.len())];
    for (index, image) in images.iter().take(LISTED_IMAGES).enumerate() {
        let state = match image.look(reduced, place) {
            Ok((media_type, bytes)) => format!(" ({media_type}, {})", size_words(bytes)),
            Err(unseen) => format!(": {}", unseen.reason()),
        };
        lines.push(format!("{}. {}{state}", index + 1, image.title()));
    }
    if images.len() > LISTED_IMAGES {
        lines.push(format!("{} more images are not named here.", images.len() - LISTED_IMAGES));
    }
    match accepts {
        Some(true) => lines.push("Use view_image to see one of them.".to_string()),
        Some(false) => lines.push("The model of this turn does not accept images.".to_string()),
        None => {}
    }
    Some(format!("{}]", lines.join("\n")))
}
