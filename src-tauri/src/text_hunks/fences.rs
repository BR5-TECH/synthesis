//! Diagram fences in a prompt (`DCP-draft-change-proposals.md` DCP-FR-WSLE,
//! DCP-FR-HXNP).
//!
//! A diagram hunk changes, adds, or removes one diagram fence: a Mermaid fence
//! or a CALM fence. This module finds the fences of a text and nothing more. It
//! judges no source: whether a source is valid for its kind is the tool's
//! (PDM-FR-HOQI, PDM-FR-KLQK).
//!
//! Pure over `&str`. It reaches no store and needs no runtime.

use super::anchors::normalise_newlines;

/// The kind of a diagram fence (DCP-FR-HXNP, EDT-FR-MOYS).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DiagramKind {
    /// A fence whose info string starts with `mermaid`.
    #[default]
    Mermaid,
    /// A fence whose info string starts with `calm`.
    Calm,
}

impl DiagramKind {
    /// The word that opens a fence of this kind, after its marker.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Mermaid => "mermaid",
            Self::Calm => "calm",
        }
    }

    /// The kind that `word` names, compared without regard to case, or `None`
    /// for any other word (PDM-FR-GOEY).
    pub fn parse(word: &str) -> Option<Self> {
        let word = word.trim();
        if word.eq_ignore_ascii_case("mermaid") {
            Some(Self::Mermaid)
        } else if word.eq_ignore_ascii_case("calm") {
            Some(Self::Calm)
        } else {
            None
        }
    }
}

/// One diagram fence of a text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fence {
    /// The kind of the fence, from the first word of its info string.
    pub kind: DiagramKind,
    /// Byte offset of the start of the opening line, indent included.
    pub start: usize,
    /// Byte offset of the end of the closing line. The line break is not part
    /// of the fence.
    pub end: usize,
    /// The whole opening line, as the text holds it.
    pub opening: String,
    /// The whole closing line, as the text holds it. For a fence that is not
    /// closed, this is a closing line the fence would need.
    pub closing: String,
    /// The spaces and tabs before the opening marker.
    pub indent: String,
    /// The lines between the two marker lines, with up to the indent of the
    /// opening line taken off each, joined with `\n`.
    pub source: String,
    /// False when the text ends before a closing line. Such a fence runs to
    /// the end of the text.
    pub closed: bool,
}

/// How an opening line starts a fence.
struct Opener {
    indent: String,
    marker: char,
    length: usize,
    /// The diagram kind of the fence, or `None` for a code block of another
    /// language.
    diagram: Option<DiagramKind>,
}

/// Read a line as the opening line of a fenced code block, if it is one.
fn read_opener(line: &str) -> Option<Opener> {
    let body = line.trim_start_matches([' ', '\t']);
    let indent = &line[..line.len() - body.len()];
    let marker = body.chars().next().filter(|c| *c == '`' || *c == '~')?;
    let length = body.chars().take_while(|c| *c == marker).count();
    if length < 3 {
        return None;
    }
    let info = &body[length..];
    // A backtick fence has no backtick in its info string. Without this rule,
    // a line of inline code is read as a fence.
    if marker == '`' && info.contains('`') {
        return None;
    }
    let diagram = info.split_whitespace().next().and_then(DiagramKind::parse);
    Some(Opener { indent: indent.to_string(), marker, length, diagram })
}

/// True when the line closes a fence opened with `opener`.
fn closes(line: &str, opener: &Opener) -> bool {
    let body = line.trim_start_matches([' ', '\t']).trim_end_matches([' ', '\t']);
    let run = body.chars().take_while(|c| *c == opener.marker).count();
    run >= opener.length && run == body.chars().count()
}

/// Take up to `indent_chars` leading spaces and tabs off a line.
fn strip_indent(line: &str, indent_chars: usize) -> &str {
    let mut rest = line;
    for _ in 0..indent_chars {
        match rest.strip_prefix([' ', '\t']) {
            Some(next) => rest = next,
            None => break,
        }
    }
    rest
}

/// The lines of `text` with the byte offset where each starts and ends. The
/// end excludes the line break. A text that ends with a line break has no
/// empty last line.
fn lines_of(text: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < text.len() {
        let end = text[at..].find('\n').map_or(text.len(), |i| at + i);
        out.push((at, end));
        at = end + 1;
    }
    out
}

/// Every diagram fence of `text`, Mermaid and CALM, in order.
///
/// The text is normalised for line endings first, so the offsets are offsets in
/// `normalise_newlines(text)`. A fence of another language is skipped whole, so
/// a diagram fence quoted inside it is not found. A fence that is not closed
/// runs to the end of the text.
pub fn find_fences(text: &str) -> Vec<Fence> {
    let text = normalise_newlines(text);
    let lines = lines_of(&text);
    let mut found = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        let (start, end) = lines[index];
        let Some(opener) = read_opener(&text[start..end]) else {
            index += 1;
            continue;
        };
        let close =
            (index + 1..lines.len()).find(|&i| closes(&text[lines[i].0..lines[i].1], &opener));
        let last = close.unwrap_or(lines.len() - 1);
        if let Some(kind) = opener.diagram {
            let inner_end = close.unwrap_or(lines.len());
            let indent_chars = opener.indent.chars().count();
            let source: Vec<&str> = lines[index + 1..inner_end]
                .iter()
                .map(|&(s, e)| strip_indent(&text[s..e], indent_chars))
                .collect();
            let closing = match close {
                Some(i) => text[lines[i].0..lines[i].1].to_string(),
                None => {
                    format!("{}{}", opener.indent, opener.marker.to_string().repeat(opener.length))
                }
            };
            found.push(Fence {
                kind,
                start,
                end: lines[last].1,
                opening: text[start..end].to_string(),
                closing,
                indent: opener.indent.clone(),
                source: source.join("\n"),
                closed: close.is_some(),
            });
        }
        index = last + 1;
    }
    found
}

/// The byte range of every fenced code block of `text`, of any language, in
/// order. The range runs from the start of the opening line to the end of the
/// closing line. A block that is not closed runs to the end of the text.
///
/// `text` is already normalised for line endings.
pub(super) fn code_block_ranges(text: &str) -> Vec<(usize, usize)> {
    let lines = lines_of(text);
    let mut found = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        let (start, end) = lines[index];
        let Some(opener) = read_opener(&text[start..end]) else {
            index += 1;
            continue;
        };
        let close =
            (index + 1..lines.len()).find(|&i| closes(&text[lines[i].0..lines[i].1], &opener));
        let last = close.unwrap_or(lines.len() - 1);
        found.push((start, lines[last].1));
        index = last + 1;
    }
    found
}

/// The diagram fences of `text` whose source equals `before`, with `lead`
/// immediately before the opening line and `trail` immediately after the
/// closing line (PDM-FR-RNUS, DCP-FR-HXNP).
///
/// The three texts are normalised for line endings here, so a caller can give
/// them as it holds them. The offsets of a fence are offsets in
/// `normalise_newlines(text)`. A blank `before` names no fence.
pub fn named_fences(text: &str, before: &str, lead: &str, trail: &str) -> Vec<Fence> {
    let text = normalise_newlines(text);
    let lead = normalise_newlines(lead);
    let trail = normalise_newlines(trail);
    let wanted = comparable(before);
    if wanted.is_empty() {
        return Vec::new();
    }
    find_fences(&text)
        .into_iter()
        .filter(|f| comparable(&f.source) == wanted)
        .filter(|f| text[..f.start].ends_with(&lead) && text[f.end..].starts_with(&trail))
        .collect()
}

/// A source made ready to compare: line endings normalised, blank lines at the
/// start cut, and white space at the end cut.
pub fn comparable(source: &str) -> String {
    let source = normalise_newlines(source);
    let mut rest = source.as_str();
    while let Some(i) = rest.find('\n') {
        if !rest[..i].trim().is_empty() {
            break;
        }
        rest = &rest[i + 1..];
    }
    rest.trim_end().to_string()
}

/// The source of the first fence in the text of a diagram hunk, without its
/// marker lines and its indent (DCP-FR-NDAQ). The text of a hunk that holds no
/// fence is given back as it is: the diagram hunk of an Architecture file holds
/// the whole file and no fence (PCP-FR-BPII).
pub fn source_of(hunk_text: &str) -> String {
    match find_fences(hunk_text).into_iter().next() {
        Some(fence) => fence.source,
        None => normalise_newlines(hunk_text),
    }
}
