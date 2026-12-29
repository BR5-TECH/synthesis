//! The records of the memory (MEM-FR-FKIM to MEM-FR-PJXG). They name no
//! database, no path, and no model.

use serde::{Deserialize, Serialize};

/// MEM-FR-OYKK: the owner of a memory.
pub use crate::agents::AgentIdentity;

/// MEM-FR-VPLM.
pub use crate::actors::Actor;

pub use super::provenance::*;

/// MEM-FR-ONYW, MEM-FR-ZZDG: the limits of an entry and of a scope.
pub const MAX_TITLE_CHARS: usize = 120;
pub const MAX_BODY_CHARS: usize = 1000;
pub const MAX_SOURCES: usize = 5;
pub const MAX_ACTIVE: usize = 500;
pub const MAX_TAGS: usize = 5;
pub const MAX_TAG_CHARS: usize = 40;
/// MEM-FR-ZHQI.
pub const MAX_ADDRESS_CHARS: usize = 2000;

/// MEM-FR-ZSZR.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    Author,
    Project,
}

impl Scope {
    pub fn as_str(self) -> &'static str {
        match self {
            Scope::Author => "author",
            Scope::Project => "project",
        }
    }
}

/// MEM-FR-MWCW.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Preference,
    Decision,
    Fact,
    /// MEM-FR-BEZT: a rule that the agent gives itself for its own work.
    Practice,
    /// MEM-FR-TNXU: what happened in the work. It is never an instruction.
    Observation,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Preference => "preference",
            Kind::Decision => "decision",
            Kind::Fact => "fact",
            Kind::Practice => "practice",
            Kind::Observation => "observation",
        }
    }
}

/// MEM-FR-PJXG.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Active,
    Superseded,
    Retired,
}

/// MEM-FR-NSWJ.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    File,
    HldFeature,
    PlanItem,
    Discussion,
    /// MEM-FR-ZHQI: a web page.
    Url,
}

impl SourceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            SourceKind::File => "file",
            SourceKind::HldFeature => "hld_feature",
            SourceKind::PlanItem => "plan_item",
            SourceKind::Discussion => "discussion",
            SourceKind::Url => "url",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Source {
    pub kind: SourceKind,
    #[serde(rename = "ref")]
    pub reference: String,
}

/// A source with the fingerprint that it had when the entry was written or
/// last confirmed. `None` where the source could not be read then.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeptSource {
    #[serde(flatten)]
    pub source: Source,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fingerprint: Option<String>,
}

/// MEM-FR-FKIM.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryEntry {
    pub id: String,
    pub scope: Scope,
    pub kind: Kind,
    pub title: String,
    pub body: String,
    pub status: Status,
    pub superseded_by: Option<String>,
    pub sources: Vec<KeptSource>,
    pub discussion_id: Option<String>,
    pub expires_at: Option<String>,
    pub pinned: bool,
    pub created_at: String,
    pub updated_at: String,
    pub confirmed_at: String,
    pub used_at: String,
    #[serde(flatten)]
    pub more: More,
}

impl MemoryEntry {
    pub fn is_active(&self) -> bool {
        self.status == Status::Active
    }
}

/// What a writer gives for a new entry, or for a change of one.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Draft {
    pub kind: Kind,
    pub title: String,
    pub body: String,
    #[serde(default)]
    pub sources: Vec<Source>,
    #[serde(default)]
    pub expires_at: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    /// MEM-FR-WZXS.
    #[serde(default)]
    pub check_at: Option<String>,
}

/// MEM-FR-JVIH: a source of a recalled entry that is not as it was.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct NeedsCheck {
    #[serde(flatten)]
    pub source: Source,
    pub state: SourceState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceState {
    Changed,
    Gone,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Recalled {
    pub entry: MemoryEntry,
    /// MEM-FR-LLOI, with the check that gives it.
    pub trust: Trust,
    pub checked: Option<Check>,
    pub needs_check: Vec<NeedsCheck>,
    /// MEM-FR-WZXS: the check date of the entry came.
    pub check_due: bool,
}

/// MEM-FR-HDVS.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Episode {
    pub discussion_id: String,
    #[serde(default)]
    pub topic_id: Option<String>,
    pub subject: String,
    pub agent: String,
    pub at: String,
    pub request: String,
    pub answer: String,
}

/// MEM-FR-HKGQ: what one change did to one entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangeKind {
    Added,
    Revised,
    Superseded,
    Retired,
    Confirmed,
    Erased,
}

/// MEM-FR-HKGQ: who made a change. `Expired` is the end date of the entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cause {
    Agent,
    /// An event of an earlier build (MEM-FR-AVKD).
    Review,
    Dream,
    /// MEM-FR-POCI.
    Application,
    Author,
    /// MEM-FR-ZVCV.
    Import,
    Expired,
}

/// DRM-FR-RHLV: what a change of a dream rests on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BasisKind {
    AuthorWords,
    Decision,
    Outcome,
    Source,
    Entries,
}

/// DRM contract surface `Basis`. `reference` is the id of the discussion, of the
/// decision, or of the action, or the `ref` of the source.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Basis {
    pub kind: BasisKind,
    #[serde(rename = "ref", default)]
    pub reference: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub words: String,
}

/// DRM-FR-EFKR, MEM-FR-YAFS: an entry that the author took back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TakenBack {
    pub at: String,
    pub title: String,
    pub body: String,
}

/// DRM-FR-CCSJ.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DreamOutcome {
    Done,
    Stopped,
    Failed,
}

impl DreamOutcome {
    pub fn as_str(self) -> &'static str {
        match self {
            DreamOutcome::Done => "done",
            DreamOutcome::Stopped => "stopped",
            DreamOutcome::Failed => "failed",
        }
    }
}

/// DRM-FR-CCSJ: the record of one dream.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DreamRecord {
    pub id: String,
    pub started_at: String,
    pub ended_at: String,
    pub outcome: DreamOutcome,
    pub calls: usize,
    /// DRM-FR-BNAN: the ones that no provider cache served.
    pub input_tokens: u64,
}

/// DRM contract surface `Dream`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Dream {
    #[serde(flatten)]
    pub record: DreamRecord,
    pub changes: Vec<MemoryEvent>,
}

/// DRM-FR-WKEQ, DRM-FR-UEQG: what the last dream left for the next one.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DreamPlan {
    pub next_at: Option<String>,
    pub agenda: String,
    /// How many dreams in a row failed.
    pub failures: u32,
}

/// MEM-FR-HKGQ: the record of one change, with the state before it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Event {
    pub id: String,
    pub at: String,
    pub change: ChangeKind,
    pub entry_id: String,
    pub title: String,
    pub cause: Cause,
    pub turn_id: Option<String>,
    pub discussion_id: Option<String>,
    pub before: Option<MemoryEntry>,
    /// MEM-FR-HKGQ: who made the change. An event of an earlier build has nobody.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actor: Option<Actor>,
    /// MEM-FR-RNVR.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub import_id: Option<String>,
    /// The event that this one reverses, for an undo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undoes: Option<String>,
    /// MEM-FR-AVKD: the dream that made the change, why, and on what basis.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dream_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub basis: Option<Basis>,
    /// MMU-FR-EFSO: the kind of the entry then. An event of an earlier build has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<Kind>,
}

/// MEM contract surface `MemoryEvent`: an event without the state before it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryEvent {
    pub id: String,
    pub owner: AgentIdentity,
    pub scope: Scope,
    pub at: String,
    pub change: ChangeKind,
    pub entry_id: String,
    pub title: String,
    pub actor: Option<Actor>,
    pub cause: Cause,
    pub turn_id: Option<String>,
    pub dream_id: Option<String>,
    pub import_id: Option<String>,
    pub reason: Option<String>,
    pub kind: Option<Kind>,
    /// DRM-FR-QRWE: the entry took the place of two or more that said one thing.
    pub merged: bool,
    pub undoable: bool,
    /// MMU-FR-PTPH: the author took this change back.
    pub undone: bool,
}

/// The refusals of MEM. Each has the stable code of the contract surface.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MemoryError {
    Invalid(&'static str),
    Secret,
    NotFound,
    Full,
    NotAllowed,
    /// DRM-FR-RHLV, DRM-FR-RNKW, DRM-FR-QRWE: the basis of a change does not hold, and
    /// what it needs.
    NoEvidence(&'static str),
    /// DRM-FR-EFKR: the entry has a pin, or the author took this change back.
    Kept,
    Off,
    Unavailable(String),
    /// The owner that a command names is no agent with a memory.
    UnknownOwner,
    UndoNotPossible,
    /// MEM-FR-UNID: nobody can tell who confirms, and a check needs a name.
    UnknownPerson,
}

impl MemoryError {
    pub fn code(&self) -> &'static str {
        match self {
            MemoryError::Invalid(_) => "memory_invalid",
            MemoryError::Secret => "memory_secret",
            MemoryError::NotFound => "memory_not_found",
            MemoryError::Full => "memory_full",
            MemoryError::NotAllowed => "memory_not_allowed",
            MemoryError::NoEvidence(_) => "memory_no_evidence",
            MemoryError::Kept => "memory_kept",
            MemoryError::Off => "memory_off",
            MemoryError::Unavailable(_) => "memory_unavailable",
            MemoryError::UnknownOwner => "memory_unknown_owner",
            MemoryError::UndoNotPossible => "undo_not_possible",
            MemoryError::UnknownPerson => "memory_unknown_person",
        }
    }
}

impl MemoryError {
    /// Why the store did not answer, for the log. It holds no text of an entry.
    pub fn reason(&self) -> &str {
        match self {
            MemoryError::Unavailable(reason) => reason,
            _ => "",
        }
    }
}

impl std::fmt::Display for MemoryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.code())
    }
}
