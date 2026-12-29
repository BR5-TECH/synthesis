//! One entry as one OKF concept (OKF-FR-QQGC to OKF-FR-PWLO).

use std::collections::HashMap;

use percent_encoding::{utf8_percent_encode, AsciiSet, NON_ALPHANUMERIC};
use yaml_serde::{Mapping, Value};

use super::actors::{self, own};
use crate::agent_memory::model::*;

/// OKF-FR-RVTS: the address of a source that is no web page.
pub(super) const OWN_ADDRESS: &str = "synthesis:";
/// The `resource` of words with no comment and no decision.
pub(super) const WORDS: &str = "words of a person in a discussion";
/// The characters that stand as they are in the address of a source.
const PATH: &AsciiSet =
    &NON_ALPHANUMERIC.remove(b'-').remove(b'_').remove(b'.').remove(b'~').remove(b'/');
const DESCRIPTION_CHARS: usize = 200;
const SLUG_CHARS: usize = 60;

/// OKF-FR-RISS: the folder of a kind.
pub(super) fn folder_of(kind: Kind) -> &'static str {
    match kind {
        Kind::Preference => "preferences",
        Kind::Decision => "decisions",
        Kind::Fact => "facts",
        Kind::Practice => "practices",
        Kind::Observation => "observations",
    }
}

fn type_of(kind: Kind) -> &'static str {
    match kind {
        Kind::Preference => "Preference",
        Kind::Decision => "Decision",
        Kind::Fact => "Fact",
        Kind::Practice => "Practice",
        Kind::Observation => "Observation",
    }
}

/// OKF-FR-GSJP.
pub(super) fn kind_of(of_type: &str) -> Option<Kind> {
    let all = [Kind::Preference, Kind::Decision, Kind::Fact, Kind::Practice, Kind::Observation];
    all.into_iter().find(|kind| type_of(*kind).eq_ignore_ascii_case(of_type.trim()))
}

/// Lowercase ASCII letters, digits, and single hyphens.
fn slug(text: &str, most: usize) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c.to_ascii_lowercase() {
            c if c.is_ascii_alphanumeric() => out.push(c),
            _ if !out.is_empty() && !out.ends_with('-') => out.push('-'),
            _ => {}
        }
        if out.len() == most {
            break;
        }
    }
    out.trim_matches('-').to_string()
}

/// OKF-FR-RISS: the path of each entry in the bundle, by its id.
pub(super) fn paths_of(entries: &[MemoryEntry]) -> HashMap<String, String> {
    let mut taken = std::collections::HashSet::new();
    let mut paths = HashMap::new();
    for entry in entries {
        let id = slug(&entry.id, usize::MAX);
        let end = &id[id.len().saturating_sub(8)..];
        let parts = [slug(&entry.title, SLUG_CHARS), end.trim_matches('-').to_string()];
        let name = parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join("-");
        let name = if name.is_empty() { "entry".to_string() } else { name };
        let path = |more: &str| format!("{}/{name}{more}.md", folder_of(entry.kind));
        let mut free = path("");
        let mut count = 2;
        while !taken.insert(free.clone()) {
            free = path(&format!("-{count}"));
            count += 1;
        }
        paths.insert(entry.id.clone(), free);
    }
    paths
}

/// OKF-FR-QQGC: the first sentence of a body, on one line.
pub(super) fn description_of(body: &str) -> String {
    let line = body.split_whitespace().collect::<Vec<_>>().join(" ");
    let end = line.find(". ").map_or(line.len(), |at| at + 1);
    let sentence = &line[..end];
    match sentence.chars().count() > DESCRIPTION_CHARS {
        true => format!("{}…", sentence.chars().take(DESCRIPTION_CHARS).collect::<String>()),
        false => sentence.to_string(),
    }
}

fn person_source(person: &Person) -> Value {
    let place =
        |kind: &str, id: &str| format!("{OWN_ADDRESS}{kind}/{}", utf8_percent_encode(id, PATH));
    let resource = match (&person.decision_id, &person.comment_id) {
        (Some(id), _) => place("decision", id),
        (None, Some(id)) => place("comment", id),
        // A description of where it comes from, which nobody can follow.
        (None, None) => WORDS.to_string(),
    };
    let mut item = Mapping::new();
    item.insert("resource".into(), resource.into());
    actors::put(&mut item, "author", Some(&person.actor));
    item.insert("last_modified".into(), person.at.clone().into());
    if let (Some(_), Some(comment)) = (&person.decision_id, &person.comment_id) {
        item.insert(own("comment"), comment.clone().into());
    }
    item.into()
}

fn source(kept: &KeptSource) -> Value {
    let Source { kind, reference } = &kept.source;
    let mut item = Mapping::new();
    let resource = match kind {
        SourceKind::Url => reference.clone(),
        _ => {
            let reference = utf8_percent_encode(reference, PATH);
            format!("{OWN_ADDRESS}{}/{reference}", kind.as_str())
        }
    };
    item.insert("resource".into(), resource.into());
    if *kind != SourceKind::Url {
        item.insert("title".into(), reference.clone().into());
    }
    if let Some(fingerprint) = &kept.fingerprint {
        item.insert(own("fingerprint"), fingerprint.clone().into());
    }
    item.into()
}

/// The Markdown file of one entry. `paths` names the other entries of the bundle.
pub(super) fn write(entry: &MemoryEntry, paths: &HashMap<String, String>) -> String {
    let more = &entry.more;
    let mut map = Mapping::new();
    let mut set = |key: Value, value: Value| {
        map.insert(key, value);
    };
    let of_type = more.foreign.of_type.clone().unwrap_or_else(|| type_of(entry.kind).into());
    set("type".into(), of_type.into());
    set("title".into(), entry.title.clone().into());
    set("description".into(), description_of(&entry.body).into());
    if !more.tags.is_empty() {
        set("tags".into(), more.tags.iter().cloned().map(Value::from).collect::<Vec<_>>().into());
    }
    let sources: Vec<Value> =
        more.people.iter().map(person_source).chain(entry.sources.iter().map(source)).collect();
    if !sources.is_empty() {
        set("sources".into(), sources.into());
    }
    let mut generated = Mapping::new();
    let written = more.writer.as_ref();
    actors::put(&mut generated, "by", written.and_then(|writer| writer.actor.as_ref()));
    let at = written.map_or(&entry.updated_at, |writer| &writer.at);
    generated.insert("at".into(), at.clone().into());
    set("generated".into(), generated.into());
    let check = |check: &Check| {
        let mut item = Mapping::new();
        actors::put(&mut item, "by", Some(&check.actor));
        item.insert("at".into(), check.at.clone().into());
        Value::from(item)
    };
    if !more.checks.is_empty() {
        set("verified".into(), more.checks.iter().map(check).collect::<Vec<_>>().into());
    }
    // OKF-FR-QDZR.
    let status = if entry.is_active() { "stable" } else { "deprecated" };
    set("status".into(), status.into());
    if let Some(path) = entry.superseded_by.as_ref().and_then(|id| paths.get(id)) {
        set("superseded_by".into(), format!("/{path}").into());
    }
    if let Some(at) = more.check_at.as_ref().or(entry.expires_at.as_ref()) {
        set("stale_after".into(), at.clone().into());
    }
    // OKF-FR-SALT.
    set(own("id"), entry.id.clone().into());
    set(own("scope"), entry.scope.as_str().into());
    if entry.pinned {
        set(own("pinned"), true.into());
    }
    set(own("created-at"), entry.created_at.clone().into());
    if let Some(at) = &entry.expires_at {
        set(own("expires-at"), at.clone().into());
    }
    if let Some(id) = &entry.discussion_id {
        set(own("discussion"), id.clone().into());
    }
    // OKF-FR-PWLO.
    for (key, value) in &more.foreign.keys {
        let known = map.contains_key(key.as_str());
        if let Ok(value) = yaml_serde::to_value(value) {
            if !known {
                map.insert(key.clone().into(), value);
            }
        }
    }
    let frontmatter = yaml_serde::to_string(&map).unwrap_or_default();
    format!("---\n{frontmatter}---\n\n{}\n", entry.body)
}

/// OKF-FR-PFJW: the root `index.md`.
pub(super) fn index(
    title: &str,
    about: &str,
    entries: &[MemoryEntry],
    paths: &HashMap<String, String>,
) -> String {
    let mut map = Mapping::new();
    map.insert("okf_version".into(), super::VERSION.into());
    map.insert("title".into(), title.into());
    map.insert("description".into(), about.into());
    let mut text = format!("---\n{}---\n", yaml_serde::to_string(&map).unwrap_or_default());
    // A bracket or a line break in a title would end the link.
    let link_text = |title: &str| {
        title.split_whitespace().collect::<Vec<_>>().join(" ").replace(['[', ']'], "")
    };
    for (kind, heading) in [
        (Kind::Decision, "Decisions"),
        (Kind::Fact, "Facts"),
        (Kind::Preference, "Preferences"),
        (Kind::Practice, "Practices"),
        (Kind::Observation, "Observations"),
    ] {
        let of_kind: Vec<_> = entries.iter().filter(|e| e.kind == kind).collect();
        if of_kind.is_empty() {
            continue;
        }
        text.push_str(&format!("\n# {heading}\n\n"));
        for entry in of_kind {
            let path = paths.get(&entry.id).map(String::as_str).unwrap_or_default();
            let about = description_of(&entry.body);
            text.push_str(&format!("* [{}]({path}) - {about}\n", link_text(&entry.title)));
        }
    }
    text
}
