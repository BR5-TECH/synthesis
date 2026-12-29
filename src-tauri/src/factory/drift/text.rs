//! The two comparisons of the application with a file of the checkout: a quote
//! (DRF-FR-ZHQV) and an edit of an HLD file (DRF-FR-YBXV). Pure.

use std::ops::Range;

use super::model::{HldEdit, WrittenEdit};
use crate::factory::hld::parse::{headings, without_marker};

/// The words of a text, each one with its 0-based line. The ID marker of an HLD
/// feature is no part of a quote (HLI-FR-PRNP), so it is no word.
fn words(text: &str) -> Vec<(usize, String)> {
    text.lines()
        .enumerate()
        .flat_map(|(line, content)| {
            let content = without_marker(content).into_owned();
            content.split_whitespace().map(|word| (line, word.to_string())).collect::<Vec<_>>()
        })
        .collect()
}

/// DRF-FR-ZHQV: a text with its white space normalized, ready for many quotes.
pub struct Normalized {
    text: String,
    /// The offset in `text` where each word starts, with its 1-based line.
    starts: Vec<(usize, usize)>,
}

impl Normalized {
    pub fn of(text: &str) -> Self {
        let mut out = Self { text: String::new(), starts: Vec::new() };
        for (line, word) in words(text) {
            if !out.text.is_empty() {
                out.text.push(' ');
            }
            out.starts.push((out.text.len(), line + 1));
            out.text.push_str(&word);
        }
        out
    }

    /// The 1-based line where `quote` starts, or `None` where the text does not
    /// hold it. A quote with no word is in no text.
    pub fn line_of(&self, quote: &str) -> Option<usize> {
        let quote = Self::of(quote).text;
        if quote.is_empty() {
            return None;
        }
        let at = self.text.match_indices(&quote).map(|(at, _)| at).find(|at| {
            // A quote that is cut inside a word is another text.
            let end = at + quote.len();
            !splits_word(&self.text, *at) && !splits_word(&self.text, end)
        })?;
        let word = self.starts.partition_point(|(start, _)| *start <= at);
        self.starts.get(word.checked_sub(1)?).map(|(_, line)| *line)
    }

    pub fn holds(&self, quote: &str) -> bool {
        self.line_of(quote).is_some()
    }
}

/// Whether `at` stands between two letters or digits of `text`.
fn splits_word(text: &str, at: usize) -> bool {
    let is_word = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
    is_word(text[..at].chars().next_back()) && is_word(text[at..].chars().next())
}

/// DRF-FR-QBZE: whether two statements are the same text.
pub fn same_text(a: &str, b: &str) -> bool {
    Normalized::of(a).text == Normalized::of(b).text
}

/// DRF-FR-YBXV: why an edit does not match its file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditRefusal {
    /// The old text is not in the file.
    OldTextGone,
    /// The old text stands more than one time in the file.
    OldTextRepeated,
    /// The edit adds a text and names no heading of the file, or one that
    /// stands more than one time.
    HeadingUnknown,
    /// The edit changes nothing.
    NoChange,
}

impl EditRefusal {
    /// What is wrong, for the agent that wrote the edit.
    pub fn sentence(self) -> &'static str {
        match self {
            Self::OldTextGone => "the file does not hold the text of `old`, byte for byte",
            Self::OldTextRepeated => "the text of `old` stands more than one time in the file",
            Self::HeadingUnknown => {
                "`old` is empty, and `heading` is not the text of exactly one heading of the file"
            }
            Self::NoChange => "the edit changes nothing",
        }
    }
}

/// DRF-FR-YBXV: the place of `edit` in `text`, and the text that goes there. The
/// old text stands exactly once in it. The empty old text adds the new text after
/// the named heading.
fn place(text: &str, edit: &HldEdit) -> Result<(Range<usize>, String), EditRefusal> {
    if edit.old == edit.new || (edit.old.is_empty() && edit.new.trim().is_empty()) {
        return Err(EditRefusal::NoChange);
    }
    if !edit.old.is_empty() {
        let mut found = text.match_indices(&edit.old);
        let Some((at, _)) = found.next() else { return Err(EditRefusal::OldTextGone) };
        if found.next().is_some() {
            return Err(EditRefusal::OldTextRepeated);
        }
        return Ok((at..at + edit.old.len(), edit.new.clone()));
    }
    let named = edit.heading.as_deref().unwrap_or_default();
    let named = without_marker(named).trim().trim_start_matches('#').trim().to_string();
    let found: Vec<usize> =
        headings(text).into_iter().filter(|(_, text)| *text == named).map(|(at, _)| at).collect();
    let [at] = found[..] else { return Err(EditRefusal::HeadingUnknown) };
    let line_ends = text.match_indices('\n').map(|(end, _)| end);
    let start = line_ends.chain([text.len()]).nth(at).unwrap_or(text.len());
    let rest = text[start..].trim_start_matches(['\r', '\n']);
    let space = if rest.is_empty() { "" } else { "\n" };
    let added = format!("\n\n{}\n{space}", edit.new.trim_matches(['\r', '\n']));
    Ok((start..text.len() - rest.len(), added))
}

/// DRF-FR-YBXV: `text` with `edit` applied, or why the edit does not match.
pub fn apply_edit(text: &str, edit: &HldEdit) -> Result<String, EditRefusal> {
    write_edit(text, edit).map(|(text, _)| text)
}

/// [`apply_edit`], with what takes the edit back (DRF-FR-KNXC).
pub fn write_edit(text: &str, edit: &HldEdit) -> Result<(String, WrittenEdit), EditRefusal> {
    let (range, new) = place(text, edit)?;
    let out = format!("{}{new}{}", &text[..range.start], &text[range.end..]);
    let own = range.start..range.start + new.len();
    let wide = wide_enough(&out, own.clone());
    let (lead, trail) = (&out[wide.start..own.start], &out[own.end..wide.end]);
    let written = WrittenEdit {
        path: edit.path.clone(),
        before: format!("{lead}{}{trail}", &text[range]),
        after: out[wide.clone()].to_string(),
    };
    Ok((out, written))
}

/// `range` of `text`, with as many whole lines around it as it needs to stand in
/// the text one time.
fn wide_enough(text: &str, mut range: Range<usize>) -> Range<usize> {
    let stands_once = |part: &str| !part.trim().is_empty() && text.matches(part).count() == 1;
    while !stands_once(&text[range.clone()]) && range != (0..text.len()) {
        // One line more on each side: the end of the line that stands before it.
        let before = text[..range.start].trim_end_matches('\n');
        range.start = before.rfind('\n').map_or(0, |at| at + 1);
        range.end = text[range.end..].find('\n').map_or(text.len(), |at| range.end + at + 1);
    }
    range
}

/// DRF-FR-KNXC: `text` with the edit taken back, where the new text still stands
/// in it one time.
pub fn take_back(text: &str, written: &WrittenEdit) -> Option<String> {
    let mut found = text.match_indices(&written.after);
    let (at, _) = found.next()?;
    let once = found.next().is_none();
    once.then(|| format!("{}{}{}", &text[..at], written.before, &text[at + written.after.len()..]))
}

/// DRF-FR-DMRS: the hash of the text of a specification. A line end of another
/// system is no change.
pub fn text_hash(text: &str) -> String {
    crate::fs::sha256_bytes(text.replace("\r\n", "\n").as_bytes())
}
