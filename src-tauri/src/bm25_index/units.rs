//! The units that a long text is divided between (BMI-FR-UILV, BMI-FR-CZMJ), and the
//! estimate of its tokens (BMI-FR-MXUD). Every function here is pure.

use std::rc::Rc;

/// BMI-FR-MXUD: the tokens that an embedding model reads in `text`, with no model.
pub(super) fn estimated_tokens(text: &str) -> usize {
    let mut tokens = 0;
    let mut chars = text.chars().peekable();
    while let Some(first) = chars.next() {
        if first.is_ascii_alphabetic() {
            let (mut length, mut capitals) = (1usize, first.is_ascii_uppercase());
            while let Some(next) = chars.next_if(char::is_ascii_alphabetic) {
                length += 1;
                capitals &= next.is_ascii_uppercase();
            }
            tokens += match length {
                1 => 1,
                _ if capitals => length.div_ceil(2),
                2..=10 => (length.div_ceil(4) - 1).max(1),
                _ => length.div_ceil(4),
            };
        } else if first.is_ascii_digit() {
            let mut length = 1usize;
            while chars.next_if(char::is_ascii_digit).is_some() {
                length += 1;
            }
            tokens += length.div_ceil(2);
        } else if !first.is_whitespace() {
            tokens += 1;
        }
    }
    tokens
}

/// The characters of a part of a run that has no space. Each one is at most one token.
const SLICE_CHARS: usize = 200;

/// How far a unit is divided already.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Grain {
    Block,
    Line,
    Sentence,
    Word,
    Character,
}

/// One part of a text that a chunk takes whole.
#[derive(Clone, Debug)]
pub(super) struct Unit {
    pub text: String,
    grain: Grain,
    /// The header of a table, for a chunk that starts with a later row of it.
    pub header: Option<Rc<str>>,
    pub is_heading: bool,
}

impl Unit {
    fn new(text: String, grain: Grain) -> Unit {
        Unit { text, grain, header: None, is_heading: false }
    }

    /// The parts of this unit on the next finer grain. `prose` says that a line end means
    /// nothing, so the sentences come before the lines.
    pub(super) fn finer(&self, prose: bool) -> Vec<Unit> {
        let (next, parts) = match (self.grain, prose) {
            (Grain::Block, false) | (Grain::Sentence, true) => (Grain::Line, lines(&self.text)),
            (Grain::Block, true) | (Grain::Line, false) => (Grain::Sentence, sentences(&self.text)),
            (Grain::Sentence, false) | (Grain::Line, true) => (Grain::Word, words(&self.text)),
            (Grain::Word | Grain::Character, _) => (Grain::Character, slices(&self.text)),
        };
        let of_table = match self.grain {
            Grain::Block => table_header(&self.text),
            _ => None,
        };
        let mut parts = parts;
        if let Some(header) = &of_table {
            // The header stays with the first row, and only a later row brings it again.
            let first: String = parts.drain(..parts.len().min(3)).collect();
            let rows = parts
                .into_iter()
                .map(|text| Unit { header: Some(Rc::clone(header)), ..Unit::new(text, next) });
            return std::iter::once(Unit::new(first, next)).chain(rows).collect();
        }
        let part = |text| Unit { header: self.header.clone(), ..Unit::new(text, next) };
        parts.into_iter().map(part).collect()
    }

    pub(super) fn is_smallest(&self) -> bool {
        self.grain == Grain::Character
    }
}

/// A run with no place to cut, such as an encoded picture.
fn slices(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    chars.chunks(SLICE_CHARS).map(|part| part.iter().collect()).collect()
}

fn lines(text: &str) -> Vec<String> {
    text.split_inclusive('\n').map(String::from).collect()
}

fn words(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut after_space = true;
    for c in text.chars() {
        match out.last_mut() {
            Some(word) if c.is_whitespace() || !after_space => word.push(c),
            _ => out.push(c.into()),
        }
        after_space = c.is_whitespace();
    }
    out
}

/// Words that end with a full stop inside a sentence.
const SHORT_FORMS: [&str; 14] = [
    "e.g.", "i.e.", "al.", "cf.", "vs.", "fig.", "figs.", "eq.", "sec.", "no.", "dr.", "mr.",
    "ms.", "resp.",
];

/// The sentences of `text`, each with the white space after it.
pub(super) fn sentences(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        if !matches!(c, '.' | '!' | '?' | '。' | '！' | '？') {
            continue;
        }
        let mut end = at + c.len_utf8();
        while let Some((at, c)) = chars
            .next_if(|(_, c)| matches!(c, '.' | '!' | '?' | '"' | '\'' | ')' | ']' | '”' | '’'))
        {
            end = at + c.len_utf8();
        }
        let wide = matches!(c, '。' | '！' | '？');
        if !wide && chars.peek().is_some_and(|(_, next)| !next.is_whitespace()) {
            continue;
        }
        let word = text[start..end].rsplit(char::is_whitespace).next().unwrap_or_default();
        let word = word.trim_start_matches(['(', '[', '"']).to_lowercase();
        while let Some((at, c)) = chars.next_if(|(_, c)| c.is_whitespace()) {
            end = at + c.len_utf8();
        }
        let goes_on = chars.peek().is_some_and(|(_, next)| next.is_lowercase());
        if goes_on || SHORT_FORMS.contains(&word.as_str()) {
            continue;
        }
        out.push(text[start..end].to_string());
        start = end;
    }
    if start < text.len() {
        out.push(text[start..].to_string());
    }
    out
}

/// The header row and the delimiter row, where `text` is a table.
fn table_header(text: &str) -> Option<Rc<str>> {
    let mut rows = text.split_inclusive('\n');
    let (head, line) = (rows.next()?, rows.next()?);
    let delimits = |c: char| matches!(c, '|' | '-' | ':' | ' ' | '\n');
    let is_table =
        is_row(head) && is_row(line) && line.contains("--") && line.chars().all(delimits);
    let header = format!("{head}{line}");
    // A header that takes the place of the rows is not repeated.
    let is_short = estimated_tokens(&header) <= super::chunking::REPEATED_TOKENS;
    (is_table && is_short).then(|| header.into())
}

fn is_row(line: &str) -> bool {
    line.trim_start().starts_with('|')
}

/// The column of the marker, where `line` starts an item of a list.
fn item_at(line: &str) -> Option<usize> {
    let text = line.trim_start();
    let column = line.len() - text.len();
    let digits = text.bytes().take_while(u8::is_ascii_digit).count();
    let marker = match text.as_bytes().first()? {
        b'-' | b'*' | b'+' => 1,
        b'0'..=b'9' if digits <= 9 && matches!(text.as_bytes().get(digits), Some(b'.' | b')')) => {
            digits + 1
        }
        _ => return None,
    };
    text[marker..].starts_with([' ', '\t']).then_some(column)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Block {
    Paragraph,
    Table,
    /// A list item, with the column of its marker.
    Item(usize),
}

/// BMI-FR-UILV: the units of a Markdown section, or of a text with no headings.
/// `has_heading` says that its first line is a heading.
pub(super) fn markdown_units(section: &str, has_heading: bool) -> Vec<Unit> {
    let mut units: Vec<Unit> = Vec::new();
    let mut block = Block::Paragraph;
    let mut in_fence = false;
    let mut blank_before = true;
    for (at, line) in section.split_inclusive('\n').enumerate() {
        let blank = line.trim().is_empty();
        let indent = line.len() - line.trim_start().len();
        let fence = super::chunking::is_fence(line);
        let starts = if at == 0 {
            Some(Block::Paragraph)
        } else if in_fence || blank {
            None
        } else {
            let inside = matches!(block, Block::Item(column) if indent >= column + 2);
            match (item_at(line), block) {
                _ if inside => None,
                (Some(column), _) => Some(Block::Item(column)),
                _ if fence => Some(Block::Paragraph),
                _ if is_row(line) => {
                    (block != Block::Table || blank_before).then_some(Block::Table)
                }
                // A line that goes on with an item with no indent.
                (None, Block::Item(_)) if !blank_before => None,
                (None, Block::Paragraph) if !blank_before && at != 1 => None,
                _ => Some(Block::Paragraph),
            }
        };
        match starts {
            Some(next) => {
                block = next;
                let is_heading = at == 0 && has_heading;
                units.push(Unit { is_heading, ..Unit::new(line.to_string(), Grain::Block) });
            }
            None => units.last_mut().expect("the first line starts a unit").text.push_str(line),
        }
        if fence {
            in_fence = !in_fence;
        }
        // A paragraph after a fence is a unit of its own.
        blank_before = blank || (fence && !in_fence);
    }
    units
}

/// BMI-FR-CZMJ: the paragraphs of a plain text.
pub(super) fn paragraphs(text: &str) -> Vec<Unit> {
    let mut units: Vec<Unit> = Vec::new();
    let mut blank_before = true;
    for line in text.split_inclusive('\n') {
        let blank = line.trim().is_empty();
        match units.last_mut() {
            Some(unit) if blank || !blank_before => unit.text.push_str(line),
            _ => units.push(Unit::new(line.to_string(), Grain::Block)),
        }
        blank_before = blank;
    }
    units
}

/// BMI-FR-CZMJ: the sentences of the text of a PDF.
pub(super) fn sentence_units(text: &str) -> Vec<Unit> {
    sentences(text).into_iter().map(|text| Unit::new(text, Grain::Sentence)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    // BMI-FR-MXUD
    #[test]
    fn tokens_are_estimated_from_the_runs_of_a_text() {
        for (text, tokens) in [
            ("", 0),
            ("a", 1),
            ("the", 1),
            ("sections", 1),
            ("specification", 4),
            ("dictionary", 2),
            ("information", 3),
            ("123", 2),
            ("DLG-FR-GIZG", 2 + 1 + 1 + 1 + 2),
            ("2026", 2),
            ("x = 1;", 4),
            ("дом", 3),
        ] {
            assert_eq!(estimated_tokens(text), tokens, "{text}");
        }
    }

    // BMI-FR-UILV
    #[test]
    fn sentences_end_where_a_new_one_begins() {
        let text =
            "See Fig. 3 of Smith et al. 2020. It works (mostly). e.g. this one! v1.2 is\nold.";
        assert_eq!(
            sentences(text),
            [
                "See Fig. 3 of Smith et al. 2020. ",
                "It works (mostly). e.g. this one! v1.2 is\nold."
            ]
        );
        assert_eq!(sentences("第一。第二。"), ["第一。", "第二。"]);
        assert!(sentences("").is_empty());
    }

    // BMI-FR-UILV: a unit is a code block, a table, an outer list item with all that belongs
    // to it, or a paragraph. No text is lost.
    #[test]
    fn a_section_is_read_as_its_blocks() {
        let blocks = [
            "## Rules\n",
            "Intro line one\nand two.\n\n",
            " 9. First\n    - *Why:* nested\n\n    more of it\n",
            "10. Second\n",
            "```sh\n# no heading\n\n- no item\n```\n",
            "After it.\n\n",
            "| a | b |\n|---|---|\n| 1 | 2 |\n",
        ];
        let units = markdown_units(&blocks.concat(), true);
        let texts: Vec<&str> = units.iter().map(|unit| unit.text.as_str()).collect();
        assert_eq!(texts, blocks);
        assert!(units[0].is_heading && !units[1].is_heading);
        let rows = units[6].finer(false);
        assert_eq!(rows.len(), 1, "the header stays with its first row");
    }
}
