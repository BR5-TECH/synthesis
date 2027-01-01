//! The plan of the conversion of a project with HLD feature IDs
//! (`HLC-hld-conversion.md` HLC-FR-WJMA to HLC-FR-BXWR). Pure: it reads the
//! texts that it is given and writes nothing.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::flow_validation::model::Kind;
use crate::project_settings::factory_settings::Component;

use super::index::{index_of, states_requirement, HldIndex, HldPart};
use super::links::{refs_of, PartRef};
use super::parse::{
    fenced_lines, lines_text, parse_parts, without_marker, without_markers, ParsedPart,
};

/// HLC-FR-WJMA: what the conversion takes an ID as.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IdKind {
    Feature,
    Requirement,
}

/// HLC contract surface: the kind that the author gives an ID.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Choice {
    pub id: String,
    pub kind: IdKind,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ConversionId {
    pub id: String,
    pub kind: IdKind,
    pub path: String,
    pub title: String,
    /// The name that the part gets, or `None` where the ID cannot be replaced.
    pub name: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TicketChange {
    pub item_id: String,
    pub name: String,
    /// The link entries of the ticket, before and after.
    pub before: Vec<String>,
    pub after: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct NoTicketPart {
    pub id: String,
    pub name: String,
    pub specifications: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Unconverted {
    pub id: String,
    pub reason: &'static str,
}

/// HLC-FR-TFGS: the part has no title that can name it.
pub const NO_TITLE: &str = "no_title";
/// HLC-FR-TFGS: no name of the part is unique.
pub const NAME_TAKEN: &str = "name_taken";
/// HLC-FR-CGTA: a ticket or a specification with the ID could not be written.
pub const NOT_WRITTEN: &str = "not_written";

/// HLC contract surface `HldConversion`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HldConversion {
    pub basis: String,
    pub ids: Vec<ConversionId>,
    pub tickets: Vec<TicketChange>,
    pub specifications: Vec<String>,
    pub hld_files: Vec<String>,
    pub no_ticket: Vec<NoTicketPart>,
    pub unconverted: Vec<Unconverted>,
}

/// A ticket of the plan as the conversion reads it, with its own link entries.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Ticket {
    pub item_id: String,
    pub kind: Kind,
    pub name: String,
    pub description: Option<String>,
    pub entries: Vec<String>,
}

/// What the conversion reads.
#[derive(Clone, Debug, Default)]
pub struct Sources {
    /// Each HLD file with its text, in the order of the settings.
    pub hld: Vec<(String, Option<String>)>,
    pub components: Vec<Component>,
    pub tickets: Vec<Ticket>,
    /// Each specification with its text.
    pub specifications: Vec<(String, String)>,
}

impl Sources {
    /// HLC-FR-YSNH: a hash of what a preview reads.
    pub fn basis(&self, choices: &[Choice]) -> String {
        let text =
            serde_json::to_string(&(&self.hld, &self.tickets, &self.specifications, choices))
                .unwrap_or_default();
        crate::fs::sha256_bytes(text.as_bytes())
    }
}

/// The preview with the texts that the apply writes.
#[derive(Clone, Debug, Default)]
pub struct Planned {
    pub preview: HldConversion,
    /// Each HLD file that changes, with its new text.
    pub hld: Vec<(String, String)>,
    /// Each specification that changes, with its new text.
    pub specifications: Vec<(String, String)>,
    /// Each ticket that changes, as it is after the conversion.
    pub tickets: Vec<Ticket>,
}

/// `text` with each whole token that `names` holds replaced (HLC-FR-BXWR).
pub(super) fn replace_ids(text: &str, names: &BTreeMap<String, String>) -> String {
    if names.is_empty() {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let alnum = |at: usize| chars.get(at).is_some_and(|(_, c)| c.is_ascii_alphanumeric());
    let mut at = 0;
    while at < chars.len() {
        if !alnum(at) {
            out.push(chars[at].1);
            at += 1;
            continue;
        }
        let mut end = at + 1;
        while alnum(end)
            || (chars.get(end).is_some_and(|(_, c)| matches!(c, '-' | '.')) && alnum(end + 1))
        {
            end += 1;
        }
        let from = chars[at].0;
        let to = chars.get(end).map_or(text.len(), |(i, _)| *i);
        let token = &text[from..to];
        out.push_str(names.get(token).map_or(token, String::as_str));
        at = end;
    }
    out
}

/// `line` of a feature with no hidden ID and no leading `id`.
fn without_leading_id(line: &str, id: &str) -> String {
    let line = without_marker(line).into_owned();
    let Some(start) = line.find(id) else { return line };
    let leading = |c: char| c.is_whitespace() || c.is_ascii_digit() || "#-*+_`[(|.)".contains(c);
    if !line[..start].chars().all(leading) {
        return line;
    }
    let before = line[..start].trim_end_matches(['[', '(', '`']);
    let mut after = line[start + id.len()..].trim_start_matches([']', ')', '`']);
    loop {
        let next = after
            .strip_prefix([' ', '\t', '.', ':', '|', '—', '–'])
            .or_else(|| after.strip_prefix("- "));
        match next {
            Some(rest) => after = rest,
            None => break,
        }
    }
    let joined = format!("{before}{after}");
    joined.replacen("**** ", "", 1).replacen("****", "", 1)
}

/// `line` with `id` as a visible ID at the start of its part: after the marks of
/// a heading or of a list item, and inside the bold text of a title.
fn with_visible_id(line: &str, id: &str) -> String {
    let body = line.trim_start();
    let mark = body.find([' ', '\t']).unwrap_or(body.len());
    let mut at = line.len() - body[mark..].trim_start().len();
    if line[at..].starts_with("**") {
        at += 2;
    }
    format!("{}{id} {}", &line[..at], &line[at..])
}

/// What the conversion does with the IDs of the HLD files.
struct Marks<'a> {
    /// The feature IDs that go.
    strip: &'a BTreeSet<String>,
    /// The feature IDs that cannot be replaced, so their hidden comment stays.
    stays: &'a BTreeSet<String>,
    /// The requirement IDs that become visible where they are hidden.
    show: &'a BTreeSet<String>,
}

/// HLC-FR-BXWR: the text of an HLD file with no feature ID of `strip` at the
/// start of a part, and no hidden comment except those of `stays`.
fn stripped(text: &str, marks: &Marks<'_>) -> String {
    let parts = parse_parts(text);
    let of_line: BTreeMap<usize, &ParsedPart> = parts.iter().map(|p| (p.line, p)).collect();
    text.split('\n')
        .enumerate()
        .map(|(at, line)| {
            let part = of_line.get(&(at + 1));
            let Some((part, id)) = part.and_then(|p| Some((p, p.id.as_deref()?))) else {
                return without_markers(line, marks.stays);
            };
            let line = match () {
                () if marks.strip.contains(id) => without_leading_id(line, id),
                () if part.hidden_id && marks.show.contains(id) => with_visible_id(line, id),
                () => line.to_string(),
            };
            without_markers(&line, marks.stays)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The part that starts on `line` of the file `path`.
fn part_at<'a>(index: &'a HldIndex, path: &str, line: usize) -> Option<&'a HldPart> {
    index.files.iter().find(|f| f.path == path)?.parts.iter().find(|p| p.line == line)
}

/// The name of each feature ID of `features`, and each one that has none.
/// `held` and `show` are as in [`Marks`].
fn names_of(
    sources: &Sources,
    features: &BTreeMap<String, (String, ParsedPart)>,
    held: &BTreeSet<String>,
    show: &BTreeSet<String>,
) -> (BTreeMap<String, String>, Vec<Unconverted>) {
    let mut strip: BTreeSet<String> = features.keys().cloned().collect();
    let mut stays = held.clone();
    let mut unconverted = Vec::new();
    loop {
        let marks = Marks { strip: &strip, stays: &stays, show };
        let files = sources
            .hld
            .iter()
            .map(|(path, text)| (path.clone(), text.as_deref().map(|t| stripped(t, &marks))))
            .collect();
        let index = index_of(files, &sources.components);
        let mut names = BTreeMap::new();
        let mut failed = Vec::new();
        for id in &strip {
            let (path, old) = &features[id];
            let found = part_at(&index, path, old.line).filter(|_| old.title != *id);
            let Some(part) = found else {
                failed.push(Unconverted { id: id.clone(), reason: NO_TITLE });
                continue;
            };
            let in_section = part.section.as_ref().map(|s| format!("{s} > {}", part.title));
            if part.key == part.title || Some(&part.key) == in_section.as_ref() {
                names.insert(id.clone(), part.key.clone());
            } else {
                failed.push(Unconverted { id: id.clone(), reason: NAME_TAKEN });
            }
        }
        if failed.is_empty() {
            unconverted.sort_by(|a: &Unconverted, b| a.id.cmp(&b.id));
            // A title that holds a feature ID gets the name in its place, as the
            // HLD does.
            let replaced =
                names.iter().map(|(id, name)| (id.clone(), replace_ids(name, &names))).collect();
            return (replaced, unconverted);
        }
        // An ID that stays changes the names of the others.
        for one in &failed {
            strip.remove(&one.id);
            stays.insert(one.id.clone());
        }
        unconverted.extend(failed);
    }
}

/// HLC-FR-LHCY: the link entries of a ticket after the conversion.
fn converted_entries(entries: &[String], names: &BTreeMap<String, String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut push = |entry: String| {
        if !out.contains(&entry) {
            out.push(entry);
        }
    };
    for entry in entries {
        let refs = refs_of(entry);
        let converts = |r: &PartRef| matches!(r, PartRef::Id(id) if names.contains_key(id));
        if !refs.iter().any(converts) {
            push(replace_ids(entry, names));
            continue;
        }
        let mut lead = None;
        let mut kept = Vec::new();
        for named in refs {
            match named {
                PartRef::Name(name) => lead = Some(replace_ids(&name, names)),
                PartRef::Id(id) => match names.get(&id) {
                    Some(name) => push(name.clone()),
                    None => kept.push(id),
                },
            }
        }
        match (lead, kept.is_empty()) {
            (Some(lead), true) => push(lead),
            (Some(lead), false) => push(format!("{lead}: {}", kept.join(", "))),
            (None, false) => push(kept.join(", ")),
            (None, true) => {}
        }
    }
    out
}

/// The IDs of an `HLD:` line of a specification, or `None` where the line is
/// none.
fn hld_line(line: &str) -> Option<Vec<String>> {
    let line = line.trim();
    let value = line.strip_prefix("**HLD:**").or_else(|| line.strip_prefix("HLD:"))?.trim();
    let tokens: Vec<&str> = value.split(',').map(|t| t.trim().trim_matches(['`', '.'])).collect();
    if tokens == ["none"] {
        return Some(Vec::new());
    }
    let ids = tokens.iter().all(|t| super::links::is_requirement_id(t));
    ids.then(|| tokens.into_iter().map(str::to_string).collect())
}

/// The IDs that the `HLD:` lines of a specification name.
fn specification_ids(text: &str) -> Vec<String> {
    let lines: Vec<&str> = text.split('\n').collect();
    let fenced = fenced_lines(&lines);
    lines
        .iter()
        .zip(fenced)
        .filter(|(_, f)| !f)
        .filter_map(|(l, _)| hld_line(l))
        .flatten()
        .collect()
}

/// The reference of a ticket as a specification writes it.
fn ticket_reference(item_id: &str) -> String {
    match item_id.strip_prefix("issue-") {
        Some(number) => format!("#{number}"),
        None => format!("`{item_id}`"),
    }
}

/// HLC-FR-AZQM: a specification after the conversion. `requirements` holds
/// each ID that is a requirement, and `tickets` the references of the tickets
/// of each feature ID.
fn converted_specification(
    text: &str,
    names: &BTreeMap<String, String>,
    requirements: &BTreeSet<String>,
    tickets: &BTreeMap<String, Vec<String>>,
) -> String {
    let lines: Vec<&str> = text.split('\n').collect();
    let fenced = fenced_lines(&lines);
    let mut out: Vec<String> = Vec::new();
    // Whether the last line was removed with nothing in its place.
    let mut removed = false;
    for (line, fenced) in lines.iter().zip(fenced) {
        let Some(ids) = (!fenced).then(|| hld_line(line)).flatten() else {
            let blank = line.trim().is_empty();
            if !(removed && blank && out.last().is_some_and(|l| l.trim().is_empty())) {
                out.push(line.to_string());
            }
            removed = false;
            continue;
        };
        let mut refs: Vec<&str> = Vec::new();
        let mut stated = Vec::new();
        let mut stays = Vec::new();
        for id in &ids {
            if names.contains_key(id) {
                for reference in tickets.get(id).into_iter().flatten() {
                    if !refs.contains(&reference.as_str()) {
                        refs.push(reference);
                    }
                }
            } else if requirements.contains(id) {
                stated.push(id.as_str());
            } else {
                stays.push(id.as_str());
            }
        }
        let before = out.len();
        for (label, values) in [("HLD", &stays), ("Requirements", &stated), ("Tickets", &refs)] {
            if !values.is_empty() {
                out.push(format!("**{label}:** {}", values.join(", ")));
            }
        }
        removed = out.len() == before;
    }
    replace_ids(&out.join("\n"), names)
}

/// HLC-FR-RKXV: the whole conversion of `sources`. `held` holds the IDs that
/// stay because a ticket or a specification with them could not be written.
pub fn plan(sources: &Sources, choices: &[Choice], held: &BTreeSet<String>) -> Planned {
    // Each ID of the HLD files, with its first part.
    let mut parts: Vec<(String, String, ParsedPart)> = Vec::new();
    for (path, text) in &sources.hld {
        for part in text.as_deref().map(parse_parts).unwrap_or_default() {
            if let Some(id) = part.id.clone() {
                if !parts.iter().any(|(seen, _, _)| *seen == id) {
                    parts.push((id, path.clone(), part));
                }
            }
        }
    }
    let of_tickets = sources.tickets.iter().flat_map(|t| t.entries.iter()).flat_map(|e| refs_of(e));
    let linked: BTreeSet<String> = of_tickets
        .map(|r| r.text().to_string())
        .chain(sources.specifications.iter().flat_map(|(_, text)| specification_ids(text)))
        .collect();
    let mut features = BTreeMap::new();
    let mut requirements = BTreeSet::new();
    let mut kept = BTreeSet::new();
    let mut show = BTreeSet::new();
    let mut kinds = Vec::new();
    for (id, path, part) in &parts {
        let chosen = choices.iter().find(|c| c.id == *id).map(|c| c.kind);
        let kind = chosen.unwrap_or_else(|| {
            let text = sources.hld.iter().find(|(p, _)| p == path).and_then(|(_, t)| t.as_deref());
            let body = text.map(|t| lines_text(t, part.line, part.end_line)).unwrap_or_default();
            let shaped = part.titled || part.level.is_some();
            let feature = part.hidden_id || linked.contains(id) || !states_requirement(&body);
            match shaped && feature {
                true => IdKind::Feature,
                false => IdKind::Requirement,
            }
        });
        match kind {
            IdKind::Feature if !held.contains(id) => {
                features.insert(id.clone(), (path.clone(), part.clone()));
            }
            IdKind::Feature => {
                kept.insert(id.clone());
            }
            IdKind::Requirement => {
                requirements.insert(id.clone());
                if part.hidden_id {
                    show.insert(id.clone());
                }
            }
        }
        kinds.push((id, path, part, kind));
    }
    let (names, mut unconverted) = names_of(sources, &features, &kept, &show);
    unconverted.extend(kept.iter().map(|id| Unconverted { id: id.clone(), reason: NOT_WRITTEN }));
    unconverted.sort_by(|a, b| a.id.cmp(&b.id));
    let ids = kinds
        .into_iter()
        .map(|(id, path, part, kind)| ConversionId {
            id: id.clone(),
            kind,
            path: path.clone(),
            title: part.title.clone(),
            name: match kind {
                IdKind::Requirement => Some(id.clone()),
                IdKind::Feature => names.get(id).cloned(),
            },
        })
        .collect();

    let strip: BTreeSet<String> = names.keys().cloned().collect();
    let stays: BTreeSet<String> = unconverted.iter().map(|u| u.id.clone()).collect();
    let marks = Marks { strip: &strip, stays: &stays, show: &show };
    let hld: Vec<(String, String)> = sources
        .hld
        .iter()
        .filter_map(|(path, text)| {
            let text = text.as_deref()?;
            let new = replace_ids(&stripped(text, &marks), &names);
            (new != text).then(|| (path.clone(), new))
        })
        .collect();

    let mut changes = Vec::new();
    let mut tickets = Vec::new();
    // The references of the tickets that link each feature ID.
    let mut linking: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for ticket in &sources.tickets {
        for named in ticket.entries.iter().flat_map(|e| refs_of(e)) {
            let PartRef::Id(id) = named else { continue };
            let reference = ticket_reference(&ticket.item_id);
            let list = linking.entry(id).or_default();
            if !list.contains(&reference) {
                list.push(reference);
            }
        }
        let new = Ticket {
            name: replace_ids(&ticket.name, &names),
            description: ticket.description.as_ref().map(|d| replace_ids(d, &names)),
            entries: converted_entries(&ticket.entries, &names),
            ..ticket.clone()
        };
        if new != *ticket {
            changes.push(TicketChange {
                item_id: ticket.item_id.clone(),
                name: new.name.clone(),
                before: ticket.entries.clone(),
                after: new.entries.clone(),
            });
            tickets.push(new);
        }
    }

    let mut specifications = Vec::new();
    let mut unticketed: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (path, text) in &sources.specifications {
        for id in specification_ids(text) {
            if names.contains_key(&id) && !linking.contains_key(&id) {
                let list = unticketed.entry(id).or_default();
                if !list.contains(path) {
                    list.push(path.clone());
                }
            }
        }
        let new = converted_specification(text, &names, &requirements, &linking);
        if new != *text {
            specifications.push((path.clone(), new));
        }
    }
    let no_ticket = unticketed
        .into_iter()
        .map(|(id, specifications)| NoTicketPart {
            name: names.get(&id).cloned().unwrap_or_default(),
            id,
            specifications,
        })
        .collect();

    let preview = HldConversion {
        basis: sources.basis(choices),
        ids,
        tickets: changes,
        specifications: specifications.iter().map(|(p, _)| p.clone()).collect(),
        hld_files: hld.iter().map(|(p, _)| p.clone()).collect(),
        no_ticket,
        unconverted,
    };
    Planned { preview, hld, specifications, tickets }
}
