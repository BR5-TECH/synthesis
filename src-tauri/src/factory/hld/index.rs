//! The HLD index of a project (`HLI-hld-index.md` HLI-FR-MNWL, HLI-FR-OBQV,
//! HLI-FR-QYDF, HLI-FR-KXUJ, HLI-FR-WQSZ). It reads the HLD files through
//! `FsAccess` and writes nothing.

use std::collections::HashSet;

use serde::Serialize;

use crate::flow_delivery::IssueReference;
use crate::fs::RootFs;
use crate::project_settings::factory_settings::{Component, FactorySettingsRecord};

use super::links::{normalized, refs_of, PartRef};
use super::parse::{fenced_lines, lines_text, parse_parts, without_marker, PartKind};
use super::DEFAULT_HLD_PATH;

/// HLI contract surface: one part of an HLD file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HldPart {
    /// HLI-FR-QYDF: the name that a ticket uses.
    pub key: String,
    pub kind: PartKind,
    pub requirement_id: Option<String>,
    pub title: String,
    pub section: Option<String>,
    pub line: usize,
    pub level: Option<usize>,
    pub text_hash: String,
    /// HLI-FR-EKPW: the ticket references that a person wrote in the part:
    /// `#<n>`, or `<host>/<owner>/<repo>#<n>` for the address of an issue page.
    pub tickets: Vec<String>,
    #[serde(skip)]
    pub end_line: usize,
    #[serde(skip)]
    pub own_hash: String,
    #[serde(skip)]
    pub old_hash: String,
    /// The tokens in code marks, which can be the id of a plan item.
    #[serde(skip)]
    pub code_tokens: Vec<String>,
    #[serde(skip)]
    norm_key: String,
    #[serde(skip)]
    norm_title: String,
}

impl HldPart {
    /// Whether the hash of an earlier record is still the text of the part.
    pub fn same_text(&self, recorded: &str) -> bool {
        recorded == self.text_hash || recorded == self.old_hash
    }

    /// HLI-FR-EKPW: whether a person wrote a reference to the item in the part.
    /// `issue` is the issue of the item, where its delivery plan has one.
    pub fn names_item(&self, item_id: &str, issue: Option<&IssueReference>) -> bool {
        let number = item_id.strip_prefix("issue-").map(|n| format!("#{n}"));
        let address = issue.map(|i| address_ref(&i.host, &i.owner, &i.repo, i.number));
        number.is_some_and(|n| self.tickets.contains(&n))
            || address.is_some_and(|a| self.tickets.contains(&a))
            || self.code_tokens.iter().any(|t| t == item_id)
    }

    /// Whether `other` of the same file stands in this part.
    pub fn holds(&self, other: &HldPart) -> bool {
        self.line <= other.line && other.end_line <= self.end_line
    }
}

/// HLI contract surface: one HLD file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HldFile {
    pub path: String,
    pub component: Option<String>,
    pub missing: bool,
    pub parts: Vec<HldPart>,
}

/// HLI-FR-KXUJ: a later occurrence of a requirement ID.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HldDuplicate {
    pub id: String,
    pub path: String,
    pub line: usize,
}

/// HLI contract surface `HldIndex`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HldIndex {
    pub files: Vec<HldFile>,
    pub duplicates: Vec<HldDuplicate>,
    /// HLI-FR-WQSZ: whether a conversion applies.
    pub legacy_ids: bool,
}

impl HldIndex {
    /// Every part with its file, in the order of the files, then in line order.
    pub fn parts(&self) -> impl Iterator<Item = (&HldFile, &HldPart)> {
        self.files.iter().flat_map(|f| f.parts.iter().map(move |p| (f, p)))
    }

    pub fn part_count(&self) -> usize {
        self.files.iter().map(|f| f.parts.len()).sum()
    }

    /// HLI-FR-DNWK: the part that `name` matches: its requirement ID, its
    /// name, its title where one part alone has it, or `<section> > <title>`.
    pub fn resolve(&self, name: &str) -> Option<(&HldFile, &HldPart)> {
        let wanted = normalized(name);
        if wanted.is_empty() {
            return None;
        }
        let exact = self.parts().find(|(_, p)| p.norm_key == wanted);
        let titled = || {
            let mut titled = self.parts().filter(|(_, p)| p.norm_title == wanted);
            titled.next().filter(|_| titled.next().is_none())
        };
        let in_section = || {
            self.parts().find(|(_, p)| {
                let full = p.section.as_ref().map(|s| format!("{s} > {}", p.title));
                full.is_some_and(|full| normalized(&full) == wanted)
            })
        };
        exact.or_else(titled).or_else(in_section)
    }

    /// The names of the parts that the link entries name, and the names that
    /// match no part, each with no repeat.
    pub fn cited(&self, entries: &[String]) -> (Vec<String>, Vec<String>) {
        let mut found: Vec<String> = Vec::new();
        let mut missing: Vec<String> = Vec::new();
        for named in entries.iter().flat_map(|e| refs_of(e)) {
            // A title with `:` and IDs after it can be the whole name of a
            // part, which the entry then names.
            let (list, name) = match self.resolve(named.text()) {
                Some((_, part)) => (&mut found, part.key.clone()),
                None => (&mut missing, named.text().to_string()),
            };
            if !list.contains(&name) {
                list.push(name);
            }
        }
        (found, missing)
    }

    /// HLI-FR-EKPW: the names of the parts whose text names the item.
    pub fn named(&self, item_id: &str, issue: Option<&IssueReference>) -> Vec<String> {
        let named = self.parts().filter(|(_, p)| p.names_item(item_id, issue));
        named.map(|(_, p)| p.key.clone()).collect()
    }

    /// Whether the entries name a part that no HLD file holds.
    pub fn unknown_refs(&self, entries: &[String]) -> Vec<PartRef> {
        let unknown = |r: &PartRef| self.resolve(r.text()).is_none();
        entries.iter().flat_map(|e| refs_of(e)).filter(unknown).collect()
    }
}

/// HLI-FR-MNWL: the HLD files of the settings, in their order. Where the
/// setting is unset, the files are `docs/HLD.md` where it exists, and none
/// otherwise.
pub fn hld_paths(root: &RootFs, record: &FactorySettingsRecord) -> Vec<String> {
    match &record.hld_paths {
        Some(paths) => paths.clone(),
        None if root.is_file(DEFAULT_HLD_PATH) => vec![DEFAULT_HLD_PATH.to_string()],
        None => Vec::new(),
    }
}

/// HLI-FR-OBQV: the component whose path holds `path`, or `None`. Where the
/// paths of several components hold it, the longest path wins.
pub fn component_of(path: &str, components: &[Component]) -> Option<String> {
    components
        .iter()
        .filter(|c| {
            let base = c.path.trim_end_matches('/');
            !base.is_empty()
                && (path == base || path.strip_prefix(base).is_some_and(|r| r.starts_with('/')))
        })
        .max_by_key(|c| c.path.trim_end_matches('/').len())
        .map(|c| c.name.clone())
}

/// The reference to an issue of one repository. GitHub compares no case.
fn address_ref(host: &str, owner: &str, repo: &str, number: impl std::fmt::Display) -> String {
    format!("{host}/{owner}/{repo}#{number}").to_lowercase()
}

/// HLI-FR-EKPW: the reference of `<before>/issues/<number>`. A relative link
/// names an issue of the own repository. Another form names no ticket.
fn issue_address(before: &str, number: &str) -> Option<String> {
    // A space can have more than one byte, for example a no-break space, so the
    // cut uses no byte arithmetic.
    let ends = |c: char| c.is_whitespace() || "()<>[]\"'".contains(c);
    let path = before.rsplit(ends).next().unwrap_or(before);
    let path = path.split_once("://").map_or(path, |(_, rest)| rest);
    let segments: Vec<&str> = path.split('/').collect();
    if segments.iter().all(|s| matches!(*s, "" | "." | "..")) {
        return Some(format!("#{number}"));
    }
    match segments[..] {
        [host, owner, repo] if host.contains('.') => Some(address_ref(host, owner, repo, number)),
        _ => None,
    }
}

/// HLI-FR-EKPW: the issue references of one line outside code marks, and the
/// tokens in code marks.
fn refs_of_line(line: &str) -> (Vec<String>, Vec<String>) {
    let (mut tickets, mut code) = (Vec::new(), Vec::new());
    for (at, part) in line.split('`').enumerate() {
        if at % 2 == 1 {
            if !part.is_empty() && !part.chars().any(char::is_whitespace) {
                code.push(part.to_string());
            }
            continue;
        }
        for (marker, url) in [("#", false), ("/issues/", true)] {
            for (start, _) in part.match_indices(marker) {
                let before = part[..start].chars().next_back();
                if !url && before.is_some_and(|c| c.is_alphanumeric() || c == '/' || c == '&') {
                    continue;
                }
                let rest = &part[start + marker.len()..];
                let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
                let after = rest[digits.len()..].chars().next();
                // `](#1-scope)` is an anchor of a heading.
                if digits.is_empty() || after.is_some_and(|c| c.is_alphanumeric() || c == '-') {
                    continue;
                }
                if url {
                    tickets.extend(issue_address(&part[..start], &digits));
                } else {
                    tickets.push(format!("#{digits}"));
                }
            }
        }
    }
    (tickets, code)
}

/// Whether the text states what the system must do, in the words of EARS.
pub fn states_requirement(text: &str) -> bool {
    text.split(|c: char| !c.is_ascii_alphabetic())
        .any(|w| w.eq_ignore_ascii_case("shall") || w.eq_ignore_ascii_case("must"))
}

/// The parts of one file, with their ticket references, before the names of
/// all files are compared.
fn parts_of(text: &str) -> Vec<(HldPart, bool)> {
    let mut parts: Vec<(HldPart, bool)> = parse_parts(text)
        .into_iter()
        .map(|p| {
            let legacy = p.titled
                && p.id.is_some()
                && !states_requirement(&lines_text(text, p.line, p.end_line));
            let part = HldPart {
                key: String::new(),
                kind: p.kind,
                requirement_id: p.id,
                title: p.title,
                section: p.section,
                line: p.line,
                level: p.level,
                text_hash: p.text_hash,
                tickets: Vec::new(),
                end_line: p.end_line,
                own_hash: p.own_hash,
                old_hash: p.old_hash,
                code_tokens: Vec::new(),
                norm_key: String::new(),
                norm_title: String::new(),
            };
            (part, legacy)
        })
        .collect();
    let lines: Vec<&str> = text.split('\n').collect();
    let fenced = fenced_lines(&lines);
    for (at, line) in lines.iter().enumerate().filter(|(at, _)| !fenced[*at]) {
        let (tickets, code) = refs_of_line(&without_marker(line));
        if tickets.is_empty() && code.is_empty() {
            continue;
        }
        // The innermost part is the last one that starts before the line and
        // holds it.
        let holder = parts.iter_mut().rev().find(|(p, _)| p.line <= at + 1 && at + 1 < p.end_line);
        if let Some((part, _)) = holder {
            for ticket in tickets {
                if !part.tickets.contains(&ticket) {
                    part.tickets.push(ticket);
                }
            }
            part.code_tokens.extend(code);
        }
    }
    parts
}

/// HLI-FR-KXUJ, HLI-FR-WQSZ: the index of `files`, each a path and its text
/// (`None` where the file does not exist), in the order of the settings. The
/// first occurrence of an ID is the requirement; each later one is a
/// duplicate. Pure.
pub fn index_of(files: Vec<(String, Option<String>)>, components: &[Component]) -> HldIndex {
    let mut ids: HashSet<String> = HashSet::new();
    let mut names: HashSet<String> = HashSet::new();
    let mut index = HldIndex::default();
    for (path, text) in files {
        let mut parts = Vec::new();
        for (mut part, legacy) in text.as_deref().map(parts_of).unwrap_or_default() {
            if let Some(id) = &part.requirement_id {
                if !ids.insert(id.clone()) {
                    let id = id.clone();
                    index.duplicates.push(HldDuplicate { id, path: path.clone(), line: part.line });
                    continue;
                }
            }
            // HLI-FR-QYDF: the name of the part.
            let base = part.requirement_id.clone().unwrap_or_else(|| part.title.clone());
            let mut key = base.clone();
            let mut copy = 1;
            while !names.insert(normalized(&key)) {
                copy += 1;
                key = match (&part.section, copy) {
                    (Some(section), 2) => format!("{section} > {base}"),
                    _ => format!("{base} ({copy})"),
                };
            }
            part.norm_key = normalized(&key);
            part.norm_title = normalized(&part.title);
            part.key = key;
            index.legacy_ids |= legacy;
            parts.push(part);
        }
        index.files.push(HldFile {
            component: component_of(&path, components),
            missing: text.is_none(),
            path,
            parts,
        });
    }
    index
}

/// HLI-FR-WQSZ: read the HLD files of `record` from `root` and index them. A
/// file that cannot be read as text is reported as missing, with its error in
/// `unreadable`.
pub fn read_index(root: &RootFs, record: &FactorySettingsRecord) -> (HldIndex, Vec<String>) {
    let mut unreadable = Vec::new();
    let files = read_files(root, record, &mut unreadable);
    (index_of(files, &record.components), unreadable)
}

/// Each HLD file with its text.
pub fn read_files(
    root: &RootFs,
    record: &FactorySettingsRecord,
    unreadable: &mut Vec<String>,
) -> Vec<(String, Option<String>)> {
    hld_paths(root, record)
        .into_iter()
        .map(|path| {
            let text = if root.is_file(&path) {
                match root.read_text(&path) {
                    Ok(text) => Some(text),
                    Err(e) => {
                        unreadable.push(e.to_string());
                        None
                    }
                }
            } else {
                None
            };
            (path, text)
        })
        .collect()
}
