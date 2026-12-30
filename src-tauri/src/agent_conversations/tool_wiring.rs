//! The bounds a tool loop runs under, and the tools a turn is offered.
//!
//! [`conversation_tools`] itself stands in the module root, beside the
//! contract surface, because a source-scanning test of
//! `crate::tools::propose_prompt_changes` reads it there.

use super::*;

// ---------------------------------------------------------------------------
// The tools (CVL-FR-08)
// ---------------------------------------------------------------------------

/// CVL-FR-13: how many model calls one turn may make.
///
/// The ceiling on a turn's token spend as well as on its length, since each call
/// carries an exchange larger than the last as fetched material accumulates in
/// it. Eight leaves room for a search, a few reads, and an answer — the shape of
/// an agent actually consulting the project — without letting one that keeps
/// searching become an open-ended expense.
pub(super) const MAX_MODEL_CALLS: usize = 8;

/// CVL-FR-YNJS: the logical bound of a turn that can propose plan changes.
/// Such a turn reads issues, posts its card, and updates it, so it takes more
/// rounds than a turn that answers.
pub(super) const MAX_PLAN_MODEL_CALLS: usize = 12;

/// CVL-FR-YNJS: the logical bound of a turn on a factory target. Such a turn
/// compares the HLD, the specifications, and the plan before it proposes.
pub(super) const MAX_FACTORY_MODEL_CALLS: usize = 24;

/// CVL-FR-YNJS: the logical bound of a turn, from whether its target is a
/// factory target and whether it is attached `propose_plan_changes`.
pub(super) fn max_model_calls(factory: bool, plans: bool) -> usize {
    if factory {
        MAX_FACTORY_MODEL_CALLS
    } else if plans {
        MAX_PLAN_MODEL_CALLS
    } else {
        MAX_MODEL_CALLS
    }
}

/// CVL-FR-FSAY: the line the loop appends before the last invocation under the
/// logical bound, so the model answers rather than asks for tools that will not
/// run.
pub(super) const LAST_CALL_LINE: &str = "This is your last model call in this turn. No tool call will run. Give your answer now with what you have.";

/// CVL-FR-33: the most searches a turn reports from a provider's own count
/// alone, where the provider named no call to report.
///
/// The provider's own step budget is thirty, and this is that number: a count
/// above it is a number this application has no reason to believe, and a report
/// per unit of it would be an event storm sourced from a field rather than from
/// anything that happened.
pub(super) const MAX_COUNTED_NATIVE_REPORTS: u32 = 30;

/// MPR-FR-ZCAM: whether a GitHub delivery source allows the plan tools. It is
/// true for a GitHub Project whose configuration is `valid` or `unchecked`
/// (`GPP-github-polling.md` GPP-FR-NLPG). The configuration is `unchecked` from
/// the start of the application until the first read, which checks it. A
/// `file` source is checked against its Flow file by
/// [`map_plan_tools_enabled`]. Pure.
pub(crate) fn plan_tools_allowed(source: &crate::delivery::source::DeliverySource) -> bool {
    matches!(
        source,
        crate::delivery::source::DeliverySource::Github { configuration, .. }
            if matches!(
                configuration.state,
                crate::github_polling::ConfigurationState::Valid
                    | crate::github_polling::ConfigurationState::Unchecked
            )
    )
}

/// MPR-FR-ZCAM: whether the delivery source of the open project allows the plan
/// tools. Checked at the start of a turn. It reads memory, the settings of the
/// project, and the Flow file of a `file` source, and makes no request. A
/// `file` source allows them where its Flow passes validation (FGV-FR-02). A
/// source that cannot be resolved allows nothing.
pub(crate) fn map_plan_tools_enabled<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> bool {
    match crate::delivery::source::resolve_source(app) {
        Ok(crate::delivery::source::DeliverySource::File { flow_id, .. }) => {
            crate::delivery::source::project_root(app).is_ok_and(|root| {
                crate::delivery::source::publish::read_valid_flow(&root, &flow_id).is_ok()
            })
        }
        Ok(source) => plan_tools_allowed(&source),
        Err(_) => false,
    }
}

/// CVL-FR-RWQB, CVL-FR-NTZZ, MPR-FR-ZCAM: whether a turn is attached the plan
/// tools. Every turn is, of every discussion and target, where the delivery
/// source allows them (`enabled`). A turn of the Dashboard conversation is
/// attached them in each state: there a call of a tool that is not available
/// answers with the reason. Pure.
pub(crate) fn plan_tools_wanted(origin: &ConversationOrigin, enabled: bool) -> bool {
    let floor = origin
        .factory_target()
        .is_some_and(|(surface, _)| surface == comments::FactorySurface::Floor);
    enabled || floor
}

/// CVL-FR-RWQB: the plan tools of one turn: `list_plan_issues`,
/// `search_plan_issues`, `read_plan_issue`, `list_plan_milestones`, and
/// `propose_plan_changes`.
///
/// The gate decides first: a turn whose delivery source does not allow the
/// tools gets nothing, apart from a turn of the Dashboard conversation
/// ([`plan_tools_wanted`]). After the gate, the five tools are bound to `origin`,
/// and `propose_plan_changes` to `author`, `roots`, and the plan card of the
/// turn. None of the five ends the turn (CVL-FR-FCWM).
pub(super) fn plan_tools_for_turn<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    roots: Roots<'_>,
    origin: &ConversationOrigin,
    author: &Participant,
    plan_card: &Arc<crate::tools::propose_plan_changes::PlanTurnCard>,
) -> Vec<rig::tool::DynamicTool> {
    if !plan_tools_wanted(origin, map_plan_tools_enabled(app)) {
        return Vec::new();
    }
    plan_tools(app, roots, origin, author, plan_card)
}

/// The five tools of [`plan_tools_for_turn`], without its gate.
pub(super) fn plan_tools<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    roots: Roots<'_>,
    origin: &ConversationOrigin,
    author: &Participant,
    plan_card: &Arc<crate::tools::propose_plan_changes::PlanTurnCard>,
) -> Vec<rig::tool::DynamicTool> {
    vec![
        erase_tool(crate::tools::plan_issue_read::ListPlanIssuesTool::new(
            app.clone(),
            origin.clone(),
        )),
        erase_tool(crate::tools::plan_issue_read::SearchPlanIssuesTool::new(
            app.clone(),
            origin.clone(),
        )),
        erase_tool(crate::tools::plan_issue_read::ReadPlanIssueTool::new(
            app.clone(),
            origin.clone(),
        )),
        erase_tool(crate::tools::plan_issue_read::milestones::ListPlanMilestonesTool::new(
            app.clone(),
            origin.clone(),
        )),
        erase_tool(crate::tools::propose_plan_changes::ProposePlanChangesTool::new(
            app.clone(),
            roots.owned(),
            origin.clone(),
            author.clone(),
            Arc::clone(plan_card),
        )),
    ]
}

/// CVL-FR-DPWP: the three OpenSpec read tools, without their gate.
pub(super) fn openspec_read_tools<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    session: &str,
) -> Vec<rig::tool::DynamicTool> {
    use crate::tools as t;
    vec![
        erase_tool(t::openspec_list_specs::ListOpenSpecSpecsTool::new(app.clone(), session)),
        erase_tool(t::openspec_read_spec::ReadOpenSpecSpecTool::new(app.clone(), session)),
        erase_tool(t::openspec_list_changes::ListOpenSpecChangesTool::new(app.clone(), session)),
    ]
}

/// CVL-FR-HDQY: the tools of the plan-work set that no other rule attaches: the
/// HLD read tools `read_hld_feature`, `list_hld_features`, and
/// `list_specifications`, then `create_document`, and
/// `propose_new_task`. Every turn is attached them, in this order, after the
/// plan tools. `propose_new_task` is bound to this conversation, and refuses
/// a call on a conversation that is not about a task (PND-FR-YFES). A turn on
/// an OpenSpec change is not attached it: `propose_new_openspec_change` does
/// the same work there, and a stored call of `propose_new_task` must never
/// read as a call of that tool (PVC-FR-HMJD). The other plan-work tools are
/// `read_file` and the plan tools.
pub(super) fn plan_work_tools<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    roots: Roots<'_>,
    origin: &ConversationOrigin,
    author: &Participant,
    proposed: &Arc<AtomicBool>,
    by_person: bool,
) -> Vec<rig::tool::DynamicTool> {
    use crate::tools::factory_tools as ftl;
    let mut tools = vec![
        erase_tool(ftl::ReadHldFeatureTool::new(app.clone())),
        erase_tool(ftl::ListHldFeaturesTool::new(app.clone())),
        erase_tool(ftl::ListSpecificationsTool::new(app.clone())),
        erase_tool(crate::tools::create_document::CreateDocumentTool::new(
            app.clone(),
            roots.owned(),
        )),
    ];
    if !origin.is_change() {
        tools.push(erase_tool(crate::tools::propose_new_task::ProposeNewTaskTool::new(
            app.clone(),
            roots.owned(),
            origin.clone(),
            author.clone(),
            Arc::clone(proposed),
        )));
    }
    // CVL-FR-JQUM: after the plan-work set, whatever started the turn, so that the
    // set of tools stays the same from one turn to the next.
    tools.push(erase_tool(crate::tools::read_ticket::ReadTicketTool::new(app.clone(), by_person)));
    tools
}

/// The three signals that the turn-ending tools set when a contribution goes
/// out (CVL-FR-15): a question, a set of discussion questions, or a proposal.
/// [`conversation_tools`] gives each one to the tool that sets it.
#[derive(Clone, Copy)]
pub(super) struct ContributionFlags<'a> {
    pub(super) asked: &'a Arc<AtomicBool>,
    pub(super) asked_questions: &'a Arc<AtomicBool>,
    pub(super) proposed: &'a Arc<AtomicBool>,
    /// PPT-FR-ZMBA: the plan card of the turn, for `propose_plan_changes`.
    pub(super) plan_card: &'a Arc<crate::tools::propose_plan_changes::PlanTurnCard>,
    /// MNT-FR-CKVS: what started the turn, for the actions of the Maintainer.
    /// `None` for a turn that can cause none.
    pub(super) cause: Option<crate::factory::maintainer::model::ActionCause>,
    /// VIM-FR-BOWR, DIM-FR-DXSM: the images of the turn. `None` for a reader that
    /// adds no image to its exchange.
    pub(super) images: Option<&'a Arc<crate::tools::view_image::TurnImages>>,
    /// RTK-FR-ZHGS: a comment of a person or a speech started the turn.
    pub(super) by_person: bool,
}

/// MNT-FR-CKVS, MNT-FR-YJOJ: what started a turn on a surface of the `floor`
/// slot. A turn with no comment is a speech of the author (AGC-FR-ANBX).
pub(super) fn maintainer_cause<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    roots: Roots<'_>,
    origin: &ConversationOrigin,
    trigger_comment_id: Option<&str>,
) -> Option<crate::factory::maintainer::model::ActionCause> {
    let (surface, _) = origin.factory_target()?;
    if surface.slot() != comments::FactorySlot::Floor {
        return None;
    }
    let Some(comment_id) = trigger_comment_id else {
        return Some(crate::factory::maintainer::model::ActionCause::Author);
    };
    let thread =
        comments::locate_discussion_of(roots.store, &origin.target, origin.discussion_id())?;
    let comment = thread.comments.iter().find(|c| c.id == comment_id)?;
    crate::factory::maintainer::ops::cause_of(app, comment_id, &comment.author)
}

/// CVL-FR-08, VIM-FR-BOWR: `view_image`, for a reader that adds its images to
/// the exchange.
pub(super) fn view_image_tool<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    session: &str,
    input_files: Vec<String>,
    images: Option<&Arc<crate::tools::view_image::TurnImages>>,
) -> Option<rig::tool::DynamicTool> {
    let images = Arc::clone(images?);
    let tool =
        crate::tools::view_image::ViewImageTool::new(app.clone(), session, input_files, images);
    Some(erase_tool(tool))
}

/// CVL-FR-ETSC, CVL-FR-VLIN, CVL-FR-PWEK, CVL-FR-HDQY, FDS-FR-BCFZ: the tools of
/// a turn on a `factory` target. The gathering tools of CVL-FR-08 except
/// `read_file`, `ask_discussion_questions`, the Factory tools that the surface
/// takes (FTL-FR-GDOQ, FTL-FR-CWDG), the plan tools ([`plan_tools_wanted`]), and last the rest of the plan-work set: `read_file`, the two HLD
/// read tools, and `propose_new_task`. Each surface also gets
/// `propose_prompt_changes` and `propose_diagram_changes`, which hold the files
/// that each surface reaches (PPC-FR-XQMG). No other
/// proposal tool or decision tool of CVL-FR-08, no execution tool, and no MCP
/// tool.
// Each argument binds a different tool to this one turn, as in
// `conversation_tools`.
#[allow(clippy::too_many_arguments)]
pub(super) fn factory_turn_tools<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    session: &str,
    roots: Roots<'_>,
    origin: &ConversationOrigin,
    author: &Participant,
    flags: ContributionFlags<'_>,
    budget: DocumentBudget,
    skills: &crate::skills::SkillFilter,
) -> Vec<rig::tool::DynamicTool> {
    use crate::tools::factory_tools as ftl;
    let ContributionFlags { asked, asked_questions, proposed, plan_card, cause, images, by_person } =
        flags;
    let mut tools = vec![
        erase_tool(crate::tools::spec_search::SpecSearchTool::new(app.clone())),
        erase_tool(crate::tools::task_search::TaskSearchTool::new(app.clone(), session)),
        erase_tool(
            crate::tools::task_read::TaskReadTool::new(app.clone(), session)
                .with_images(images.cloned()),
        ),
        erase_tool(crate::tools::note_search::NoteSearchTool::new(app.clone(), session)),
        erase_tool(crate::tools::document_search::SearchDocumentsTool::new(app.clone())),
        erase_tool(
            crate::tools::document_get::GetDocumentTool::new(app.clone())
                .with_images(images.cloned()),
        ),
        erase_tool(crate::tools::skill_search::SkillSearchTool::new(app.clone(), skills.clone())),
        erase_tool(crate::tools::skill_list::SkillListTool::new(app.clone(), skills.clone())),
        erase_tool(crate::tools::skill_load::SkillLoadTool::new(app.clone(), skills.clone())),
        erase_tool(crate::tools::measure_document::MeasureDocumentTool::new(
            app.clone(),
            session,
            budget,
        )),
        erase_tool(crate::tools::ask_user_comment::AskUserCommentTool::new(
            app.clone(),
            roots.owned(),
            origin.clone(),
            author.clone(),
            Arc::clone(asked),
        )),
        erase_tool(crate::tools::ask_discussion_questions::AskDiscussionQuestionsTool::new(
            app.clone(),
            roots.owned(),
            origin.clone(),
            author.clone(),
            Arc::clone(asked_questions),
        )),
        // FTL-FR-OOUJ: the six Factory tools that each surface gets. The HLD
        // read tools go to every turn and follow the plan tools.
        erase_tool(ftl::ReadFactoryBriefTool::new(app.clone())),
        erase_tool(ftl::ReadFactoryStateTool::new(app.clone())),
        erase_tool(ftl::ReadFactoryInboxTool::new(app.clone())),
        erase_tool(ftl::ReadFactorySpendTool::new(app.clone())),
        erase_tool(ftl::ReadRunFactsTool::new(app.clone())),
        erase_tool(ftl::ProposeQueueChangeTool::new(
            app.clone(),
            roots.owned(),
            origin.clone(),
            author.clone(),
            Arc::clone(proposed),
        )),
        // RTC-FR-ONAT: the task coverage check, on each surface.
        erase_tool(ftl::ReadTaskCoverageTool::new(app.clone())),
        erase_tool(ftl::ReportTaskCoverageTool::new(app.clone(), author.clone())),
    ];
    // FTL-FR-GDOQ: only a surface of the `floor` slot gets the start proposal,
    // the focus proposal, the pause tool, and the tools of the Maintainer.
    let surface = origin.factory_target().map(|(s, _)| s);
    if surface.is_some_and(|s| s.slot() == comments::FactorySlot::Floor) {
        tools.push(erase_tool(ftl::ProposeRunStartTool::new(
            app.clone(),
            roots.owned(),
            origin.clone(),
            author.clone(),
            Arc::clone(proposed),
        )));
        tools.push(erase_tool(ftl::ProposeFocusTool::new(
            app.clone(),
            roots.owned(),
            origin.clone(),
            author.clone(),
            Arc::clone(proposed),
        )));
        let pause = ftl::PauseFactoryRunsTool::new(
            app.clone(),
            roots.owned(),
            origin.clone(),
            author.clone(),
        );
        tools.push(erase_tool(pause.with_cause(cause)));
        // FTL-FR-HPOX, FTL-FR-LGPZ: the tools of the Maintainer.
        tools.push(erase_tool(ftl::ReadRunActivityTool::new(app.clone())));
        tools.push(erase_tool(ftl::MessageRunTool::new(app.clone(), cause)));
        tools.push(erase_tool(ftl::RestartRunTurnTool::new(app.clone(), cause)));
        tools.push(erase_tool(ftl::HoldItemTool::new(app.clone(), cause)));
        // FTL-FR-NQVI.
        tools.push(erase_tool(ftl::ReviseFollowUpTool::new(app.clone(), cause)));
    }
    // FTL-FR-CWDG: the decision cards go to the Dashboard conversation alone.
    if surface == Some(comments::FactorySurface::Floor) {
        tools.push(erase_tool(ftl::ShowDecisionsTool::new(
            app.clone(),
            roots.owned(),
            origin.clone(),
            author.clone(),
            Arc::clone(proposed),
        )));
        // CFT-FR-YXYG: two versions of one thing are a talk of this conversation.
        tools.push(erase_tool(crate::tools::conflict_tools::ReadConflictsTool::new(app.clone())));
        tools.push(erase_tool(crate::tools::conflict_tools::SuggestConflictAnswersTool::new(
            app.clone(),
        )));
        // DRT-FR-DDAA.
        tools.push(erase_tool(ftl::CheckDriftTool::new(
            app.clone(),
            origin.discussion_id(),
            author.clone(),
            cause,
        )));
        tools.push(erase_tool(ftl::ReportDriftTool::new(
            app.clone(),
            origin.discussion_id(),
            author.clone(),
            cause,
        )));
        tools.push(erase_tool(ftl::ReadDriftTool::new(app.clone())));
        tools.push(erase_tool(ftl::ReviseDriftTool::new(app.clone(), cause)));
    }
    // CVL-FR-ETSC, SSF-FR-DNZK: a panel, such as a report, on each surface where
    // the author reads. A comparison ends with its result, and a request from
    // outside has no author.
    use comments::FactorySurface::{Intake, Reconcile};
    if !matches!(surface, Some(Intake | Reconcile)) {
        tools.push(erase_tool(crate::tools::show_surface::ShowSurfaceTool::new(
            app.clone(),
            roots.owned(),
            origin.clone(),
            author.clone(),
            Arc::clone(asked),
        )));
    }
    // CVL-FR-PWEK: a turn of each surface proposes edits of documents and of
    // their diagrams.
    tools.push(erase_tool(crate::tools::propose_prompt_changes::ProposePromptChangesTool::new(
        app.clone(),
        roots.owned(),
        origin.clone(),
        author.clone(),
        Arc::clone(proposed),
    )));
    tools.push(erase_tool(crate::tools::propose_diagram_changes::ProposeDiagramChangesTool::new(
        app.clone(),
        roots.owned(),
        origin.clone(),
        author.clone(),
        Arc::clone(proposed),
    )));
    // CVL-FR-ETSC, VIM-FR-BOWR.
    tools.extend(view_image_tool(app, session, Vec::new(), images));
    // CVL-FR-VLIN, CVL-FR-RWQB, CVL-FR-NTZZ: the plan tools.
    tools.extend(plan_tools_for_turn(app, roots, origin, author, plan_card));
    // CVL-FR-HDQY: the rest of the plan-work set, the same on every target.
    tools.push(erase_tool(
        crate::tools::file_read::FileReadTool::new(app.clone(), session)
            .with_images(images.cloned()),
    ));
    tools.extend(plan_work_tools(app, roots, origin, author, proposed, by_person));
    // MRT-FR-YTMG, CVL-FR-BGZC: as in every other turn.
    tools.extend(turn_memory::reading_tools(app, roots, author));
    if surface == Some(comments::FactorySurface::Intake) {
        tools.retain(|tool| !WITHHELD_FROM_INTAKE.contains(&tool.name().as_str()));
    }
    tools
}

/// FDS-FR-OLLE: the tools that a turn on a request from outside does not get. A
/// source outside the application must cause no write, and it sees a question
/// only in a question set.
pub(crate) const WITHHELD_FROM_INTAKE: [&str; 7] = [
    // CVL-FR-JQUM.
    crate::tools::read_ticket::NAME,
    crate::tools::ask_user_comment::NAME,
    crate::tools::factory_tools::PROPOSE_QUEUE_CHANGE,
    crate::tools::propose_new_task::NAME,
    crate::tools::factory_tools::REPORT_TASK_COVERAGE,
    crate::tools::create_document::NAME,
    crate::tools::propose_diagram_changes::NAME,
];

/// Erase a `PortableTool` into the form the loop can dispatch by name.
///
/// The typed `PortableTool` knows its own argument type; the loop has a name and
/// a `serde_json::Value` the model composed. This is the one place the two meet,
/// and it is deliberately generic so every tool crosses it identically rather
/// than each growing its own dispatch arm.
///
/// Arguments that do not decode are the tool's own `InvalidArgs` refusal, which
/// reaches the model as a result it can correct (CVL-FR-14) rather than as
/// anything that ends the turn.
pub(crate) fn erase_tool<T>(tool: T) -> rig::tool::DynamicTool
where
    T: rig::tool::PortableTool + Send + Sync + 'static,
{
    use rig::tool::IntoToolOutput;

    let definition = rig::tool::tool_definition(&tool);
    let tool = Arc::new(tool);
    rig::tool::DynamicTool::new(
        definition.name,
        definition.description,
        definition.parameters,
        move |arguments: serde_json::Value| {
            let tool = Arc::clone(&tool);
            Box::pin(async move {
                let parsed = match serde_json::from_value::<T::Args>(arguments) {
                    Ok(parsed) => parsed,
                    Err(_) => return Err(undecodable_arguments()),
                };
                match tool.call(parsed).await {
                    Ok(output) => output.into_tool_output(),
                    Err(error) => Err(tool.map_error(error)),
                }
            })
        },
    )
}

/// TLC-FR-14 / TLC-FR-SPRR: the refusal of a call whose arguments do not
/// decode into the tool's argument type, made before the tool runs.
///
/// The message names what a model can act on and carries no Rust type name, no
/// crate name, and nothing it sent (TLC-FR-09).
pub(crate) fn undecodable_arguments() -> rig::tool::ToolExecutionError {
    rig::tool::ToolExecutionError::new(
        rig::tool::ToolErrorKind::InvalidArgs,
        "The arguments for that tool were not in the shape it expects. Check the tool's parameters and call it again.",
    )
    // TLC-FR-14: what tells this refusal apart from the ones a tool authors
    // itself, which all arrive under the same kind. The dispatcher reads it to
    // log the shape the model sent, the tool having never run to log anything.
    .with_code(crate::tools::ARGUMENTS_UNDECODABLE)
    .with_retryable(true)
}

/// CVL-FR-30: the provider-native entries a turn is offered, decided by the
/// **provider** carrying the call and by nothing else.
///
/// Both or neither: `web_search` and `web_fetch` are two tools the model sees
/// separately (WST-FR-06, WFT-FR-06), so an agent holding an address reaches for
/// the page rather than searching for what it can already name — and no turn is
/// offered one of them alone. A provider this application has no native contract
/// for gets nothing, and nothing local stands in for them there (TLC-FR-23): the
/// capability is simply absent from that provider's conversations until its own
/// entries are defined and mapped here.
///
/// Named here for the reason [`conversation_tools`] names its own set: there is
/// no registry (TLC-FR-19), so a capability reaches a model only where a caller
/// wrote it down. Only a conversation calls this — a graduation phase assembles
/// its own request and fills the field with nothing (TLC-FR-24).
///
/// Nothing else varies the set. No origin kind, no agent definition, no project,
/// no selected model, and no setting of any kind reaches it (TLC-FR-22), so the
/// entries are byte-identical on every request that carries them.
pub(super) fn conversation_native_tools(provider: &str) -> Vec<crate::tools::ProviderNativeTool> {
    if provider == crate::tools::web_search::PROVIDER {
        // CVL-FR-30: the search alone. `web_fetch` is **withheld** — the entry
        // exists and is byte-identical to what it always was, and nothing here
        // is offered to the model (per `../tools/WFT-web-fetch-tool.md`
        // WFT-FR-16).
        //
        // OpenRouter refuses a request carrying it on every OpenAI model, on
        // every engine, and the narrowing of CVL-FR-36 recovers such a turn at
        // the price of one refused call per model per process. Withholding it
        // spends nothing at all, which is the right trade while the models an
        // author actually uses are the models that refuse it. Restoring it is
        // this list — nothing else in the application distinguishes the two
        // entries.
        return vec![crate::tools::web_search::entry()];
    }
    // WST-FR-IZIW.
    if provider == crate::tools::web_search::ANTHROPIC {
        return vec![crate::tools::web_search::anthropic_entry()];
    }
    Vec::new()
}

/// A thin stand-in for `openrouter-rs`' derived builder, whose generated setters
/// take a different shape per field. Keeping the assembly here means one place
/// to look when the SDK's builder changes.
pub(super) struct ChatCompletionRequestBuilderShim {
    pub(super) model: String,
    pub(super) messages: Vec<openrouter_rs::api::chat::Message>,
    pub(super) reasoning: Option<openrouter_rs::types::ReasoningConfig>,
    pub(super) tools: Vec<openrouter_rs::types::Tool>,
    /// CVL-FR-30: the provider-native entries, which this SDK serializes into
    /// the same `tools` array as the function definitions above.
    pub(super) server_tools: Vec<openrouter_rs::types::ServerTool>,
    /// CVL-FR-23: the boundary this client advances for itself, so what a call
    /// ends with is held for the call after it.
    pub(super) advancing_boundary: Option<openrouter_rs::api::chat::CacheControl>,
    /// CVL-FR-40: the upstream to ask for, or `None` before anything is known
    /// of this model.
    pub(super) upstream: Option<String>,
}

impl ChatCompletionRequestBuilderShim {
    pub(super) fn new(model: String, messages: Vec<openrouter_rs::api::chat::Message>) -> Self {
        Self {
            model,
            messages,
            reasoning: None,
            tools: Vec::new(),
            server_tools: Vec::new(),
            advancing_boundary: None,
            upstream: None,
        }
    }

    pub(super) fn build(self) -> Result<openrouter_rs::api::chat::ChatCompletionRequest, String> {
        let mut builder = openrouter_rs::api::chat::ChatCompletionRequest::builder();
        builder.model(self.model).messages(self.messages);
        if let Some(reasoning) = self.reasoning {
            builder.reasoning(reasoning);
        }
        // The SDK's setter takes one tool at a time; the field itself is
        // `#[builder(setter(custom))]` and not reachable as a whole.
        for tool in self.tools {
            builder.tool(tool);
        }
        // CVL-FR-30: the same one-at-a-time shape, and the SDK writes both kinds
        // into one `tools` array on the wire — which is where the spec puts them.
        for tool in self.server_tools {
            builder.server_tool(tool);
        }
        // CVL-FR-23: the boundary the client advances for itself, at the request
        // level rather than on any one message — which is what lets it hold a
        // block this module never has to reshape.
        if let Some(boundary) = self.advancing_boundary {
            builder.cache_control(boundary);
        }
        // CVL-FR-40: ask for the upstream that served the last answered call,
        // and keep fallback allowed — an upstream that has gone away costs this
        // call its cache and never the call itself.
        if let Some(upstream) = self.upstream {
            let mut preferences = openrouter_rs::types::ProviderPreferences::default();
            preferences.order = Some(vec![upstream]);
            preferences.allow_fallbacks = Some(true);
            builder.provider(preferences);
        }
        builder.build().map_err(|e| e.to_string())
    }
}
