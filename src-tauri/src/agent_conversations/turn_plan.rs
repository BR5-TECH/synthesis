//! What a running turn holds.

use super::*;

/// Everything a running turn needs, gathered before the thread starts so the
/// thread borrows nothing.
pub(super) struct TurnPlan {
    pub(super) turn_id: String,
    /// The project the turn belongs to, so a steering message the turn could
    /// not read goes to a new turn of the same project (AGC-FR-CEKN).
    pub(super) project_key: String,
    pub(super) roots: OwnedRoots,
    pub(super) origin: ConversationOrigin,
    /// AGC-FR-16: the agent participant this turn contributes as, for whichever
    /// of its two contributions it makes — an answer, or a question.
    pub(super) author: Participant,
    /// CVL-FR-15, CVL-FR-IULT: the turn grant that the tool calls go through,
    /// which also says whether a call ended the turn. The name of a call says
    /// what the model asked for, and only its result says whether a question or
    /// a proposal went out: a refused one ends nothing.
    pub(super) tool_server: TurnToolServer,
    /// PPT-FR-ZMBA, CVL-FR-KYBE: the plan card of this turn, shared with
    /// `propose_plan_changes`. The loop reads it when the turn ends.
    pub(super) plan_card: Arc<crate::tools::propose_plan_changes::PlanTurnCard>,
    /// CVL-FR-ONOG, VIM-FR-BOWR: the images that `view_image` gives to this turn.
    pub(super) images: Arc<crate::tools::view_image::TurnImages>,
    /// CVL-FR-YNJS: the logical bound of this turn (CVL-FR-13).
    pub(super) max_model_calls: usize,
    pub(super) agent: Agent,
    /// AGC-FR-14: the AI API provider the open project resolved to when the turn
    /// was dispatched. An agent stores none, so this is what the turn's endpoint
    /// is resolved against, and a later change of the active provider reaches
    /// the next turn rather than this one.
    pub(super) provider: String,
    pub(super) request: AgentRequest,
    /// CVL-FR-08: the same six the request carries definitions of, in the form
    /// the loop dispatches by name.
    pub(super) tools: Vec<rig::tool::DynamicTool>,
    /// CVL-FR-13 / CVL-FR-28: how many **logical** `complete` invocations the
    /// loop has made — the rounds of the loop, one per reply the model is asked
    /// for. Kept here rather than returned because both the success and the
    /// failure paths out of the loop need to be counted.
    pub(super) model_calls: AtomicUsize,
    /// CVL-FR-13 / CVL-FR-28: how many **physical** attempts actually reached a
    /// provider, retries included.
    ///
    /// Reported beside `model_calls` rather than instead of it, because a turn
    /// that made four calls and one that made four calls across nine attempts
    /// are the same turn to the loop and very different ones to the endpoint.
    pub(super) physical_calls: AtomicUsize,
    /// CVL-FR-PFNV: set when the last failed invocation ended on a context
    /// overflow, so the loop can recover (CVL-FR-QJLU). The loop clears it.
    pub(super) overflowed: AtomicBool,
    /// AGC-FR-MPWR: the provider's message of the last invocation that ended
    /// on `refused_request`. The terminal state writes it to the turn.
    pub(super) refused_message: std::sync::Mutex<Option<String>>,
    /// CVL-FR-UONV: the status of the last invocation that ended on an image
    /// refusal, else 0. The loop clears it.
    pub(super) image_refusal: std::sync::atomic::AtomicU16,
    /// CVL-FR-28: the turn's input tokens, split by whether the provider served
    /// them from its cache (CVL-FR-23), accumulated over every call that
    /// reported the split.
    ///
    /// `tokens_reported` is what tells a turn whose provider said nothing from
    /// one that genuinely read nothing: without it, a provider that reports no
    /// usage at all would be recorded as a confident pair of zeroes, which reads
    /// as "cached nothing" when what happened is "would not say".
    pub(super) cached_input_tokens: AtomicU64,
    pub(super) uncached_input_tokens: AtomicU64,
    pub(super) tokens_reported: AtomicBool,
    /// LWK-FR-GVQV.
    pub(super) work: Arc<crate::conversation::work::Tally>,
    pub(super) cancelled: Arc<AtomicBool>,
    /// AGC-FR-24: the label of the turn's progress operation, supplied here and
    /// displayed as it is.
    pub(super) progress_label: String,
    /// AGC-FR-19: how many resolving lines the conversation held when the turn
    /// was dispatched, or `None` where it could not be read then.
    ///
    /// A count rather than a time, because a log only grows and the fold counts
    /// every resolving line it applies: a higher count later shows that the
    /// conversation was resolved after dispatch, also when the author reopened
    /// it since. A comparison of second-granularity times cannot tell a
    /// resolution just before dispatch from one just after it.
    pub(super) resolution_baseline: Option<usize>,
    /// AGC-FR-GMSF: the window and the percent resolved at dispatch.
    pub(super) document_budget: DocumentBudget,
    /// AGC-FR-OYVH: the size of the document the input was built from, or
    /// `None` on a note target and where it could not be read.
    pub(super) document: Option<DocumentSize>,
    /// AGC-FR-UVKF: the model downgrade pairs this turn has emitted.
    pub(super) reported_downgrades: ReportedDowngrades,
    /// AGC-FR-AIQM: the group the turn belongs to, if any.
    pub(super) group: Option<GroupBinding>,
    /// AGC-FR-VDOO, AGC-FR-CZCU: the attachments the turn's comment carries.
    pub(super) attachments: Vec<comments::Attachment>,
    /// AGC-FR-EFCL: the plan reference fingerprints that a Map turn's input was
    /// assembled with. A turn of another kind has none.
    pub(super) plan_fingerprints: Option<plan_references::AssembledFingerprints>,
    /// ERP-FR-CMMA, ERP-FR-CRJL: the trigger comment; `None` for a speech turn.
    pub(super) trigger_comment_id: Option<String>,
    /// DLG-FR-BWUU: the delegated task that a sub-agent turn serves.
    pub(super) sub_agent: Option<sub_agent::SubAgentBinding>,
    /// LVT-FR-QDEJ.
    pub(super) live: live_text::LiveRun,
    /// RAC-FR-RJDN: the AG-UI run of a remote agent, which stands in place of
    /// the model call.
    pub(super) remote: Option<Arc<remote_run::RemoteRun>>,
}
