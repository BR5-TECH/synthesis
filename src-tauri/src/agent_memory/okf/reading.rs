//! One OKF concept as an entry that can be imported (OKF-FR-LMYH, OKF-FR-GSJP to
//! OKF-FR-WOQJ).

use percent_encoding::percent_decode_str;
use yaml_serde::{Mapping, Value};

use super::actors::{self, own};
use super::document::{kind_of, OWN_ADDRESS, WORDS};
use super::OWN_KEYS;
use crate::agent_memory::core::Incoming;
use crate::agent_memory::model::*;
use crate::agent_memory::text::{looks_like_credential, same_text};
use crate::document_export::convert::frontmatter;

/// OKF-FR-PWLO.
const FOREIGN_CHARS: usize = 4_000;
/// OKF-FR-ZRJF: an alias can make a small block large.
const UNPACKED_BYTES: usize = 64 * 1024;
/// The keys that have a place in an entry. `description` is made again by an export.
const KNOWN: [&str; 11] = [
    "type",
    "title",
    "description",
    "tags",
    "sources",
    "generated",
    "verified",
    "status",
    "superseded_by",
    "stale_after",
    "timestamp",
];

/// One concept of a bundle.
#[derive(Clone, Debug, PartialEq)]
pub struct Concept {
    pub entry: Incoming,
    /// The type of the file, as it is written there.
    pub of_type: String,
    /// OKF-FR-DMPN, OKF-FR-ZRJF, OKF-FR-JGGJ: why it can not be imported at all.
    pub refused: Option<&'static str>,
    /// OKF-FR-PWLO.
    pub keys_left_out: bool,
}

/// What a file of a bundle is.
pub enum File {
    Concept(Box<Concept>),
    /// OKF-FR-ETIW: a file with no type.
    Other,
}

/// A concept that can not be read, with the name of its file.
pub fn refused(path: &str, why: &'static str) -> Concept {
    let written = Written { actor: None, at: String::new() };
    let entry = Incoming {
        key: path.to_string(),
        id: None,
        kind: Kind::Fact,
        title: name_of(path),
        body: String::new(),
        sources: Vec::new(),
        discussion_id: None,
        expires_at: None,
        pinned: false,
        created_at: None,
        written,
        more: More::default(),
    };
    Concept { entry, of_type: String::new(), refused: Some(why), keys_left_out: false }
}

/// OKF-FR-SDZX: a title from the name of the file.
fn name_of(path: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or(path).trim_end_matches(".md");
    let words = name.replace(['-', '_'], " ");
    let mut letters = words.trim().chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).take(MAX_TITLE_CHARS).collect(),
        None => "Untitled".to_string(),
    }
}

/// OKF-FR-LMYH: an empty value is no value.
fn text(map: &Mapping, key: impl Into<Value>) -> Option<&str> {
    map.get(key.into())?.as_str().map(str::trim).filter(|text| !text.is_empty())
}

/// OKF-FR-LMYH: one value stands for a list with one item.
fn list(map: &Mapping, key: &str) -> Vec<Value> {
    match map.get(key) {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Sequence(items)) => items.clone(),
        Some(one) => vec![one.clone()],
    }
}

/// OKF-FR-ZPON: an instant of RFC 3339, in UTC and in whole seconds. A date is the start of
/// its day. An instant with no time zone is none.
fn instant(text: &str) -> Option<String> {
    let text = text.trim();
    let whole = match text.len() {
        10 => format!("{text}T00:00:00Z"),
        _ => text.to_string(),
    };
    let at = chrono::DateTime::parse_from_rfc3339(&whole).ok()?.timestamp();
    Some(crate::notes::format_rfc3339_utc(at.max(0)))
}

/// OKF-FR-ZPON: a file can not say that it was written later than now.
fn past(map: &Mapping, key: &str, now: &str) -> Option<String> {
    let at = instant(text(map, key)?)?;
    Some(if at.as_str() > now { now.to_string() } else { at })
}

/// Whether a value holds a tag of its own (OKF-FR-ZRJF).
fn is_tagged(value: &Value) -> bool {
    match value {
        Value::Tagged(_) => true,
        Value::Sequence(items) => items.iter().any(is_tagged),
        Value::Mapping(map) => map.iter().any(|(key, value)| is_tagged(key) || is_tagged(value)),
        _ => false,
    }
}

/// OKF-FR-ZRJF.
fn mapping_of(block: &str) -> Option<Mapping> {
    let value: Value = yaml_serde::from_str(block).ok()?;
    let unpacked = yaml_serde::to_string(&value).ok()?;
    if is_tagged(&value) || unpacked.len() > UNPACKED_BYTES {
        return None;
    }
    match value {
        Value::Mapping(map) => Some(map),
        _ => None,
    }
}

/// OKF-FR-WOQJ: a source of this application, or a web page.
fn source_of(item: &Mapping) -> Option<KeptSource> {
    let resource = text(item, "resource")?;
    let (kind, reference) = match resource.strip_prefix(OWN_ADDRESS) {
        None => {
            let is_page = resource.starts_with("http://") || resource.starts_with("https://");
            is_page.then(|| (SourceKind::Url, resource.to_string()))?
        }
        Some(rest) => {
            let (kind, reference) = rest.split_once('/')?;
            let kinds = [
                SourceKind::File,
                SourceKind::HldFeature,
                SourceKind::PlanItem,
                SourceKind::Discussion,
            ];
            let kind = kinds.into_iter().find(|known| known.as_str() == kind)?;
            (kind, percent_decode_str(reference).decode_utf8().ok()?.into_owned())
        }
    };
    let fingerprint = text(item, own("fingerprint")).map(str::to_string);
    Some(KeptSource { source: Source { kind, reference }, fingerprint })
}

/// OKF-FR-LTDA: a person whose words or decision the concept rests on.
fn person_of(item: &Mapping, now: &str) -> Option<Person> {
    let actor = actors::take(item, "author").filter(|actor| actor.is_person())?;
    let resource = text(item, "resource").unwrap_or_default();
    let place = |kind: &str| {
        let id = resource.strip_prefix(OWN_ADDRESS)?.strip_prefix(kind)?.strip_prefix('/')?;
        Some(percent_decode_str(id).decode_utf8().ok()?.into_owned())
    };
    Some(Person {
        actor,
        at: past(item, "last_modified", now).unwrap_or_else(|| now.to_string()),
        comment_id: place("comment").or_else(|| text(item, own("comment")).map(str::to_string)),
        decision_id: place("decision"),
    })
}

/// OKF-FR-WOQJ: whether a source that is a web page says more than an entry can hold.
fn has_more_keys(item: &Mapping, of_person: bool) -> bool {
    let held = |key: &str| {
        key == "resource"
            || key.starts_with(OWN_KEYS)
            || (of_person && matches!(key, "author" | "last_modified"))
    };
    item.keys().any(|key| !key.as_str().is_some_and(held))
}

/// OKF-FR-SDZX: a heading that says the title again.
fn without_heading<'a>(body: &'a str, title: &str) -> &'a str {
    let body = body.trim();
    let (first, rest) = body.split_once('\n').unwrap_or((body, ""));
    match first.strip_prefix("# ").is_some_and(|heading| same_text(heading, title)) {
        true if !rest.trim().is_empty() => rest.trim(),
        _ => body,
    }
}

/// Whether a value of a file holds what looks like a credential.
fn has_secret(value: &serde_json::Value) -> bool {
    match value {
        serde_json::Value::String(text) => looks_like_credential(text),
        serde_json::Value::Array(items) => items.iter().any(has_secret),
        serde_json::Value::Object(map) => {
            map.iter().any(|(key, value)| looks_like_credential(key) || has_secret(value))
        }
        _ => false,
    }
}

/// OKF-FR-PWLO: the keys that this module does not know, as far as they fit. Answers also
/// whether something was left out.
fn foreign_keys(
    map: &Mapping,
    others: Vec<Value>,
) -> (serde_json::Map<String, serde_json::Value>, bool) {
    let mut kept = serde_json::Map::new();
    let (mut left, mut dropped) = (FOREIGN_CHARS, false);
    let unknown = map.iter().filter(|(key, _)| {
        !key.as_str().is_some_and(|key| KNOWN.contains(&key) || key.starts_with(OWN_KEYS))
    });
    let mut keys: Vec<(Value, Value)> = unknown.map(|(k, v)| (k.clone(), v.clone())).collect();
    if !others.is_empty() {
        keys.push(("x-synthesis-other-sources".into(), others.into()));
    }
    for (key, value) in keys {
        let value = serde_json::to_value(&value).ok().filter(|value| !has_secret(value));
        let (Some(key), Some(value)) = (key.as_str(), value) else {
            dropped = true;
            continue;
        };
        let size = key.len() + value.to_string().len();
        if size > left {
            dropped = true;
            continue;
        }
        left -= size;
        kept.insert(key.to_string(), value);
    }
    (kept, dropped)
}

/// OKF-FR-GSJP to OKF-FR-WOQJ: the file `path` of a bundle. `now` is the instant of the
/// import.
pub fn read(path: &str, file: &str, now: &str) -> File {
    let split = frontmatter::split(file);
    let Some(block) = split.frontmatter else { return File::Other };
    let Some(map) = mapping_of(block) else {
        return File::Concept(Box::new(refused(path, "unreadable")));
    };
    let Some(of_type) = text(&map, "type").map(str::to_string) else { return File::Other };
    let kind = kind_of(&of_type);
    let title = text(&map, "title").map_or_else(|| name_of(path), str::to_string);
    let body = without_heading(split.body, &title).to_string();

    let generated = map.get("generated").and_then(Value::as_mapping);
    let written = Written {
        actor: generated.and_then(|by| actors::take(by, "by")),
        // `timestamp` is the key of OKF 0.1.
        at: generated
            .and_then(|by| past(by, "at", now))
            .or_else(|| past(&map, "timestamp", now))
            .unwrap_or_else(|| now.to_string()),
    };
    let mut more = More::default();
    for item in list(&map, "verified") {
        // OKF-FR-LMYH: a check with no actor or no instant is none.
        let check = item.as_mapping().and_then(|item| {
            Some(Check { actor: actors::take(item, "by")?, at: past(item, "at", now)? })
        });
        more.checks.extend(check);
    }
    let (mut sources, mut others) = (Vec::new(), Vec::new());
    for item in list(&map, "sources").into_iter().chain(list(&map, "x-synthesis-other-sources")) {
        // An address with nothing beside it is a source too (OKF-FR-LMYH).
        let bare =
            item.as_str().map(|address| Mapping::from_iter([("resource".into(), address.into())]));
        let Some(of_item) = bare.as_ref().or(item.as_mapping()) else {
            others.push(item.clone());
            continue;
        };
        let person = person_of(of_item, now);
        let source = source_of(of_item)
            .filter(|source| sources.contains(source) || sources.len() < MAX_SOURCES);
        // The address of a person's own words says nothing more.
        let of_words = text(of_item, "resource")
            .is_some_and(|resource| resource == WORDS || resource.starts_with(OWN_ADDRESS));
        // OKF-FR-WOQJ: what the entry has no place for goes out again with the item.
        let is_page = source.as_ref().is_some_and(|kept| kept.source.kind == SourceKind::Url);
        let says_more = is_page && has_more_keys(of_item, person.is_some());
        if says_more || (source.is_none() && !(person.is_some() && of_words)) {
            others.push(item.clone());
        }
        more.add_people(person);
        let source = source.filter(|source| !sources.contains(source));
        sources.extend(source);
    }
    let tag = |tag: &Value| {
        let tag = tag.as_str().map(str::trim)?;
        let fits = (1..=MAX_TAG_CHARS).contains(&tag.chars().count());
        (fits && !looks_like_credential(tag)).then(|| tag.to_string())
    };
    let tags = list(&map, "tags");
    more.tags = tags.iter().filter_map(tag).take(MAX_TAGS).collect();
    let mut keys_left_out = more.tags.len() < tags.len();

    // OKF-FR-FURE.
    let expires_at = text(&map, own("expires-at")).and_then(instant);
    let stale = map.get("stale_after").filter(|value| !value.is_null());
    let stale = stale.filter(|value| value.as_str().is_none_or(|text| !text.trim().is_empty()));
    more.check_at = stale
        .map(|value| value.as_str().and_then(instant).unwrap_or_else(|| now.to_string()))
        .filter(|at| Some(at) != expires_at.as_ref());

    let (keys, dropped) = foreign_keys(&map, others);
    keys_left_out |= dropped;
    more.foreign = Foreign { of_type: kind.is_none().then(|| of_type.clone()), keys };

    let is_id = |id: &&str| {
        (1..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    };
    let own_id = |key: &str| text(&map, own(key)).filter(is_id).map(str::to_string);
    let status = text(&map, "status").unwrap_or("stable");
    let entry = Incoming {
        key: path.to_string(),
        id: own_id("id"),
        kind: kind.unwrap_or(Kind::Fact),
        title,
        body,
        sources,
        discussion_id: own_id("discussion"),
        expires_at,
        pinned: map.get(own("pinned")).and_then(Value::as_bool).unwrap_or(false),
        created_at: text(&map, own("created-at")).and_then(instant),
        written,
        more,
    };
    let refused = (!matches!(status, "stable" | "draft")).then_some("not_current");
    File::Concept(Box::new(Concept { entry, of_type, refused, keys_left_out }))
}
