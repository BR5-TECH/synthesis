//! The logs that were folded last. The log of the Dashboard conversation grows for the
//! life of a project, and each message folds it more than one time. A log only grows at
//! its end, so only its new lines are parsed.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use super::fold::parse_events;
use super::*;

/// How many logs are held. A project has a few long ones.
const MAX_LOGS: usize = 32;

struct Held {
    /// The part of the log that was parsed: its size and its hash.
    size: usize,
    hash: u64,
    events: Vec<Event>,
    folded: Arc<Vec<Discussion>>,
}

static LOGS: LazyLock<Mutex<HashMap<PathBuf, Held>>> = LazyLock::new(Mutex::default);

fn hash_of(text: &str) -> u64 {
    let mut hasher = std::hash::DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

/// The discussions of the log at `path`, which holds `text` now.
pub(super) fn folded(
    path: &Path,
    text: &str,
    fold: impl Fn(Vec<Event>) -> Vec<Discussion>,
) -> Vec<Discussion> {
    // A line that another process still writes has no end. It is read, and not held.
    let whole = text.rfind('\n').map_or(0, |at| at + 1);
    let mut held = LOGS.lock().unwrap_or_else(PoisonError::into_inner).remove(path);
    held =
        held.filter(|held| text.get(..held.size).is_some_and(|start| hash_of(start) == held.hash));
    let held = match held {
        Some(held) if held.size == whole => held,
        old => {
            let (from, mut events) = old.map_or((0, Vec::new()), |old| (old.size, old.events));
            events.extend(parse_events(&text[from..whole]));
            let folded = Arc::new(fold(events.clone()));
            Held { size: whole, hash: hash_of(&text[..whole]), events, folded }
        }
    };
    let answer = match whole == text.len() {
        true => held.folded.as_ref().clone(),
        false => {
            let last = parse_events(&text[whole..]);
            fold(held.events.iter().cloned().chain(last).collect())
        }
    };
    let mut logs = LOGS.lock().unwrap_or_else(PoisonError::into_inner);
    if logs.len() >= MAX_LOGS {
        logs.clear();
    }
    logs.insert(path.to_path_buf(), held);
    answer
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn line(id: &str, comment: &str) -> String {
        let open = serde_json::json!({
            "v": SCHEMA_VERSION, "eventId": id, "at": format!("2026-01-01T00:00:0{comment}Z"),
            "by": { "kind": "human", "login": "ada" }, "threadId": "d1",
            "type": "comment_added", "commentId": comment, "body": "x", "quotes": [],
        });
        format!("{open}\n")
    }

    // The answer is that of the whole log, whatever was held before.
    #[test]
    fn a_log_that_grows_is_parsed_from_its_new_lines() {
        let path = Path::new("/log-cache-test/floor.jsonl");
        let seen = RefCell::new(Vec::new());
        let fold = |events: Vec<Event>| {
            seen.borrow_mut().push(events.len());
            Vec::new()
        };
        let read = |text: &str| {
            seen.borrow_mut().clear();
            folded(path, text, fold);
            seen.borrow().clone()
        };
        let (a, b, c) = (line("e1", "1"), line("e2", "2"), line("e3", "3"));
        assert_eq!(parse_events(&a).len(), 1, "the line is an event");
        assert_eq!(read(&a), [1]);
        assert!(read(&a).is_empty(), "nothing is new");
        let part = format!("{a}{b}{}", c.trim_end());
        assert_eq!(read(&part), [2, 3], "the last line has no end yet");
        let cut = format!("{a}{b}{}", &c[..20]);
        assert_eq!(read(&cut), [2], "and is no event while it is not whole");
        assert_eq!(read(&format!("{a}{b}{c}")), [3]);
        assert_eq!(read(&b), [1], "another log in its place");
        assert_eq!(read(""), [0], "an empty log");
    }
}
