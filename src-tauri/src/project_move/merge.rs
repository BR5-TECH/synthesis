//! What happens to one record that both sides can have (PMV-FR-CFOI …
//! PMV-FR-NEVP).

use std::collections::HashSet;

/// How two versions of a record come together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// An append-only log: each event of both sides stays.
    Log,
    /// A layout or a view: the version of the source.
    View,
    /// A file whose name is the digest of its content.
    Blob,
    Record,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Keep,
    Take,
    Remove,
    Join,
    Conflict,
}

/// `last` is the digest after the last move between the two sides, `here` the one
/// of the destination, and `there` the one of the source.
pub fn act(kind: Kind, last: Option<&str>, here: Option<&str>, there: Option<&str>) -> Act {
    if here == there {
        return Act::Keep;
    }
    let (Some(here), Some(there)) = (here, there) else {
        return match (kind, here, there) {
            (_, None, Some(_)) if kind != Kind::Record => Act::Take,
            // The source has it no more, or never had it.
            (Kind::Record, Some(here), None) if last == Some(here) => Act::Remove,
            (_, Some(_), None) => Act::Keep,
            // The destination removed it after the last move.
            (_, None, Some(there)) if last == Some(there) => Act::Keep,
            _ => Act::Take,
        };
    };
    match kind {
        Kind::Log => Act::Join,
        Kind::View => Act::Take,
        Kind::Blob => Act::Keep,
        Kind::Record if last == Some(here) => Act::Take,
        Kind::Record if last == Some(there) => Act::Keep,
        Kind::Record => Act::Conflict,
    }
}

/// The lines of `there` that `here` does not have, in their order. A line with an
/// event id counts as that event, as each reader of a log does (CMS-FR-06).
pub fn missing_lines(here: &str, there: &str) -> Vec<String> {
    let id_of = |line: &str| {
        let event: Option<serde_json::Value> = serde_json::from_str(line).ok();
        let id = event.as_ref().and_then(|event| {
            ["event_id", "eventId"].iter().find_map(|name| event.get(name)?.as_str())
        });
        id.map_or_else(|| line.to_string(), str::to_string)
    };
    let mut known: HashSet<String> = here.lines().map(id_of).collect();
    let is_new = |line: &&str| !line.trim().is_empty() && known.insert(id_of(line));
    there.lines().filter(is_new).map(str::to_string).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    // PMV-FR-CFOI, PMV-FR-HYBO, PMV-FR-NEVP: no work of the destination is lost,
    // and what changed on one side alone needs no question.
    #[test]
    fn a_record_that_changed_on_one_side_needs_no_question() {
        let (a, b, c) = (Some("a"), Some("b"), Some("c"));
        for (name, kind, last, here, there, expected) in [
            ("equal", Kind::Record, None, a, a, Act::Keep),
            ("new there", Kind::Record, None, None, a, Act::Take),
            ("changed there", Kind::Record, a, a, b, Act::Take),
            ("changed here", Kind::Record, a, b, a, Act::Keep),
            ("changed on both", Kind::Record, a, b, c, Act::Conflict),
            ("no last move", Kind::Record, None, a, b, Act::Conflict),
            ("removed there", Kind::Record, a, a, None, Act::Remove),
            ("removed there, changed here", Kind::Record, a, b, None, Act::Keep),
            ("new here", Kind::Record, None, a, None, Act::Keep),
            ("removed here", Kind::Record, a, None, a, Act::Keep),
            ("removed here, changed there", Kind::Record, a, None, b, Act::Take),
            ("log", Kind::Log, None, a, b, Act::Join),
            ("log that is only here", Kind::Log, a, a, None, Act::Keep),
            ("blob", Kind::Blob, None, None, a, Act::Take),
            ("view", Kind::View, None, a, b, Act::Take),
        ] {
            assert_eq!(act(kind, last, here, there), expected, "{name}");
        }
    }

    // PMV-FR-NEVP.
    #[test]
    fn a_log_takes_each_event_one_time() {
        let here = "{\"event_id\":\"1\",\"a\":1}\n{\"event_id\":\"3\"}\n";
        let there = "{\"event_id\":\"1\",\"a\":2}\n\n{\"event_id\":\"2\"}\nplain\nplain\n";
        assert_eq!(missing_lines(here, there), ["{\"event_id\":\"2\"}", "plain"]);
        assert!(missing_lines(there, there).is_empty());
    }
}
