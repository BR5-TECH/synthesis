//! Chunking (BMI-FR-05 to BMI-FR-07) and file language detection (BMI-FR-08).

use std::borrow::Cow;
use std::collections::VecDeque;

use bm25::Language;

use super::units::{self, estimated_tokens, Unit};
use super::MAX_CHUNK_TOKENS;

/// BMI-FR-IFYH.
const MAX_HEADING_CHARS: usize = 80;
/// What stands before the new text of a chunk: its context line, and the header of a table
/// or the repeated sentences.
const MAX_CONTEXT_TOKENS: usize = 100;
const MAX_LEAD_TOKENS: usize = MAX_CONTEXT_TOKENS + REPEATED_TOKENS;
/// BMI-FR-CZMJ.
const REPEATED_SENTENCES: usize = 2;
pub(super) const REPEATED_TOKENS: usize = 60;
/// Stands between two headings of a context line.
const PLACES: &str = " › ";
/// DCL-FR-GLUS: stands between two pages of the text of a PDF.
const PAGE_END: char = '\u{c}';

// ---------------------------------------------------------------------------
// Chunking (BMI-FR-05, BMI-FR-06, BMI-FR-07)
// ---------------------------------------------------------------------------

/// Whether a line opens or closes a fenced code block.
pub(super) fn is_fence(line: &str) -> bool {
    let t = line.trim_start();
    t.starts_with("```") || t.starts_with("~~~")
}

/// Whether a line is an ATX Markdown heading.
///
/// Deliberately not applied inside a fenced code block by [`split_at_headings`]:
/// a shell comment (`# rebuild the index`) is not a section boundary, and
/// splitting on one would cut a code sample in half.
fn is_heading(line: &str) -> bool {
    let t = line.trim_start();
    let hashes = t.chars().take_while(|c| *c == '#').count();
    (1..=6).contains(&hashes) && matches!(t.chars().nth(hashes), Some(c) if c == ' ' || c == '\t')
}

/// Whether `text` carries heading structure at all — the choice BMI-FR-05 makes
/// between splitting at headings and falling back to the size-bounded blocks of
/// BMI-FR-06.
fn has_headings(text: &str) -> bool {
    let mut in_fence = false;
    for line in text.lines() {
        if is_fence(line) {
            in_fence = !in_fence;
            continue;
        }
        if !in_fence && is_heading(line) {
            return true;
        }
    }
    false
}

/// BMI-FR-05: a chunk runs from one heading to the next heading of any level,
/// so headings never nest one chunk inside another. The content preceding the
/// first heading is a section of its own.
fn split_at_headings(text: &str) -> Vec<String> {
    let mut sections: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut in_fence = false;
    for line in text.lines() {
        if is_fence(line) {
            in_fence = !in_fence;
        } else if !in_fence && is_heading(line) && !current.is_empty() {
            sections.push(std::mem::take(&mut current));
        }
        current.push_str(line);
        current.push('\n');
    }
    if !current.is_empty() {
        sections.push(current);
    }
    sections
}

/// The way a text is divided into chunks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Cut {
    /// BMI-FR-05: at its headings. A text with none is one section.
    #[default]
    Markdown,
    /// BMI-FR-CZMJ: a `text` document with this name.
    Text(String),
    /// BMI-FR-CZMJ: the text of a `pdf` document with this name.
    Pdf(String),
}

/// The level and the text of an ATX heading.
fn heading_of(line: &str) -> Option<(usize, String)> {
    is_heading(line).then(|| {
        let line = line.trim();
        let level = line.chars().take_while(|c| *c == '#').count();
        let text = line[level..].trim().trim_end_matches('#').trim();
        (level, crate::comments::one_line(text, MAX_HEADING_CHARS))
    })
}

/// BMI-FR-IFYH: the line that says where a chunk stands, with the blank line after it. Of
/// a path that is too long, the headings after the first one go, and then the rest is cut.
fn context_line(places: &[String]) -> String {
    let mut places: Vec<&str> =
        places.iter().map(String::as_str).filter(|place| !place.is_empty()).collect();
    if places.is_empty() {
        return String::new();
    }
    let fits = |places: &[&str]| estimated_tokens(&places.join(PLACES)) <= MAX_CONTEXT_TOKENS;
    while places.len() > 2 && !fits(&places) {
        places.remove(1);
    }
    // One character is at most one token.
    let most = (MAX_CONTEXT_TOKENS - PLACES.len()) / places.len();
    let short: Vec<String> = match fits(&places) {
        true => places.iter().map(|place| place.to_string()).collect(),
        false => places.iter().map(|place| crate::comments::one_line(place, most)).collect(),
    };
    format!("{}\n\n", short.join(PLACES))
}

/// The chunks of one run of units, in their order.
struct Packer<'a> {
    /// BMI-FR-CZMJ: the lines of the text mean nothing, and a chunk starts with the end of
    /// the one before it.
    prose: bool,
    /// The context line of a chunk: whether it is the first one, and the byte at which its
    /// new text starts.
    context: &'a dyn Fn(bool, usize) -> String,
}

impl Packer<'_> {
    fn pack(&self, units: Vec<Unit>) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let mut waiting: VecDeque<Unit> = units.into();
        let mut at = 0;
        let mut lead = (self.context)(true, 0);
        let (mut body, mut size) = (String::new(), estimated_tokens(&lead));
        let mut only_heading = true;
        while let Some(unit) = waiting.pop_front() {
            // Two runs of letters that touch are one, so the sum holds after white space.
            let with_unit = match body.is_empty() || body.ends_with(char::is_whitespace) {
                true => size + estimated_tokens(&unit.text),
                false => estimated_tokens(&format!("{lead}{body}{}", unit.text)),
            };
            // A chunk takes at least one unit, so each round comes nearer to the end.
            let must_take = body.is_empty() && unit.is_smallest();
            if with_unit <= MAX_CHUNK_TOKENS || must_take {
                only_heading &= unit.is_heading;
                at += unit.text.len();
                body.push_str(&unit.text);
                size = with_unit;
                continue;
            }
            // A unit that a new chunk can not hold, or that would leave a heading alone, is
            // divided. Any other one starts the next chunk.
            let too_long = estimated_tokens(&unit.text) > MAX_CHUNK_TOKENS - MAX_LEAD_TOKENS;
            if (too_long || only_heading || body.is_empty()) && !unit.is_smallest() {
                unit.finer(self.prose).into_iter().rev().for_each(|part| waiting.push_front(part));
                continue;
            }
            let mut next = (self.context)(false, at);
            if self.prose {
                next.push_str(&last_sentences(&body));
            } else if let Some(header) = &unit.header {
                next.push_str(header);
            }
            out.push(format!("{lead}{body}"));
            size = estimated_tokens(&next);
            lead = next;
            body.clear();
            only_heading = false;
            waiting.push_front(unit);
        }
        if !body.trim().is_empty() {
            out.push(format!("{lead}{body}"));
        }
        out
    }
}

/// BMI-FR-CZMJ: the end of a chunk that the next one repeats.
fn last_sentences(body: &str) -> String {
    let all = units::sentences(body);
    let mut from = all.len();
    let mut size = 0;
    while from > 0 && all.len() - from < REPEATED_SENTENCES {
        size += estimated_tokens(&all[from - 1]);
        if size > REPEATED_TOKENS {
            break;
        }
        from -= 1;
    }
    let mut text = all[from..].concat();
    if !text.is_empty() && !text.ends_with(char::is_whitespace) {
        text.push(' ');
    }
    text
}

/// Divide a Markdown file, or a file with no headings, into the documents that are indexed
/// for it (BMI-FR-05, BMI-FR-06). Chunks come back in file order, which is what makes
/// their positions the `chunk_ordinal` of BMI-FR-07.
///
/// A chunk holding nothing but whitespace is dropped rather than indexed: it
/// would match no query and would only shift every later ordinal.
pub fn chunk_text(text: &str) -> Vec<String> {
    chunk_file(text, &Cut::Markdown)
}

/// BMI-FR-05, BMI-FR-FGGU: the chunks of a text.
pub fn chunk_file(text: &str, cut: &Cut) -> Vec<String> {
    // Line endings are normalised first, so a CRLF file gives the chunks of an LF file.
    let normalised;
    let text = if text.contains('\r') {
        normalised = text.replace("\r\n", "\n").replace('\r', "\n");
        normalised.as_str()
    } else {
        text
    };
    let text = &*without_embedded_data(text);
    match cut {
        Cut::Markdown => markdown_chunks(text),
        Cut::Text(name) => {
            let context = |_: bool, _: usize| context_line(&[named(name)]);
            Packer { prose: true, context: &context }.pack(units::paragraphs(text))
        }
        Cut::Pdf(name) => {
            // A form feed stands between two pages (DCL-FR-GLUS).
            let pages: Vec<usize> = text.match_indices(PAGE_END).map(|(at, _)| at).collect();
            let context = |_: bool, at: usize| {
                let from = at + (text[at..].len() - text[at..].trim_start().len());
                let page = 1 + pages.partition_point(|end| *end < from);
                context_line(&[named(name), format!("page {page}")])
            };
            let chunks =
                Packer { prose: true, context: &context }.pack(units::sentence_units(text));
            chunks.into_iter().map(|chunk| chunk.replace(PAGE_END, "\n")).collect()
        }
    }
}

/// BMI-FR-XXQG: `text` with the encoded bytes of each `data:` address left out. The kind
/// of the data stays, and so does the text around it.
pub(super) fn without_embedded_data(text: &str) -> Cow<'_, str> {
    const MARK: &str = ";base64,";
    if !text.contains(MARK) {
        return text.into();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(MARK) {
        let after = &rest[at + MARK.len()..];
        let encoded =
            |c: char| c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '=' | '-' | '_');
        let is_data = rest[..at].rsplit(|c: char| c.is_whitespace() || "(\"'<".contains(c)).next();
        let is_data = is_data.is_some_and(|address| address.starts_with("data:"));
        let kept = if is_data { after.trim_start_matches(encoded) } else { after };
        out.push_str(&rest[..at]);
        if !is_data {
            out.push_str(MARK);
        }
        rest = kept;
    }
    out.push_str(rest);
    out.into()
}

fn named(name: &str) -> String {
    crate::comments::one_line(name, MAX_HEADING_CHARS)
}

fn markdown_chunks(text: &str) -> Vec<String> {
    let sections =
        if has_headings(text) { split_at_headings(text) } else { vec![text.to_string()] };
    let mut path: Vec<(usize, String)> = Vec::new();
    let mut out = Vec::new();
    for section in sections {
        let heading = section.lines().next().and_then(heading_of);
        if let Some((level, _)) = &heading {
            path.retain(|(above, _)| above < level);
        }
        let above: Vec<String> = path.iter().map(|(_, text)| text.clone()).collect();
        let has_heading = heading.is_some();
        path.extend(heading);
        let all: Vec<String> = path.iter().map(|(_, text)| text.clone()).collect();
        let context =
            |first: bool, _: usize| context_line(if first && has_heading { &above } else { &all });
        let section = section.trim_start_matches('\n');
        if !section.trim().is_empty() {
            let units = units::markdown_units(section, has_heading);
            out.extend(Packer { prose: false, context: &context }.pack(units));
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Language (BMI-FR-08)
// ---------------------------------------------------------------------------

/// BMI-FR-08: detect a file's language once, over the whole file's text.
///
/// A file whose language cannot be determined, or whose language has no stemmer
/// in this tokenizer's set, falls back to English rather than being left
/// unstemmed or unindexed — a short heading-only chunk is therefore stemmed as
/// the document it came from rather than guessed at on its own few words.
pub fn detect_file_language(text: &str) -> Language {
    if text.trim().is_empty() {
        return Language::English;
    }
    Language::try_from(whichlang::detect_language(text)).unwrap_or(Language::English)
}

/// A stable key for a language, so shards order deterministically. `Language`
/// carries `Hash`/`Eq` but no `Ord`, and a `HashMap`'s iteration order would
/// make a merged result set's tie-breaking depend on hash seeding.
pub(super) fn language_key(language: &Language) -> &'static str {
    match language {
        Language::Arabic => "arabic",
        Language::Danish => "danish",
        Language::Dutch => "dutch",
        Language::English => "english",
        Language::French => "french",
        Language::German => "german",
        Language::Greek => "greek",
        Language::Hungarian => "hungarian",
        Language::Italian => "italian",
        Language::Norwegian => "norwegian",
        Language::Portuguese => "portuguese",
        Language::Romanian => "romanian",
        Language::Russian => "russian",
        Language::Spanish => "spanish",
        Language::Swedish => "swedish",
        Language::Tamil => "tamil",
        Language::Turkish => "turkish",
    }
}
