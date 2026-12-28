//! The topic tag of an answer (`TPL-conversation-topics.md` TPL-FR-PIQL,
//! TPL-FR-EUOU).
//!
//! The default agent ends its answer with `<topic>` around one JSON object. The
//! tag is a label for the application and no part of the answer: it is cut before
//! a comment is stored. A tag inside code is text that the answer talks about, as
//! it is for the spoken part (CVL-FR-AGNN), and it stays.

use serde::Deserialize;

use super::spoken_part::{code_ranges, find_outside};
use crate::conversation::topics::TopicState;

const OPEN: &str = "<topic>";
const CLOSE: &str = "</topic>";
/// TPL-FR-FQML: fields of the tag that a model can write as tags of their own.
const FIELD_TAGS: [(&str, &str); 2] = [("<settles>", "</settles>"), ("<used>", "</used>")];

/// TPL-FR-TQOE: the longest title of a topic.
pub const MAX_TITLE_CHARS: usize = 80;
/// The longest wait, outcome, and reason of a topic. Each one is one line.
pub const MAX_LINE_CHARS: usize = 200;
/// TPL-FR-KSGE: how many other topics one tag settles.
const MAX_SETTLES: usize = 5;
/// TPL-FR-SFUZ.
const MAX_USED: usize = 10;

/// TPL-FR-PIQL: what one valid tag says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TopicTag {
    pub id: Option<String>,
    pub title: Option<String>,
    pub state: TopicState,
    pub waits_for: Option<String>,
    pub outcome: Option<String>,
    pub raised_for: Option<String>,
    /// TPL-FR-KSGE: the other topics that the author decided, by id, each with its outcome.
    pub settles: Vec<(String, String)>,
    /// TPL-FR-SFUZ: the memory entries that the answer rests on.
    pub used: Vec<String>,
}

/// TPL-FR-ZJQX: why a tag gives no label. The name of the fault is all that a log
/// record holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TagFault {
    NoEnd,
    NotJson,
    NoState,
    NoSubject,
    UnknownId,
}

impl TagFault {
    pub fn as_str(self) -> &'static str {
        match self {
            TagFault::NoEnd => "no_end",
            TagFault::NotJson => "not_json",
            TagFault::NoState => "no_state",
            TagFault::NoSubject => "no_subject",
            TagFault::UnknownId => "unknown_id",
        }
    }
}

/// What the first tag of a text says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum TopicRead {
    #[default]
    None,
    Tag(TopicTag),
    Fault(TagFault),
}

/// A text without its topic tags, and what the first tag said.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TakenTopic {
    pub body: String,
    pub read: TopicRead,
}

#[derive(Deserialize)]
struct Written {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    state: Option<String>,
    #[serde(default, alias = "waitsFor")]
    waits_for: Option<String>,
    #[serde(default)]
    outcome: Option<String>,
    #[serde(default, alias = "raisedFor")]
    raised_for: Option<String>,
    /// Any JSON, so that a wrong value costs the label nothing.
    #[serde(default)]
    settles: serde_json::Value,
    #[serde(default)]
    used: serde_json::Value,
}

/// TPL-FR-KSGE: the entries that hold an id and an outcome. Another one is left out.
fn read_settles(written: &serde_json::Value) -> Vec<(String, String)> {
    let text = |entry: &serde_json::Value, key: &str| {
        entry.get(key).and_then(serde_json::Value::as_str).map(|t| one_line(t, MAX_LINE_CHARS))
    };
    written
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| Some((text(entry, "id")?, text(entry, "outcome")?)))
        .filter(|(id, outcome)| !id.is_empty() && !outcome.is_empty())
        .take(MAX_SETTLES)
        .collect()
}

/// TPL-FR-SFUZ: the ids, each one time.
fn read_used(written: &serde_json::Value) -> Vec<String> {
    let mut used: Vec<String> = Vec::new();
    for id in written.as_array().into_iter().flatten().filter_map(|id| id.as_str()) {
        let id = one_line(id, MAX_TITLE_CHARS);
        if !id.is_empty() && !used.contains(&id) && used.len() < MAX_USED {
            used.push(id);
        }
    }
    used
}

/// `text` on one line, cut at `most` characters.
pub fn one_line(text: &str, most: usize) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= most {
        return line;
    }
    let mut cut: String = line.chars().take(most.saturating_sub(1)).collect();
    cut.push('…');
    cut
}

fn read_tag(inner: &str) -> TopicRead {
    let Ok(written) = serde_json::from_str::<Written>(inner.trim()) else {
        return TopicRead::Fault(TagFault::NotJson);
    };
    let line = |text: Option<String>, most: usize| {
        text.map(|t| one_line(&t, most)).filter(|t| !t.is_empty())
    };
    let Some(state) = written.state.as_deref().and_then(TopicState::parse) else {
        return TopicRead::Fault(TagFault::NoState);
    };
    let id = written.id.map(|id| id.trim().to_string()).filter(|id| !id.is_empty());
    let title = line(written.title, MAX_TITLE_CHARS);
    if id.is_none() && title.is_none() {
        return TopicRead::Fault(TagFault::NoSubject);
    }
    TopicRead::Tag(TopicTag {
        id,
        title,
        state,
        waits_for: line(written.waits_for, MAX_LINE_CHARS),
        outcome: line(written.outcome, MAX_LINE_CHARS),
        raised_for: line(written.raised_for, MAX_LINE_CHARS),
        settles: read_settles(&written.settles),
        used: read_used(&written.used),
    })
}

/// TPL-FR-PIQL, TPL-FR-EUOU: cut each topic tag from `body`, also one that cannot
/// be read and one with no end. The first tag counts.
///
/// A tag with no end that starts an object runs to the end of the text, because
/// the answer was cut inside it. An opening alone, in front of prose, loses only
/// itself, so no word of the answer goes with it.
pub fn take_topic_tag(body: &str) -> TakenTopic {
    if !body.contains(OPEN) && !body.contains(CLOSE) {
        return TakenTopic { body: without_field_tags(body), read: TopicRead::None };
    }
    let code = code_ranges(body);
    let mut read = TopicRead::None;
    let mut kept = String::with_capacity(body.len());
    let mut at = 0;
    while let Some(open) = find_outside(body, OPEN, at, &code) {
        kept.push_str(&body[at..open]);
        let inner = open + OPEN.len();
        let rest = &body[inner..];
        // The text of an object can hold a backtick, so its end is looked for in
        // code too. In prose an end inside code is a part of the prose.
        let object = rest.trim_start().starts_with('{');
        let close = match object {
            true => rest.find(CLOSE),
            false => find_outside(body, CLOSE, inner, &code).map(|close| close - inner),
        };
        let close = close.filter(|close| !rest[..*close].contains(OPEN));
        let (found, end) = match close {
            Some(close) => (read_tag(&rest[..close]), inner + close + CLOSE.len()),
            None => {
                let object = object && !rest.contains(OPEN);
                (TopicRead::Fault(TagFault::NoEnd), if object { body.len() } else { inner })
            }
        };
        if read == TopicRead::None {
            read = found;
        }
        at = end;
    }
    kept.push_str(&body[at..]);
    if read != TopicRead::None {
        kept.truncate(kept.trim_end().len());
    }
    // An end with no start is a piece of a tag too.
    let code = code_ranges(&kept);
    let mut text = String::with_capacity(kept.len());
    let mut at = 0;
    while let Some(close) = find_outside(&kept, CLOSE, at, &code) {
        text.push_str(&kept[at..close]);
        at = close + CLOSE.len();
    }
    text.push_str(&kept[at..]);
    TakenTopic { body: without_field_tags(&text), read }
}

/// TPL-FR-FQML: cut each field of the topic tag that stands as a tag of its own, outside
/// code, with a JSON list or object in it. One with no end runs to the end of the text.
/// The same words in prose stay.
fn without_field_tags(body: &str) -> String {
    let mut text = body.to_string();
    for (open, close) in FIELD_TAGS {
        let mut at = 0;
        while let Some(start) = find_outside(&text, open, at, &code_ranges(&text)) {
            let inner = start + open.len();
            let rest = &text[inner..];
            if !rest.trim_start().starts_with(['[', '{']) {
                at = inner;
                continue;
            }
            let end = rest.find(close).map_or(text.len(), |found| inner + found + close.len());
            text.replace_range(start..end, "");
            text.truncate(text.trim_end().len());
            at = start.min(text.len());
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tag(id: Option<&str>, title: Option<&str>, state: TopicState) -> TopicRead {
        TopicRead::Tag(TopicTag {
            id: id.map(str::to_string),
            title: title.map(str::to_string),
            state,
            waits_for: None,
            outcome: None,
            raised_for: None,
            settles: Vec::new(),
            used: Vec::new(),
        })
    }

    // TPL-FR-FQML: a field that the model wrote as a tag goes, with and without a real tag
    // beside it, and gives no label. The words in prose and in code stay.
    #[test]
    fn a_field_written_as_a_tag_leaves_the_body() {
        let settles = "<settles>[{\"id\": \"tp-1\", \"outcome\": \"No voice\"}]</settles>";
        for (name, body, kept) in [
            ("alone", format!("Yes.\n\n{settles}"), "Yes."),
            ("no end", "Yes.\n\n<settles>[{\"id\": \"tp".to_string(), "Yes."),
            ("two fields", format!("Yes.\n{settles}\n<used>[\"m-1\"]</used>"), "Yes."),
            ("in the middle", format!("One. {settles}Two."), "One. Two."),
            ("in code", format!("Write `{settles}` here"), &format!("Write `{settles}` here")),
            (
                "in prose",
                "The <settles> field closes it.".to_string(),
                "The <settles> field closes it.",
            ),
        ] {
            let taken = take_topic_tag(&body);
            assert_eq!(taken.body, kept, "{name}");
            assert_eq!(taken.read, TopicRead::None, "{name}");
        }
        let tag_and_field =
            format!("Yes.\n<topic>{{\"title\":\"One\",\"state\":\"open\"}}</topic>\n{settles}");
        let taken = take_topic_tag(&tag_and_field);
        assert_eq!(taken.body, "Yes.");
        assert_eq!(taken.read, tag(None, Some("One"), TopicState::Open));
    }

    // TPL-FR-PIQL, TPL-FR-EUOU, CMS-FR-FIVN
    #[test]
    fn each_tag_leaves_the_body_and_the_first_one_counts() {
        use TagFault::*;
        let open = |title| tag(None, Some(title), TopicState::Open);
        for (name, body, kept, read) in [
            ("no tag", "Yes. ", "Yes. ", TopicRead::None),
            (
                "at the end",
                "Yes.\n\n<topic>{\"title\":\"Refunds\",\"state\":\"open\"}</topic>",
                "Yes.",
                open("Refunds"),
            ),
            (
                "by id, in the middle",
                "A <topic>{\"id\":\"tp-1\",\"state\":\"decided\"}</topic>B",
                "A B",
                tag(Some("tp-1"), None, TopicState::Decided),
            ),
            (
                "the first of two",
                "A<topic>{\"title\":\"One\",\"state\":\"open\"}</topic><topic>{\"title\":\"Two\",\"state\":\"open\"}</topic>",
                "A",
                open("One"),
            ),
            ("not JSON", "A<topic>Refunds</topic>", "A", TopicRead::Fault(NotJson)),
            (
                "a state that is no state",
                "A<topic>{\"title\":\"One\",\"state\":\"later\"}</topic>",
                "A",
                TopicRead::Fault(NoState),
            ),
            (
                "no subject",
                "A<topic>{\"title\":\" \",\"state\":\"open\"}</topic>",
                "A",
                TopicRead::Fault(NoSubject),
            ),
            (
                "an object with no end",
                "A\n<topic>{\"title\":\"One\",\"sta",
                "A",
                TopicRead::Fault(NoEnd),
            ),
            (
                "an opening in prose",
                "The <topic> element holds a title.",
                "The  element holds a title.",
                TopicRead::Fault(NoEnd),
            ),
            (
                "code is text",
                "Write `<topic>{}</topic>` there.",
                "Write `<topic>{}</topic>` there.",
                TopicRead::None,
            ),
            (
                "an opening in prose with its end in code",
                "The <topic> ends with `</topic>` there.",
                "The  ends with `</topic>` there.",
                TopicRead::Fault(NoEnd),
            ),
            ("an end with no start", "A</topic>", "A", TopicRead::None),
        ] {
            assert_eq!(take_topic_tag(body), TakenTopic { body: kept.into(), read }, "{name}");
        }
    }

    // TPL-FR-TQOE: each text of a tag is one line with a limit.
    #[test]
    fn the_texts_of_a_tag_are_one_line_each() {
        let long = "x".repeat(300);
        let body = format!(
            "<topic>{{\"title\":\"{long}\",\"state\":\"open\",\"waits_for\":\"a\\n b\",\"raisedFor\":\"{long}\"}}</topic>"
        );
        let TopicRead::Tag(tag) = take_topic_tag(&body).read else { panic!("a tag") };
        assert_eq!(tag.title.unwrap().chars().count(), MAX_TITLE_CHARS);
        assert_eq!(tag.waits_for.as_deref(), Some("a b"));
        assert_eq!(tag.raised_for.unwrap().chars().count(), MAX_LINE_CHARS);
    }

    // TPL-FR-KSGE: a wrong entry costs the others, and the label, nothing.
    #[test]
    fn a_tag_names_the_other_topics_that_it_settles() {
        let settles = |json: &str| {
            let body =
                format!("<topic>{{\"title\":\"A\",\"state\":\"open\",\"settles\":{json}}}</topic>");
            let TopicRead::Tag(tag) = take_topic_tag(&body).read else { panic!("a tag") };
            tag.settles
        };
        let two =
            r#"[{"id":"tp-1","outcome":"The buyer"},{"id":"tp-2"},7,{"id":"tp-3","outcome":"No"}]"#;
        let pair = |id: &str, outcome: &str| (id.to_string(), outcome.to_string());
        assert_eq!(settles(two), [pair("tp-1", "The buyer"), pair("tp-3", "No")]);
        assert!(settles("\"tp-1\"").is_empty());
    }

    // TPL-FR-SFUZ: the ids of `used`, each one time and at most ten. Another value is no
    // fault of the tag.
    #[test]
    fn the_used_entries_are_read_from_the_tag() {
        let used = |value: &str| {
            let body = format!(
                "Yes.<topic>{{\"title\":\"A\",\"state\":\"open\",\"used\":{value}}}</topic>"
            );
            match take_topic_tag(&body).read {
                TopicRead::Tag(tag) => tag.used,
                other => panic!("{other:?}"),
            }
        };
        assert_eq!(used(r#"["m1", " m2 ", "m1", 3, ""]"#), ["m1", "m2"]);
        assert!(used(r#""m1""#).is_empty() && used("null").is_empty());
        let many: Vec<String> = (0..15).map(|at| format!("m{at}")).collect();
        assert_eq!(used(&serde_json::to_string(&many).unwrap()).len(), 10);
    }
}
