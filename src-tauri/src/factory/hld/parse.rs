//! The parts of one HLD file (`HLI-hld-index.md` HLI-FR-ZKQA to
//! HLI-FR-GGAY). Pure: the same text always gives the same parts.

use std::borrow::Cow;

use sha2::{Digest, Sha256};

use super::links::is_requirement_id;

/// What a part is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PartKind {
    Section,
    Feature,
    Requirement,
}

/// One part of an HLD file, before the parts of all files are compared.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedPart {
    pub kind: PartKind,
    /// HLI-FR-MCVE, HLI-FR-UXHN: the requirement ID, visible or hidden.
    pub id: Option<String>,
    /// Whether the ID stands in a hidden comment alone.
    pub hidden_id: bool,
    /// The heading text, the bold text, or the text after the ID.
    pub title: String,
    /// The title of the nearest heading above the part.
    pub section: Option<String>,
    /// The level of a heading.
    pub level: Option<usize>,
    /// The 1-based line where the part starts.
    pub line: usize,
    /// The 1-based line after the last line of the part.
    pub end_line: usize,
    /// HLI-FR-GGAY.
    pub text_hash: String,
    /// The hash of the lines of a section before its first subsection
    /// (HLI-FR-RGZJ). The text hash for each other part.
    pub own_hash: String,
    /// The hash of the earlier record form (HLI-FR-MCKV).
    pub old_hash: String,
    /// A bold list item or a heading of level 3 to 6 (HLI-FR-WQSZ).
    pub titled: bool,
}

/// HLI-FR-UXHN: the first hidden ID `<!-- id: <ID> -->` of `line`: the ID,
/// and the byte range of the comment.
fn id_marker(line: &str) -> Option<(&str, std::ops::Range<usize>)> {
    id_marker_from(line, 0)
}

/// [`id_marker`] at or after the byte `from`.
fn id_marker_from(line: &str, mut from: usize) -> Option<(&str, std::ops::Range<usize>)> {
    while let Some(open) = line[from..].find("<!--").map(|at| at + from) {
        let close = line[open..].find("-->").map(|at| at + open)?;
        // `<!-->` closes inside its own opening, so it holds no text.
        let inside = line.get(open + 4..close).unwrap_or_default();
        let id = inside.trim().strip_prefix("id:").map(str::trim);
        let one_token = |id: &&str| !id.is_empty() && !id.chars().any(char::is_whitespace);
        if let Some(id) = id.filter(one_token) {
            return Some((id, open..close + 3));
        }
        from = close + 3;
    }
    None
}

/// HLI-FR-UXHN: `line` with no hidden ID and no space before it.
pub(crate) fn without_marker(line: &str) -> Cow<'_, str> {
    match id_marker(line) {
        None => line.into(),
        Some((_, at)) => format!("{}{}", line[..at.start].trim_end(), &line[at.end..]).into(),
    }
}

/// `line` with no hidden ID, also a later one, except each ID of `stays`.
pub(crate) fn without_markers(line: &str, stays: &std::collections::BTreeSet<String>) -> String {
    let mut out = line.to_string();
    let mut from = 0;
    while let Some((id, at)) = id_marker_from(&out, from) {
        if stays.contains(id) {
            from = at.end;
            continue;
        }
        from = out[..at.start].trim_end().len();
        out.replace_range(from..at.end, "");
    }
    out
}

/// The count of the leading space of a line. A tab counts as four.
fn indent(line: &str) -> usize {
    line.chars()
        .take_while(|c| *c == ' ' || *c == '\t')
        .map(|c| if c == '\t' { 4 } else { 1 })
        .sum()
}

/// The level and the text of an ATX heading, or `None`.
pub(crate) fn heading(line: &str) -> Option<(usize, &str)> {
    if indent(line) > 3 {
        return None;
    }
    let t = line.trim_start();
    let level = t.chars().take_while(|c| *c == '#').count();
    if !(1..=6).contains(&level) {
        return None;
    }
    let rest = &t[level..];
    if !rest.is_empty() && !rest.starts_with([' ', '\t']) {
        return None;
    }
    Some((level, rest.trim().trim_end_matches('#').trim_end()))
}

/// The text of a list item after its marker, or `None`.
fn list_body(line: &str) -> Option<&str> {
    let t = line.trim_start();
    let after_marker = if let Some(rest) = t.strip_prefix(['-', '*', '+']) {
        rest
    } else {
        let digits = t.chars().take_while(char::is_ascii_digit).count();
        if digits == 0 || digits > 9 {
            return None;
        }
        t[digits..].strip_prefix(['.', ')'])?
    };
    after_marker.starts_with([' ', '\t']).then(|| after_marker.trim_start())
}

/// HLI-FR-MCVE: the requirement ID that starts `text`, bare or in bold, in
/// brackets, or in code marks, and the text after it.
pub(crate) fn leading_id(text: &str) -> Option<(&str, &str)> {
    let body = text.trim_start().trim_start_matches(['*', '_', '`', '[', '(']);
    let end = body
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '.'))
        .unwrap_or(body.len());
    let token = body[..end].trim_end_matches(['.', '-']);
    if !is_requirement_id(token) {
        return None;
    }
    let rest = body[token.len()..].trim_start_matches(|c: char| {
        c.is_whitespace() || matches!(c, '*' | '_' | '`' | ']' | ')' | '.' | ':' | '|' | '—' | '–')
    });
    Some((token, rest))
}

/// Whether each line is a fence or inside a fenced code block (HLI-FR-JZTS).
pub(crate) fn fenced_lines(lines: &[&str]) -> Vec<bool> {
    let mut out = Vec::with_capacity(lines.len());
    let mut open: Option<(char, usize)> = None;
    for line in lines {
        let t = line.trim_start();
        let fence = ['`', '~'].into_iter().find_map(|c| {
            let n = t.chars().take_while(|x| *x == c).count();
            (n >= 3 && indent(line) <= 3).then_some((c, n))
        });
        match (open, fence) {
            (None, Some(f)) => {
                open = Some(f);
                out.push(true);
            }
            (Some((c, n)), Some((fc, fnum)))
                if c == fc && fnum >= n && t.trim_end().chars().all(|x| x == c) =>
            {
                open = None;
                out.push(true);
            }
            (Some(_), _) => out.push(true),
            (None, None) => out.push(false),
        }
    }
    out
}

/// DRF-FR-YBXV: the headings of `text` outside fenced code blocks: the 0-based
/// line and the text of each one with no hidden ID.
pub(crate) fn headings(text: &str) -> Vec<(usize, String)> {
    let lines: Vec<&str> = text.split('\n').collect();
    let fenced = fenced_lines(&lines);
    lines
        .iter()
        .enumerate()
        .filter(|(at, _)| !fenced[*at])
        .filter_map(|(at, line)| {
            let line = without_marker(line);
            heading(&line).map(|(_, text)| (at, text.to_string()))
        })
        .collect()
}

/// HLI-FR-GGAY: the sha256 of the lines less their indent, list and heading
/// marks, hidden IDs, and trailing space, with no empty line.
pub fn text_hash(lines: &[&str]) -> String {
    let text: Vec<String> = lines
        .iter()
        .filter_map(|line| {
            let line = without_marker(line);
            let body = match heading(&line) {
                Some((_, text)) => text,
                None => list_body(&line).unwrap_or(&line).trim(),
            };
            (!body.is_empty()).then(|| body.to_string())
        })
        .collect();
    format!("{:x}", Sha256::digest(text.join("\n").as_bytes()))
}

/// The hash that a record of an earlier version holds: the lines with each
/// hidden ID and the trailing space of each line removed. An approval that
/// recorded it is still current (HLI-FR-MCKV).
pub fn old_hash(lines: &[&str]) -> String {
    let text: Vec<String> =
        lines.iter().map(|l| without_marker(l).trim_end().to_string()).collect();
    format!("{:x}", Sha256::digest(text.join("\n").as_bytes()))
}

/// HLI-FR-WPTD: a title less its emphasis marks and a final `.`.
fn clean_title(text: &str) -> String {
    let text = text.trim().trim_matches(['*', '_']).trim();
    text.strip_suffix('.').unwrap_or(text).trim_end().to_string()
}

/// The start of a part on one line.
struct Start {
    kind: PartKind,
    id: Option<String>,
    hidden_id: bool,
    title: String,
    level: Option<usize>,
    /// Whether the part is a list item, a table row, or a paragraph.
    block: Block,
    titled: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Block {
    Heading,
    Item,
    Row,
    Paragraph,
}

/// The title of a requirement: the text after its ID, up to the end of its
/// bold text where the ID stands in bold.
fn requirement_title(rest: &str, bold: Option<&str>) -> String {
    let own = bold.and_then(leading_id).map(|(_, rest)| clean_title(rest)).unwrap_or_default();
    if own.is_empty() {
        clean_title(rest)
    } else {
        own
    }
}

/// The part that `line` starts, or `None`. `after_blank` says that the line
/// before it ends a block, so a paragraph can start.
fn start_of(line: &str, after_blank: bool) -> Option<Start> {
    let marker = id_marker(line).map(|(id, _)| id.to_string());
    let plain = without_marker(line);
    if let Some((level, text)) = heading(&plain) {
        let found = leading_id(text);
        let hidden_id = found.is_none() && marker.is_some();
        let (kind, id, title) = match found {
            Some((id, rest)) => (PartKind::Requirement, Some(id.to_string()), clean_title(rest)),
            None => {
                let kind = PartKind::Section;
                (kind, marker, clean_title(text))
            }
        };
        let title = if title.is_empty() { id.clone().unwrap_or_default() } else { title };
        return (!title.is_empty()).then_some(Start {
            kind,
            id,
            hidden_id,
            title,
            level: Some(level),
            block: Block::Heading,
            titled: (3..=6).contains(&level),
        });
    }
    let requirement = |id: &str, title: String, block| Start {
        kind: PartKind::Requirement,
        id: Some(id.to_string()),
        hidden_id: false,
        title: if title.is_empty() { id.to_string() } else { title },
        level: None,
        block,
        titled: false,
    };
    if let Some(body) = list_body(&plain) {
        let bold = body.strip_prefix("**").and_then(|b| b.find("**").map(|end| &b[..end]));
        if let Some((id, rest)) = leading_id(body) {
            let part = requirement(id, requirement_title(rest, bold), Block::Item);
            return Some(Start { titled: bold.is_some(), ..part });
        }
        let title = clean_title(bold?);
        let kind = if marker.is_some() { PartKind::Requirement } else { PartKind::Feature };
        return (!title.is_empty()).then_some(Start {
            kind,
            hidden_id: marker.is_some(),
            id: marker,
            title,
            level: None,
            block: Block::Item,
            titled: true,
        });
    }
    let trimmed = plain.trim_start();
    let (body, block) = match trimmed.strip_prefix('|') {
        Some(cell) => (cell, Block::Row),
        None if after_blank => (trimmed, Block::Paragraph),
        // A line of a paragraph starts a requirement of its own where its ID
        // stands in bold or in brackets.
        None if trimmed.starts_with(['*', '[']) => (trimmed, Block::Paragraph),
        None => return None,
    };
    let (id, rest) = leading_id(body)?;
    let rest = if block == Block::Row { rest.split('|').next().unwrap_or(rest) } else { rest };
    Some(requirement(id, clean_title(rest), block))
}

/// HLI-FR-ZKQA to HLI-FR-GGAY: every part of `text`, in line order.
pub fn parse_parts(text: &str) -> Vec<ParsedPart> {
    let lines: Vec<&str> = text.split('\n').map(|l| l.trim_end_matches('\r')).collect();
    let fenced = fenced_lines(&lines);
    let mut starts: Vec<(usize, Start)> = Vec::new();
    let mut after_blank = true;
    for (i, line) in lines.iter().enumerate() {
        if fenced[i] {
            after_blank = true;
            continue;
        }
        if let Some(start) = start_of(line, after_blank) {
            after_blank = start.block == Block::Heading;
            starts.push((i, start));
        } else {
            after_blank = line.trim().is_empty() || heading(line).is_some();
        }
    }
    let heading_at = |i: usize| if fenced[i] { None } else { heading(lines[i]) };
    let begins = |i: usize| starts.binary_search_by_key(&i, |(at, _)| *at).is_ok();
    let mut out = Vec::new();
    // The open headings: level and title.
    let mut sections: Vec<(usize, String)> = Vec::new();
    for (i, start) in &starts {
        let i = *i;
        if let Some(level) = start.level {
            sections.retain(|(open, _)| *open < level);
        }
        let section = sections.last().map(|(_, title)| title.clone());
        if let Some(level) = start.level {
            sections.push((level, start.title.clone()));
        }
        let mut end = i + 1;
        while end < lines.len() {
            let stop = match start.block {
                Block::Heading => {
                    heading_at(end).is_some_and(|(next, _)| next <= start.level.unwrap_or(6))
                }
                Block::Item => {
                    heading_at(end).is_some()
                        || (!lines[end].trim().is_empty() && indent(lines[end]) <= indent(lines[i]))
                }
                Block::Row => true,
                Block::Paragraph => {
                    heading_at(end).is_some()
                        || lines[end].trim().is_empty()
                        || list_body(lines[end]).is_some()
                        || begins(end)
                }
            };
            if stop {
                break;
            }
            end += 1;
        }
        while end > i + 1 && lines[end - 1].trim().is_empty() {
            end -= 1;
        }
        let hash = text_hash(&lines[i..end]);
        let own_hash = match start.block {
            Block::Heading => {
                let own = (i + 1..end).find(|at| heading_at(*at).is_some()).unwrap_or(end);
                text_hash(&lines[i..own])
            }
            _ => hash.clone(),
        };
        out.push(ParsedPart {
            kind: start.kind,
            id: start.id.clone(),
            hidden_id: start.hidden_id,
            title: start.title.clone(),
            section,
            level: start.level,
            line: i + 1,
            end_line: end + 1,
            text_hash: hash,
            own_hash,
            old_hash: old_hash(&lines[i..end]),
            titled: start.titled,
        });
    }
    out
}

/// The text of the lines `line..end_line` of `text` with no hidden ID.
pub fn lines_text(text: &str, line: usize, end_line: usize) -> String {
    let lines: Vec<Cow<'_, str>> = text
        .split('\n')
        .skip(line.saturating_sub(1))
        .take(end_line.saturating_sub(line))
        .map(without_marker)
        .collect();
    lines.join("\n")
}
