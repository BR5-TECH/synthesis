//! The driven ports of the memory (MEM-FR-XSQR, MEM-FR-WIKJ, MEM-FR-LHNP).
//! `core.rs` calls them and names no adapter.

use super::model::{Draft, Episode, Event, MemoryEntry, Source, Status};

/// Why a store did not answer. The text goes to the log and holds no entry.
pub type StoreResult<T> = Result<T, String>;

/// One write of a [`Batch`].
#[derive(Clone, Debug, PartialEq)]
pub enum Write {
    /// Write an entry, or replace the one with its id.
    Put(Box<MemoryEntry>),
    /// MEM-FR-RDYM: remove an entry for good, with its place in each index and
    /// its text in every event.
    Erase(String),
}

impl Write {
    pub fn put(entry: MemoryEntry) -> Write {
        Write::Put(Box::new(entry))
    }
}

/// The writes of one use case, with their events. A store applies all of them
/// or none, the writes before the events.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Batch {
    pub writes: Vec<Write>,
    pub events: Vec<Event>,
}

/// Which events a list holds, oldest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventsOf<'a> {
    Entry(&'a str),
    Discussion(&'a str),
}

/// MEM-FR-XSQR: keeps the entries, the episodes, and the events of one scope,
/// and searches them. How it ranks is its own affair.
pub trait MemoryStore: Send + Sync {
    fn apply(&self, batch: &Batch) -> StoreResult<()>;
    fn get(&self, id: &str) -> StoreResult<Option<MemoryEntry>>;
    /// The entries of a status, or of each one, the newest change first.
    fn list(&self, status: Option<Status>) -> StoreResult<Vec<MemoryEntry>>;
    /// The active entries that match `query`, best first. An entry that has
    /// nothing to do with the query is not in the answer.
    fn search(&self, query: &str, limit: usize) -> StoreResult<Vec<MemoryEntry>>;
    /// MEM-FR-BMZB: the active entries about the same subject as this text.
    fn similar(&self, title: &str, body: &str, limit: usize) -> StoreResult<Vec<MemoryEntry>>;
    /// MEM-FR-DFCS.
    fn mark_used(&self, ids: &[String], at: &str) -> StoreResult<()>;

    /// MEM-FR-LWOS: keep an episode, and only the newest `keep` of them.
    fn add_episode(&self, episode: &Episode, keep: usize) -> StoreResult<()>;
    /// The newest episodes, the newest first.
    fn recent_episodes(&self, limit: usize) -> StoreResult<Vec<Episode>>;
    fn search_episodes(&self, query: &str, limit: usize) -> StoreResult<Vec<Episode>>;
    /// MEM-FR-RDYM: this one episode.
    fn erase_episode(&self, episode: &Episode) -> StoreResult<()>;
    /// The episodes of one discussion, or all of them.
    fn erase_episodes(&self, discussion_id: Option<&str>) -> StoreResult<()>;

    fn event(&self, id: &str) -> StoreResult<Option<Event>>;
    fn events(&self, of: EventsOf<'_>) -> StoreResult<Vec<Event>>;

    /// MEM-FR-MCQZ: what the last review of a discussion had read.
    fn review_mark(&self, discussion_id: &str) -> StoreResult<Option<String>>;
    fn set_review_mark(&self, discussion_id: &str, mark: &str) -> StoreResult<()>;
}

/// One comment of a discussion that is reviewed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReviewComment {
    pub author: String,
    pub by_author: bool,
    pub at: String,
    pub text: String,
}

/// MEM-FR-WIKJ: one change that a review asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReviewChange {
    Add { scope: super::model::Scope, draft: Draft, replaces: Vec<String> },
    Revise { id: String, title: Option<String>, body: Option<String> },
    Retire { id: String },
}

/// MEM-FR-WIKJ: a change, with the words of the author that it rests on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reviewed {
    pub change: ReviewChange,
    pub author_words: String,
}

/// MEM-FR-WIKJ: reads one finished discussion with the related entries.
pub trait MemoryReviewer: Send + Sync {
    fn review(
        &self,
        comments: &[ReviewComment],
        related: &[MemoryEntry],
    ) -> Result<Vec<Reviewed>, String>;
}

/// What a source is now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Probe {
    Is(String),
    Gone,
    /// The source can not be read now, so nothing is known about it.
    Unknown,
}

/// MEM-FR-LHNP.
pub trait SourceProbe: Send + Sync {
    fn probe(&self, source: &Source) -> Probe;
}

/// The present instant, as seconds since the epoch.
pub type Clock = std::sync::Arc<dyn Fn() -> i64 + Send + Sync>;
