//! The advisors tool of a Meta turn (AGC-FR-HVQD): the call that starts the
//! advisors, waits for the end of an open speech, and returns their advice.
//!
//! The system starts no advisor by itself. A Meta turn calls `ask_advisors`
//! with its own brief. Each call is one fork-join of its own
//! (AGC-FR-ZOCI), and its result is the advice of the advisors that finished.

use super::*;
use crate::agent_groups::{
    is_ready, ready_nicknames, render_advisors_section, GroupMode, GroupState, JoinOutcome,
    MemberStatus,
};
use crate::agents::ProjectAgent;
use crate::project_scope::ProjectStores;

/// AGC-FR-HVQD: the name of the advisors tool.
pub const ADVISORS_TOOL_NAME: &str = "ask_advisors";

/// CVL-FR-RBQV: the fixed text the model reads.
const ADVISORS_TOOL_DESCRIPTION: &str = "Ask the other agents in `advisor_panel` for their perspectives before you answer. Give a broad brief in `brief`. Each advisor reads the message of the author and your brief, and answers from its own role with important points and key questions. Call it at the start of a discussion. A later call is optional, and you can answer with no call. The call can take some time. The result holds the advice of each advisor that answered.";

/// AGC-FR-HVQD, CVL-FR-RBQV: the brief asks for perspectives, not for one
/// narrow answer.
const BRIEF_DESCRIPTION: &str = "Your brief for the advisors, in your own words: the task of the author as you see it, and what is at stake. Ask each advisor for its own perspective. Do not ask a narrow question, and do not suggest an answer.";

/// AGC-FR-HVQD: the longest brief, in characters.
const BRIEF_LIMIT: usize = 1000;

/// AGC-FR-RFJX: the longest part of the instructions of an agent that the
/// panel of a Meta turn shows, in characters.
const PANEL_INSTRUCTIONS_CHARS: usize = 600;

/// AGC-FR-WBZN: the time a call can take in the tool dispatcher. The join
/// timeout and the cancel of the turn bound the call, so this limit is only a
/// backstop for a defect.
pub(super) const ADVISORS_CALL_LIMIT: Duration = Duration::from_secs(6 * 60 * 60);

/// AGC-FR-HVQD: the result of a call that found no advisor to ask.
const NO_ADVISOR_READY: &str =
    "No other agent is ready to advise. Go on without advice and answer the author.";

/// AGC-FR-ANSK: the result of a call whose advisors gave no advice.
const NO_ADVICE: &str = "No advice came: every advisor failed or ran out of time. Go on without advice and answer the author.";

/// AGC-FR-HVQD: what a Meta turn needs to make the call.
#[derive(Clone)]
pub(super) struct AdvisorsSetup {
    /// AGC-FR-ZLWN: the join timeout of each call.
    pub(super) timeout: Duration,
}

/// AGC-FR-VDOO: one call of the advisors tool: what Meta asked, the group it
/// started, and the role of each advisor it asked.
struct AdvisorCall {
    /// AGC-FR-HVQD: the brief of Meta. A saved round keeps it in `question`.
    brief: String,
    state: Arc<GroupState>,
    /// The title of each advisor's agent, by nickname. An advisor with no title
    /// is absent.
    titles: Vec<(String, String)>,
}

/// AGC-FR-VDOO: the calls that one Meta turn made, in order.
#[derive(Default)]
pub(super) struct AdvisorCalls {
    calls: Mutex<Vec<AdvisorCall>>,
}

impl AdvisorCalls {
    fn push(&self, call: AdvisorCall) {
        self.calls.lock().unwrap_or_else(|e| e.into_inner()).push(call);
    }

    /// AGC-FR-VDOO, AGC-FR-FTZL: one round for each call that asked at least
    /// one advisor, in call order.
    pub(super) fn rounds(&self) -> Vec<comments::AdvisorRound> {
        let calls = self.calls.lock().unwrap_or_else(|e| e.into_inner());
        calls.iter().filter_map(round_of).collect()
    }

    /// AGC-FR-VDOO: the `advisors` attachment over all calls, or `None` where
    /// no call asked an advisor.
    pub(super) fn attachment(&self) -> Option<comments::Attachment> {
        let rounds = self.rounds();
        (!rounds.is_empty())
            .then_some(comments::Attachment::Advisors(comments::AdvisorsList { rounds }))
    }
}

/// AGC-FR-VDOO: the round of one call, or `None` where it asked no advisor.
fn round_of(call: &AdvisorCall) -> Option<comments::AdvisorRound> {
    let entries = call.state.advice_entries();
    let advisors: Vec<comments::AdvisorEntry> = call
        .state
        .statuses()
        .into_iter()
        .map(|(handle, status)| {
            let title = call.titles.iter().find(|(n, _)| same(n, &handle)).map(|(_, t)| t.clone());
            let mut entry = advisor_entry(&call.state, &entries, handle, status);
            entry.title = title;
            entry
        })
        .collect();
    (!advisors.is_empty())
        .then(|| comments::AdvisorRound { question: call.brief.clone(), advisors })
}

/// Everything the tool of one Meta turn is bound to.
struct CallContext<R: tauri::Runtime> {
    app: tauri::AppHandle<R>,
    roots: OwnedRoots,
    project_key: String,
    origin: ConversationOrigin,
    meta_turn_id: String,
    meta_nickname: String,
    author: Participant,
    cancelled: Arc<AtomicBool>,
    setup: AdvisorsSetup,
    calls: Arc<AdvisorCalls>,
}

/// What the call of the tool needs from the turn that makes it.
pub(super) struct AdvisorsBinding<R: tauri::Runtime> {
    pub(super) app: tauri::AppHandle<R>,
    pub(super) roots: OwnedRoots,
    pub(super) project_key: String,
    pub(super) origin: ConversationOrigin,
    pub(super) meta_turn_id: String,
    pub(super) meta_nickname: String,
    pub(super) author: Participant,
    pub(super) cancelled: Arc<AtomicBool>,
    pub(super) setup: AdvisorsSetup,
    pub(super) calls: Arc<AdvisorCalls>,
}

fn tool_name() -> rig::completion::message::ToolName {
    rig::completion::message::ToolName::new(ADVISORS_TOOL_NAME).expect("a tool name")
}

/// AGC-FR-HVQD: the advisors tool of one Meta turn.
pub(super) fn advisors_tool<R: tauri::Runtime>(
    binding: AdvisorsBinding<R>,
) -> rig::tool::DynamicTool {
    use rig::tool::IntoToolOutput;
    let context = Arc::new(CallContext {
        app: binding.app,
        roots: binding.roots,
        project_key: binding.project_key,
        origin: binding.origin,
        meta_turn_id: binding.meta_turn_id,
        meta_nickname: binding.meta_nickname,
        author: binding.author,
        cancelled: binding.cancelled,
        setup: binding.setup,
        calls: binding.calls,
    });
    let parameters = serde_json::json!({
        "type": "object",
        "properties": { "brief": { "type": "string", "description": BRIEF_DESCRIPTION } },
        "required": ["brief"],
        "additionalProperties": false,
    });
    rig::tool::DynamicTool::new(
        tool_name(),
        ADVISORS_TOOL_DESCRIPTION,
        parameters,
        move |arguments: serde_json::Value| {
            let context = Arc::clone(&context);
            Box::pin(async move {
                match run_call(&context, &arguments) {
                    Ok(text) => text.into_tool_output(),
                    Err(error) => Err(error),
                }
            })
        },
    )
}

fn invalid(message: &str) -> rig::tool::ToolExecutionError {
    rig::tool::ToolExecutionError::new(rig::tool::ToolErrorKind::InvalidArgs, message)
        .with_retryable(true)
}

/// AGC-FR-HVQD: the brief of Meta, trimmed. An empty brief or a brief over
/// the limit is refused.
pub(super) fn brief_of(
    arguments: &serde_json::Value,
) -> Result<String, rig::tool::ToolExecutionError> {
    let brief = arguments.get("brief").and_then(|b| b.as_str()).unwrap_or("").trim();
    if brief.is_empty() {
        return Err(invalid("The brief is empty. Give your own brief for the advisors."));
    }
    if brief.chars().count() > BRIEF_LIMIT {
        return Err(invalid("The brief is too long. Give a shorter brief, up to 1000 characters."));
    }
    Ok(brief.to_string())
}

/// AGC-FR-NXPQ: the brief of Meta, bound by AGC-FR-11 like every other
/// section.
pub(super) fn meta_brief_section(brief: &str) -> InputSection {
    section("meta_brief", Vec::new(), brief.to_string())
}

/// AGC-FR-RFJX, AGC-FR-HVQD: the `advisor_panel` section. It lists the ready
/// agents of the roster, in roster order, except the agents `excluded` names.
/// The panel of Meta shows the instructions of each agent, cut to
/// `PANEL_INSTRUCTIONS_CHARS`. The panel of an advisor shows the nickname and
/// the title alone. With no agent to list, there is no section.
pub(super) fn advisor_panel_section(
    roster: &[ProjectAgent],
    excluded: &[&str],
    with_instructions: bool,
) -> Option<InputSection> {
    let entries: Vec<String> = roster
        .iter()
        .filter(|member| is_ready(member))
        .map(|member| &member.agent)
        .filter(|agent| !excluded.iter().any(|name| same(name, &agent.nickname)))
        .map(|agent| {
            let head = format!("nickname: {}\ntitle: {}", agent.nickname, agent.title);
            if !with_instructions {
                return head;
            }
            let instructions: String =
                agent.instructions.chars().take(PANEL_INSTRUCTIONS_CHARS).collect();
            format!("{head}\ninstructions:\n{instructions}")
        })
        .collect();
    (!entries.is_empty()).then(|| group_section("advisor_panel", entries.join("\n\n")))
}

/// AGC-FR-RFJX: the panel of a Meta turn: every other ready agent of the
/// roster as it stands at dispatch. A roster that cannot be read is an error,
/// so the caller can tell it from a roster with no other ready agent.
pub(super) fn meta_panel_section<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    roots: Roots<'_>,
    project_key: &str,
    meta_nickname: &str,
) -> Result<Option<InputSection>, String> {
    use tauri::Manager;
    let store = app.state::<GlobalSettingsStore>();
    let roster = agents::list_project_agents_impl(&store, project_key, roots.synthesis)?;
    Ok(advisor_panel_section(&roster, &[meta_nickname], true))
}

/// AGC-FR-HVQD, AGC-FR-KRTP: one call of the tool.
fn run_call<R: tauri::Runtime>(
    context: &CallContext<R>,
    arguments: &serde_json::Value,
) -> Result<String, rig::tool::ToolExecutionError> {
    use tauri::Manager;
    let turns = context.app.project_store::<TurnRegistry>();
    let brief = brief_of(arguments)?;
    logging::log_info(
        &context.app,
        turns.buffer(),
        &[Domain::Ai],
        "advisors tool called",
        log_fields! {
            "turnId" => &context.meta_turn_id,
            "agent" => &context.meta_nickname,
            "briefChars" => brief.chars().count(),
        },
    );
    // AGC-FR-HVQD: the Meta turn frees its call slot while it waits, so the
    // advisors can use it. The turn takes a slot again before its next model call.
    turns.release_slot(&context.meta_turn_id);
    // AGC-FR-KRTP: with the speech open, no advisor starts before its comment.
    let comment_id =
        match turns.wait_for_speech_end(&context.app, &context.meta_turn_id, &context.cancelled) {
            SpeechWait::Ended(Some(comment_id)) => comment_id,
            SpeechWait::Ended(None) | SpeechWait::Cancelled => {
                logging::log_info(
                    &context.app,
                    turns.buffer(),
                    &[Domain::Ai],
                    "advisors tool call ended with no comment",
                    log_fields! { "turnId" => &context.meta_turn_id },
                );
                return Err(rig::tool::ToolExecutionError::other(
                    "The turn ended before the advisors could start.",
                ));
            }
        };
    let store = context.app.state::<GlobalSettingsStore>();
    let roots = context.roots.borrowed();
    let roster = agents::list_project_agents_impl(&store, &context.project_key, roots.synthesis)
        .unwrap_or_default();
    let advisors: Vec<String> = ready_nicknames(&roster)
        .into_iter()
        .filter(|nickname| !same(nickname, &context.meta_nickname))
        .collect();
    // AGC-FR-FTZL: each advisor's role is the title of its agent.
    let titles: Vec<(String, String)> = roster
        .iter()
        .filter(|a| advisors.iter().any(|n| same(n, &a.agent.nickname)))
        .filter(|a| !a.agent.title.trim().is_empty())
        .map(|a| (a.agent.nickname.clone(), a.agent.title.trim().to_string()))
        .collect();
    if advisors.is_empty() {
        return Ok(NO_ADVISOR_READY.to_string());
    }
    let state = Arc::new(GroupState::new(new_group_id(), GroupMode::Advisor));
    let mut started = 0usize;
    for advisor in &advisors {
        match dispatch_grouped(
            &context.app,
            roots,
            &context.project_key,
            advisor,
            context.origin.clone(),
            Trigger::Comment(&comment_id),
            Some(GroupSetup {
                state: Arc::clone(&state),
                role: GroupRole::Advisor,
                meta_turn_id: Some(context.meta_turn_id.clone()),
                extra_sections: std::iter::once(meta_brief_section(&brief))
                    .chain(advisor_panel_section(
                        &roster,
                        &[context.meta_nickname.as_str(), advisor.as_str()],
                        false,
                    ))
                    .collect(),
                instructions_suffix: Some(ADVISOR_PROMPT.to_string()),
                advisors: None,
            }),
        ) {
            Ok(_) => started += 1,
            Err(refusal) => logging::log_warn(
                &context.app,
                turns.buffer(),
                &[Domain::Ai],
                "an advisor could not be dispatched",
                log_fields! { "refusal" => refusal, "groupId" => &state.id },
            ),
        }
    }
    // The wait below is reached on every path.
    state.seal(context.setup.timeout, std::time::Instant::now());
    context.calls.push(AdvisorCall { brief: brief.clone(), state: Arc::clone(&state), titles });
    logging::log_info(
        &context.app,
        turns.buffer(),
        &[Domain::Ai],
        "advisor group dispatched",
        log_fields! { "groupId" => &state.id, "advisors" => started },
    );
    if started == 0 {
        return Ok(NO_ADVICE.to_string());
    }
    match state.wait_join(&context.cancelled) {
        JoinOutcome::Cancelled => {
            // AGC-FR-ANSK: an advisor has no pending row and no Cancel of its
            // own, so the cancelled Meta turn ends the advisors that still run.
            let pending = state.skip_pending(SkipReason::Cancelled);
            skip_pending(&context.app, &pending, SkipReason::Cancelled);
            return Err(rig::tool::ToolExecutionError::other("The turn was cancelled."));
        }
        JoinOutcome::Over { pending, timed_out } => {
            skip_pending(&context.app, &pending, SkipReason::TimedOut);
            logging::log_info(
                &context.app,
                turns.buffer(),
                &[Domain::Ai],
                "advisor group joined",
                log_fields! {
                    "turnId" => &context.meta_turn_id,
                    "groupId" => &state.id,
                    "finished" => state.finished_count(),
                    "advisors" => state.member_count(),
                    "timedOut" => timed_out,
                },
            );
        }
    }
    // AGC-FR-FTZL: the pending contribution of Meta shows the rounds so far,
    // before the model reads the advice.
    turns.set_advisor_rounds(&context.app, &context.meta_turn_id, context.calls.rounds());
    // AGC-FR-VDOO: the comment of a question or a proposal that a tool of this
    // turn appends carries the list too.
    if let Some(attachment) = context.calls.attachment() {
        comments::set_turn_marks(context.origin.discussion_id(), &context.author, vec![attachment]);
    }
    Ok(result_text(&state))
}

/// AGC-FR-HVQD: the result of a call.
fn result_text(state: &GroupState) -> String {
    let entries = state.advice_entries();
    if entries.is_empty() {
        return NO_ADVICE.to_string();
    }
    let mut text = render_advisors_section(&entries);
    for (nickname, status) in state.statuses() {
        if let MemberStatus::Skipped(reason) = status {
            text.push_str(&format!("\n\n@{nickname}: skipped ({})", reason.label()));
        }
    }
    text
}

/// AGC-FR-WBZN: the call of the advisors tool ran, so the whole-turn deadline
/// restarts. The name tells the dispatcher which call it is.
pub(super) fn is_advisors_call(name: &str) -> bool {
    name == ADVISORS_TOOL_NAME
}
