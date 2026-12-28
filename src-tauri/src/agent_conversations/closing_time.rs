//! The closing time of a turn (`CVL-conversation-loop.md` CVL-FR-OOOL, CVL-FR-YLCI):
//! what a turn can still do when its time is over.

use super::*;

/// CVL-FR-YLCI: the line before the last invocation of a turn whose time is over.
pub(super) const TIME_OVER_LINE: &str = "The time for this turn is over. No tool call will run. Give your answer now with what you have, and say what you did not check.";

/// CVL-FR-OOOL: the result of a call that would start new work after the bound.
pub(super) const TIME_OVER_NOT_RUN: &str = "Not run: the time for this turn is over.";

/// CVL-FR-OOOL: the longest closing time of a turn.
const MAX_CLOSING_TIME: Duration = Duration::from_secs(5 * 60);

/// CVL-FR-OOOL: how long a turn can take after its bound to give its answer. A turn that
/// gathered nothing gets no such time.
pub(crate) fn closing_time(bound: Duration, gathered: bool) -> Duration {
    if gathered {
        bound.min(MAX_CLOSING_TIME)
    } else {
        Duration::ZERO
    }
}

/// CVL-FR-OOOL: whether a call can run in the closing time, because it gives the answer or
/// keeps it.
pub(super) fn runs_in_closing_time(tool: &str) -> bool {
    ends_turn(tool)
        || [
            crate::tools::propose_plan_changes::NAME,
            crate::tools::memory_tools::REMEMBER,
            crate::tools::memory_tools::FORGET,
        ]
        .contains(&tool)
}

/// CVL-FR-YLCI: the time of the turn is over, and its last call gives the answer.
pub(super) fn log_closing<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    turns: &TurnRegistry,
    plan: &TurnPlan,
    model_calls: usize,
    closing: Duration,
) {
    logging::log_warn(
        app,
        turns.buffer(),
        &[Domain::Ai],
        "agent turn answers after its time",
        log_fields! {
            "turnId" => &plan.turn_id,
            "agent" => &plan.agent.nickname,
            "modelCalls" => model_calls,
            "closingMs" => closing.as_millis() as u64,
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    // CVL-FR-OOOL
    #[test]
    fn only_a_turn_that_gathered_something_has_a_closing_time() {
        let minutes = |n: u64| Duration::from_secs(n * 60);
        for (bound, gathered, closing) in [
            (minutes(5), true, minutes(5)),
            (minutes(2), true, minutes(2)),
            (minutes(15), true, minutes(5)),
            (minutes(5), false, Duration::ZERO),
        ] {
            assert_eq!(closing_time(bound, gathered), closing, "{bound:?}");
        }
    }

    // CVL-FR-OOOL
    #[test]
    fn only_a_call_that_gives_or_keeps_the_answer_runs_in_the_closing_time() {
        for (tool, runs) in [
            ("ask_user_comment", true),
            ("propose_plan_changes", true),
            ("remember", true),
            ("forget", true),
            ("read_file", false),
            ("delegate_tasks", false),
        ] {
            assert_eq!(runs_in_closing_time(tool), runs, "{tool}");
        }
    }
}
