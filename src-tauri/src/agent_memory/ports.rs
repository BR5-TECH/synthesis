//! The driven ports of the memory (MEM-FR-XSQR, MEM-FR-SKXA, MEM-FR-LHNP).
//! `core.rs` calls them and names no adapter.

use super::model::{
    Actor, AgentIdentity, Basis, DreamPlan, DreamRecord, Episode, Event, MemoryEntry, Source,
    Status, TakenBack,
};

/// Why a store did not answer. The text goes to the log and holds no entry.
pub type StoreResult<T> = Result<T, String>;

/// MEM-FR-YAFS: how many entries stay as taken back.
pub const KEPT_TAKEN_BACK: usize = 200;

/// MEM-FR-WLAX: why a write to the id of another owner fails.
pub const FOREIGN: &str = "the id belongs to another owner";

/// One write of a [`Batch`].
#[derive(Clone, Debug, PartialEq)]
pub enum Write {
    /// Write an entry, or replace the one with its id.
    Put(Box<MemoryEntry>),
    /// MEM-FR-RDYM: remove an entry for good, with its place in each index and
    /// its text in every event.
    Erase(String),
    /// MEM-FR-YAFS: keep an entry as taken back, and only the newest of them.
    TakeBack(TakenBack),
    /// MEM-FR-YAFS: remove it from the ones that were taken back.
    ForgetTakenBack(TakenBack),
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
    Dream(&'a str),
    /// MEM-FR-IQFF.
    Import(&'a str),
}

/// MEM-FR-DUSQ: how well an entry must match.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Match {
    /// Each entry that has something to do with the query.
    Any,
    /// Only an entry that is about the query.
    Sure,
}

/// MEM-FR-XSQR: keeps the entries, the episodes, and the events of one scope,
/// and searches them. How it ranks is its own affair.
///
/// MEM-FR-WEAE: each operation but the first two names the owner, and works on
/// the records of that owner alone. The id of a record of another owner is an id
/// that does not exist, and a write that would replace such a record fails
/// (MEM-FR-WLAX).
pub trait MemoryStore: Send + Sync {
    /// MEM-FR-TGWK: the identities that have records here.
    fn owners(&self) -> StoreResult<Vec<AgentIdentity>>;
    /// MEM-FR-TGWK, MEM-FR-XPRJ: give the records of the default agent of this
    /// store to `owner`, which is the default agent from then on. Answers whether
    /// the store changed. The records of each other owner stay.
    fn claim_default(&self, owner: &AgentIdentity) -> StoreResult<bool>;

    fn apply(&self, owner: &AgentIdentity, batch: &Batch) -> StoreResult<()>;
    fn get(&self, owner: &AgentIdentity, id: &str) -> StoreResult<Option<MemoryEntry>>;
    /// The entries of a status, or of each one, the newest change first.
    fn list(&self, owner: &AgentIdentity, status: Option<Status>) -> StoreResult<Vec<MemoryEntry>>;
    /// The active entries that match `query`, best first. An entry that has
    /// nothing to do with the query is not in the answer.
    fn search(
        &self,
        owner: &AgentIdentity,
        query: &str,
        limit: usize,
        how: Match,
    ) -> StoreResult<Vec<MemoryEntry>>;
    /// MEM-FR-BMZB: the active entries about the same subject as this text.
    fn similar(
        &self,
        owner: &AgentIdentity,
        title: &str,
        body: &str,
        limit: usize,
    ) -> StoreResult<Vec<MemoryEntry>>;
    /// MEM-FR-DFCS.
    fn mark_used(&self, owner: &AgentIdentity, ids: &[String], at: &str) -> StoreResult<()>;

    /// MEM-FR-LWOS: keep an episode, and only the newest `keep` of them.
    fn add_episode(&self, owner: &AgentIdentity, episode: &Episode, keep: usize)
        -> StoreResult<()>;
    /// The newest episodes, the newest first.
    fn recent_episodes(&self, owner: &AgentIdentity, limit: usize) -> StoreResult<Vec<Episode>>;
    fn search_episodes(
        &self,
        owner: &AgentIdentity,
        query: &str,
        limit: usize,
    ) -> StoreResult<Vec<Episode>>;
    /// MEM-FR-RDYM: this one episode.
    fn erase_episode(&self, owner: &AgentIdentity, episode: &Episode) -> StoreResult<()>;
    /// The episodes of one discussion, or all of them.
    fn erase_episodes(&self, owner: &AgentIdentity, discussion_id: Option<&str>)
        -> StoreResult<()>;

    fn event(&self, owner: &AgentIdentity, id: &str) -> StoreResult<Option<Event>>;
    fn events(&self, owner: &AgentIdentity, of: EventsOf<'_>) -> StoreResult<Vec<Event>>;

    /// MEM-FR-YAFS: the entries that the author took back, the newest first.
    fn taken_back(&self, owner: &AgentIdentity) -> StoreResult<Vec<TakenBack>>;

    /// DRM-FR-KAYU: up to where the agent went over the material `key`.
    fn read_mark(&self, owner: &AgentIdentity, key: &str) -> StoreResult<Option<String>>;
    /// Set each mark, a key with its value, or none of them.
    fn set_read_marks(&self, owner: &AgentIdentity, marks: &[(String, String)]) -> StoreResult<()>;
    /// DRM-FR-WKEQ.
    fn dream_plan(&self, owner: &AgentIdentity) -> StoreResult<DreamPlan>;
    fn set_dream_plan(&self, owner: &AgentIdentity, plan: &DreamPlan) -> StoreResult<()>;
    /// DRM-FR-CCSJ: keep the record of a dream, and only the newest `keep` of them.
    fn add_dream(&self, owner: &AgentIdentity, dream: &DreamRecord, keep: usize)
        -> StoreResult<()>;
    /// The newest first.
    fn dreams(&self, owner: &AgentIdentity) -> StoreResult<Vec<DreamRecord>>;
}

/// When and where the evidence of a basis stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Said {
    pub at: String,
    pub discussion_id: Option<String>,
    /// MEM-FR-VPLM: who said or decided it. `None` where the record names nobody.
    pub person: Option<Actor>,
    pub comment_id: Option<String>,
}

/// MEM-FR-SKXA: finds the evidence of a change, the newest where there is more, or `None`
/// where the basis does not hold. It answers for `author_words`, `decision`, and
/// `outcome`; the core checks the two others itself.
pub trait Evidence: Send + Sync {
    fn said(&self, basis: &Basis) -> Option<Said>;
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
