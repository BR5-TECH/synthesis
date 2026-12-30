//! The closing calls of a turn (`CVL-conversation-loop.md` CVL-FR-FSAY,
//! CVL-FR-YLCI, CVL-FR-CMKS, CVL-FR-YHZB): the last model calls, in which the
//! agent answers, asks the author, or makes its proposal, and gathers no more.

use super::*;

/// CVL-FR-FSAY: the line before the last invocation under the logical bound.
pub(super) const LAST_CALL_LINE: &str = "This is your last model call in this turn. No search and no read will run. Give your answer now with what you have. To ask the author or to make a proposal, call the tool for it now: that call still runs.";

/// CVL-FR-FSAY: the same line where no contributing call can run.
pub(super) const LAST_CALL_TEXT_LINE: &str = "This is your last model call in this turn. No tool call will run. Give your answer now with what you have.";

/// CVL-FR-YLCI: the line before the last invocation of a turn whose time is over.
pub(super) const TIME_OVER_LINE: &str = "The time for this turn is over. No search and no read will run. Give your answer now with what you have, and say what you did not check. To ask the author or to make a proposal, call the tool for it now: that call still runs.";

/// CVL-FR-YLCI: the same line where no contributing call can run.
pub(super) const TIME_OVER_TEXT_LINE: &str = "The time for this turn is over. No tool call will run. Give your answer now with what you have, and say what you did not check.";

/// ERP-FR-GWPG: every line of a closing call. A later turn reads none of them.
pub(super) const CLOSING_LINES: [&str; 4] =
    [LAST_CALL_LINE, LAST_CALL_TEXT_LINE, TIME_OVER_LINE, TIME_OVER_TEXT_LINE];

/// CVL-FR-CMKS: the result of a call that a closing call does not dispatch.
pub(super) const LAST_CALL_NOT_RUN: &str = "Not run: this was the last model call of the turn.";

/// CVL-FR-YHZB: the most invocations that a turn makes after a refused
/// contributing call. The last of them dispatches no tool call.
const MAX_AFTER_REFUSAL: usize = 2;

/// CVL-FR-YHZB: the invocations that the turn made after its last regular one.
#[derive(Default)]
pub(super) struct ClosingCalls {
    more: usize,
}

impl ClosingCalls {
    /// Whether the turn is past its last regular invocation.
    pub(super) fn begun(&self) -> bool {
        self.more > 0
    }

    /// CVL-FR-CMKS, CVL-FR-YHZB: whether the next closing call can dispatch a
    /// contributing call.
    pub(super) fn may_contribute(&self, plan: &TurnPlan) -> bool {
        self.more < MAX_AFTER_REFUSAL
            && plan.request.tools.iter().any(|tool| contributes(&tool.name))
    }

    /// CVL-FR-CMKS: a closing call posted or changed the plan card. Whether the
    /// turn ends on it now. It does not where it owes a closing comment that the
    /// reply does not hold: the next call then gives text alone.
    pub(super) fn ends_on_card<R: tauri::Runtime>(
        &mut self,
        app: &tauri::AppHandle<R>,
        turns: &TurnRegistry,
        plan: &TurnPlan,
        reply: &ModelReply,
    ) -> bool {
        let complete = plan_card::answer_is_discarded(plan)
            || crate::comments::spoken_part(&reply.text).is_some();
        if !complete {
            self.more = MAX_AFTER_REFUSAL;
            logging::log_info(
                app,
                turns.buffer(),
                &[Domain::Ai],
                "last model call left the closing comment of the plan card open",
                log_fields! { "turnId" => &plan.turn_id, "agent" => &plan.agent.nickname },
            );
        }
        complete
    }

    /// CVL-FR-PFIN, CVL-FR-YHZB: the answer of a turn whose call ended in `end`: a
    /// reply that waited for its correction, or none beside the plan card that a
    /// closing call left. Otherwise the turn ends as `end` says.
    pub(super) fn answer_in_place_of<R: tauri::Runtime>(
        &self,
        app: &tauri::AppHandle<R>,
        turns: &TurnRegistry,
        plan: &TurnPlan,
        corrections: &mut diagram_corrections::DiagramCorrections,
        end: TurnEnd,
    ) -> Result<String, TurnEnd> {
        if let Some(kept) = corrections.answer_for(turns, plan, &end) {
            return Ok(final_text(app, turns, plan, kept));
        }
        let failed =
            matches!(end, TurnEnd::Failed(_) | TurnEnd::TimedOut | TurnEnd::TlsUntrusted(_));
        if failed && self.begun() && plan.plan_card.has_card() {
            return Ok(String::new());
        }
        Err(end)
    }

    /// CVL-FR-YHZB: the contributing call of a closing call was refused.
    pub(super) fn note_refused<R: tauri::Runtime>(
        &mut self,
        app: &tauri::AppHandle<R>,
        turns: &TurnRegistry,
        plan: &TurnPlan,
        model_calls: usize,
        reply: &ModelReply,
    ) {
        self.more += 1;
        let tools: Vec<&str> = reply
            .tool_calls
            .iter()
            .map(|call| call.function.name.as_str())
            .filter(|name| contributes(name))
            .collect();
        logging::log_warn(
            app,
            turns.buffer(),
            &[Domain::Ai],
            "contributing call of the last model call was refused",
            log_fields! {
                "turnId" => &plan.turn_id,
                "agent" => &plan.agent.nickname,
                "modelCalls" => model_calls,
                "tools" => tools.join(","),
                "refusals" => self.more,
            },
        );
    }
}

/// CVL-FR-FSAY: the line of the last invocation under the logical bound.
pub(super) fn last_call_line(may_contribute: bool) -> &'static str {
    if may_contribute {
        LAST_CALL_LINE
    } else {
        LAST_CALL_TEXT_LINE
    }
}

/// CVL-FR-YLCI: the line of an invocation of a turn whose time is over.
pub(super) fn time_over_line(may_contribute: bool) -> &'static str {
    if may_contribute {
        TIME_OVER_LINE
    } else {
        TIME_OVER_TEXT_LINE
    }
}

fn contributes(tool: &str) -> bool {
    ends_turn(tool) || tool == crate::tools::propose_plan_changes::NAME
}

/// CVL-FR-CMKS: whether the reply holds a contributing call. A call that the
/// state of the turn refuses, such as a question after the plan card, is one
/// too: the agent reads the refusal and answers in the next call.
pub(super) fn holds_contribution(reply: &ModelReply) -> bool {
    reply.tool_calls.iter().any(|call| contributes(&call.function.name))
}

/// CVL-FR-13: the turn delivers the text of its last reply, and dispatches no
/// tool that the reply asked for.
pub(super) fn log_at_bound<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    turns: &TurnRegistry,
    plan: &TurnPlan,
    model_calls: usize,
    reply: &ModelReply,
) {
    logging::log_warn(
        app,
        turns.buffer(),
        &[Domain::Ai],
        "agent turn reached its model-call bound",
        log_fields! {
            "turnId" => &plan.turn_id,
            "agent" => &plan.agent.nickname,
            "modelCalls" => model_calls,
            "undispatchedToolCalls" => reply.tool_calls.len(),
            "replyChars" => reply.text.chars().count(),
        },
    );
}
