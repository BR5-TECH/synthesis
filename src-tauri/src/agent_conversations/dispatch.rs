//! The dispatch: what a turn is planned from, and the thread it runs on.
//!
//! [`dispatch_impl`] validates the request, registers the turn, and returns —
//! the call itself happens on a thread of its own, in `turn_body`.

use super::*;
use crate::project_scope::ProjectStores;

/// Tools that a test adds to each turn it dispatches, as managed state.
#[cfg(test)]
pub(super) struct TestTools(pub(super) Vec<rig::tool::DynamicTool>);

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
}

/// AGC-FR-02: register the turn and return it `running` without waiting for the
/// model, so no surface is blocked by a conversation.
///
/// The refusals returned *before* registering are exactly the ones knowable
/// without a call — an unresolvable nickname, an unavailable agent, a resolved
/// conversation. Every other outcome arrives as a state change on the registered
/// turn (AGC-FR-21).
///
/// Collaborators are read off the app handle rather than passed in, because the
/// spawned thread outlives this call and a `State<'_, T>` borrow does not. The
/// handle is the one thing that can cross that boundary.
pub fn dispatch_impl<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    roots: Roots<'_>,
    project_key: &str,
    nickname: &str,
    origin: ConversationOrigin,
    trigger_comment_id: &str,
) -> Result<AgentTurn, String> {
    dispatch_with(app, roots, project_key, nickname, origin, Trigger::Comment(trigger_comment_id))
}

/// What a dispatch answers: a comment that addressed the agent, or the first
/// chunk of a speech (AGC-FR-SJQP).
#[derive(Clone, Copy)]
pub(super) enum Trigger<'a> {
    Comment(&'a str),
    Speech { speech_id: &'a str, text: &'a str, speaker: &'a Participant },
}

impl Trigger<'_> {
    /// AGC-FR-ANBX: a turn that a speech registered has no trigger comment.
    fn comment_id(&self) -> Option<&str> {
        match self {
            Trigger::Comment(id) => Some(id),
            Trigger::Speech { .. } => None,
        }
    }

    fn speech_id(&self) -> Option<&str> {
        match self {
            Trigger::Comment(_) => None,
            Trigger::Speech { speech_id, .. } => Some(speech_id),
        }
    }

    /// AGC-FR-ISKZ, AGC-FR-SJQP: the steering message a running turn takes.
    fn steering_item(&self) -> SteeringItem {
        match self {
            Trigger::Comment(id) => SteeringItem::Comment(id.to_string()),
            Trigger::Speech { text, .. } => SteeringItem::Chunk(text.to_string()),
        }
    }
}

/// [`dispatch_impl`] for either kind of trigger.
pub(super) fn dispatch_with<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    roots: Roots<'_>,
    project_key: &str,
    nickname: &str,
    origin: ConversationOrigin,
    trigger: Trigger<'_>,
) -> Result<AgentTurn, String> {
    dispatch_grouped(app, roots, project_key, nickname, origin, trigger, None)
}

/// [`dispatch_with`] for a turn that may belong to an agent group (AGC-FR-KOHJ).
/// With no `setup` it is the dispatch of AGC-FR-02, unchanged.
pub(super) fn dispatch_grouped<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    roots: Roots<'_>,
    project_key: &str,
    nickname: &str,
    origin: ConversationOrigin,
    trigger: Trigger<'_>,
    setup: Option<GroupSetup>,
) -> Result<AgentTurn, String> {
    use tauri::Manager;
    // AGC-FR-GNMP, AGC-FR-CZCU: an advisor turn and a synthesis turn are turns of
    // their own. They take no steering message and retire no wait, so a running
    // turn of the same agent in the conversation is never given a message that
    // was meant for the group.
    let joins_conversation =
        setup.as_ref().is_none_or(|s| matches!(s.role, GroupRole::Participant | GroupRole::Meta));
    let store = app.state::<GlobalSettingsStore>();
    let turns = app.project_store::<TurnRegistry>();

    // AGC-FR-05: the owner and the fragment are read from the discussion the id
    // names, so the origin every later step works from is the stored one.
    let origin = normalise_origin(roots, origin);

    // AGC-FR-04: a turn names exactly one agent.
    let agent = agents::resolve_project_agent(&store, project_key, roots.synthesis, nickname)
        .map_err(|e| {
            let failure = match e.as_str() {
                agents::ERR_AGENT_UNAVAILABLE => FAIL_AGENT_UNAVAILABLE,
                _ => FAIL_AGENT_NOT_FOUND,
            };
            // A refusal before registration produces no turn, so it emits no state
            // change either (AGC-FR-02) — this record is the only account of an
            // author whose `@mention` went nowhere.
            log_refusal(app, turns.buffer(), nickname, &origin, failure);
            failure.to_string()
        })?;

    // AGC-FR-14: the provider is the one the open project resolves to, read from
    // the registry alone. Availability has just found one that serves the
    // agent's model, so a refusal here means the registry changed between the
    // two reads; it is refused like any other unavailable agent.
    let provider = ai_api::resolve_agent_provider(&store, project_key).map_err(|_| {
        log_refusal(app, turns.buffer(), nickname, &origin, FAIL_AGENT_UNAVAILABLE);
        FAIL_AGENT_UNAVAILABLE.to_string()
    })?;

    // AGC-FR-30: a turn for a conversation whose **note has been deleted** is
    // refused *before it is registered*, so no turn record is created for a
    // deleted note by any route or any race. Knowable without a model call, like
    // the resolution below, and refused here rather than left to fail as
    // `context_unavailable` on a turn that was published first — a registration
    // for a conversation that no longer exists is a turn a roster would show and
    // a surface would render a pending contribution for.
    if origin.note_id().is_some() {
        let resolves = resolve_origin(roots, &origin).is_some();
        if !resolves {
            log_refusal(app, turns.buffer(), nickname, &origin, FAIL_CONTEXT_UNAVAILABLE);
            return Err(FAIL_CONTEXT_UNAVAILABLE.to_string());
        }
    }

    // AGC-FR-19: a resolution is what stops a conversation taking further
    // contributions, and an agent is subject to it exactly as an author is. The
    // resolution in place *at dispatch* is knowable without a call, so it
    // refuses here rather than failing a registered turn. The same read gives
    // the baseline a later resolution is measured against.
    let at_dispatch = resolve_origin(roots, &origin);
    if at_dispatch.as_ref().is_some_and(|d| d.resolved) {
        log_refusal(app, turns.buffer(), nickname, &origin, FAIL_DISCUSSION_RESOLVED);
        return Err(FAIL_DISCUSSION_RESOLVED.to_string());
    }
    let resolution_baseline = at_dispatch.as_ref().map(|d| d.resolving_events());

    // DRM-FR-HJKT: a comment of the author, and a speech, stop the dream.
    let by_author = match trigger {
        Trigger::Speech { .. } => true,
        Trigger::Comment(id) => at_dispatch.as_ref().is_some_and(|d| {
            let mut own = d.comments.iter().filter(|c| c.id == id);
            own.any(|c| matches!(c.author, Participant::Human { .. }))
        }),
    };
    if by_author {
        turns.dreams.stop();
    }

    // PMV-FR-VPTL.
    if crate::project_move::moves_now(app) {
        log_refusal(app, turns.buffer(), nickname, &origin, crate::project_move::ERR_RUNNING);
        return Err(crate::project_move::ERR_RUNNING.to_string());
    }

    // AGC-FR-29: a reply is answered by a fresh turn and never by resuming the
    // one that asked. If this agent was awaiting a reply in this conversation,
    // that is what this dispatch is — so the wait is over: the awaiting turn
    // retires to `delivered`, having delivered its question, and stops being
    // outstanding. Nothing of it carries over into the turn below, which
    // assembles its input from the conversation as it now stands (AGC-FR-13) and
    // so reads the question and the answer as its last two comments.
    let retired = if joins_conversation { turns.retire_awaiting(&agent.id, &origin) } else { 0 };
    if retired > 0 {
        logging::log_info(
            app,
            turns.buffer(),
            &[Domain::Ai],
            "the author answered a question an agent was waiting on",
            log_fields! {
                "agent" => &agent.nickname,
                "agentId" => &agent.id,
                "originKind" => origin.kind().as_str(),
                "discussionId" => origin.discussion_id(),
                "retired" => retired,
            },
        );
    }

    // AGC-FR-ISKZ: a running turn of this agent in this conversation takes the
    // comment as a steering message, and no new turn is registered for it.
    // AGC-FR-SJQP: the first chunk of a speech goes to it on the same terms,
    // and binds it to the speech.
    if let Some(steered) = joins_conversation
        .then(|| {
            turns.offer_steering(
                app,
                &agent.id,
                &origin,
                trigger.steering_item(),
                trigger.speech_id(),
            )
        })
        .flatten()
    {
        logging::log_info(
            app,
            turns.buffer(),
            &[Domain::Ai],
            "agent turn took a steering message",
            log_fields! {
                "turnId" => &steered.id,
                "agent" => &agent.nickname,
                "agentId" => &agent.id,
                "commentId" => trigger.comment_id().unwrap_or_default(),
                "speech" => trigger.speech_id().is_some(),
                "originKind" => origin.kind().as_str(),
                "discussionId" => origin.discussion_id(),
            },
        );
        return Ok(steered);
    }

    // AGC-FR-LDTX: the language of what the discussion is about. AGC-FR-MECW:
    // it is read before the registration, so every payload of the turn carries
    // the language of its spoken part.
    let language = document_language::document_language(
        roots,
        &origin.target,
        origin.fragment_target.as_ref(),
    );
    let spoken_language = spoken_part_language(&store, language.name);
    let (turn, cancelled) = turns.register(
        &agent,
        origin.clone(),
        trigger.comment_id(),
        project_key,
        trigger.speech_id(),
        Some(spoken_language),
    );
    // AGC-FR-AIQM: the turn joins its group before anyone can see it, so its
    // registration event already carries the role.
    let turn = match &setup {
        Some(setup) => {
            if matches!(setup.role, GroupRole::Participant | GroupRole::Advisor) {
                setup.state.add_member(&turn.id, &agent.nickname);
            }
            let mirror = (setup.role == GroupRole::Advisor)
                .then(|| setup.meta_turn_id.clone().map(|id| (id, agent.nickname.clone())))
                .flatten();
            turns
                .attach_group(&turn.id, Arc::clone(&setup.state), setup.role, mirror)
                .unwrap_or(turn)
        }
        None => turn,
    };
    publish(app, &turn);
    logging::log_info(
        app,
        turns.buffer(),
        &[Domain::Ai],
        "agent turn dispatched",
        log_fields! {
            "turnId" => &turn.id,
            "agent" => &agent.nickname,
            "agentId" => &agent.id,
            "provider" => &provider,
            "model" => &agent.model_id,
            "reasoning" => reasoning_label(agent.reasoning.as_ref()),
            "originKind" => origin.kind().as_str(),
            "discussionId" => origin.discussion_id(),
            "speech" => trigger.speech_id().is_some(),
        },
    );

    // AGC-FR-24: the progress operation is registered when the turn holds a
    // call slot (see `run_turn_body`), so a turn that waits for a slot is not
    // reported as running. The label is decided here, where the roots are at
    // hand, and names the agent and the subject of the conversation.
    let progress_label = progress_label_of(roots, &origin, &agent.nickname);

    // AGC-FR-GMSF: the document size limit of this turn — its agent's model on
    // the resolved provider, and the stored percent. Read from the registry
    // alone; no key is read here.
    let document_budget = DocumentBudget::resolve(&store, &provider, &agent.model_id);
    // AGC-FR-13: input is assembled at dispatch, so a turn answers the
    // conversation as it stood when the agent was addressed.
    // AGC-FR-SJQP: a speech turn's `current_comment` holds the first chunk.
    let BuiltInput { sections: mut input, document, question_set_unreadable } = match trigger {
        Trigger::Comment(id) => build_input_within(roots, &origin, id, &document_budget),
        Trigger::Speech { text, speaker, .. } => {
            speech_input(roots, &origin, text, speaker, &document_budget)
        }
    };
    // AGC-FR-KQNF: a Flow's material also carries its delivery state and its
    // overlaps, which need the run queue only the application holds.
    flow_context::extend_flow_material(app, roots, &document_budget, &mut input);
    // AGC-FR-HFLM: a Factory turn's material is its Sees list.
    super::feature_context::extend_task_feature(app, &origin, &mut input);
    super::factory_context::extend_factory_material(
        app,
        roots,
        &origin,
        trigger.comment_id(),
        &mut input,
    );
    // AGC-FR-UOPJ: a Map thread's material also carries the short summary of the
    // delivery plan, read from the cache of the GitHub plan with no request.
    // AGC-FR-UOPJ, MPR-FR-HRUK: and the plan references, read from disk now.
    let plan_fingerprints = if origin.is_map() {
        map_context::extend_map_material(app, roots, &document_budget, &mut input);
        // MPR-FR-WOVI: and the item of the plan that the turn is about.
        if let Some(discussion) = resolve_origin(roots, &origin) {
            map_focus::extend_map_focus(
                app,
                roots,
                &document_budget,
                &discussion,
                trigger.comment_id().unwrap_or(""),
                &mut input,
            );
        }
        plan_references::extend_plan_references(
            app,
            roots,
            &document_budget,
            origin.discussion_id(),
            &mut input,
        )
    } else {
        None
    };
    // AGC-FR-QSWD: a record that cannot be read adds no question set. The kind
    // is the whole of the record: no path and no content.
    if let Some(kind) = question_set_unreadable {
        logging::log_warn(
            app,
            turns.buffer(),
            &[Domain::Ai, Domain::Backend],
            "a pending question set could not be read for a turn",
            log_fields! { "discussionId" => origin.discussion_id(), "kind" => kind },
        );
    }
    // The shape of the material and nothing of the material itself: which
    // sections a builder could produce, how much they came to, and whether the
    // bound of AGC-FR-11 bit — which is what explains a reply about half a
    // document, and what a `context_unavailable` failure is read against. The
    // bodies are an artifact's text and a participant's words (CVL-FR-07) and
    // stay out of the record.
    logging::log_debug(
        app,
        turns.buffer(),
        &[Domain::Ai],
        "agent turn context assembled",
        log_fields! {
            "turnId" => &turn.id,
            "sections" => input.len(),
            "tags" => input.iter().map(|s| s.tag.as_str()).collect::<Vec<_>>().join(","),
            "chars" => input.iter().map(|s| s.body.chars().count()).sum::<usize>(),
            "truncated" => input.iter().any(|s| s.truncated),
            // AGC-FR-GMSF, AGC-FR-OYVH: the limit and the size of the document,
            // numbers only.
            "window" => document_budget.window,
            "limitTokens" => document_budget.limit_tokens(),
            "documentTokens" => document.map(|d| d.estimated_tokens.to_string()).unwrap_or_default(),
            "aboveLimit" => above_limit(document.as_ref(), document_budget.limit_tokens()),
        },
    );
    // AGC-FR-CZCU: the sections a synthesis turn receives besides the
    // conversation.
    if let Some(setup) = &setup {
        input.extend(setup.extra_sections.iter().cloned());
        // AGC-FR-RFJX: a Meta turn reads the roles of its advisors.
        if setup.role == GroupRole::Meta {
            match meta_panel_section(app, roots, project_key, &agent.nickname) {
                Ok(panel) => {
                    logging::log_debug(
                        app,
                        turns.buffer(),
                        &[Domain::Ai],
                        "meta turn advisor panel",
                        log_fields! { "turnId" => &turn.id, "panel" => panel.is_some() },
                    );
                    input.extend(panel);
                }
                // The error names a failure of the agent store. It holds no
                // instructions of an agent.
                Err(error) => logging::log_warn(
                    app,
                    turns.buffer(),
                    &[Domain::Ai],
                    "the roster for the advisor panel could not be read",
                    log_fields! { "turnId" => &turn.id, "error" => error },
                ),
            }
        }
    }
    // AGC-FR-GSZL: the topics, before the memory.
    turn_memory::add_topics_section(roots, &origin, &agent, &mut input);
    // AGC-FR-WULS: what the agent knows from other discussions.
    turn_memory::add_memory_sections(app, roots, &origin, &agent, trigger.comment_id(), &mut input);
    // DLG-FR-DJSK, DLG-FR-TBQN: a delegating turn with another ready agent
    // reads who can take a task, and is attached the tool below.
    let delegates = attach_delegation(app, roots, project_key, &agent, &setup, &turn, &mut input);
    // Read before the origin is moved into the plan below.
    let origin_kind = origin.kind();
    // CVL-FR-DNCX: the calls of one agent in one discussion share a cache key.
    let cache_key = conversation_cache_key(&agent.id, origin.discussion_id());
    document_language::log_document_language(app, turns.buffer(), "turn", &origin.target, language);
    // AGC-FR-16: the participant an agent contributes as, whether it is
    // answering or asking. Composed here so the two paths cannot disagree about
    // who a comment came from.
    // CMS-FR-65: the title snapshot is taken here, from the registry as it
    // stands at dispatch, and never resolved again. Composing the participant at
    // this one site is what makes AGC-FR-16, AUC-FR-04, and PDC-FR-13 agree by
    // construction: the answer, the question, and the proposal's comment are all
    // stamped from this value, so no append path can carry a different title
    // from another.
    //
    // `Some(_)` even when the agent carries no title: the empty string is what
    // this build recorded, and it is distinct from the `None` an older log
    // carries because nothing recorded anything (AGC-FR-16, CVL-FR-04, CMS-FR-65).
    let author = Participant::Agent {
        agent_id: agent.id.clone(),
        handle: agent.nickname.clone(),
        model: Some(agent.model_id.clone()),
        title: Some(agent.title.clone()),
    };
    // CVL-FR-15: set by the two turn-ending tools when a contribution actually
    // goes out — a question here, a proposal there.
    let asked = Arc::new(AtomicBool::new(false));
    let asked_questions = Arc::new(AtomicBool::new(false));
    let proposed = Arc::new(AtomicBool::new(false));
    // AGC-FR-DIZM: set where the group holds the contribution instead.
    let held = Arc::new(AtomicBool::new(false));
    let plan_card = Arc::new(crate::tools::propose_plan_changes::PlanTurnCard::default());
    // CVL-FR-08: named here, and decided by the origin kind. The definitions the
    // request carries are taken from the very tools the loop will dispatch, so
    // what the model is offered and what it can actually reach cannot drift
    // apart.
    let skill_filter = crate::skills::SkillFilter::of(&agent);
    // CVL-FR-VZZR: how many project skills this turn's agent selected and how
    // many synthesis skills it turns off, so a report that an agent does not
    // see a skill can be read against it. Counts only: a path names project
    // material.
    logging::log_debug(
        app,
        turns.buffer(),
        &[Domain::Ai],
        "agent turn skill selection",
        log_fields! {
            "turnId" => &turn.id,
            "projectSkills" => skill_filter.project_path_count(),
            "disabledSkills" => skill_filter.disabled_path_count(),
        },
    );
    skill_index::add_skill_index(app, &skill_filter, &mut input);
    // MNT-FR-YJOJ: several agents answer one comment in a group. Only the turn
    // that answers for it acts.
    let answers =
        setup.as_ref().is_none_or(|s| matches!(s.role, GroupRole::Meta | GroupRole::Synthesis));
    let cause = maintainer_cause(app, roots, &origin, turn.trigger_comment_id.as_deref())
        .filter(|_| answers);
    let mut tools = conversation_tools(
        app,
        &turn.id,
        roots,
        &origin,
        &author,
        ContributionFlags {
            asked: &asked,
            asked_questions: &asked_questions,
            proposed: &proposed,
            plan_card: &plan_card,
            cause,
        },
        document_budget,
        // CVL-FR-VZZR / AGR-FR-LAQP: the selection as it stands at dispatch.
        &skill_filter,
    );
    // CVL-FR-HNGB: an advisor offers advice and contributes nothing, so the tools
    // that end a turn on a contribution, and the tools that decide a proposal,
    // are not among its tools.
    if setup.as_ref().is_some_and(|s| s.role == GroupRole::Advisor) {
        tools.retain(|tool| !ADVISOR_WITHHELD_TOOLS.contains(&tool.definition().name.as_str()));
    }
    // AGC-FR-DIZM: an addressed agent of a synthesis group offers its questions and
    // its proposals to the group instead of recording them.
    if let Some(setup) = setup.as_ref().filter(|s| s.role == GroupRole::Participant) {
        // AGC-FR-DIZM: the diagram tool is not offered to an addressed agent of a
        // synthesis group. The synthesis turn keeps it.
        tools.retain(|tool| tool.definition().name != crate::tools::propose_diagram_changes::NAME);
        tools = capture_contributions(tools, &setup.state, &agent.nickname, &held);
    }
    let instructions = {
        let rules = language_rules(&app.state::<GlobalSettingsStore>(), language.name);
        let base = compile_prompt_for(origin_kind, &agent, &rules);
        let base = match setup.as_ref().and_then(|s| s.instructions_suffix.as_deref()) {
            Some(suffix) => format!("{base}\n\n{suffix}"),
            None => base,
        };
        // DLG-FR-DKCH, DLG-FR-DENC: the rules stand with the tool.
        match delegates {
            true => with_delegation_rules(base),
            false => base,
        }
    };
    // AGC-FR-HVQD: the advisors tool of a Meta turn. It is bound to this turn and
    // to its conversation, and the model gives only its own question.
    let advisor_calls = setup.as_ref().and_then(|s| s.advisors.as_ref()).map(|_| Arc::default());
    if let (Some(advisors), Some(calls)) =
        (setup.as_ref().and_then(|s| s.advisors.clone()), advisor_calls.as_ref())
    {
        tools.push(advisors_tool(AdvisorsBinding {
            app: app.clone(),
            roots: roots.owned(),
            project_key: project_key.to_string(),
            origin: origin.clone(),
            meta_turn_id: turn.id.clone(),
            meta_nickname: agent.nickname.clone(),
            author: author.clone(),
            cancelled: Arc::clone(&cancelled),
            setup: advisors,
            calls: Arc::clone(calls),
        }));
    }
    let work = Arc::default();
    if delegates {
        insert_delegate_tool(
            &mut tools,
            DelegateBinding {
                app: app.clone(),
                roots: roots.owned(),
                project_key: project_key.to_string(),
                origin: origin.clone(),
                turn_id: turn.id.clone(),
                coordinator: agent.nickname.clone(),
                skills: skill_filter.clone(),
                cancelled: Arc::clone(&cancelled),
                work: Arc::clone(&work),
            },
        );
    }
    let role = setup.as_ref().map(|s| s.role);
    turn_memory::insert_writing_tools(app, roots, &origin, &agent, role, &turn, &mut tools);
    // A test can add tools of its own, last, for the paths no real tool can
    // drive. Each has a name of an MCP tool, which stands last too.
    #[cfg(test)]
    if let Some(extra) = app.try_state::<TestTools>() {
        tools.extend(extra.0.iter().cloned());
    }
    let group = setup.as_ref().map(|s| GroupBinding {
        state: Arc::clone(&s.state),
        role: s.role,
        advisor_calls: advisor_calls.clone(),
    });
    let attachments = match setup.as_ref().map(|s| s.role) {
        Some(GroupRole::Synthesis) => vec![comments::Attachment::Synthesis],
        _ => Vec::new(),
    };
    // CVL-FR-YNJS: a factory turn, and a turn that can propose plan changes,
    // take more rounds.
    let max_model_calls = max_model_calls(
        origin.is_factory(),
        tools.iter().any(|t| t.definition().name == crate::tools::propose_plan_changes::NAME),
    );
    // ERP-FR-OPRO: the agent's own earlier exchanges, planned once the tools are
    // final. The material then moves into the first opening.
    let trigger_comment_id = match trigger {
        Trigger::Comment(id) => Some(id.to_string()),
        Trigger::Speech { .. } => None,
    };
    let definitions: Vec<_> = tools.iter().map(|tool| tool.definition()).collect();
    // CVL-FR-RWWP, CVL-FR-CHSF: every tool but the ones that control the loop
    // is called through the MCP server of the application.
    let mut local = vec![ADVISORS_TOOL_NAME, delegate_tool::DELEGATE_TOOL_NAME];
    if setup.as_ref().is_some_and(|s| s.role == GroupRole::Participant) {
        local.extend(CAPTURED_TOOLS);
    }
    let (tools, tool_server) =
        serve_turn_tools(tools, &local, vec![asked, asked_questions, proposed], held);
    let replay = replay_for_dispatch(
        app,
        turns.buffer(),
        DispatchReplay {
            turn_id: &turn.id,
            roots,
            origin: &origin,
            agent: &agent,
            provider: &provider,
            trigger_comment_id: trigger_comment_id.as_deref(),
            tools: &definitions,
            instructions: &instructions,
            budget: &document_budget,
            advisor: setup.as_ref().is_some_and(|s| s.role == GroupRole::Advisor),
        },
        &mut input,
    );
    turn_memory::follow_history_start(app, roots, &origin, &agent, replay.start, &mut input);
    // LVT-FR-ZHLL: the advice of an advisor is no comment.
    let live = match setup.as_ref().is_some_and(|s| s.role == GroupRole::Advisor) {
        true => live_text::LiveRun::none(),
        false => live_text::LiveRun::of(app, &turn.id, origin.discussion_id()),
    };
    let plan = TurnPlan {
        turn_id: turn.id.clone(),
        project_key: project_key.to_string(),
        roots: roots.owned(),
        origin,
        author,
        tool_server,
        plan_card,
        max_model_calls,
        request: AgentRequest {
            // CVL-FR-04 / CVL-FR-03: the prompt the origin kind selects, with the
            // persona composed into it. What differs between two turns of one kind
            // is the persona and the material, never the shape of the request.
            // CVL-FR-FQMM: the rules of the document language and of the
            // author's spoken language.
            instructions,
            // CVL-FR-39: the material under discussion leads, and the discussion
            // itself follows it (CVL-FR-06), so the head is the run of sections
            // before the first one the conversation grows.
            one_off: false,
            stable_head_sections: if replay.blocks.is_empty() {
                stable_head_of(&input)
            } else {
                replay.head
            },
            input,
            tools: definitions,
            // CVL-FR-30: decided by the provider carrying the call and by nothing
            // else. Read from the dispatch's resolution rather than from the
            // resolved endpoint because the two are the same provider by
            // construction (AGC-FR-14),
            // and deciding it here is what lets the seam see a request whose
            // entries are already provider-decided.
            native_tools: conversation_native_tools(&provider),
            cache_key: Some(cache_key),
            replay: replay.blocks,
        },
        tools,
        model_calls: AtomicUsize::new(0),
        physical_calls: AtomicUsize::new(0),
        overflowed: AtomicBool::new(false),
        refused_message: std::sync::Mutex::new(None),
        cached_input_tokens: AtomicU64::new(0),
        uncached_input_tokens: AtomicU64::new(0),
        tokens_reported: AtomicBool::new(false),
        work,
        agent,
        provider,
        cancelled,
        progress_label,
        resolution_baseline,
        document_budget,
        document,
        reported_downgrades: ReportedDowngrades::default(),
        group,
        attachments,
        plan_fingerprints,
        trigger_comment_id,
        sub_agent: None,
        live,
    };

    let app = app.clone();
    let thread = crate::project_scope::context::thread_spawn(move || {
        run_turn(&app, plan);
    });
    turns.keep_turn_thread(thread);

    Ok(turn)
}

/// AGC-FR-02: a dispatch refused before it registered anything.
///
/// `WARN` rather than `ERROR`: the application is intact and the surface was
/// told, but the author's question went unanswered and the reason — a nickname
/// naming nobody, an agent whose provider stopped serving it, a thread someone
/// resolved — is the thing they will be looking for.
fn log_refusal<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    buffer: &'static LogBuffer,
    nickname: &str,
    origin: &ConversationOrigin,
    failure: &str,
) {
    logging::log_warn(
        app,
        buffer,
        &[Domain::Ai],
        "agent turn refused",
        log_fields! {
            "agent" => nickname,
            "failure" => failure,
            "originKind" => origin.kind().as_str(),
            "discussionId" => origin.discussion_id(),
        },
    );
}

/// AGC-FR-19: whether the turn's conversation is resolved now, or was resolved
/// at any moment after the turn was dispatched.
///
/// The second half is what makes a reopen before delivery no route back for the
/// turn: reopening dispatches nothing, so after a reopen only the author writes
/// in the conversation again. A conversation that cannot be read is not
/// resolved here; the append that follows fails on its own terms.
pub(super) fn resolved_during_turn(plan: &TurnPlan) -> bool {
    resolve_origin(plan.roots.borrowed(), &plan.origin).is_some_and(|d| {
        d.resolved || plan.resolution_baseline.is_some_and(|base| d.resolving_events() > base)
    })
}

/// The whole life of one turn after dispatch has returned.
pub(super) fn run_turn<R: tauri::Runtime>(app: &tauri::AppHandle<R>, plan: TurnPlan) {
    use tauri::Manager;
    // CVL-FR-28: the whole turn's elapsed time, measured from where its work
    // begins rather than from where it was registered — a turn that waited on a
    // concurrency slot did not spend that time on a model.
    let started = std::time::Instant::now();
    let store = app.state::<GlobalSettingsStore>();
    let ai = app.state::<AiApiIntegrations>();
    let turns = app.project_store::<TurnRegistry>();
    let progress_registry = app.project_store::<ProgressRegistry>();

    // CVL-FR-24: a session of its own, begun when the turn starts running and
    // ended when it terminates by any route. A failure to open one is not fatal:
    // only `read_file` needs it, and that tool refuses on its own terms
    // (RFT-FR-17) rather than costing the turn the other four and its answer.
    if let Some(fs_state) = crate::fs::project_fs_state(app) {
        if let Err(e) = fs_state.open_agent_session(&plan.turn_id) {
            logging::log_warn(
                app,
                turns.buffer(),
                &[Domain::Ai],
                "agent session could not be opened",
                log_fields! { "turnId" => &plan.turn_id, "reason" => e.to_string() },
            );
        }
    }

    // AGC-FR-YBJC: the comments that the tools of this turn append read its
    // tool list from here.
    register_tool_source(app, &plan);

    // A panic anywhere in the loop must still end the turn, on the same terms
    // `crate::search`'s spawned body is guarded (PRG-FR-09): without this the
    // turn never reaches a terminal state, so it stays `running` for the rest of
    // the session, its progress operation never resolves, and its filesystem
    // session leaks until the project closes. The loop widened what can panic —
    // arguments decoded from what a model composed, and three SDK paths — so the
    // guard is the difference between a defect that is reported and one that
    // silently strands a conversation.
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        run_turn_body(app, &store, &ai, &turns, &plan)
    }));

    // Ended on every route out — delivered, failed, cancelled, timed out, or
    // panicked — which is what takes the session's temp directory with it
    // (CVL-FR-24).
    if let Some(fs_state) = crate::fs::project_fs_state(app) {
        fs_state.close_agent_session(&plan.turn_id);
    }

    // CVL-FR-YNOE: the turn has stopped working, so it takes no further
    // steering message. What it took and did not read goes to a new turn after
    // the terminal event (AGC-FR-CEKN).
    let unread = turns.close_steering(&plan.turn_id);

    turn_memory::note_episode(app, &plan, &outcome);
    turn_memory::note_large_work(app, &plan, &outcome, started.elapsed());

    let outcome = match outcome {
        Ok(outcome) => outcome,
        Err(_) => {
            // The one failure the vocabulary of AGC-FR-15 has no word for, since
            // every value there names something an author could correct. The
            // record is where the truth lives: a reader seeing `unreachable`
            // against this message knows to look for a defect rather than for a
            // provider that was down.
            logging::log_error(
                app,
                turns.buffer(),
                &[Domain::Ai, Domain::Backend],
                "agent turn panicked",
                log_fields! {
                    "turnId" => &plan.turn_id,
                    "agent" => &plan.agent.nickname,
                    "modelCalls" => plan.model_calls.load(Ordering::SeqCst),
                },
            );
            Err(TurnEnd::Panicked)
        }
    };

    // DLG-FR-FDIF: the delegation records how a sub-agent turn ended.
    if let Some(task) = &plan.sub_agent {
        task.finish(&turns, &plan.turn_id, &outcome);
    }

    // CVL-FR-18: whether repeating the call could plausibly have helped, decided
    // by the path that ended the turn rather than read back off the failure
    // value — `timed_out` names two deadlines and only one of them is retryable.
    let (state, failure, recoverable) = match outcome {
        Ok(thread) => {
            // CMS-FR-51: an agent's answer is an append like any other, so the
            // thread it landed in announces itself on the same channel a human's
            // comment does. Emitted before the terminal turn event so a rail
            // that redraws on either sees the comment already present.
            comments::emit_discussion_changed(app, &thread);
            (AgentTurnState::Delivered, None, false)
        }
        Err(TurnEnd::Cancelled) => (AgentTurnState::Cancelled, None, false),
        // CVL-FR-16 / CVL-FR-18: the whole-turn deadline, whose budget is spent
        // by definition. Reported as `timed_out` like the per-call one and
        // offered no retry, unlike it.
        Err(TurnEnd::TimedOut) => (AgentTurnState::Failed, Some(FAIL_TIMED_OUT), false),
        Err(TurnEnd::Panicked) => (AgentTurnState::Failed, Some(FAIL_UNREACHABLE), false),
        // AGC-FR-28: terminal like any other — the session above is already
        // closed, the slot already surrendered, and the progress operation ends
        // with the turn. What survives is the registration alone.
        // AGC-FR-VRHM: a recorded question set is terminal on exactly these
        // terms, and is the one `awaiting_reply` that carries no ordinary
        // conversation contribution — the durable set is what the author sees.
        Err(TurnEnd::Asked) | Err(TurnEnd::AskedQuestions) | Err(TurnEnd::Proposed) => {
            (AgentTurnState::AwaitingReply, None, false)
        }
        // AGC-FR-GNMP: the advice went to the group, and nothing was appended.
        // AGC-FR-JWMZ: the tool announced the comment with the surface itself.
        Err(TurnEnd::Advised | TurnEnd::Shown) => (AgentTurnState::Delivered, None, false),
        Err(TurnEnd::Failed(reason)) => {
            // AGC-FR-MPWR: the provider's message is written to the live turn
            // first, so the terminal event and the recovery registry carry it.
            if reason == FAIL_REFUSED_REQUEST {
                let message = plan.refused_message.lock().unwrap_or_else(|e| e.into_inner()).take();
                turns.note_provider_message(&plan.turn_id, message);
            }
            (AgentTurnState::Failed, Some(reason), is_recoverable(reason))
        }
        // AGC-FR-RWPT: the host and the cause are written to the live turn
        // first, so the terminal event and the recovery registry both carry them.
        Err(TurnEnd::TlsUntrusted(tls)) => {
            turns.note_tls_failure(&plan.turn_id, &tls);
            (AgentTurnState::Failed, Some(FAIL_TLS_UNTRUSTED), true)
        }
    };
    plan.live.finish(app, state, failure);
    clear_marks(&plan);
    comments::clear_turn_tool_source(&plan.turn_id);
    topic_reply::forget(&plan);
    comments::clear_turn_usage(&plan.turn_id);
    // CVL-FR-SUIZ.
    log_card_left_changed(app, &turns, &plan, state);
    // AGC-FR-EFCL, MPR-FR-VGCX: a Map turn that delivered or asked replaces the
    // fingerprint record of its discussion, where its contribution reaches the
    // discussion. A failed or cancelled turn, an advisor turn, and a participant
    // turn of a synthesis group do not.
    if plan_references::records_fingerprints(role_of(&plan), state) {
        if let Some(assembled) = &plan.plan_fingerprints {
            plan_references::record_fingerprints(app, turns.buffer(), &plan.roots.store, assembled);
        }
    }
    // AGC-FR-GNMP: an advisor's failure is shown in the Advisors list of the reply
    // it advised, so it offers no retry of its own.
    let recoverable = recoverable && role_of(&plan) != Some(GroupRole::Advisor);
    finish(
        app,
        &turns,
        &progress_registry,
        &plan.turn_id,
        TurnEnding { state, failure, recoverable },
        TurnCounts {
            logical: Some(plan.model_calls.load(Ordering::SeqCst)),
            physical: Some(plan.physical_calls.load(Ordering::SeqCst)),
            elapsed_ms: Some(started.elapsed().as_millis() as u64),
            input_tokens: plan.tokens_reported.load(Ordering::SeqCst).then(|| InputTokens {
                cached: plan.cached_input_tokens.load(Ordering::SeqCst),
                uncached: plan.uncached_input_tokens.load(Ordering::SeqCst),
            }),
        },
    );
    // DLG-FR-OAMJ: a sub-agent turn took no steering message and is part of
    // the turn that waits for it.
    if plan.sub_agent.is_some() {
        return;
    }
    // MPR-FR-BCKW, MPR-FR-KDTQ: a follow-up that this turn deferred is checked
    // again now that the turn does not run. A proposal can belong to any
    // discussion, and the check costs nothing where nothing waits.
    crate::map_plan::follow_up::request_deferred(app, plan.origin.discussion_id());
    redispatch_unread_steering(app, &plan, state, unread);
}
