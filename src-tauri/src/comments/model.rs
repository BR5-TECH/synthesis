//! The wire shapes of the comments contract surface.

use super::*;

// ---------------------------------------------------------------------------
// Wire shapes (the Contract surface of CMS-comments-storage.md)
// ---------------------------------------------------------------------------

/// CMS-FR-09: who produced an event.
///
/// A tagged union rather than one shape with an `is_agent` flag, so nothing about
/// a human's record has to bend to fit an agent: a human is a GitHub account, an
/// agent is an integration. A third kind can be added without touching either.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Participant {
    #[serde(rename_all = "camelCase")]
    Human {
        login: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        display_name: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        email: Option<String>,
        /// CMS-FR-SEBV: the host and the number of the account.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        account_id: Option<String>,
    },
    #[serde(rename_all = "camelCase")]
    Agent {
        agent_id: String,
        handle: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        model: Option<String>,
        /// CMS-FR-65: the agent's title as the registry held it when this line
        /// was appended — a **snapshot**, taken once and never resolved again,
        /// which is what lets a conversation read as it was held after the
        /// agent has been retitled.
        ///
        /// `Option` rather than `String` because absence is a distinct state
        /// this module has to preserve rather than paper over: a line written
        /// before the field existed carries none, and folding it must not
        /// invent one. Every append path this build has stamps `Some(_)` — the
        /// empty string included, for an agent that carries no title — so only
        /// an older log produces `None`. Both render alike (CTA-FR-KYPK), so the
        /// distinction costs a reader nothing while keeping an old log honest.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
    },
}

impl Participant {
    /// CMS-FR-HTOA: the fixed human a project that stores no GitHub token writes
    /// as — an empty login, the display name `Me`, and no email.
    pub fn local_human() -> Self {
        Participant::Human {
            login: String::new(),
            display_name: Some(LOCAL_PARTICIPANT_NAME.to_string()),
            email: None,
            account_id: None,
        }
    }

    /// CMS-FR-MKEV: the fixed agent participant the application writes as
    /// where no agent is the author. No record is kept for it, and no agent of
    /// the registry has its id (AGR-FR-03).
    pub fn synthesis() -> Self {
        Participant::Agent {
            agent_id: SYNTHESIS_AGENT_ID.to_string(),
            handle: SYNTHESIS_HANDLE.to_string(),
            model: None,
            title: Some(String::new()),
        }
    }
}

impl From<GithubIdentity> for Participant {
    fn from(identity: GithubIdentity) -> Self {
        Participant::Human {
            login: identity.login,
            display_name: identity.display_name,
            email: identity.email,
            account_id: identity.account_id,
        }
    }
}

/// A passage position as a legacy log line stored it (`thread_opened`,
/// `thread_reanchored`).
///
/// Read-only: no line this build writes carries one. The fold turns it into a
/// [`FragmentTarget`] on read.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LegacyAnchor {
    pub start: usize,
    pub end: usize,
    pub quote: String,
}

/// CMS-FR-22: the part of an owner's source a discussion is about.
///
/// `start`/`end` are offsets in **Unicode scalar values**, not bytes, so a fragment
/// means the same range whatever encodes the surrounding text. This module stores
/// and serves them and never reads the source to check them: matching a fragment
/// against content belongs to the owner surface, which holds the buffer the user is
/// editing.
///
/// Only an `artifact` or a `draft` owner can have a fragment. `path` is the
/// project-relative path for an artifact and the task-relative path of the task
/// file for a task.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FragmentTarget {
    pub owner: DiscussionTarget,
    pub path: String,
    pub start: usize,
    pub end: usize,
    pub quote: String,
}

/// CMS-FR-16: a comment quoting an earlier one in the same thread.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommentQuote {
    pub comment_id: String,
    pub excerpt: String,
}

/// CMS-FR-BSQB: how many hunks, or plan rows, one update of a proposal
/// changed, added, and withdrew. Stored and folded as appended; this module validates nothing
/// about the counts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProposalUpdateCounts {
    #[serde(default)]
    pub changed: u32,
    #[serde(default)]
    pub added: u32,
    #[serde(default)]
    pub withdrawn: u32,
}

/// CMS-FR-42: an attachment as stored and as served back.
///
/// Five kinds rather than one shape with optional fields, because what an
/// attachment *is* differs at every match site and a tagged union makes that
/// unmissable. A `url` is an address this module records and never resolves
/// (CMS-FR-43); a `blob` is content it holds, named by the digest of its bytes so
/// the same picture attached twice is one file (CMS-FR-44); a `proposal` holds no
/// content at all (CMS-FR-60).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Attachment {
    #[serde(rename_all = "camelCase")]
    Url {
        url: String,
        media_type: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
    },
    #[serde(rename_all = "camelCase")]
    Blob { digest: String, media_type: String, filename: String, bytes: u64 },
    /// CMS-FR-60: a reference to a change an agent proposed to a task file
    /// (`DCP-task-change-proposals.md` DCP-FR-05).
    ///
    /// It carries the proposal's **identity** and nothing else — no bytes, no
    /// address, no media type — which is what makes it immutable on exactly the
    /// terms CMS-FR-50 sets for the other two even though the proposal it names
    /// gets accepted or rejected afterwards: the state lives in that module, and
    /// what is stored here never changes. This module validates nothing about it
    /// and never reads the proposal, so a reference whose task has since gone
    /// folds and serves exactly as one whose proposal still stands — the same
    /// relationship a `url` has to whatever its address stops serving.
    #[serde(rename_all = "camelCase")]
    Proposal {
        proposal_id: String,
        #[serde(rename = "draftId")]
        task_id: String,
        /// Task-relative path the proposal would replace.
        path: String,
        /// CMS-FR-BSQB: present on the comment an update of the proposal
        /// appended, and absent on the comment that recorded it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        update: Option<ProposalUpdateCounts>,
    },
    /// CMS-FR-66: a reference to a change an agent proposed to a **prompt
    /// artifact the project already holds** (`PCP-prompt-change-proposals.md`
    /// PCP-FR-05).
    ///
    /// Separate from [`Attachment::Proposal`] rather than one kind carrying a
    /// target, because the two name two stores with two lifetimes: a `proposal`
    /// dies with the task folder it points into, while this one
    /// names a file of the project that outlives every conversation about it.
    ///
    /// Like its sibling it carries the proposal's **identity** and nothing else
    /// — no bytes, no address, no media type — and this module validates
    /// nothing about it: it neither reads the proposal, nor checks that it
    /// exists, nor learns of its decision, so a reference whose artifact has
    /// since gone folds and serves exactly as one whose proposal still stands.
    #[serde(rename_all = "camelCase")]
    PromptProposal {
        proposal_id: String,
        artifact_id: String,
        /// Project-relative path the proposal would replace.
        path: String,
        /// CMS-FR-BSQB: present on the comment an update of the proposal
        /// appended, and absent on the comment that recorded it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        update: Option<ProposalUpdateCounts>,
    },
    /// CMS-FR-QLMV: a reference to edits an agent proposed to an OpenSpec
    /// change (`CEP-change-edit-proposals.md` CEP-FR-QDJH). Identity alone,
    /// appended through `append_as` alone; no [`AttachmentInput`] produces one.
    #[serde(rename_all = "camelCase")]
    ChangeProposal {
        proposal_id: String,
        stream_id: String,
        change: String,
        /// CMS-FR-BSQB: present on the comment an update appended.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        update: Option<ProposalUpdateCounts>,
    },
    /// CMS-FR-42 / CMS-FR-TQVB: one change of a task change proposal
    /// (`DCP-task-change-proposals.md` DCP-FR-FHWN) or of a prompt change
    /// proposal (`PCP-prompt-change-proposals.md`), which the comment is about.
    ///
    /// Exactly one of `task_id` and `artifact_id` is present. Both are optional
    /// in the stored shape, so every reference stored before artifact hunks
    /// existed still parses unchanged.
    ///
    /// Like the two proposal kinds it carries identity and no content, and this
    /// module validates nothing about what it names. Unlike them it reaches a
    /// comment through both append paths: it names a change that already exists
    /// and offers no control that rewrites the author's material, so it needs
    /// none of the forging rule of CMS-FR-60.
    #[serde(rename_all = "camelCase")]
    ProposalHunk {
        proposal_id: String,
        hunk_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[serde(rename = "draftId")]
        task_id: Option<String>,
        /// CMS-FR-TQVB: the artifact of a prompt change proposal.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        artifact_id: Option<String>,
        /// CMS-FR-YQAX: the change of a change edit proposal.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        change: Option<ChangeOwnerRef>,
        /// Task-relative path for a task, project-relative for an artifact,
        /// change-relative for a change.
        path: String,
        /// CMS-FR-HCKM: the step of a diagram hunk that the comment is about.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        step: Option<HunkStep>,
    },
    /// CMS-FR-YKGI / CMS-FR-LIBT: a reference to a new task an agent proposed
    /// during a decomposition (`DCP-task-change-proposals.md` DCP-FR-TGRN).
    /// Identity alone, appended through `append_as` alone.
    #[serde(rename_all = "camelCase")]
    #[serde(rename = "newDraftProposal")]
    NewTaskProposal {
        proposal_id: String,
        #[serde(rename = "draftId")]
        task_id: String,
        /// CMS-FR-YKGI: the action of the update that appended it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        update: Option<NewTaskUpdateAction>,
    },
    /// CMS-FR-KAXQ: the comment is about one new-task proposal.
    #[serde(rename_all = "camelCase")]
    #[serde(rename = "newDraftSubject")]
    NewTaskSubject {
        proposal_id: String,
        #[serde(rename = "draftId")]
        task_id: String,
    },
    /// CMS-FR-QYGP: a reference to a new OpenSpec change an agent proposed
    /// during a split. Identity alone, appended through `append_as` alone.
    #[serde(rename_all = "camelCase")]
    NewChangeProposal {
        proposal_id: String,
        stream_id: String,
        change: String,
        /// The action of the update that appended it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        update: Option<NewTaskUpdateAction>,
    },
    /// CMS-FR-MTUL: the comment is about one new-change proposal.
    #[serde(rename_all = "camelCase")]
    NewChangeSubject { proposal_id: String, stream_id: String, change: String },
    /// CMS-FR-OKDW: a reference to an export an agent asked the author for
    /// (`DXP-document-export.md` DXP-FR-XZVZ). Identity alone, appended
    /// through `append_as` alone; no [`AttachmentInput`] produces one.
    #[serde(rename_all = "camelCase")]
    ExportRequest {
        request_id: String,
        /// Project-relative path of the DOC artifact.
        path: String,
        /// `pdf` or `docx`: the format the agent gave.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        format: Option<String>,
    },
    /// CMS-FR-RWQQ: a reference to a panel an agent showed the author
    /// (`AUI-agent-ui-surfaces.md` AUI-FR-QRCX). Identity alone, appended
    /// through `append_as` alone; no [`AttachmentInput`] produces one.
    #[serde(rename_all = "camelCase")]
    AgentSurface { surface_id: String },
    /// CMS-FR-QVZP: a reference to a run an agent asked the author to start
    /// on an OpenSpec change (`CAR-change-action-requests.md` CAR-FR-KZOZ).
    /// Identity alone, appended through `append_as` alone; no
    /// [`AttachmentInput`] produces one.
    #[serde(rename_all = "camelCase")]
    ChangeActionRequest {
        request_id: String,
        stream_id: String,
        change: String,
        /// `apply` or `rework`.
        action: String,
    },
    /// CMS-FR-WRGQ: the Factory items that an agent proposes to start
    /// (`FTL-factory-tools.md` FTL-FR-OPKS). It holds no status and no
    /// decision; no [`AttachmentInput`] produces one.
    #[serde(rename_all = "camelCase")]
    RunStartProposal { item_ids: Vec<String> },
    /// CMS-FR-LHGM: the inbox items that the agent shows as decision cards
    /// (`FTL-factory-tools.md` FTL-FR-BXFR). It holds no status and no
    /// decision, and an input of the author that carries one is refused.
    #[serde(rename_all = "camelCase")]
    DecisionCards { items: Vec<DecisionCardItem> },
    /// CMS-FR-DRQX: a drift check that the agent started (`DRT-drift-tools.md`
    /// DRT-FR-FHKP). It holds no state, and an input of the author that carries one
    /// is refused.
    #[serde(rename_all = "camelCase")]
    DriftCheck {
        check_id: String,
        /// Cut to 200 characters.
        request: String,
    },
    /// CMS-FR-OIUO: a node reference of the Map. As the attachment of a human
    /// comment it is the **focus** of the turn the comment triggers
    /// (`MPR-map-plan-proposals.md` MPR-FR-PMLX). Stored as appended; this module
    /// checks nothing about the node it names.
    #[serde(rename_all = "camelCase")]
    MapNode { node: MapNodeRef },
    /// CMS-FR-OIUO: a reference to one plan proposal of a Map discussion
    /// (`MPR-map-plan-proposals.md`). Identity alone, appended through
    /// `append_as` alone; no [`AttachmentInput`] produces one.
    #[serde(rename_all = "camelCase")]
    MapPlanProposal {
        proposal_id: String,
        /// CMS-FR-BSQB: present on the comment an update of the proposal
        /// appended, and absent on the comment that recorded it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        update: Option<ProposalUpdateCounts>,
    },
    /// CMS-FR-TUHL: the comment is the Synthesis of an agent group
    /// (`AGC-agent-conversations.md` AGC-FR-CZCU). Holds no content, and appears
    /// through an agent turn's append alone.
    Synthesis,
    /// CMS-FR-KVDV: the advisors of a Meta reply (AGC-FR-VDOO). Appears through
    /// an agent turn's append alone.
    Advisors(AdvisorsList),
}

/// CMS-FR-LHGM: one inbox item of a `decision_cards` attachment, with its title
/// at the time of the comment.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DecisionCardItem {
    pub inbox_id: String,
    pub title: String,
}

/// CMS-FR-LHGM: the most items of one `decision_cards` attachment.
pub const MAX_DECISION_CARDS: usize = 3;

/// CMS-FR-HCKM: one step of a diagram hunk.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HunkStep {
    pub id: String,
    pub label: String,
}

/// CMS-FR-HCKM: the longest label of a step, in characters.
pub const MAX_STEP_LABEL_CHARS: usize = 120;

impl HunkStep {
    /// CMS-FR-HCKM: whether the step names something, and its label fits.
    pub fn is_valid(&self) -> bool {
        !self.id.trim().is_empty() && self.label.chars().count() <= MAX_STEP_LABEL_CHARS
    }
}

/// CMS-FR-YQAX: the change a `proposal_hunk` of a change edit proposal names.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeOwnerRef {
    pub stream_id: String,
    pub change: String,
}

/// CMS-FR-KVDV: the consultations of a Meta turn, one round for each call of
/// the advisors tool, in call order.
///
/// A line written before rounds existed holds a flat `advisors` list. It reads
/// as one round with no question, so the comment keeps its list.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", from = "AdvisorsListWire")]
pub struct AdvisorsList {
    pub rounds: Vec<AdvisorRound>,
}

/// CMS-FR-KVDV: what a stored `advisors` attachment can hold, the old flat
/// form included.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AdvisorsListWire {
    #[serde(default)]
    rounds: Vec<AdvisorRound>,
    #[serde(default)]
    advisors: Vec<AdvisorEntry>,
}

impl From<AdvisorsListWire> for AdvisorsList {
    fn from(wire: AdvisorsListWire) -> Self {
        let AdvisorsListWire { mut rounds, advisors } = wire;
        if rounds.is_empty() && !advisors.is_empty() {
            rounds.push(AdvisorRound { question: String::new(), advisors });
        }
        Self { rounds }
    }
}

impl AdvisorsList {
    /// Every advisor entry, over all rounds.
    pub fn entries(&self) -> impl Iterator<Item = &AdvisorEntry> {
        self.rounds.iter().flat_map(|round| round.advisors.iter())
    }
}

/// CMS-FR-KVDV: one call of the advisors tool: what Meta asked, and each
/// advisor of that call.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdvisorRound {
    /// Empty for a round read from the old flat form.
    #[serde(default)]
    pub question: String,
    pub advisors: Vec<AdvisorEntry>,
}

/// CMS-FR-KVDV: one advisor of a round, finished or skipped.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdvisorEntry {
    pub handle: String,
    /// The advisor's role: the title of its agent. `None` where it has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// `finished` or `skipped`.
    pub state: String,
    /// `timed_out`, `failed`, or `cancelled`, on a skipped entry alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub points: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub questions: Vec<String>,
}

/// CMS-FR-YKGI: what one update of a new-task proposal did.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NewTaskUpdateAction {
    Change,
    Withdraw,
}

/// CMS-FR-43: what a caller supplies on an append.
///
/// Distinct from [`Attachment`] on purpose, and in two ways. A caller may not
/// name a `digest`, or it could claim content it never supplied and produce a
/// comment pointing at another comment's file; an `inline` input carries bytes
/// and this module derives the digest itself. And there is deliberately **no
/// `proposal` and no `prompt_proposal` variant** (CMS-FR-60, CMS-FR-66): a proposal reference is what a surface
/// renders an accept-this-rewrite control from, so a frontend able to compose one
/// could offer the author a control that applies text no agent ever proposed. It
/// reaches a comment through `append_as` alone, called by
/// `crate::task_proposals`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum AttachmentInput {
    #[serde(rename_all = "camelCase")]
    Url {
        url: String,
        media_type: String,
        #[serde(default)]
        label: Option<String>,
    },
    #[serde(rename_all = "camelCase")]
    Inline {
        media_type: String,
        filename: String,
        /// Base64 of the file's bytes.
        data: String,
    },
    /// CMS-FR-43 / CMS-FR-TQVB: a reference to one change of a task change
    /// proposal or of a prompt change proposal, stored verbatim as an
    /// [`Attachment::ProposalHunk`]. Exactly one of `task_id` and
    /// `artifact_id` is present, or the append refuses it.
    #[serde(rename_all = "camelCase")]
    ProposalHunk {
        proposal_id: String,
        hunk_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[serde(rename = "draftId")]
        task_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        artifact_id: Option<String>,
        /// CMS-FR-YQAX: the change of a change edit proposal.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        change: Option<ChangeOwnerRef>,
        path: String,
        /// CMS-FR-HCKM: the step of a diagram hunk.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        step: Option<HunkStep>,
    },
    /// CMS-FR-LHGM: decision cards come from a tool of the agent alone. The
    /// input exists so that the append refuses it as `malformed_attachment`.
    DecisionCards {},
    /// CMS-FR-DRQX: as for decision cards.
    DriftCheck {},
    /// CMS-FR-KAXQ: stored verbatim as an [`Attachment::NewTaskSubject`].
    #[serde(rename_all = "camelCase")]
    #[serde(rename = "newDraftSubject")]
    NewTaskSubject {
        proposal_id: String,
        #[serde(rename = "draftId")]
        task_id: String,
    },
    /// CMS-FR-MTUL: stored verbatim as an [`Attachment::NewChangeSubject`].
    #[serde(rename_all = "camelCase")]
    NewChangeSubject { proposal_id: String, stream_id: String, change: String },
    /// CMS-FR-OIUO / MPR-FR-PMLX: the focus node of a Map comment, stored
    /// verbatim as an [`Attachment::MapNode`].
    #[serde(rename_all = "camelCase")]
    MapNode { node: MapNodeRef },
}

/// MPR-FR-CEKS: the lens of the Map that a node belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MapLens {
    Delivery,
    Specifications,
}

impl MapLens {
    /// The lens as the wire spells it.
    pub fn as_str(self) -> &'static str {
        match self {
            MapLens::Delivery => "delivery",
            MapLens::Specifications => "specifications",
        }
    }
}

/// MPR-FR-CEKS: what kind of node a node reference names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MapNodeKind {
    Item,
    Milestone,
    Index,
    Spec,
}

impl MapNodeKind {
    /// The kind as the wire spells it.
    pub fn as_str(self) -> &'static str {
        match self {
            MapNodeKind::Item => "item",
            MapNodeKind::Milestone => "milestone",
            MapNodeKind::Index => "index",
            MapNodeKind::Spec => "spec",
        }
    }
}

/// CMS-FR-SJTY / MPR-FR-CEKS: a reference to one node of the Map.
///
/// Two references name the same node when `lens`, `kind`, and `id` are equal.
/// `label` is the name shown to the author and takes no part in the match.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MapNodeRef {
    pub lens: MapLens,
    pub kind: MapNodeKind,
    pub id: String,
    pub label: String,
}

impl MapNodeRef {
    /// MPR-FR-MYLA: whether two references name the same node.
    pub fn names_same_node(&self, other: &MapNodeRef) -> bool {
        self.lens == other.lens && self.kind == other.kind && self.id == other.id
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Comment {
    pub id: String,
    pub author: Participant,
    /// Markdown source. Rendered as rich text by the rail (CMT-FR-09).
    pub body: String,
    #[serde(default)]
    pub quotes: Vec<CommentQuote>,
    /// CMS-FR-42: empty when the comment attaches nothing, which is the ordinary
    /// case. `default` so a line written before attachments existed still folds.
    #[serde(default)]
    pub attachments: Vec<Attachment>,
    /// CMS-FR-QAHZ: a question comment's option descriptions, in option order.
    /// Empty on every other comment and on a line written without the field.
    /// It is not part of the body, so a later agent turn never reads it
    /// (ADQ-FR-ZKXL).
    #[serde(default)]
    pub option_descriptions: Vec<String>,
    /// CMS-FR-UYVK: the transcript of a comment that posted as a translation.
    /// `None` on every other comment. It is not part of the body, so a turn
    /// never reads it (AGC-FR-JRXG).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spoken_original: Option<String>,
    /// CMS-FR-HRDN: the tool list of the turn that delivered an agent's answer.
    /// Empty on every other comment and on a line written without the field.
    /// It is not part of the body, so a later agent turn never reads it
    /// (AGC-FR-YBJC).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tool_calls: Vec<SavedToolCall>,
    /// CMS-FR-JDDO, FDS-FR-ZAOO: what the author selected on the Factory
    /// surface when the comment was posted. `None` on every other comment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selection: Option<FactorySelection>,
    /// CMS-FR-FIVN, TPL-FR-WSFI: the topic of an answer of the default agent.
    /// `None` on every other comment and on a line written without the field.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub topic_id: Option<String>,
    /// CMS-FR-HBDL.
    #[serde(default, skip_serializing_if = "AnswerFacts::is_empty")]
    pub facts: AnswerFacts,
    pub created_at: String,
}

/// CMS-FR-HBDL: the tokens of the calls of one turn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AnswerUsage {
    pub input: u64,
    pub cached_input: u64,
    pub output: u64,
}

/// CMS-FR-HBDL: what an answer rests on and what it took. It is no part of the body.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AnswerFacts {
    /// The ids of memory entries.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub used_memory: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub usage: Option<AnswerUsage>,
}

impl AnswerFacts {
    pub fn is_empty(&self) -> bool {
        self.used_memory.is_empty() && self.usage.is_none()
    }
}

/// CMS-FR-HRDN: how a saved tool call ended. A call is never saved as running.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SavedToolState {
    Done,
    Failed,
}

/// CMS-FR-HRDN: one tool call in the tool list of a delivered answer.
///
/// Holds no result, no result title, and no model text. `advisor` names the
/// advisor that made the call on a Meta turn, and is absent for a call that the
/// answering agent made itself (AGC-FR-PXLV).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedToolCall {
    pub tool: String,
    /// Plain text, at most [`SAVED_KEY_INPUT_LIMIT`] characters.
    pub key_input: Option<String>,
    pub state: SavedToolState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub advisor: Option<String>,
}

/// What `read_comment_attachment` serves back (CMS-FR-48).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentContent {
    pub media_type: String,
    pub filename: String,
    /// Base64 of the stored bytes.
    pub data: String,
}

impl FragmentTarget {
    /// A fragment of an artifact's source, with the path the artifact's own.
    pub fn in_artifact(artifact_id: &str, start: usize, end: usize, quote: &str) -> Self {
        Self {
            owner: DiscussionTarget::Artifact { artifact_id: artifact_id.to_string() },
            path: artifact_id.to_string(),
            start,
            end,
            quote: quote.to_string(),
        }
    }

    /// A fragment of one file of a task, with the task-relative path of that file.
    pub fn in_task(task_id: &str, path: &str, start: usize, end: usize, quote: &str) -> Self {
        Self {
            owner: DiscussionTarget::Task { task_id: task_id.to_string() },
            path: path.to_string(),
            start,
            end,
            quote: quote.to_string(),
        }
    }
}

/// A discussion as the fold produces it (CMS-FR-09).
///
/// One record for every conversation. `target` is the owner. `fragment_target` is
/// `null` for a discussion about the whole target and holds the fragment for one
/// about a part of an artifact or a task prompt. **Serialized as an explicit
/// `null`** when absent, so a caller reads "no fragment" and not "a fragment I have
/// not resolved".
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Discussion {
    pub id: String,
    pub target: DiscussionTarget,
    #[serde(default)]
    pub fragment_target: Option<FragmentTarget>,
    /// Oldest first.
    pub comments: Vec<Comment>,
    /// CMS-FR-18 / CMS-FR-WKZR: the one lifecycle flag. True while the
    /// discussion takes no further comment, whether a resolution or a legacy
    /// lock holds it.
    pub resolved: bool,
    pub created_at: String,
    pub updated_at: String,
    /// CMS-FR-SJTY: the node reference of a Map thread. Fixed by the opening
    /// event. Absent for the Map thread itself and for every other owner.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub map_node: Option<MapNodeRef>,
    /// CMS-FR-YEQF: on an answer about the Dashboard conversation alone, the
    /// count of the comments before the first of `comments`. The fold never
    /// sets it, so code that reads a log has every comment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub earlier_comments: Option<usize>,
    /// CMS-FR-WKZR: the two flags `resolved` is folded from. Internal to the
    /// backend and never serialized, so the wire shape has one flag only.
    #[serde(skip)]
    pub(crate) resolution: ResolutionMarks,
}

/// CMS-FR-WKZR: what the fold keeps about a discussion's resolution beside the
/// `resolved` flag it serves.
///
/// Two flags rather than one, because a legacy lock and a resolution were
/// independent in older logs: the reopen of CMS-FR-18 must know whether a lock
/// still stands, so it can append the `thread_unlocked` that clears it.
///
/// `resolving_events` counts every `thread_resolved` and `thread_locked` line
/// the fold applied. A log only grows, so a count that is higher than an earlier
/// reading shows that the discussion was resolved at some moment after that
/// reading, also when it was reopened since (AGC-FR-19).
///
/// Equality is always true: two discussions are equal when their wire shapes
/// are equal, and these marks are no part of the wire shape.
#[derive(Clone, Debug, Default)]
pub struct ResolutionMarks {
    /// Set by `thread_resolved`, cleared by `thread_reopened`.
    pub(crate) resolution: bool,
    /// Set by a legacy `thread_locked`, cleared by `thread_unlocked` and by
    /// `thread_reopened`.
    pub(crate) legacy_lock: bool,
    /// How many `thread_resolved` and `thread_locked` lines were applied.
    pub(crate) resolving_events: usize,
}

impl PartialEq for ResolutionMarks {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

impl Eq for ResolutionMarks {}

impl Discussion {
    /// The log this discussion is written in.
    pub fn log_ref(&self) -> ThreadRef<'_> {
        opening::log_ref_of(&self.target, self.fragment_target.as_ref())
    }

    /// Whether the discussion is about a part of its owner.
    pub fn is_fragment_targeted(&self) -> bool {
        self.fragment_target.is_some()
    }

    /// The artifact path of an artifact-owned discussion.
    pub fn artifact_id(&self) -> Option<&str> {
        match &self.target {
            DiscussionTarget::Artifact { artifact_id } => Some(artifact_id),
            _ => None,
        }
    }

    pub fn task_id(&self) -> Option<&str> {
        match &self.target {
            DiscussionTarget::Task { task_id } => Some(task_id),
            _ => None,
        }
    }

    pub fn note_id(&self) -> Option<&str> {
        match &self.target {
            DiscussionTarget::Note { note_id } => Some(note_id),
            _ => None,
        }
    }

    /// FDS-FR-ZIGT: whether this is a discussion of the surface `floor`. The one
    /// that is not resolved is the Dashboard conversation.
    pub fn is_floor(&self) -> bool {
        self.target.is_floor()
    }

    /// CMS-FR-RHXL: whether the discussion belongs to the Map owner.
    pub fn is_map(&self) -> bool {
        matches!(self.target, DiscussionTarget::Map)
    }

    /// The file the discussion is about: the fragment's path, else the artifact of
    /// an artifact-owned discussion, else `""`.
    pub fn file_rel(&self) -> &str {
        match &self.fragment_target {
            Some(fragment) => fragment.path.as_str(),
            None => self.artifact_id().unwrap_or(""),
        }
    }

    /// The path of the fragment, or `""` for a whole-target discussion.
    pub fn fragment_path(&self) -> &str {
        self.fragment_target.as_ref().map_or("", |f| f.path.as_str())
    }

    /// CMS-FR-WKZR: whether a legacy lock still stands on this discussion.
    pub fn legacy_lock_stands(&self) -> bool {
        self.resolution.legacy_lock
    }

    /// AGC-FR-19: how many resolving lines (`thread_resolved`, legacy
    /// `thread_locked`) the fold applied to this discussion.
    pub fn resolving_events(&self) -> usize {
        self.resolution.resolving_events
    }
}

// ---------------------------------------------------------------------------
// On-disk shape: one event per line
// ---------------------------------------------------------------------------

/// CMS-FR-05: the event vocabulary. `discussion_opened` begins a discussion and
/// `fragment_moved` moves its fragment. There is deliberately no event that edits
/// or removes a comment: a discussion that has outlived its usefulness is resolved
/// rather than erased (CMT-FR-14).
///
/// Read tolerantly, written in one shape. `thread_opened` and `thread_reanchored`
/// are lines older builds wrote. A log is append-only and never rewritten
/// (CMS-FR-01), so those lines stay in the file and the fold reads them as the
/// unified events (CMS-FR-04). This build writes neither of them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EventBody {
    /// Legacy. Read as a `discussion_opened` carrying a fragment.
    #[serde(rename_all = "camelCase")]
    ThreadOpened {
        artifact_path: String,
        anchor: LegacyAnchor,
    },
    /// CMS-FR-53 / CMS-FR-57: the opening event of a discussion, naming its owner
    /// and, where it has one, its fragment. Fixed here and never changed except
    /// for the fragment's position (`fragment_moved`).
    ///
    /// `task_id` is only ever read: lines from before a discussion could be about
    /// anything but a task name the task directly.
    #[serde(rename_all = "camelCase")]
    DiscussionOpened {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        target: Option<DiscussionTarget>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[serde(rename = "draftId")]
        task_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fragment_target: Option<FragmentTarget>,
        /// CMS-FR-SJTY: the node reference of a Map thread. Written only where
        /// present, and never changed.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        map_node: Option<MapNodeRef>,
    },
    #[serde(rename_all = "camelCase")]
    CommentAdded {
        comment_id: String,
        body: String,
        #[serde(default)]
        quotes: Vec<CommentQuote>,
        /// CMS-FR-42: references rather than content, so a log line stays a
        /// line however large the picture attached to it and folding a
        /// discussion never decodes a payload.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        attachments: Vec<Attachment>,
        /// CMS-FR-QAHZ: written only where non-empty, by the question comment of
        /// a submission. A line without it folds to an empty list.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        option_descriptions: Vec<String>,
        /// CMS-FR-UYVK: written only where not empty. A line without it folds
        /// to `None`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        spoken_original: Option<String>,
        /// CMS-FR-HRDN: written only where not empty, by the append of a
        /// delivered agent answer. A line without it folds to an empty list.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tool_calls: Vec<SavedToolCall>,
        /// CMS-FR-FIVN: written only where present, by the append of an answer
        /// of the default agent.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        topic_id: Option<String>,
        /// CMS-FR-HBDL: written only where it is not empty.
        #[serde(default, skip_serializing_if = "AnswerFacts::is_empty")]
        facts: AnswerFacts,
    },
    /// CMS-FR-JDDO: the selection of one comment of a `factory` discussion,
    /// appended in the same write as the comment.
    #[serde(rename_all = "camelCase")]
    SelectionRecorded {
        comment_id: String,
        selection: FactorySelection,
    },
    /// Legacy. Read as a resolution (CMS-FR-WKZR). This build never writes it.
    ThreadLocked,
    /// Legacy release of a lock (CMS-FR-WKZR). Written only by a reopen that
    /// clears a lock that still stands (CMS-FR-18).
    ThreadUnlocked,
    ThreadResolved,
    ThreadReopened,
    /// Legacy. Read as a `fragment_moved`.
    #[serde(rename_all = "camelCase")]
    ThreadReanchored {
        anchor: LegacyAnchor,
    },
    #[serde(rename_all = "camelCase")]
    FragmentMoved {
        fragment_target: FragmentTarget,
    },
}

/// One line of a log (CMS-FR-04).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    pub v: u32,
    pub event_id: String,
    pub thread_id: String,
    pub at: String,
    pub by: Participant,
    #[serde(flatten)]
    pub body: EventBody,
}

/// Who appends to a conversation, and when: the `by` and the `at` that each
/// [`Event`] of the append records.
#[derive(Clone, Copy, Debug)]
pub struct Stamp<'a> {
    pub by: &'a Participant,
    pub at: &'a str,
}
