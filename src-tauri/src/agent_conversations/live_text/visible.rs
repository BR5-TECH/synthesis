//! LVT-FR-CFLE: what a reader can see of a reply that is not complete.

use crate::agent_conversations::strip_citation_markers;
use crate::comments;

/// The tags that no surface shows, with their ends.
const TAGS: [(&str, &str); 4] = [
    ("<spoken>", "</spoken>"),
    ("<topic>", "</topic>"),
    ("<settles>", "</settles>"),
    ("<used>", "</used>"),
];
/// The character that opens a citation marker, and the one that closes it.
const MARKER: (char, char) = ('\u{E200}', '\u{E201}');

/// The part of `raw` whose meaning no later text can change.
fn settled(raw: &str) -> &str {
    let mut end = raw.len();
    for (open, close) in TAGS {
        // A tag that is open now.
        if let Some(at) = raw.rfind(open) {
            // TPL-FR-FQML: a field tag in front of prose stays, so it holds nothing back.
            let field = open == "<settles>" || open == "<used>";
            let inside = raw[at + open.len()..].trim_start();
            let prose = field && !inside.is_empty() && !inside.starts_with(['[', '{']);
            if !prose && !raw[at..].contains(close) {
                end = end.min(at);
            }
        }
        // The start of a tag at the end of the text.
        for tag in [open, close] {
            let starts = (1..tag.len()).rev().find(|size| raw.ends_with(&tag[..*size]));
            end = end.min(raw.len() - starts.unwrap_or(0));
        }
    }
    if let Some(at) = raw.rfind(MARKER.0) {
        if !raw[at..].contains(MARKER.1) {
            end = end.min(at);
        }
    }
    // The space before a marker or a tag goes with it.
    raw[..end].trim_end()
}

/// The text of `raw` as the stored comment will show it, as far as it is settled.
/// `whole` is set at the end of the call, when no more text comes.
pub(super) fn visible(raw: &str, whole: bool) -> String {
    let settled = if whole { raw.trim_end() } else { settled(raw) };
    let plain = strip_citation_markers(settled);
    let taken = comments::take_topic_tag(&plain);
    let written = comments::without_spoken_tags(&taken.body);
    written.trim_start().trim_end().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    // LVT-FR-CFLE: whatever the parts of a text are, no part of a tag shows, each step
    // only adds text, and the end is what the comment shows.
    #[test]
    fn a_tag_that_comes_in_parts_never_shows() {
        for (name, text, seen) in [
            ("a tag at the end", "Use < 3 items.\n\n<spoken>Three.</spoken>", "Use < 3 items."),
            (
                "tags in front",
                "<topic>{\"title\":\"A\",\"state\":\"open\"}</topic>\n<spoken>Yes.</spoken>\n\nYes, **do** it.",
                "Yes, **do** it.",
            ),
            ("a tag in the middle", "One. <spoken>x</spoken>Two.", "One. Two."),
            // TPL-FR-FQML
            ("a field as a tag", "Yes.\n\n<settles>[{\"id\":\"title\"}]</settles>\n<used>[\"cite\"]</used>", "Yes."),
            ("a marker", "Rust is old \u{E200}cite\u{E202}turn0\u{E201}.", "Rust is old."),
            ("the spoken part alone", "<spoken>Yes.</spoken>", ""),
            ("no tag", "a <b> c </b>", "a <b> c </b>"),
        ] {
            let mut before = String::new();
            for end in text.char_indices().map(|(at, _)| at).skip(1).chain([text.len()]) {
                let now = visible(&text[..end], false);
                assert!(now.starts_with(&before), "{name}: {before:?} then {now:?}");
                for hidden in ["<sp", "<top", "<set", "<us", "</s", "Three", "title", "cite"] {
                    assert!(!now.contains(hidden), "{name}: {now:?}");
                }
                before = now;
            }
            assert_eq!(visible(text, true), seen, "{name}");
        }
        assert_eq!(visible("The <used> field names", false), "The <used> field names");
        // The answer was cut inside the text of a sample.
        assert_eq!(visible("Write `<spoken>` there", true), "Write `<spoken>` there");
        assert_eq!(visible("Write `<spoken>` there", false), "Write `");
    }
}
