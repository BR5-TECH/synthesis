//! A sub-agent: a hidden turn that serves one delegated task, and the A2A
//! server that starts it (DLG-FR-DYQI, DLG-FR-BWUU).

use std::time::Instant;

use super::*;
use crate::delegation::a2a::{self, A2aServer};
use crate::delegation::record::{
    DelegatedTask, DelegatedTaskState, DelegatedToolCall, TaskFailure,
};
use crate::delegation::settings::DelegationSettings;
use crate::delegation::{DelegationRun, Delegations, SlotGuard};
use crate::project_scope::ProjectStores;

/// DLG-FR-TIRL: the instructions of a sub-agent.
pub const SUB_AGENT_PROMPT_TEMPLATE: &str = include_str!("../../../resources/prompts/sub-agent.md");

/// DLG-FR-OETW: the logical bound of a sub-agent turn.
pub(super) const MAX_SUB_AGENT_MODEL_CALLS: usize = 12;

/// DLG-FR-APWG: the longest result, in characters.
pub(crate) const RESULT_MAX_CHARS: usize = 12_000;
const CUT_LINE: &str = "\n[The result was cut at 12000 characters.]";

/// DLG-FR-WRDE, DLG-FR-LTNE: the only tools, besides MCP tools, that a
/// sub-agent is attached.
pub(super) const SUB_AGENT_TOOLS: [&str; 34] = [
    // MEM-FR-EZGH.
    crate::tools::memory_tools::RECALL,
    crate::tools::read_discussion::READ_DISCUSSION,
    crate::tools::spec_search::NAME,
    crate::tools::file_read::NAME,
    crate::tools::task_search::NAME,
    crate::tools::task_read::NAME,
    crate::tools::note_search::NAME,
    crate::tools::document_search::NAME,
    crate::tools::document_get::NAME,
    crate::tools::view_image::NAME,
    crate::tools::skill_search::NAME,
    crate::tools::skill_list::NAME,
    crate::tools::skill_load::NAME,
    crate::tools::measure_document::NAME,
    crate::tools::openspec_list_specs::NAME,
    crate::tools::openspec_read_spec::NAME,
    crate::tools::openspec_list_changes::NAME,
    crate::tools::plan_issue_read::LIST_NAME,
    crate::tools::plan_issue_read::SEARCH_NAME,
    crate::tools::plan_issue_read::READ_NAME,
    crate::tools::plan_issue_read::milestones::NAME,
    crate::tools::factory_tools::READ_HLD_PART,
    crate::tools::factory_tools::LIST_HLD_PARTS,
    crate::tools::factory_tools::LIST_SPECIFICATIONS,
    crate::tools::factory_tools::READ_FACTORY_BRIEF,
    crate::tools::factory_tools::READ_FACTORY_STATE,
    crate::tools::factory_tools::READ_FACTORY_INBOX,
    crate::tools::factory_tools::READ_FACTORY_SPEND,
    crate::tools::factory_tools::READ_RUN_FACTS,
    crate::tools::conflict_tools::READ_CONFLICTS,
    crate::tools::factory_tools::READ_RUN_ACTIVITY,
    crate::tools::factory_tools::READ_DRIFT,
    crate::tools::factory_tools::READ_TASK_COVERAGE,
    // CVL-FR-DZLE: attached while ticket search is on.
    crate::tools::ticket_search::NAME,
];

/// DLG-FR-BUIU, DLG-FR-LTNE: the tools of a delegating turn that a sub-agent
/// does not get. Each tool of such a turn stands in one of the two lists, and
/// the test of the tool sets keeps it so.
#[cfg(test)]
pub(super) const WITHHELD_FROM_SUB_AGENTS: [&str; 41] = [
    // FTL-FR-RMNT, FTL-FR-GDXL: they write the HLD store.
    crate::tools::factory_tools::REPORT_HLD_CHECK,
    crate::tools::factory_tools::NEW_REQUIREMENT_IDS,
    // RTK-FR-ZHGS, LUI-FR-HZNE: no person asks a sub-agent for a ticket.
    crate::tools::read_ticket::NAME,
    crate::tools::list_unplanned_issues::NAME,
    crate::tools::memory_tools::REMEMBER,
    crate::tools::memory_tools::CONFIRM,
    crate::tools::memory_tools::FORGET,
    crate::tools::ask_user_comment::NAME,
    crate::tools::ask_discussion_questions::NAME,
    crate::tools::request_document_export::NAME,
    crate::tools::show_surface::NAME,
    crate::tools::propose_task_changes::NAME,
    crate::tools::propose_prompt_changes::NAME,
    crate::tools::propose_diagram_changes::NAME,
    crate::tools::propose_change_edits::NAME,
    crate::tools::propose_new_change::NAME,
    crate::tools::propose_new_task::NAME,
    crate::tools::create_document::NAME,
    crate::tools::propose_plan_changes::NAME,
    crate::tools::decide_task_changes::NAME,
    crate::tools::decide_prompt_changes::NAME,
    crate::tools::decide_change_edits::NAME,
    crate::tools::request_change_action::NAME,
    crate::tools::factory_tools::PROPOSE_QUEUE_CHANGE,
    crate::tools::factory_tools::PROPOSE_RUN_START,
    crate::tools::factory_tools::PROPOSE_FOCUS,
    crate::tools::factory_tools::SHOW_DECISIONS,
    crate::tools::factory_tools::SHOW_WORK_QUEUE,
    crate::tools::conflict_tools::SUGGEST_CONFLICT_ANSWERS,
    crate::tools::factory_tools::PAUSE_FACTORY_RUNS,
    crate::tools::factory_tools::MESSAGE_RUN,
    crate::tools::factory_tools::RESTART_RUN_TURN,
    crate::tools::factory_tools::HOLD_ITEM,
    crate::tools::factory_tools::REVISE_FOLLOW_UP,
    // DRT-FR-DDAA.
    crate::tools::factory_tools::CHECK_DRIFT,
    crate::tools::factory_tools::REPORT_DRIFT,
    crate::tools::factory_tools::REVISE_DRIFT,
    crate::tools::factory_tools::REPORT_TASK_COVERAGE,
    "ask_advisors",
    super::delegate_tool::DELEGATE_TOOL_NAME,
    // RDG-FR-JXKC: a sub-agent gives no work to a remote agent.
    super::remote_tool::REMOTE_TOOL_NAME,
];

/// DLG-FR-LTNE: whether a tool of this name goes to a sub-agent.
pub(super) fn sub_agent_may_use(name: &str) -> bool {
    SUB_AGENT_TOOLS.contains(&name) || name.starts_with(crate::mcp::tool::NAME_PREFIX)
}

/// AME-FR-ZOQN: whether a tool of the application is declared read-only. The
/// tools that a sub-agent gets are exactly these.
pub(crate) fn is_read_only_tool(name: &str) -> bool {
    SUB_AGENT_TOOLS.contains(&name)
}

/// What the plan of a sub-agent turn holds besides the plan of any turn.
pub(super) struct SubAgentBinding {
    run: Arc<DelegationRun>,
    task_id: String,
    answer: std::sync::Mutex<Option<String>>,
}

impl SubAgentBinding {
    /// DLG-FR-VAXG, DLG-FR-UWZI: wait for a sub-agent slot, then start the task
    /// with the time limit that the project has now. Answers with the slot and
    /// the instant at which the limit ends.
    pub(super) fn start_work<R: tauri::Runtime>(
        &self,
        app: &tauri::AppHandle<R>,
        store: &GlobalSettingsStore,
        project_key: &str,
        cancelled: &AtomicBool,
    ) -> Result<(SlotGuard, Instant), TurnEnd> {
        let slot =
            app.project_store::<Delegations>().acquire(cancelled).ok_or(TurnEnd::Cancelled)?;
        let settings = store.load_delegation_settings(project_key).unwrap_or_else(|error| {
            logging::log_warn(
                app,
                app.project_store::<TurnRegistry>().buffer(),
                &[Domain::Ai, Domain::Backend],
                "the delegation time limit could not be read, so the default applies",
                log_fields! {
                    "delegationId" => self.run.id(),
                    "taskId" => &self.task_id,
                    "error" => error,
                },
            );
            DelegationSettings::default()
        });
        let secs = settings.time_limit_secs;
        let limit = Duration::from_secs(u64::from(secs));
        let ends = Instant::now() + limit;
        if !self.run.begin(&self.task_id, limit) {
            return Err(TurnEnd::Cancelled);
        }
        Ok((slot, ends))
    }

    /// DLG-FR-APWG: keep the last reply of the sub-agent as its result.
    pub(super) fn keep_answer(&self, reply: &str) {
        let result = result_of(reply);
        if !result.is_empty() {
            *self.answer.lock().unwrap_or_else(|e| e.into_inner()) = Some(result);
        }
    }

    /// DLG-FR-FDIF: record how the turn ended.
    pub(super) fn finish<T>(
        &self,
        turns: &TurnRegistry,
        turn_id: &str,
        outcome: &Result<T, TurnEnd>,
    ) {
        self.sync_tool_calls(turns, turn_id);
        let answer = self.answer.lock().unwrap_or_else(|e| e.into_inner()).take();
        let overdue = self.run.overdue().contains(&self.task_id);
        let (state, failure) = match outcome {
            Err(TurnEnd::Advised) if answer.is_some() => (DelegatedTaskState::Done, None),
            Err(TurnEnd::Cancelled) => (DelegatedTaskState::Cancelled, None),
            Err(TurnEnd::TimedOut) => (DelegatedTaskState::Failed, Some(TaskFailure::TimedOut)),
            _ if overdue => (DelegatedTaskState::Failed, Some(TaskFailure::TimedOut)),
            Err(TurnEnd::Advised) | Err(TurnEnd::Failed(FAIL_EMPTY_REPLY)) => {
                (DelegatedTaskState::Failed, Some(TaskFailure::EmptyReply))
            }
            Err(TurnEnd::Failed(FAIL_AGENT_UNAVAILABLE)) => {
                (DelegatedTaskState::Failed, Some(TaskFailure::AgentUnavailable))
            }
            _ => (DelegatedTaskState::Failed, Some(TaskFailure::ModelFailed)),
        };
        let result = answer.filter(|_| state == DelegatedTaskState::Done);
        self.run.end_by_turn(&self.task_id, state, failure, result);
    }

    /// DLG-FR-NHRS: copy the tool calls of the running turn into the record.
    pub(super) fn sync_tool_calls(&self, turns: &TurnRegistry, turn_id: &str) {
        sync_tool_calls(&self.run, &self.task_id, turns, turn_id);
    }
}

/// Copy the tool calls of a live turn into its task. A turn that is no longer
/// live has none, so the task keeps the ones it had.
pub(super) fn sync_tool_calls(
    run: &DelegationRun,
    task_id: &str,
    turns: &TurnRegistry,
    turn_id: &str,
) {
    let calls = turns.tool_calls_of(turn_id);
    if calls.is_empty() {
        return;
    }
    let calls = calls
        .into_iter()
        .map(|call| DelegatedToolCall {
            id: call.id,
            tool: call.tool,
            state: match call.state {
                ToolCallState::Running => "running",
                ToolCallState::Done => "done",
                ToolCallState::Failed => "failed",
            }
            .to_string(),
            key_input: call.key_input,
        })
        .collect();
    run.set_tool_calls(task_id, calls);
}

/// DLG-FR-APWG: the reply without its spoken tags, or the spoken part alone
/// where it has no other text, cut to the limit.
fn result_of(reply: &str) -> String {
    let text = comments::visible_body(reply);
    let text = text.trim();
    if text.chars().count() <= RESULT_MAX_CHARS {
        return text.to_string();
    }
    let keep = RESULT_MAX_CHARS - CUT_LINE.chars().count();
    let mut cut: String = text.chars().take(keep).collect();
    cut.push_str(CUT_LINE);
    cut
}

/// The A2A server of one delegation (DLG-FR-IHKJ): it starts a sub-agent turn
/// for each message, and answers about its task.
pub(super) struct SubAgentServer<R: tauri::Runtime> {
    pub(super) app: tauri::AppHandle<R>,
    pub(super) roots: OwnedRoots,
    pub(super) project_key: String,
    pub(super) origin: ConversationOrigin,
    /// The turn that delegates.
    pub(super) parent_turn_id: String,
    pub(super) run: Arc<DelegationRun>,
    /// DLG-FR-OBSL: the instructions of each skill that a task names, by path.
    pub(super) skills: std::collections::HashMap<String, String>,
}

impl<R: tauri::Runtime> A2aServer for SubAgentServer<R> {
    fn handle(&self, request: a2a::Request) -> a2a::Response {
        let id = request.id;
        match request.method.as_str() {
            a2a::SEND_MESSAGE => self.send_message(id, request.params),
            a2a::GET_TASK => self.answer_task(id, task_id_of(&request.params)),
            a2a::CANCEL_TASK => {
                let task_id = task_id_of(&request.params);
                self.cancel(&task_id);
                self.answer_task(id, task_id)
            }
            _ => a2a::Response::error(id, a2a::CODE_METHOD_NOT_FOUND, "method not found"),
        }
    }
}

fn task_id_of(params: &serde_json::Value) -> String {
    params.get("id").and_then(serde_json::Value::as_str).unwrap_or_default().to_string()
}

impl<R: tauri::Runtime> SubAgentServer<R> {
    fn task(&self, task_id: &str) -> Option<DelegatedTask> {
        self.run.snapshot().tasks.into_iter().find(|t| t.id == task_id)
    }

    fn a2a_task(&self, task: &DelegatedTask) -> a2a::Task {
        a2a::Task {
            id: task.id.clone(),
            context_id: self.run.id(),
            status: a2a::A2aTaskStatus { state: task.state.a2a() },
            artifacts: task
                .result
                .iter()
                .map(|text| a2a::Artifact {
                    artifact_id: format!("{}-result", task.id),
                    parts: vec![a2a::Part { text: text.clone() }],
                })
                .collect(),
        }
    }

    fn answer_task(&self, request_id: u64, task_id: String) -> a2a::Response {
        match self.task(&task_id) {
            Some(task) => a2a::Response::result(
                request_id,
                serde_json::to_value(self.a2a_task(&task)).unwrap_or_default(),
            ),
            None => a2a::Response::error(request_id, a2a::CODE_TASK_NOT_FOUND, "task not found"),
        }
    }

    fn send_message(&self, request_id: u64, params: serde_json::Value) -> a2a::Response {
        let message = params
            .get("message")
            .cloned()
            .and_then(|m| serde_json::from_value::<a2a::Message>(m).ok());
        let Some(message) = message else {
            return a2a::Response::error(request_id, a2a::CODE_INVALID_PARAMS, "no message");
        };
        let text = |key: &str| {
            message.metadata.get(key).and_then(serde_json::Value::as_str).unwrap_or_default()
        };
        let (agent, task_id) = (text("agent").to_string(), text("taskId").to_string());
        let skill = self.skills.get_key_value(text("skill"));
        let brief = message.parts.first().map(|p| p.text.clone()).unwrap_or_default();
        if self.task(&task_id).is_none() {
            return a2a::Response::error(request_id, a2a::CODE_INVALID_PARAMS, "unknown task");
        }
        if let Err(reason) = self.dispatch(&agent, &task_id, brief, skill) {
            let turns = self.app.project_store::<TurnRegistry>();
            logging::log_warn(
                &self.app,
                turns.buffer(),
                &[Domain::Ai],
                "a sub-agent could not be started",
                log_fields! {
                    "delegationId" => self.run.id(),
                    "taskId" => &task_id,
                    "agent" => &agent,
                    "reason" => reason,
                },
            );
            self.run.end(
                &task_id,
                DelegatedTaskState::Failed,
                Some(TaskFailure::AgentUnavailable),
                None,
            );
        }
        match self.task(&task_id) {
            Some(task) => a2a::Response::result(
                request_id,
                serde_json::json!({ "task": self.a2a_task(&task) }),
            ),
            None => a2a::Response::error(request_id, a2a::CODE_TASK_NOT_FOUND, "task not found"),
        }
    }

    /// DLG-FR-KWYI, DLG-FR-PQVP: the task ends cancelled first, and then its
    /// turn stops.
    fn cancel(&self, task_id: &str) {
        self.run.end(task_id, DelegatedTaskState::Cancelled, None, None);
        if self.run.ended_from_outside(task_id) {
            stop_sub_agent(&self.app, &self.run, task_id);
        }
    }

    /// DLG-FR-BWUU, DLG-FR-RMYI, DLG-FR-UILG: register and start the turn of one
    /// task, with the persona of the agent, and the brief and the skill of the
    /// task as its only input (DLG-FR-OBSL).
    fn dispatch(
        &self,
        nickname: &str,
        task_id: &str,
        brief: String,
        skill: Option<(&String, &String)>,
    ) -> Result<(), String> {
        use tauri::Manager;
        let app = &self.app;
        let roots = self.roots.borrowed();
        let store = app.state::<GlobalSettingsStore>();
        let turns = app.project_store::<TurnRegistry>();
        let agent =
            agents::resolve_project_agent(&store, &self.project_key, roots.synthesis, nickname)?;
        let provider = ai_api::resolve_agent_provider(&store, &self.project_key)
            .map_err(|_| FAIL_AGENT_UNAVAILABLE.to_string())?;
        let origin = self.origin.clone();
        let (turn, cancelled) = turns.register_turn(
            &agent,
            origin.clone(),
            None,
            &self.project_key,
            None,
            None,
            Some((self.parent_turn_id.clone(), agent.nickname.clone())),
        );
        self.run.bind_turn(task_id, &turn.id);
        // A cancel that ran before the turn was bound had no turn to stop.
        if self.task(task_id).is_none_or(|t| t.state.is_terminal()) {
            cancelled.store(true, Ordering::SeqCst);
        }
        let author = Participant::Agent {
            agent_id: agent.id.clone(),
            handle: agent.nickname.clone(),
            model: Some(agent.model_id.clone()),
            title: Some(agent.title.clone()),
        };
        // No tool of a sub-agent sets one of these: the tools that do are not
        // attached to it (DLG-FR-BUIU).
        let asked = Arc::new(AtomicBool::new(false));
        let asked_questions = Arc::new(AtomicBool::new(false));
        let proposed = Arc::new(AtomicBool::new(false));
        let plan_card = Arc::new(crate::tools::propose_plan_changes::PlanTurnCard::default());
        let images = Arc::new(crate::tools::view_image::TurnImages::default());
        let document_budget = DocumentBudget::resolve(&store, &provider, &agent.model_id);
        let skill_filter = crate::skills::SkillFilter::of(&agent);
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
                cause: None,
                images: Some(&images),
                by_person: false,
            },
            document_budget,
            &skill_filter,
        );
        tools.retain(|tool| sub_agent_may_use(&tool.definition().name));
        // A test can add tools of its own, on the terms of a dispatched turn.
        #[cfg(test)]
        if let Some(extra) = app.try_state::<TestTools>() {
            tools.extend(extra.0.iter().cloned());
        }
        let instructions = compile_from_template(SUB_AGENT_PROMPT_TEMPLATE, &agent, "");
        let mut input = vec![section("task_brief", Vec::new(), brief)];
        if let Some((path, text)) = skill {
            input.push(section("skill", vec![("path".into(), path.clone())], text.clone()));
        }
        let definitions: Vec<_> = tools.iter().map(|tool| tool.definition()).collect();
        // CVL-FR-IULT: no tool of a sub-agent ends its turn.
        let (tools, tool_server) = serve_turn_tools(tools, &[], Vec::new(), Arc::default());
        logging::log_info(
            app,
            turns.buffer(),
            &[Domain::Ai],
            "sub-agent turn dispatched",
            log_fields! {
                "turnId" => &turn.id,
                "parentTurnId" => &self.parent_turn_id,
                "delegationId" => self.run.id(),
                "taskId" => task_id,
                "agent" => &agent.nickname,
                "provider" => &provider,
                "model" => &agent.model_id,
                "tools" => definitions.len(),
            },
        );
        // LWK-FR-GVQV: what this turn uses counts for the turn that waits for it.
        let work = self.run.tally_of(task_id);
        let plan = TurnPlan {
            turn_id: turn.id.clone(),
            project_key: self.project_key.clone(),
            roots: roots.owned(),
            progress_label: progress_label_of(roots, &origin, &agent.nickname),
            origin,
            author,
            tool_server,
            plan_card,
            images,
            max_model_calls: MAX_SUB_AGENT_MODEL_CALLS,
            request: AgentRequest {
                instructions,
                stable_head_sections: stable_head_of(&input),
                one_off: false,
                input,
                tools: definitions,
                native_tools: conversation_native_tools(&provider),
                cache_key: Some(conversation_cache_key(&agent.id, self.origin.discussion_id())),
                replay: Vec::new(),
            },
            tools,
            model_calls: AtomicUsize::new(0),
            physical_calls: AtomicUsize::new(0),
            overflowed: AtomicBool::new(false),
            refused_message: std::sync::Mutex::new(None),
            image_refusal: Default::default(),
            cached_input_tokens: AtomicU64::new(0),
            uncached_input_tokens: AtomicU64::new(0),
            tokens_reported: AtomicBool::new(false),
            work,
            agent,
            provider,
            cancelled,
            resolution_baseline: None,
            document_budget,
            document: None,
            reported_downgrades: ReportedDowngrades::default(),
            group: None,
            attachments: Vec::new(),
            plan_fingerprints: None,
            trigger_comment_id: None,
            live: live_text::LiveRun::none(),
            remote: None,
            sub_agent: Some(SubAgentBinding {
                run: Arc::clone(&self.run),
                task_id: task_id.to_string(),
                answer: std::sync::Mutex::new(None),
            }),
        };
        let app = app.clone();
        let thread = crate::project_scope::context::thread_spawn(move || {
            run_turn(&app, plan);
        });
        turns.keep_turn_thread(thread);
        Ok(())
    }
}

/// Stop the turn that runs a task, if one does.
pub(super) fn stop_sub_agent<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &DelegationRun,
    task_id: &str,
) {
    let Some(turn_id) = run.turn_of(task_id) else { return };
    let turns = app.project_store::<TurnRegistry>();
    sync_tool_calls(run, task_id, &turns, &turn_id);
    let progress_registry = app.project_store::<ProgressRegistry>();
    if let Err(error) = cancel_impl(app, &turns, &progress_registry, &turn_id) {
        logging::log_warn(
            app,
            turns.buffer(),
            &[Domain::Ai],
            "a sub-agent turn could not be cancelled",
            log_fields! { "turnId" => &turn_id, "error" => error },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // DLG-FR-BUIU, DLG-FR-LTNE: the read tools and the MCP tools go to a
    // sub-agent, and no withheld tool does.
    #[test]
    fn a_sub_agent_may_use_no_tool_that_reaches_the_author() {
        let mcp = format!("{}server_tool", crate::mcp::tool::NAME_PREFIX);
        assert!(sub_agent_may_use(&mcp));
        assert!(sub_agent_may_use(crate::tools::note_search::NAME));
        for name in WITHHELD_FROM_SUB_AGENTS {
            assert!(!sub_agent_may_use(name), "{name}");
        }
    }

    // DLG-FR-APWG: the result has no spoken tag, and a long one is cut and says
    // so.
    #[test]
    fn a_result_is_stripped_and_cut() {
        assert_eq!(result_of("<spoken>Hi.</spoken>\nSummary: fine\n"), "Summary: fine");
        let long = result_of(&"é".repeat(RESULT_MAX_CHARS + 50));
        assert_eq!(long.chars().count(), RESULT_MAX_CHARS);
        assert!(long.ends_with(&format!("cut at {RESULT_MAX_CHARS} characters.]")));
    }
}
