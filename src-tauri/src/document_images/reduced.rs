//! The reduced text of a document: its text with no bytes of an embedded image
//! (DIM-FR-QFDV, DIM-FR-TSCK).

use std::collections::HashMap;
use std::sync::OnceLock;

use base64::Engine as _;
use regex::Regex;
use sha2::{Digest, Sha256};

/// DIM-FR-QFDV: the shortest base64 text that is taken out.
const MIN_CHARS: usize = 256;

/// DIM-FR-QFDV: a `data:` address of an image type, with a long base64
/// text.
fn embedded_pattern() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| {
        Regex::new(
            r"(?i)data:image/[a-z0-9.+-]+(?:;[a-z0-9=._-]+)*;base64,([a-z0-9+/_-]{254,}={0,2})",
        )
        .expect("the pattern is fixed")
    })
}

/// The mark in the place of the bytes, and its id.
fn mark_pattern() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| {
        Regex::new(r"\[image-([0-9a-f]{8})-left-out\]").expect("the pattern is fixed")
    })
}

/// The base64 text of one embedded image.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Embedded {
    base64: String,
}

impl Embedded {
    /// The bytes, or `None` where the text does not decode.
    pub fn bytes(&self) -> Option<Vec<u8>> {
        use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE};
        [&STANDARD, &STANDARD_NO_PAD, &URL_SAFE].iter().find_map(|e| e.decode(&self.base64).ok())
    }
}

/// One replaced span: where it stood in the text, and the length of its mark.
#[derive(Clone, Copy, Debug)]
struct Cut {
    start: usize,
    chars: usize,
    mark_chars: usize,
}

/// DIM-FR-TSCK: a text with a mark in the place of the bytes of each embedded
/// image, and the images that were taken out.
#[derive(Clone, Debug, Default)]
pub struct Reduced {
    pub text: String,
    /// By id (DIM-FR-QFDV).
    pub embedded: HashMap<String, Embedded>,
    /// In characters of the whole text, in order.
    cuts: Vec<Cut>,
}

impl Reduced {
    /// The offset in the reduced text of a character offset in the whole text.
    /// An offset inside the bytes of an image is the start of its mark.
    pub fn offset_of(&self, whole: usize) -> usize {
        let mut shift = 0usize;
        for cut in &self.cuts {
            if whole <= cut.start {
                break;
            }
            if whole < cut.start + cut.chars {
                return cut.start - shift;
            }
            shift += cut.chars - cut.mark_chars;
        }
        whole - shift
    }
}

/// DIM-FR-TSCK: the reduced text of `text`.
pub fn reduce(text: &str) -> Reduced {
    let mut out = Reduced::default();
    let (mut from, mut chars) = (0usize, 0usize);
    for found in embedded_pattern().captures_iter(text) {
        let Some(bytes) = found.get(1).filter(|b| b.len() >= MIN_CHARS) else { continue };
        let before = &text[from..bytes.start()];
        chars += before.chars().count();
        out.text.push_str(before);
        let id: String = Sha256::digest(bytes.as_str().as_bytes())[..4]
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let mark = format!("[image-{id}-left-out]");
        out.cuts.push(Cut { start: chars, chars: bytes.len(), mark_chars: mark.len() });
        chars += bytes.len();
        out.text.push_str(&mark);
        out.embedded.insert(id, Embedded { base64: bytes.as_str().to_string() });
        from = bytes.end();
    }
    out.text.push_str(&text[from..]);
    out
}

/// The id of each mark in a reduced text and the offset of its end, in order.
pub fn marks_of(text: &str) -> impl Iterator<Item = (String, usize)> + '_ {
    mark_pattern().captures_iter(text).filter_map(|found| {
        let end = found.get(0)?.end();
        Some((found[1].to_string(), end))
    })
}

/// CVL-FR-EZRH: whether a text holds the mark of an embedded image.
pub fn holds_mark(text: &str) -> bool {
    mark_pattern().is_match(text)
}

/// VIM-FR-AZWK: the id of an embedded image that `name` gives: the mark, an
/// address with the mark, `image-<id>`, or the id alone.
pub fn id_in(name: &str) -> Option<String> {
    if let Some(found) = mark_pattern().captures(name) {
        return Some(found[1].to_string());
    }
    let id = name.strip_prefix("image-").unwrap_or(name);
    let is_id = id.len() == 8 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    is_id.then(|| id.to_string())
}
