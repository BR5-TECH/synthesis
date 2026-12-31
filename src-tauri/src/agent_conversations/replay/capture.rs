//! Where a turn meets its replay (`ERP-exchange-replay.md` ERP-FR-FEAD to
//! ERP-FR-CRJL, ERP-FR-GOXP): the selection at dispatch, and the capture when
//! the turn ends.

use super::super::*;
use super::layout::{plan_replay, ReplayInputs, ReplayPlan};
use super::memory::{ReplayEntry, ReplayKey, ReplayMemory};
use super::rounds::{ending_results, without_bound_thinking};

/// What the dispatch of a turn hands its replay.
pub(in crate::agent_conversations) struct DispatchReplay<'a> {
    pub turn_id: &'a str,
    pub roots: Roots<'a>,
    pub origin: &'a ConversationOrigin,
    pub agent: &'a Agent,
    pub provider: &'a str,
    /// The trigger comment. `None` for a turn that a speech registered: every
    /// comment of the discussion stands before it (ERP-FR-AYVR).
    pub trigger_comment_id: Option<&'a str>,
    pub tools: &'a [rig::completion::ToolDefinition],
    pub instructions: &'a str,
    pub budget: &'a DocumentBudget,
    /// ERP-FR-DHKJ: an advisor turn selects nothing.
    pub advisor: bool,
}

/// ERP-FR-OPRO, ERP-FR-GOXP: plan the replay of a turn at its dispatch, and
/// emit its record where it selected entries.
pub(in crate::agent_conversations) fn replay_for_dispatch<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    buffer: &'static logging::LogBuffer,
    turn: DispatchReplay<'_>,
    input: &mut Vec<InputSection>,
) -> ReplayPlan {
    if turn.advisor {
        return ReplayPlan::default();
    }
    let Some(thread) = resolve_origin(turn.roots, turn.origin) else {
        return ReplayPlan::default();
    };
    // An application that holds no replay memory replays nothing.
    let Some(memory) = app.try_project_store::<ReplayMemory>() else {
        return ReplayPlan::default();
    };
    let inputs = ReplayInputs {
        roots: turn.roots,
        thread: &thread,
        trigger_comment_id: turn.trigger_comment_id.unwrap_or_default(),
        key: ReplayKey {
            discussion_id: turn.origin.discussion_id().to_string(),
            agent_id: turn.agent.id.clone(),
        },
        offered: turn.tools.iter().map(|t| t.name.to_string()).collect(),
        provider: turn.provider,
        model_id: &turn.agent.model_id,
        window: turn.budget.window,
        history_bound: turn.budget.history_bound_of(&turn.origin.target),
        instruction_tokens: instruction_tokens(turn.instructions, turn.tools),
        update_memory: true,
    };
    let plan = plan_replay(&memory, &inputs, input);
    if !plan.blocks.is_empty() || plan.demoted > 0 {
        logging::log_debug(
            app,
            buffer,
            &[Domain::Ai, Domain::Backend],
            "agent turn replay planned",
            log_fields! {
                "turnId" => turn.turn_id,
                "agent" => &turn.agent.nickname,
                "agentId" => &turn.agent.id,
                "provider" => turn.provider,
                "model" => &turn.agent.model_id,
                "selected" => plan.blocks.len(),
                "demoted" => plan.demoted,
                "omittedResults" => plan.omitted,
                "outdatedResults" => plan.outdated,
                "replayTokens" => plan.tokens,
            },
        );
    }
    plan
}

/// How a captured turn ended (ERP-FR-FEAD).
pub(in crate::agent_conversations) enum CaptureEnd<'a> {
    /// The turn delivered the answer comment of this id.
    Answer(String),
    /// The turn ended on the call at `ending` of the reply that asked for
    /// `calls`, and that call gave `result` (ERP-FR-QZNV).
    Contribution { calls: &'a [rig::completion::message::ToolCall], ending: usize, result: &'a str },
    /// The turn ended on its plan card (CVL-FR-KYBE).
    Card,
}

/// ERP-FR-CRJL: why a turn is not captured, or `None` where it is.
pub(in crate::agent_conversations) fn not_captured_because(
    plan: &TurnPlan,
    conversation: &compaction::Conversation,
    trigger: Option<&str>,
) -> Option<&'static str> {
    match role_of(plan) {
        Some(GroupRole::Advisor) => return Some("advisor"),
        Some(GroupRole::Synthesis) => return Some("synthesis"),
        _ => {}
    }
    // RAC-FR-JOBY: a remote agent keeps no exchange.
    if plan.remote.is_some() {
        return Some("remote_agent");
    }
    if trigger.is_none() {
        return Some("speech_with_no_comment");
    }
    if conversation.compacted.is_some() {
        return Some("compacted");
    }
    if !conversation.replayable {
        return Some("steered");
    }
    None
}

/// ERP-FR-FEAD: the id of the answer comment that the agent `agent_id` just
/// appended to `discussion`: its newest comment.
pub(in crate::agent_conversations) fn answer_comment_of(
    discussion: &comments::Discussion,
    agent_id: &str,
) -> Option<String> {
    discussion
        .comments
        .iter()
        .rev()
        .find(|c| matches!(&c.author, Participant::Agent { agent_id: id, .. } if id == agent_id))
        .map(|c| c.id.clone())
}

/// ERP-FR-SOOU: whether a message is a reply that asked for tools, or their results.
/// The other messages of a speech turn are the words that its comment holds now, and
/// replies that were set aside.
fn is_tool_round(message: &rig::completion::Message) -> bool {
    use rig::completion::message::{AssistantContent, UserContent};
    match message {
        rig::completion::Message::Assistant(reply) => {
            reply.content.iter().any(|part| matches!(part, AssistantContent::ToolCall(_)))
        }
        rig::completion::Message::User { content } => {
            content.iter().any(|part| matches!(part, UserContent::ToolResult(_)))
        }
        rig::completion::Message::System { .. } => false,
    }
}

/// ERP-FR-GWPG, ERP-FR-GARD, ERP-FR-QZNV, ERP-FR-SOOU: the rounds of a turn: its
/// messages after its input, less the line of CVL-FR-FSAY and the thinking that is
/// bound to them, with the results of an ending reply.
pub(in crate::agent_conversations) fn rounds_of(
    plan: &TurnPlan,
    conversation: &compaction::Conversation,
    end: &CaptureEnd<'_>,
) -> Vec<rig::completion::Message> {
    let opening = opening_of(&plan.request);
    // CVL-FR-YLCI: the line of a turn whose time was over goes too.
    let lines = CLOSING_LINES.map(rig::completion::Message::user);
    let of_speech = plan.trigger_comment_id.is_none();
    let mut rounds: Vec<rig::completion::Message> = conversation
        .exchange
        .iter()
        .skip(opening + 1)
        .filter(|m| !lines.contains(m))
        .filter(|m| !of_speech || is_tool_round(m))
        .cloned()
        .collect();
    if let CaptureEnd::Contribution { calls, ending, result } = end {
        rounds.extend(ending_results(calls, *ending, result));
    }
    // ERP-FR-LMMT, ERP-FR-GWPG.
    let rounds = without_refused_line(viewed_images::without_images(rounds));
    let rounds = without_bound_thinking(&plan.provider, rounds);
    match plan.provider == crate::tools::web_search::ANTHROPIC {
        true => anthropic_search::without_searches(rounds),
        false => rounds,
    }
}

/// ERP-FR-FEAD: capture a turn that ended on the terms of `end` into the
/// replay memory, where ERP-FR-CRJL does not leave it out.
pub(in crate::agent_conversations) fn capture_exchange<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    buffer: &'static logging::LogBuffer,
    plan: &TurnPlan,
    conversation: &compaction::Conversation,
    end: CaptureEnd<'_>,
) {
    // ERP-FR-SOOU: the comment of the speech that registered the turn, which the turn
    // holds since the speech ended.
    let registered = || app.project_store::<TurnRegistry>().trigger_of(&plan.turn_id);
    let trigger = plan.trigger_comment_id.clone().or_else(registered);
    if let Some(reason) = not_captured_because(plan, conversation, trigger.as_deref()) {
        logging::log_debug(
            app,
            buffer,
            &[Domain::Ai, Domain::Backend],
            "agent exchange not captured",
            log_fields! { "turnId" => &plan.turn_id, "reason" => reason },
        );
        return;
    }
    let Some(trigger) = trigger else { return };
    let rounds = rounds_of(plan, conversation, &end);
    let entry = ReplayEntry {
        seq: 0,
        trigger_comment_id: trigger,
        answer_comment_id: match end {
            CaptureEnd::Answer(id) => Some(id),
            _ => None,
        },
        provider: plan.provider.clone(),
        model_id: plan.agent.model_id.clone(),
        tool_names: plan.request.tools.iter().map(|t| t.name.to_string()).collect(),
        rounds,
        stamps: conversation.stamps.clone(),
        last_used: 0,
    };
    let chars = entry.chars();
    let rounds = entry.rounds.len();
    let key = ReplayKey {
        discussion_id: plan.origin.discussion_id().to_string(),
        agent_id: plan.agent.id.clone(),
    };
    let Some(memory) = app.try_project_store::<ReplayMemory>() else { return };
    memory.capture(key, entry);
    logging::log_debug(
        app,
        buffer,
        &[Domain::Ai, Domain::Backend],
        "agent exchange captured",
        log_fields! {
            "turnId" => &plan.turn_id,
            "agent" => &plan.agent.nickname,
            "agentId" => &plan.agent.id,
            "rounds" => rounds,
            "chars" => chars,
        },
    );
}
