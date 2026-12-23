//! The stored answers behind a conditional `GET` (`GTC-git.md` GTC-FR-CHVG).
//!
//! GitHub does not count an authorized 304 against the primary limit, so a poll
//! that finds nothing new costs nothing. The answers stay in memory only.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

/// The most answers that are stored.
const MAX_ENTRIES: usize = 256;
/// The longest body that is stored. A longer one is read in full each time.
const MAX_BODY_BYTES: usize = 512 * 1024;
/// The most bytes of all stored bodies.
const MAX_TOTAL_BYTES: usize = 32 * 1024 * 1024;

/// One address as one credential reads it.
pub(super) type Key = (u64, String);

/// One stored answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Stored {
    pub(super) etag: String,
    pub(super) body: Arc<str>,
}

#[derive(Default)]
struct Inner {
    entries: HashMap<Key, Stored>,
    /// The keys, the oldest answer first.
    order: VecDeque<Key>,
    bytes: usize,
}

impl Inner {
    fn remove(&mut self, key: &Key) {
        if let Some(gone) = self.entries.remove(key) {
            self.bytes -= gone.body.len();
            self.order.retain(|held| held != key);
        }
    }
}

/// The stored answers of this process.
#[derive(Default)]
pub(super) struct Answers(Mutex<Inner>);

impl Answers {
    fn inner(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub(super) fn get(&self, key: &Key) -> Option<Stored> {
        self.inner().entries.get(key).cloned()
    }

    /// Store the newest answer of `key` in place of the one before it. An answer
    /// with no `ETag`, or one that is too long, stores nothing.
    pub(super) fn put(&self, key: Key, etag: Option<&str>, body: &str) {
        let mut inner = self.inner();
        inner.remove(&key);
        let Some(etag) = etag.filter(|_| body.len() <= MAX_BODY_BYTES) else {
            return;
        };
        inner.bytes += body.len();
        inner.order.push_back(key.clone());
        inner.entries.insert(key, Stored { etag: etag.to_string(), body: body.into() });
        while inner.entries.len() > MAX_ENTRIES || inner.bytes > MAX_TOTAL_BYTES {
            let Some(oldest) = inner.order.front().cloned() else { break };
            inner.remove(&oldest);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // GTC-FR-CHVG: the store holds the newest answer of an address for one
    // credential, and it is bounded.
    #[test]
    fn the_store_keeps_the_newest_answers_and_is_bounded() {
        let store = Answers::default();
        let key = |n: usize| (1, format!("/{n}"));
        store.put(key(0), Some("a"), "one");
        store.put(key(0), Some("b"), "two");
        assert_eq!(store.get(&key(0)), Some(Stored { etag: "b".into(), body: "two".into() }));
        assert_eq!(store.get(&(2, "/0".into())), None, "another credential");

        store.put(key(0), None, "three");
        assert_eq!(store.get(&key(0)), None, "an answer with no ETag drops the old one");
        store.put(key(0), Some("c"), &"x".repeat(MAX_BODY_BYTES + 1));
        assert_eq!(store.get(&key(0)), None, "a long body");

        for n in 0..=MAX_ENTRIES {
            store.put(key(n), Some("e"), "body");
        }
        assert_eq!(store.get(&key(0)), None, "the oldest answer goes first");
        assert!(store.get(&key(1)).is_some() && store.get(&key(MAX_ENTRIES)).is_some());

        let long = "x".repeat(MAX_BODY_BYTES);
        for n in 0..=MAX_TOTAL_BYTES / MAX_BODY_BYTES {
            store.put(key(1000 + n), Some("e"), &long);
        }
        assert!(store.inner().bytes <= MAX_TOTAL_BYTES);
        assert_eq!(store.get(&key(1000)), None);
    }

    // GTC-FR-CHVG: the second read sends the `ETag`, and a 304 gives the stored
    // body. Another credential gets no stored answer.
    #[test]
    fn a_304_gives_the_stored_body() {
        use super::super::client::get_at;
        use crate::http::tests::{header_of, reply, Loopback};
        let tagged = [("etag", "W/\"v1\"")];
        let server = Loopback::serve(vec![
            reply(200, &tagged, br#"{"state":"open"}"#),
            reply(304, &[], b""),
            reply(200, &tagged, br#"{"state":"closed"}"#),
        ]);
        let read = |secret| get_at(&server.url(""), secret, "/repos/acme/app/pulls/7").unwrap();

        assert_eq!(read("one")["state"], "open");
        assert_eq!(read("one")["state"], "open");
        assert_eq!(read("two")["state"], "closed");

        let seen = server.requests();
        let sent: Vec<_> = seen.iter().map(|r| header_of(r, "if-none-match")).collect();
        assert_eq!(sent, [None, Some("W/\"v1\"".to_string()), None]);
    }
}
