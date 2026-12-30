//! The features of one HLD file (`HLI-hld-index.md` HLI-FR-MJIS to
//! HLI-FR-GGAY). Pure: the same text always gives the same features.

use std::borrow::Cow;

use sha2::{Digest, Sha256};

/// One feature of an HLD file, before the IDs of all files are compared.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedFeature {
    pub id: String,
    pub title: String,
    /// HLI-FR-DHRD: the nearest level 3 heading above that is not a feature.
    pub capability: Option<String>,
    /// HLI-FR-DHRD: the 1-based line where the feature starts.
    pub line: usize,
    /// The 1-based line after the last line of the feature text, so the text
    /// is the lines `line..end_line` (FTL-FR-PXOO).
    pub end_line: usize,
    /// HLI-FR-GGAY.
    pub text_hash: String,
}

/// HLI-FR-MJIS: whether `token` is a feature ID: one token with no space that
/// holds a `-` and a digit.
pub fn is_feature_id(token: &str) -> bool {
    !token.is_empty()
        && !token.chars().any(char::is_whitespace)
        && token.contains('-')
        && token.chars().any(|c| c.is_ascii_digit())
}

/// HLI-FR-OVEU: a title less a final `.`.
fn clean_title(text: &str) -> &str {
    let text = text.trim();
    text.strip_suffix('.').unwrap_or(text).trim_end()
}

/// HLI-FR-MJIS: the visible ID and the title of `text` (`<ID> <title>`), or
/// `None`.
fn id_and_title(text: &str) -> Option<(String, String)> {
    let (id, rest) = text.trim().split_once(char::is_whitespace)?;
    let title = clean_title(rest);
    (is_feature_id(id) && !title.is_empty()).then(|| (id.to_string(), title.to_string()))
}

/// HLI-FR-PRNP, HLI-FR-TWFI: the first ID marker `<!-- id: <ID> -->` of
/// `line`: the ID, and the byte range of the comment.
fn id_marker(line: &str) -> Option<(&str, std::ops::Range<usize>)> {
    let mut from = 0;
    while let Some(open) = line[from..].find("<!--").map(|at| at + from) {
        let close = line[open..].find("-->").map(|at| at + open)?;
        // `<!-->` closes inside its own opening, so it holds no text.
        let inside = line.get(open + 4..close).unwrap_or_default();
        let id = inside.trim().strip_prefix("id:").map(str::trim);
        if let Some(id) = id.filter(|id| is_feature_id(id)) {
            return Some((id, open..close + 3));
        }
        from = close + 3;
    }
    None
}

/// HLI-FR-PRNP: `line` with no ID marker and no space before it.
pub(crate) fn without_marker(line: &str) -> Cow<'_, str> {
    match id_marker(line) {
        None => line.into(),
        Some((_, at)) => format!("{}{}", line[..at.start].trim_end(), &line[at.end..]).into(),
    }
}

/// HLI-FR-MJIS, HLI-FR-TWFI: the ID and the title of a feature line, whose
/// titled part is `text`. A visible ID counts before a hidden one.
fn feature_of(line: &str, text: &str) -> Option<(String, String)> {
    id_and_title(text).or_else(|| {
        let (id, _) = id_marker(line)?;
        let title = clean_title(text);
        (!title.is_empty()).then(|| (id.to_string(), title.to_string()))
    })
}

/// HLI-FR-EFVS: a line that can carry an ID: a titled list item, or a heading
/// of level 3 to 6 with text.
pub struct TitledLine {
    /// HLI-FR-OVEU: the title, less a visible ID.
    pub title: String,
    /// The ID that the line has already.
    pub id: Option<String>,
    /// The byte offset in the line where a new ID marker goes.
    pub marker_at: usize,
}

/// HLI-FR-EFVS: `line` as a line that can carry an ID, or `None`.
pub fn titled_line(line: &str) -> Option<TitledLine> {
    let (text, end) = match heading(line) {
        Some((level, _)) if !(3..=6).contains(&level) => return None,
        Some((_, text)) => (without_marker(text), text),
        None => {
            let bold = list_item_bold(line)?;
            (bold.into(), bold)
        }
    };
    let found = feature_of(line, &text);
    let title = match &found {
        Some((_, title)) => title.clone(),
        None => clean_title(&text).to_string(),
    };
    // `end` is a part of `line`, so its end is an offset in the line. The bold
    // text of a list item has its closing `**` after it.
    let after = end.as_ptr() as usize - line.as_ptr() as usize + end.len();
    let marker_at = if heading(line).is_some() { after } else { after + 2 };
    (!title.is_empty()).then(|| TitledLine { title, id: found.map(|(id, _)| id), marker_at })
}

/// HLI-FR-EFVS: `line` with the ID marker of `id` at `at`, and no other
/// change.
pub fn with_marker(line: &str, at: usize, id: &str) -> String {
    format!("{} <!-- id: {id} -->{}", &line[..at], &line[at..])
}

/// The count of the leading space of a line. A tab counts as four.
fn indent(line: &str) -> usize {
    line.chars()
        .take_while(|c| *c == ' ' || *c == '\t')
        .map(|c| if c == '\t' { 4 } else { 1 })
        .sum()
}

/// The level and the text of an ATX heading, or `None`.
fn heading(line: &str) -> Option<(usize, &str)> {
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

/// The bold text at the start of a list item, or `None`.
fn list_item_bold(line: &str) -> Option<&str> {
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
    if !after_marker.starts_with([' ', '\t']) {
        return None;
    }
    let body = after_marker.trim_start().strip_prefix("**")?;
    let end = body.find("**")?;
    Some(&body[..end])
}

/// Whether each line is a fence or inside a fenced code block (HLI-FR-JZTS).
fn fenced_lines(lines: &[&str]) -> Vec<bool> {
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
/// line and the text of each one with no ID marker.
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

/// HLI-FR-GGAY: the sha256 of the lines with each ID marker and the trailing
/// space of each line removed. The text of a feature holds its nested
/// features, so a marker can stand on each line.
pub fn text_hash(lines: &[&str]) -> String {
    let text: Vec<String> =
        lines.iter().map(|l| without_marker(l).trim_end().to_string()).collect();
    format!("{:x}", Sha256::digest(text.join("\n").as_bytes()))
}

/// HLI-FR-MJIS to HLI-FR-GGAY: every feature of `text`, in line order.
pub fn parse_features(text: &str) -> Vec<ParsedFeature> {
    let lines: Vec<&str> = text.split('\n').collect();
    let fenced = fenced_lines(&lines);
    let heading_at = |i: usize| if fenced[i] { None } else { heading(lines[i]) };
    let mut out = Vec::new();
    let mut capability: Option<String> = None;
    for i in 0..lines.len() {
        if fenced[i] {
            continue;
        }
        let found = match heading_at(i) {
            Some((level, text)) => {
                let titled = without_marker(text);
                let feature = (3..=6).contains(&level).then(|| feature_of(text, &titled)).flatten();
                if feature.is_none() && level == 3 {
                    capability = Some(text.to_string());
                }
                feature.map(|f| (f, Some(level)))
            }
            None => {
                list_item_bold(lines[i]).and_then(|t| feature_of(lines[i], t)).map(|f| (f, None))
            }
        };
        let Some(((id, title), level)) = found else { continue };
        // HLI-FR-JZTS: a heading runs to the next heading of the same or a
        // higher level; a list item runs while the lines are blank or indented
        // deeper than the item.
        let mut end = i + 1;
        while end < lines.len() {
            let stop = match (level, heading_at(end)) {
                (Some(l), Some((next, _))) => next <= l,
                (Some(_), None) => false,
                (None, Some(_)) => true,
                (None, None) => {
                    !lines[end].trim().is_empty() && indent(lines[end]) <= indent(lines[i])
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
        out.push(ParsedFeature {
            id,
            title,
            capability: capability.clone(),
            line: i + 1,
            end_line: end + 1,
            text_hash: text_hash(&lines[i..end]),
        });
    }
    out
}

/// HLI-FR-EFVS, HLI-FR-DHRD: the capability of the 1-based `line`: the nearest
/// level 3 heading above it that is no feature. `None` where the line is in a
/// fenced code block or the text has no such line.
pub fn capability_at(text: &str, line: usize) -> Option<Option<String>> {
    let lines: Vec<&str> = text.split('\n').collect();
    let at = line.checked_sub(1).filter(|at| *at < lines.len())?;
    let fenced = fenced_lines(&lines);
    if fenced[at] {
        return None;
    }
    let capability = (0..at).rev().filter(|i| !fenced[*i]).find_map(|i| match heading(lines[i]) {
        Some((3, text)) if feature_of(text, &without_marker(text)).is_none() => {
            Some(text.to_string())
        }
        _ => None,
    });
    Some(capability)
}

/// FTL-FR-PXOO, FDS-FR-ORXA: the text of the feature `id` in the HLD file
/// text with no ID marker, or `None` where the file holds no such feature.
pub fn feature_text(text: &str, id: &str) -> Option<String> {
    let found = parse_features(text).into_iter().find(|f| f.id == id)?;
    let lines: Vec<&str> = text.split('\n').collect();
    let start = found.line.saturating_sub(1);
    let end = found.end_line.saturating_sub(1).min(lines.len());
    let text: Vec<Cow<'_, str>> =
        lines.get(start..end)?.iter().map(|l| without_marker(l)).collect();
    Some(text.join("\n"))
}
