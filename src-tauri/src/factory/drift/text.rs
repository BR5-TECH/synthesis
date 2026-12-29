//! The two comparisons of the application with a file of the checkout: a quote
//! (DRF-FR-ZHQV) and an edit of an HLD file (DRF-FR-YBXV). Pure.

use super::model::HldEdit;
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

/// DRF-FR-YBXV: `text` with `edit` applied. The old text stands exactly once in
/// it. The empty old text adds the new text after the named heading.
pub fn apply_edit(text: &str, edit: &HldEdit) -> Result<String, EditRefusal> {
    if edit.old == edit.new || (edit.old.is_empty() && edit.new.trim().is_empty()) {
        return Err(EditRefusal::NoChange);
    }
    if !edit.old.is_empty() {
        let mut found = text.match_indices(&edit.old);
        let Some((at, _)) = found.next() else { return Err(EditRefusal::OldTextGone) };
        if found.next().is_some() {
            return Err(EditRefusal::OldTextRepeated);
        }
        return Ok(format!("{}{}{}", &text[..at], edit.new, &text[at + edit.old.len()..]));
    }
    let named = edit.heading.as_deref().unwrap_or_default();
    let named = without_marker(named).trim().trim_start_matches('#').trim().to_string();
    let found: Vec<usize> =
        headings(text).into_iter().filter(|(_, text)| *text == named).map(|(at, _)| at).collect();
    let [at] = found[..] else { return Err(EditRefusal::HeadingUnknown) };
    let lines: Vec<&str> = text.split('\n').collect();
    let rest = lines[at + 1..].join("\n");
    let head = lines[..=at].join("\n");
    let rest = rest.trim_start_matches(['\r', '\n']);
    let tail = if rest.is_empty() { String::new() } else { format!("\n{rest}") };
    Ok(format!("{head}\n\n{}\n{tail}", edit.new.trim_matches(['\r', '\n'])))
}

/// DRF-FR-DMRS: the hash of the text of a specification. A line end of another
/// system is no change.
pub fn text_hash(text: &str) -> String {
    crate::fs::sha256_bytes(text.replace("\r\n", "\n").as_bytes())
}
