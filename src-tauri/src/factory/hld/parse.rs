//! The features of one HLD file (`HLI-hld-index.md` HLI-FR-MJIS to
//! HLI-FR-GGAY). Pure: the same text always gives the same features.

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

/// HLI-FR-MJIS: the ID and the title of `text` (`<ID> <title>`), or `None`.
/// The title is the rest of the text less a final `.`.
fn id_and_title(text: &str) -> Option<(String, String)> {
    let (id, rest) = text.trim().split_once(char::is_whitespace)?;
    let rest = rest.trim();
    let title = rest.strip_suffix('.').unwrap_or(rest).trim_end();
    (is_feature_id(id) && !title.is_empty()).then(|| (id.to_string(), title.to_string()))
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

/// HLI-FR-GGAY: the sha256 of the lines with the trailing space of each line
/// removed.
pub fn text_hash(lines: &[&str]) -> String {
    let text: Vec<&str> = lines.iter().map(|l| l.trim_end()).collect();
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
                let feature = (3..=6).contains(&level).then(|| id_and_title(text)).flatten();
                if feature.is_none() && level == 3 {
                    capability = Some(text.to_string());
                }
                feature.map(|f| (f, Some(level)))
            }
            None => list_item_bold(lines[i]).and_then(id_and_title).map(|f| (f, None)),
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

/// FTL-FR-PXOO, FDS-FR-ORXA: the text of the feature `id` in the HLD file
/// text, or `None` where the file holds no such feature.
pub fn feature_text(text: &str, id: &str) -> Option<String> {
    let found = parse_features(text).into_iter().find(|f| f.id == id)?;
    let lines: Vec<&str> = text.split('\n').collect();
    let start = found.line.saturating_sub(1);
    let end = found.end_line.saturating_sub(1).min(lines.len());
    Some(lines.get(start..end)?.join("\n"))
}
