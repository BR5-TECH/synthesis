//! The `sqlite` adapter of `MemoryStore` (MEM-FR-UGWD to MEM-FR-FANF): one file
//! for one scope, ranked by a full-text index, and by vectors while the
//! embeddings of the project work.

use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use rusqlite::{params, Connection, OptionalExtension, Row, Transaction, TransactionBehavior};

use super::model::*;
use super::ports::*;
use super::text;
use crate::embeddings::rrf;

/// MEM-FR-UGWD: the name of the file, in each of the two folders.
pub const FILE: &str = "memory.sqlite";

/// Each use opens the file, so two writers can meet. One that takes the lock at
/// its start waits for the other, and one that takes it later is refused.
const WRITES: TransactionBehavior = TransactionBehavior::Immediate;
const BUSY_TIMEOUT: Duration = Duration::from_secs(2);

/// MEM-FR-RHGJ: the steps that bring a file to the version of this build. The
/// version of a file is the count of its steps. A step never changes; a new
/// form of the schema is a new step.
const STEPS: [&str; 1] = ["
CREATE TABLE entries (
    id TEXT PRIMARY KEY, scope TEXT NOT NULL, kind TEXT NOT NULL,
    title TEXT NOT NULL, body TEXT NOT NULL, status TEXT NOT NULL,
    superseded_by TEXT, sources TEXT NOT NULL, discussion_id TEXT,
    expires_at TEXT, pinned INTEGER NOT NULL, created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL, confirmed_at TEXT NOT NULL, used_at TEXT NOT NULL
);
CREATE VIRTUAL TABLE entry_words USING fts5(id UNINDEXED, title, body, tokenize = 'porter unicode61');
INSERT INTO entry_words(entry_words, rank) VALUES('secure-delete', 1);
CREATE TABLE vectors (entry_id TEXT PRIMARY KEY, model TEXT NOT NULL, embedding BLOB NOT NULL);
CREATE TABLE events (
    seq INTEGER PRIMARY KEY, id TEXT NOT NULL UNIQUE, at TEXT NOT NULL,
    entry_id TEXT NOT NULL, discussion_id TEXT, event TEXT NOT NULL
);
CREATE INDEX events_entry ON events (entry_id);
CREATE INDEX events_discussion ON events (discussion_id);
CREATE TABLE episodes (
    seq INTEGER PRIMARY KEY, discussion_id TEXT NOT NULL, subject TEXT NOT NULL,
    agent TEXT NOT NULL, at TEXT NOT NULL, request TEXT NOT NULL, answer TEXT NOT NULL
);
CREATE INDEX episodes_discussion ON episodes (discussion_id);
CREATE VIRTUAL TABLE episode_words USING fts5(text, tokenize = 'porter unicode61');
INSERT INTO episode_words(episode_words, rank) VALUES('secure-delete', 1);
CREATE TABLE reviews (discussion_id TEXT PRIMARY KEY, mark TEXT NOT NULL);
"];

/// MEM-FR-YZAK: how near two vectors must be for one subject, and for a match.
const SAME_SUBJECT: f32 = 0.86;
const RELATED: f32 = 0.55;

/// MEM-FR-YZAK: the vectors of a text. `None` while embeddings do not work.
pub trait Embedder: Send + Sync {
    fn model(&self) -> Option<String>;
    fn query(&self, text: &str) -> Option<Vec<f32>>;
    fn passages(&self, texts: &[String]) -> Option<Vec<Vec<f32>>>;
}

pub struct SqliteStore {
    conn: Mutex<Connection>,
    embedder: Option<Arc<dyn Embedder>>,
}

fn says(what: &'static str) -> impl Fn(rusqlite::Error) -> String {
    // The error of SQLite can quote a statement, and never a value.
    move |error| format!("{what}: {error}")
}

const COLUMNS: &str = "id, scope, kind, title, body, status, superseded_by, sources, \
     discussion_id, expires_at, pinned, created_at, updated_at, confirmed_at, used_at";

/// A value of one of the enumerations, from its stored name.
fn named<T: serde::de::DeserializeOwned>(row: &Row<'_>, at: usize) -> rusqlite::Result<T> {
    let text: String = row.get(at)?;
    serde_json::from_value(serde_json::Value::String(text)).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(at, rusqlite::types::Type::Text, e.into())
    })
}

fn entry_of(row: &Row<'_>) -> rusqlite::Result<MemoryEntry> {
    let sources: String = row.get(7)?;
    Ok(MemoryEntry {
        id: row.get(0)?,
        scope: named(row, 1)?,
        kind: named(row, 2)?,
        title: row.get(3)?,
        body: row.get(4)?,
        status: named(row, 5)?,
        superseded_by: row.get(6)?,
        sources: serde_json::from_str(&sources).unwrap_or_default(),
        discussion_id: row.get(8)?,
        expires_at: row.get(9)?,
        pinned: row.get(10)?,
        created_at: row.get(11)?,
        updated_at: row.get(12)?,
        confirmed_at: row.get(13)?,
        used_at: row.get(14)?,
    })
}

fn episode_of(row: &Row<'_>) -> rusqlite::Result<Episode> {
    Ok(Episode {
        discussion_id: row.get(0)?,
        subject: row.get(1)?,
        agent: row.get(2)?,
        at: row.get(3)?,
        request: row.get(4)?,
        answer: row.get(5)?,
    })
}

fn status_name(status: Status) -> &'static str {
    match status {
        Status::Active => "active",
        Status::Superseded => "superseded",
        Status::Retired => "retired",
    }
}

/// The full-text query for any of the words of `text`. The words are quoted, so
/// no text is read as an operator.
fn any_word(text: &str) -> Option<String> {
    let words: Vec<String> = text::words_in_order(text)
        .into_iter()
        .take(64)
        .map(|word| format!("\"{word}\"*"))
        .collect();
    (!words.is_empty()).then(|| words.join(" OR "))
}

fn bytes_of(vector: &[f32]) -> Vec<u8> {
    vector.iter().flat_map(|v| v.to_le_bytes()).collect()
}

fn vector_of(bytes: &[u8]) -> Vec<f32> {
    bytes.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect()
}

fn cosine(a: &[f32], b: &[f32]) -> f32 {
    let dot: f32 = a.iter().zip(b).map(|(x, y)| x * y).sum();
    let size = |v: &[f32]| v.iter().map(|x| x * x).sum::<f32>().sqrt();
    let sizes = size(a) * size(b);
    if a.len() != b.len() || sizes == 0.0 {
        return 0.0;
    }
    dot / sizes
}

impl SqliteStore {
    /// Open the file at `path`, and make it where it is absent. A file that this
    /// build can not use is left as it is (MEM-FR-RHGJ).
    ///
    /// FSA-FR-19 exception, as in `embeddings/store.rs`: SQLite owns its file,
    /// its journal, and its locks, so it opens the path itself.
    pub fn open(path: &Path, embedder: Option<Arc<dyn Embedder>>) -> StoreResult<SqliteStore> {
        let mut conn = Connection::open(path).map_err(says("open"))?;
        conn.busy_timeout(BUSY_TIMEOUT).map_err(says("open"))?;
        let version_of = |conn: &Connection| {
            conn.query_row("PRAGMA user_version", [], |row| row.get::<_, u32>(0))
                .map(|version| version as usize)
                .map_err(says("read the version"))
        };
        let version = version_of(&conn)?;
        if version > STEPS.len() {
            return Err(format!("the file has the later version {version}"));
        }
        // MEM-FR-FANF: deleted content is overwritten, and no write-ahead log
        // keeps a copy of it.
        let pragma = |name: &str, value: &str| {
            conn.query_row(&format!("PRAGMA {name} = {value}"), [], |_| Ok(())).optional()
        };
        pragma("secure_delete", "ON").map_err(says("set secure delete"))?;
        pragma("journal_mode", "DELETE").map_err(says("set the journal"))?;
        if version < STEPS.len() {
            let tx = conn.transaction_with_behavior(WRITES).map_err(says("migrate"))?;
            // Another open can have done it since the first read.
            for step in STEPS.iter().skip(version_of(&tx)?) {
                tx.execute_batch(step).map_err(says("migrate"))?;
            }
            tx.pragma_update(None, "user_version", STEPS.len() as u32).map_err(says("migrate"))?;
            tx.commit().map_err(says("migrate"))?;
        }
        Ok(SqliteStore { conn: Mutex::new(conn), embedder })
    }

    fn conn(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn entries_by_id(&self, ids: &[String]) -> StoreResult<Vec<MemoryEntry>> {
        let mut out = Vec::new();
        for id in ids {
            out.extend(self.get(id)?);
        }
        Ok(out)
    }

    /// The active entries nearest to `text` by meaning, nearest first. Empty
    /// while embeddings do not work: the words alone then rank (MEM-FR-YZAK).
    fn nearest(&self, text: &str, as_passage: bool) -> StoreResult<Vec<(String, f32)>> {
        let Some(embedder) = &self.embedder else { return Ok(Vec::new()) };
        let Some(model) = embedder.model() else { return Ok(Vec::new()) };
        self.embed_missing(embedder.as_ref(), &model)?;
        let wanted = match as_passage {
            true => embedder.passages(&[text.to_string()]).and_then(|v| v.into_iter().next()),
            false => embedder.query(text),
        };
        let Some(wanted) = wanted else { return Ok(Vec::new()) };
        let conn = self.conn();
        let mut read = conn
            .prepare(
                "SELECT v.entry_id, v.embedding FROM vectors v JOIN entries e ON e.id = v.entry_id
                 WHERE e.status = 'active' AND v.model = ?1",
            )
            .map_err(says("read vectors"))?;
        let rows = read
            .query_map([&model], |row| Ok((row.get::<_, String>(0)?, row.get::<_, Vec<u8>>(1)?)))
            .map_err(says("read vectors"))?;
        let mut near = Vec::new();
        for row in rows {
            let (id, bytes) = row.map_err(says("read vectors"))?;
            near.push((id, cosine(&wanted, &vector_of(&bytes))));
        }
        near.sort_by(|a, b| b.1.total_cmp(&a.1));
        Ok(near)
    }

    /// Give a vector to each active entry that has none of this model.
    fn embed_missing(&self, embedder: &dyn Embedder, model: &str) -> StoreResult<()> {
        let missing: Vec<(String, String)> = {
            let conn = self.conn();
            let mut read = conn
                .prepare(
                    "SELECT e.id, e.title || '\n' || e.body FROM entries e
                     LEFT JOIN vectors v ON v.entry_id = e.id AND v.model = ?1
                     WHERE e.status = 'active' AND v.entry_id IS NULL LIMIT 64",
                )
                .map_err(says("find entries with no vector"))?;
            let rows = read
                .query_map([model], |row| Ok((row.get(0)?, row.get(1)?)))
                .map_err(says("find entries with no vector"))?;
            rows.collect::<Result<_, _>>().map_err(says("find entries with no vector"))?
        };
        let (ids, texts): (Vec<String>, Vec<String>) = missing.into_iter().unzip();
        if texts.is_empty() {
            return Ok(());
        }
        let Some(vectors) = embedder.passages(&texts) else { return Ok(()) };
        let conn = self.conn();
        for (id, vector) in ids.iter().zip(vectors) {
            // The entry can be gone since the read, and then gets no vector.
            conn.execute(
                "INSERT OR REPLACE INTO vectors (entry_id, model, embedding)
                 SELECT id, ?2, ?3 FROM entries WHERE id = ?1",
                params![id, model, bytes_of(&vector)],
            )
            .map_err(says("write a vector"))?;
        }
        Ok(())
    }
}

fn put(tx: &Transaction<'_>, entry: &MemoryEntry) -> rusqlite::Result<()> {
    let old: Option<(String, String)> = tx
        .query_row("SELECT title, body FROM entries WHERE id = ?1", [&entry.id], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })
        .optional()?;
    let sources = serde_json::to_string(&entry.sources).unwrap_or_else(|_| "[]".into());
    tx.execute(
        &format!(
            "INSERT OR REPLACE INTO entries ({COLUMNS})
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)"
        ),
        params![
            entry.id,
            entry.scope.as_str(),
            entry.kind.as_str(),
            entry.title,
            entry.body,
            status_name(entry.status),
            entry.superseded_by,
            sources,
            entry.discussion_id,
            entry.expires_at,
            entry.pinned,
            entry.created_at,
            entry.updated_at,
            entry.confirmed_at,
            entry.used_at,
        ],
    )?;
    if old.is_none_or(|(title, body)| title != entry.title || body != entry.body) {
        tx.execute("DELETE FROM entry_words WHERE id = ?1", [&entry.id])?;
        tx.execute("DELETE FROM vectors WHERE entry_id = ?1", [&entry.id])?;
        tx.execute(
            "INSERT INTO entry_words (id, title, body) VALUES (?1, ?2, ?3)",
            params![entry.id, entry.title, entry.body],
        )?;
    }
    Ok(())
}

fn event_json(event: &Event) -> String {
    serde_json::to_string(event).unwrap_or_default()
}

/// MEM-FR-RDYM.
fn erase(tx: &Transaction<'_>, id: &str) -> rusqlite::Result<()> {
    tx.execute("DELETE FROM entry_words WHERE id = ?1", [id])?;
    tx.execute("DELETE FROM vectors WHERE entry_id = ?1", [id])?;
    tx.execute("DELETE FROM entries WHERE id = ?1", [id])?;
    let events: Vec<(i64, String)> = tx
        .prepare("SELECT seq, event FROM events WHERE entry_id = ?1")?
        .query_map([id], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<Result<_, _>>()?;
    for (seq, text) in events {
        let Ok(event) = serde_json::from_str::<Event>(&text) else {
            tx.execute("DELETE FROM events WHERE seq = ?1", [seq])?;
            continue;
        };
        let bare = Event { title: String::new(), before: None, ..event };
        tx.execute("UPDATE events SET event = ?2 WHERE seq = ?1", params![seq, event_json(&bare)])?;
    }
    Ok(())
}

fn erase_episode_rows(tx: &Transaction<'_>, seqs: Vec<i64>) -> rusqlite::Result<()> {
    for seq in seqs {
        tx.execute("DELETE FROM episode_words WHERE rowid = ?1", [seq])?;
        tx.execute("DELETE FROM episodes WHERE seq = ?1", [seq])?;
    }
    Ok(())
}

impl MemoryStore for SqliteStore {
    fn apply(&self, batch: &Batch) -> StoreResult<()> {
        let mut conn = self.conn();
        let tx = conn.transaction_with_behavior(WRITES).map_err(says("write"))?;
        for write in &batch.writes {
            match write {
                Write::Put(entry) => put(&tx, entry),
                Write::Erase(id) => erase(&tx, id),
            }
            .map_err(says("write"))?;
        }
        for event in &batch.events {
            tx.execute(
                "INSERT INTO events (id, at, entry_id, discussion_id, event)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![event.id, event.at, event.entry_id, event.discussion_id, event_json(event)],
            )
            .map_err(says("write an event"))?;
        }
        tx.commit().map_err(says("write"))
    }

    fn get(&self, id: &str) -> StoreResult<Option<MemoryEntry>> {
        self.conn()
            .query_row(&format!("SELECT {COLUMNS} FROM entries WHERE id = ?1"), [id], entry_of)
            .optional()
            .map_err(says("read an entry"))
    }

    fn list(&self, status: Option<Status>) -> StoreResult<Vec<MemoryEntry>> {
        let conn = self.conn();
        let mut read = conn
            .prepare(&format!(
                "SELECT {COLUMNS} FROM entries WHERE ?1 IS NULL OR status = ?1
                 ORDER BY updated_at DESC, rowid DESC"
            ))
            .map_err(says("list"))?;
        let rows = read.query_map([status.map(status_name)], entry_of).map_err(says("list"))?;
        rows.collect::<Result<_, _>>().map_err(says("list"))
    }

    fn search(&self, query: &str, limit: usize) -> StoreResult<Vec<MemoryEntry>> {
        let by_words: Vec<String> = match any_word(query) {
            None => Vec::new(),
            Some(words) => {
                let conn = self.conn();
                let mut read = conn
                    .prepare(
                        "SELECT w.id FROM entry_words w JOIN entries e ON e.id = w.id
                         WHERE entry_words MATCH ?1 AND e.status = 'active'
                         ORDER BY bm25(entry_words, 0.0, 3.0, 1.0) LIMIT 50",
                    )
                    .map_err(says("search"))?;
                let rows = read.query_map([words], |row| row.get(0)).map_err(says("search"))?;
                rows.collect::<Result<_, _>>().map_err(says("search"))?
            }
        };
        // A failure of the vectors leaves the ranks of the words (MEM-FR-YZAK).
        let near = self.nearest(query, false).unwrap_or_default();
        let near: Vec<String> = near
            .into_iter()
            .take(50)
            .take_while(|(_, near)| *near >= RELATED)
            .map(|n| n.0)
            .collect();
        let ids: Vec<String> =
            rrf::fuse(&by_words, &near).into_iter().take(limit).map(|f| f.chunk_id).collect();
        self.entries_by_id(&ids)
    }

    fn similar(&self, title: &str, body: &str, limit: usize) -> StoreResult<Vec<MemoryEntry>> {
        let near = self.nearest(&format!("{title}\n{body}"), true).unwrap_or_default();
        let close: Vec<String> =
            near.into_iter().take_while(|(_, near)| *near >= SAME_SUBJECT).map(|n| n.0).collect();
        let mut out = self.list(Some(Status::Active))?;
        out.retain(|e| {
            close.contains(&e.id) || text::same_subject((title, body), (&e.title, &e.body))
        });
        out.truncate(limit);
        Ok(out)
    }

    fn mark_used(&self, ids: &[String], at: &str) -> StoreResult<()> {
        let mut conn = self.conn();
        let tx = conn.transaction_with_behavior(WRITES).map_err(says("mark"))?;
        for id in ids {
            tx.execute("UPDATE entries SET used_at = ?2 WHERE id = ?1", params![id, at])
                .map_err(says("mark"))?;
        }
        tx.commit().map_err(says("mark"))
    }

    fn add_episode(&self, episode: &Episode, keep: usize) -> StoreResult<()> {
        let mut conn = self.conn();
        let tx = conn.transaction_with_behavior(WRITES).map_err(says("write an episode"))?;
        let write = || -> rusqlite::Result<()> {
            tx.execute(
                "INSERT INTO episodes (discussion_id, subject, agent, at, request, answer)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    episode.discussion_id,
                    episode.subject,
                    episode.agent,
                    episode.at,
                    episode.request,
                    episode.answer
                ],
            )?;
            let seq = tx.last_insert_rowid();
            let words = [&episode.subject, &episode.request, &episode.answer].map(String::as_str);
            tx.execute(
                "INSERT INTO episode_words (rowid, text) VALUES (?1, ?2)",
                params![seq, words.join("\n")],
            )?;
            let old = tx
                .prepare("SELECT seq FROM episodes ORDER BY seq DESC LIMIT -1 OFFSET ?1")?
                .query_map([keep as i64], |row| row.get(0))?
                .collect::<Result<_, _>>()?;
            erase_episode_rows(&tx, old)
        };
        write().map_err(says("write an episode"))?;
        tx.commit().map_err(says("write an episode"))
    }

    fn recent_episodes(&self, limit: usize) -> StoreResult<Vec<Episode>> {
        let conn = self.conn();
        let mut read = conn
            .prepare(
                "SELECT discussion_id, subject, agent, at, request, answer FROM episodes
                 ORDER BY seq DESC LIMIT ?1",
            )
            .map_err(says("read episodes"))?;
        let rows = read.query_map([limit as i64], episode_of).map_err(says("read episodes"))?;
        rows.collect::<Result<_, _>>().map_err(says("read episodes"))
    }

    fn search_episodes(&self, query: &str, limit: usize) -> StoreResult<Vec<Episode>> {
        let Some(words) = any_word(query) else { return Ok(Vec::new()) };
        let conn = self.conn();
        let mut read = conn
            .prepare(
                "SELECT e.discussion_id, e.subject, e.agent, e.at, e.request, e.answer
                 FROM episode_words w JOIN episodes e ON e.seq = w.rowid
                 WHERE episode_words MATCH ?1 ORDER BY bm25(episode_words), e.seq DESC LIMIT ?2",
            )
            .map_err(says("search episodes"))?;
        let rows = read
            .query_map(params![words, limit as i64], episode_of)
            .map_err(says("search episodes"))?;
        rows.collect::<Result<_, _>>().map_err(says("search episodes"))
    }

    fn erase_episode(&self, episode: &Episode) -> StoreResult<()> {
        let mut conn = self.conn();
        let tx = conn.transaction_with_behavior(WRITES).map_err(says("erase an episode"))?;
        let write = || -> rusqlite::Result<()> {
            let seqs = tx
                .prepare(
                    "SELECT seq FROM episodes WHERE discussion_id = ?1 AND at = ?2 AND answer = ?3",
                )?
                .query_map([&episode.discussion_id, &episode.at, &episode.answer], |row| {
                    row.get(0)
                })?
                .collect::<Result<_, _>>()?;
            erase_episode_rows(&tx, seqs)
        };
        write().map_err(says("erase an episode"))?;
        tx.commit().map_err(says("erase an episode"))
    }

    fn erase_episodes(&self, discussion_id: Option<&str>) -> StoreResult<()> {
        let mut conn = self.conn();
        let tx = conn.transaction_with_behavior(WRITES).map_err(says("erase episodes"))?;
        let write = || -> rusqlite::Result<()> {
            let seqs = tx
                .prepare("SELECT seq FROM episodes WHERE ?1 IS NULL OR discussion_id = ?1")?
                .query_map([discussion_id], |row| row.get(0))?
                .collect::<Result<_, _>>()?;
            erase_episode_rows(&tx, seqs)
        };
        write().map_err(says("erase episodes"))?;
        tx.commit().map_err(says("erase episodes"))
    }

    fn event(&self, id: &str) -> StoreResult<Option<Event>> {
        let text: Option<String> = self
            .conn()
            .query_row("SELECT event FROM events WHERE id = ?1", [id], |row| row.get(0))
            .optional()
            .map_err(says("read an event"))?;
        Ok(text.and_then(|text| serde_json::from_str(&text).ok()))
    }

    fn events(&self, of: EventsOf<'_>) -> StoreResult<Vec<Event>> {
        let (column, id) = match of {
            EventsOf::Entry(id) => ("entry_id", id),
            EventsOf::Discussion(id) => ("discussion_id", id),
        };
        let conn = self.conn();
        let mut read = conn
            .prepare(&format!("SELECT event FROM events WHERE {column} = ?1 ORDER BY seq"))
            .map_err(says("read events"))?;
        let rows =
            read.query_map([id], |row| row.get::<_, String>(0)).map_err(says("read events"))?;
        let texts: Vec<String> = rows.collect::<Result<_, _>>().map_err(says("read events"))?;
        Ok(texts.iter().filter_map(|text| serde_json::from_str(text).ok()).collect())
    }

    fn review_mark(&self, discussion_id: &str) -> StoreResult<Option<String>> {
        self.conn()
            .query_row(
                "SELECT mark FROM reviews WHERE discussion_id = ?1",
                [discussion_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(says("read a review"))
    }

    fn set_review_mark(&self, discussion_id: &str, mark: &str) -> StoreResult<()> {
        self.conn()
            .execute(
                "INSERT OR REPLACE INTO reviews (discussion_id, mark) VALUES (?1, ?2)",
                params![discussion_id, mark],
            )
            .map(|_| ())
            .map_err(says("write a review"))
    }
}
