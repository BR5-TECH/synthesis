//! The typed errors and the records of a prompt change proposal.

use super::*;
use crate::text_hunks::anchors;
use crate::text_hunks::hunks as text;

// ---------------------------------------------------------------------------
// Typed errors (PCP contract surface)
// ---------------------------------------------------------------------------

/// PCP-FR-26: no project is open, so nothing here can be resolved.
pub const ERR_NO_PROJECT_OPEN: &str = "no_project_open";
/// PCP-FR-07 / PCP-FR-19: the id names no file the worktree holds.
pub const ERR_ARTIFACT_NOT_FOUND: &str = "artifact_not_found";
/// PCP-FR-07 / PCP-FR-19: the file's resolved type is not exactly `prompt`.
pub const ERR_NOT_A_PROMPT_ARTIFACT: &str = "not_a_prompt_artifact";
/// PCP-FR-26: the id names no proposal.
pub const ERR_PROPOSAL_NOT_FOUND: &str = "proposal_not_found";
/// PCP-FR-18: decided once, and a second decision finds it settled.
pub const ERR_ALREADY_DECIDED: &str = "already_decided";
/// PCP-FR-EDTW: the hunk document has moved on since the caller read it.
pub const ERR_CANDIDATE_STALE: &str = "candidate_stale";
/// PCP-FR-ZQAH: the text a hunk names is no longer in the file.
pub const ERR_ANCHOR_LOST: &str = "anchor_lost";
/// PCP-FR-RVSN: a revision names text the file holds more than once.
pub const ERR_HUNK_AMBIGUOUS: &str = "hunk_ambiguous";
/// PCP-FR-RVSN: a revision's `lead` or `trail` is longer than its bound. The
/// side follows after a colon.
pub const ERR_HUNK_CONTEXT_TOO_LONG: &str = "hunk_context_too_long";
/// PCP-FR-ZQAH: `hunk_id` names no hunk of this proposal.
pub const ERR_HUNK_NOT_FOUND: &str = "hunk_not_found";
/// PCP-FR-ZQAH / PCP-FR-RJHN: that hunk is already decided.
pub const ERR_HUNK_ALREADY_DECIDED: &str = "hunk_already_decided";
/// PCP-FR-18: a decision, a hold, or an edit of a hunk its agent withdrew.
pub const ERR_HUNK_WITHDRAWN: &str = "hunk_withdrawn";
/// PCP-FR-KDTA: an edit of a diagram hunk, whose source is not the author's to
/// edit.
pub const ERR_HUNK_NOT_EDITABLE: &str = "hunk_not_editable";
/// PCP-FR-WSGE: a `change` or a `withdraw` that names a hunk of the other
/// subject, text or diagram.
pub const ERR_HUNK_SUBJECT_MISMATCH: &str = "hunk_subject_mismatch";
/// PPC-FR-NHUB: a text hunk that touches a diagram fence, or adds one.
pub const ERR_HUNK_INSIDE_DIAGRAM: &str = "hunk_inside_diagram";
/// PCP-FR-14: a failure at or before the commit point. The artifact was never
/// written and the proposal is still `pending`.
pub const ERR_WRITE_FAILED: &str = "write_failed";
/// PCP-FR-14: another acceptance of this proposal is in flight.
pub const ERR_ACCEPTANCE_IN_PROGRESS: &str = "acceptance_in_progress";
/// PCP-FR-14: the acceptance **landed** and its decision comment is still owed.
///
/// Not a failure of the acceptance and never rendered as one (PCR-FR-15): the
/// artifact holds the candidate and the record reads `accepted`. What is
/// outstanding is the line the conversation is owed.
pub const ERR_ACCEPTANCE_INCOMPLETE: &str = "acceptance_incomplete";

/// PCP-FR-GKKM: the file is not the one that the last acceptance wrote.
pub const ERR_FILE_CHANGED: &str = "file_changed";
/// PCP-FR-GKKM: no acceptance of the proposal is kept.
pub const ERR_NOTHING_TO_UNDO: &str = "nothing_to_undo";
/// PCP-FR-GKKM: the file holds another open proposal.
pub const ERR_PROPOSAL_PENDING: &str = "proposal_pending";

/// AGC-FR-05's spellings, which a dispatched turn's origin is named by.
pub const ORIGIN_ARTIFACT_DISCUSSION: &str = "artifact_discussion";
pub const ORIGIN_ARTIFACT_COMMENT: &str = "artifact_comment";

/// PCP-FR-07: the refusals `record_prompt_proposal` reports, which
/// `crate::tools::propose_prompt_changes` renders as its own.
///
/// A typed enum rather than the string errors the Tauri commands return, because
/// the tool has to tell them apart to pick a refusal message and a retryable
/// flag, and matching on prose would break the moment a sentence was edited.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecordRefusal {
    /// PCP-FR-04: the artifact already carries an undecided proposal.
    ProposalPending,
    /// PCP-FR-07: `path` names no file the project holds.
    ArtifactNotFound,
    /// PCP-FR-07: the file's resolved artifact type is not `prompt`.
    NotAPromptArtifact,
    /// PCP-FR-07: the proposed text is what the artifact already holds.
    NoChange,
    /// PCP-FR-CUTC: a `hunks` change with no hunks in it.
    NoHunks,
    /// PCP-FR-CUTC: a hunk's text is not in the file. Carries the one-based
    /// place of the hunk in the list the caller passed, and how many it passed.
    HunkAnchorLost { at: usize, of: usize },
    /// PCP-FR-CUTC: a hunk's text is in the file more than once.
    HunkAmbiguous { at: usize, of: usize },
    /// PCP-FR-CUTC: two hunks cover the same text, and the later of them.
    HunkOverlap { at: usize, of: usize },
    /// PPC-FR-NHUB: a text hunk that touches a diagram fence, or adds one.
    HunkInsideDiagram { at: usize, of: usize },
    /// PCP-FR-CUTC: a hunk's `lead` or `trail` is over its bound, and which of
    /// the two (PPC-FR-KWQB).
    HunkContextTooLong { at: usize, of: usize, side: crate::text_hunks::hunks::ContextSide },
    /// CMS-FR-17: the conversation takes no further comments.
    ThreadResolved,
    /// Anything else — a write that failed, a thread that is not there.
    NotRecorded,
}

impl RecordRefusal {
    /// The one-based place of the hunk that this refusal is about.
    pub fn place(&self) -> Option<usize> {
        match self {
            Self::HunkAnchorLost { at, .. }
            | Self::HunkAmbiguous { at, .. }
            | Self::HunkOverlap { at, .. }
            | Self::HunkInsideDiagram { at, .. }
            | Self::HunkContextTooLong { at, .. } => Some(*at),
            _ => None,
        }
    }

    /// The same refusal with another place, for a caller that counts its hunks
    /// in two lists (PPC-FR-WJHB).
    pub fn at_place(mut self, place: usize, count: usize) -> Self {
        if let Self::HunkAnchorLost { at, of }
        | Self::HunkAmbiguous { at, of }
        | Self::HunkOverlap { at, of }
        | Self::HunkInsideDiagram { at, of }
        | Self::HunkContextTooLong { at, of, .. } = &mut self
        {
            (*at, *of) = (place, count);
        }
        self
    }
}

// ---------------------------------------------------------------------------
// Record shapes (PCP contract surface)
// ---------------------------------------------------------------------------

/// PCP-FR-04: where a proposal stands. `pending` is the only state that occupies
/// the artifact's one slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[derive(Default)]
pub enum PromptProposalState {
    Pending,
    Accepted,
    #[default]
    Rejected,
}

impl PromptProposalState {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            PromptProposalState::Pending => "pending",
            PromptProposalState::Accepted => "accepted",
            PromptProposalState::Rejected => "rejected",
        }
    }
}

/// Read a record's state, taking anything this enum does not admit as
/// `rejected`.
///
/// The same reasoning `crate::task_proposals` applies: a record whose state
/// will not parse fails the whole record, and a proposal that silently read as
/// `pending` would occupy the artifact's one slot forever (PCP-FR-04) with no
/// way to clear it. `rejected` is the state that is safe to be wrong about — it
/// writes nothing, holds nothing, and the agent can simply propose again.
pub(super) fn state_or_rejected<'de, D>(de: D) -> Result<PromptProposalState, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let raw = String::deserialize(de)?;
    Ok(match raw.as_str() {
        "pending" => PromptProposalState::Pending,
        "accepted" => PromptProposalState::Accepted,
        _ => PromptProposalState::Rejected,
    })
}

/// The persisted record, serialised as TOML into `<proposal-id>.toml`.
///
/// `agent` stands last: `serde`'s TOML serialiser emits fields in declaration
/// order, and the tables (`counts`, `ledger`, `originChecksums`, `agent`) come
/// after every scalar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PromptChangeProposal {
    pub id: String,
    /// The stable, path-derived node key of the target (ASC-FR-13).
    pub artifact_id: String,
    /// Project-relative path of the prompt artifact.
    pub path: String,
    /// What the agent wrote, which is also the body of its comment.
    pub rationale: String,
    pub thread_id: String,
    /// The comment carrying the `prompt_proposal` attachment (CMS-FR-66).
    pub comment_id: String,
    /// PCP-FR-HKLD: derived from the ledger on every write (as DCP-FR-PWSF).
    #[serde(default, deserialize_with = "state_or_rejected")]
    pub state: PromptProposalState,
    /// PCP-FR-LGXQ: the checksum of a legacy candidate as its recording wrote
    /// it. A proposal recorded as hunks carries none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin_checksum: Option<String>,
    /// PCP-FR-EDTW: true while any hunk's text differs from the agent's own.
    #[serde(default)]
    pub candidate_edited: bool,
    /// PCP-FR-14: true between an acceptance landing and its decision comment
    /// being appended. The decision is settled either way; only the
    /// conversation is owed one.
    #[serde(default)]
    pub comment_owed: bool,
    /// PCP-FR-LGXQ: a proposal held as a whole candidate (`.content`) with no
    /// `.hunks` file beside it. It is read, never migrated.
    #[serde(default)]
    pub legacy: bool,
    /// PCP-FR-HKLD: the file as the agent read it, at record time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_sha256: Option<String>,
    /// PCP-FR-HKLD: how many hunks the proposal holds.
    #[serde(default)]
    pub hunk_count: u32,
    pub created_at: String,
    /// RFC 3339 UTC; absent while pending.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decided_at: Option<String>,
    /// PCP-FR-NTEQ: the hunks of the last acceptance, while it can be taken
    /// back. Set on a served copy alone ([`super::served`]) and never read from
    /// a record.
    #[serde(default, skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub undoable: Option<Vec<String>>,
    /// EDN-FR-HICV: where the last accepted hunk is, where that is not the active
    /// worktree. It is read when the proposal is served, and never stored.
    #[serde(default, skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub elsewhere: Option<LandedAt>,
    /// PCP-FR-HKLD: how many hunks stand in each state, derived from the
    /// ledger on every write.
    #[serde(default)]
    pub counts: HunkCounts,
    /// PCP-FR-HKLD: the per-hunk decision ledger, in proposal order. It lives
    /// in the record because a decision must be one atomic write.
    #[serde(default)]
    pub ledger: Vec<HunkLedgerRow>,
    /// PCP-FR-EDTW: the checksum of each hunk's `after` as the agent wrote it,
    /// by hunk id. An edit that restores the agent's own text clears the
    /// row's `edited` flag again.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub origin_checksums: std::collections::BTreeMap<String, String>,
    /// EDN-FR-GTGG: the choice of the author. A table, so it stands late.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub destination: Option<EditDestination>,
    /// PCP-FR-05: the agent participant that proposed it — the same shape a
    /// comment's author carries, so a surface renders the two alike.
    pub agent: Participant,
}

/// PCP contract surface: what a decision hands back.
///
/// The proposal as it now stands, whether this decision resolved it, plus the
/// identity of the comment the decision was recorded as and the origin kind of
/// the conversation it landed in — which together are exactly what the surface
/// needs to dispatch the decision's own turns (PCR-FR-14), and nothing more.
/// Who those reach is the surface's own rule, read from the conversation's
/// comments (per `../../specifications/ui/CMT-comments.md` CTA-FR-LCFU,
/// CTA-FR-SSUZ): this module names no recipient and knows of none.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PromptDecisionOutcome {
    pub proposal: PromptChangeProposal,
    /// PCP-FR-RSLV: true when this decision left no hunk undecided.
    pub resolved: bool,
    /// Absent when no comment was appended — a decision that did not resolve
    /// the proposal, or a comment that could not be appended.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comment_id: Option<String>,
    /// `artifact_discussion` or `artifact_comment`, as AGC-FR-05 spells them.
    pub origin_kind: &'static str,
    /// PCP-FR-XTSA: the hunk that stopped a batch acceptance, and its typed
    /// error. Absent where nothing stopped it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stopped: Option<BatchStop>,
}

/// PCP-FR-XTSA: the hunk at which a batch acceptance stopped, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchStop {
    pub hunk_id: String,
    pub error: String,
}

/// PCP-FR-LDHK: one hunk's placement in the file as it stands, for the surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum HunkPlacement {
    Resolved { start: usize, end: usize },
    Lost,
}

impl From<anchors::Resolution> for HunkPlacement {
    fn from(r: anchors::Resolution) -> Self {
        match r {
            anchors::Resolution::Resolved { start, end } => HunkPlacement::Resolved { start, end },
            anchors::Resolution::Lost => HunkPlacement::Lost,
        }
    }
}

/// PCP-FR-LDHK: the proposal's hunks in proposal order, each with its
/// placement against the file as it stands, and the baseline the next hunk
/// edit is checked against (PCP-FR-EDTW).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PromptProposalHunks {
    pub hunks: Vec<text::ProposalHunk>,
    pub resolutions: Vec<HunkPlacement>,
    pub checksum: String,
    /// PCP-FR-LGXQ: a legacy proposal's one hunk is not editable, so the
    /// surface has to be told which kind it holds.
    pub legacy: bool,
}

/// PCP-FR-EDTW: what a hunk edit reports — the checksum of the hunk document
/// it wrote, which becomes the caller's next baseline.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PromptCandidateSaved {
    pub checksum: String,
}

/// PCP-FR-14: the standing acceptance operation.
///
/// It carries everything a reconciliation needs to finish or undo the operation
/// **without its caller**, because the caller may be a process that no longer
/// exists. The decision comment's body, its identity, and both of its pre-minted
/// ids are here rather than being recomposed: a body recomposed after a crash
/// could differ from the one that was owed, and an id minted a second time would
/// fold as a second comment (CMS-FR-06).
///
/// There is deliberately no phase field. What to do is read from the artifact's
/// own bytes against the two checksums recorded here (PCP-FR-14), which is a
/// fact about the file rather than a claim a crashed process left behind.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Journal {
    pub(super) operation_id: String,
    pub(super) proposal_id: String,
    pub(super) artifact_id: String,
    /// The artifact's project-relative path at the moment the operation began.
    pub(super) path: String,
    /// The digest of the bytes `<proposal-id>.prior` holds.
    pub(super) prior_sha256: String,
    /// The digest of the candidate **as the write path will persist it**, which
    /// is what tells a reconciliation whether the commit point was passed.
    pub(super) candidate_sha256: String,
    pub(super) comment_id: String,
    pub(super) event_id: String,
    pub(super) thread_id: String,
    pub(super) comment_body: String,
    pub(super) created_at: String,
    /// PCP-FR-ZQAH: the hunk this acceptance settles. Absent in a journal an
    /// older build wrote, which accepted a legacy proposal's one hunk.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) hunk_id: Option<String>,
    /// PCP-FR-ZQAH: the hunk's ledger row before the acceptance, which a
    /// rollback restores. `pending` for an older journal.
    #[serde(default = "pending_state")]
    pub(super) prior_state: HunkState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) prior_decided_at: Option<String>,
    /// PCP-FR-RSLV: whether this acceptance resolves the proposal, and so owes
    /// the decision comment. An older journal always did.
    #[serde(default = "resolves_by_default")]
    pub(super) resolves: bool,
    /// The acting human the decision comment is stamped with.
    pub(super) comment_by: Participant,
    /// PCP-FR-ZIHB / PCP-FR-14: the further hunks a batch acceptance settles
    /// after `hunk_id`, each with its prior ledger row. Empty for an acceptance
    /// of one hunk.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) more: Vec<JournalHunk>,
    /// PCP-FR-SEAY: true for the undo of an acceptance, which leaves each hunk
    /// it names `pending` in place of `accepted`.
    #[serde(default)]
    pub(super) undo: bool,
    /// PCP-FR-SEAY: when the proposal was resolved before an undo, which a
    /// rollback restores.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) prior_resolved_at: Option<String>,
    /// EDN-FR-TMEN: where the file of the operation is. Absent in a journal that
    /// an older build wrote, whose file is in the active worktree.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) landed_at: Option<LandedAt>,
}

/// PCP-FR-14: one further hunk of a batch acceptance, with the ledger row it
/// held before, which a rollback restores.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct JournalHunk {
    pub(super) id: String,
    pub(super) prior_state: HunkState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) prior_decided_at: Option<String>,
}

fn pending_state() -> HunkState {
    HunkState::Pending
}

fn resolves_by_default() -> bool {
    true
}

impl Journal {
    /// The hunk this journal settles. An older journal names none and settled
    /// the one hunk of a legacy proposal (PCP-FR-LGXQ).
    pub(super) fn hunk(&self) -> &str {
        self.hunk_id.as_deref().unwrap_or(LEGACY_HUNK_ID)
    }

    /// PCP-FR-14: whether a row of a hunk that this journal names still has to
    /// move for the operation to be settled.
    pub(super) fn moves(&self, state: HunkState) -> bool {
        // PCP-FR-SEAY: after the undo, the agent can have changed or withdrawn
        // a hunk, so only one that still reads `accepted` moves.
        (state == HunkState::Accepted) == self.undo
    }

    /// PCP-FR-14: the state in which the operation leaves its hunks.
    pub(super) fn settled_state(&self) -> HunkState {
        if self.undo {
            HunkState::Pending
        } else {
            HunkState::Accepted
        }
    }

    /// PCP-FR-14: every hunk this journal settles, in order, each with the
    /// ledger row it held before.
    pub(super) fn hunks(&self) -> Vec<JournalHunk> {
        let first = JournalHunk {
            id: self.hunk().to_string(),
            prior_state: self.prior_state,
            prior_decided_at: self.prior_decided_at.clone(),
        };
        std::iter::once(first).chain(self.more.iter().cloned()).collect()
    }
}
