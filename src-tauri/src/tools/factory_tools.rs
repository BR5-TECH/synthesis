//! `FTL-factory-tools.md`: the tools of a Factory agent in a Factory
//! discussion. They are the Factory operations that the desktop uses, seen
//! from an agent, and they hold no Factory logic of their own.
//!
//! The nine read tools change nothing (FTL-FR-NCWT). `report_hld_check` and
//! `new_requirement_ids` write the HLD store alone (FTL-FR-RMNT, FTL-FR-GDXL). `propose_queue_change`
//! records one queue proposal and appends one comment, and ends the turn
//! (FTL-FR-MLYJ, FTL-FR-JQRI). `propose_run_start` appends one comment that names
//! ready items for the author to start, and ends the turn (FTL-FR-ESQL).
//! `show_decisions` appends one comment that shows inbox items as cards, and
//! ends the turn (FTL-FR-BXFR). `pause_factory_runs` pauses new runs and
//! appends one comment (FTL-FR-YNUZ). `message_run`, `restart_run_turn`, and
//! `hold_item` are the actions of the Maintainer (FTL-FR-LGPZ).
//! `revise_follow_up` replaces the text of a follow-up that waits (FTL-FR-NQVI). No tool of the set approves, starts,
//! resumes, sets a level or a limit, answers a run question, merges,
//! publishes a proof, or writes to a main branch (FTL-FR-JCGI).

mod coverage;
mod drift;
mod drift_report;
mod focus;
mod follow_up;
mod hld;
mod maintainer;
mod queue;
mod reads;
mod refusal;
mod run_start;
mod show_decisions;
mod show_work_queue;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_adhoc;
#[cfg(test)]
mod tests_coverage;
#[cfg(test)]
mod tests_documents;
#[cfg(test)]
mod tests_drift;
#[cfg(test)]
mod tests_facts;
#[cfg(test)]
mod tests_maintainer;
#[cfg(test)]
mod tests_state;

pub use coverage::{ReadTaskCoverageTool, ReportTaskCoverageTool};
pub use drift::{
    CheckDriftTool, ReadDriftTool, ReviseDriftTool, CHECK_DRIFT, READ_DRIFT, REVISE_DRIFT,
};
pub use drift_report::{ReportDriftTool, REPORT_DRIFT};
pub use focus::{ProposeFocusTool, ReadFactoryBriefTool};
pub use follow_up::ReviseFollowUpTool;
pub use hld::{
    ListHldPartsArgs, ListHldPartsTool, ListSpecificationsArgs, ListSpecificationsTool,
    NewRequirementIdsArgs, NewRequirementIdsTool, ReadHldPartArgs, ReadHldPartTool,
    ReportHldCheckArgs, ReportHldCheckTool,
};
pub use maintainer::{HoldItemTool, MessageRunTool, ReadRunActivityTool, RestartRunTurnTool};
pub use queue::{PauseFactoryRunsTool, ProposeQueueChangeTool, StepArg};
pub use reads::{
    ReadFactoryInboxTool, ReadFactorySpendTool, ReadFactoryStateTool, ReadRunFactsTool,
};
pub use refusal::FactoryToolRefusal;
pub use run_start::ProposeRunStartTool;
pub use show_decisions::ShowDecisionsTool;
pub use show_work_queue::ShowWorkQueueTool;

/// FTL-FR-VMCA: the names of the set.
pub const READ_FACTORY_BRIEF: &str = "read_factory_brief";
pub const READ_FACTORY_STATE: &str = "read_factory_state";
pub const READ_FACTORY_INBOX: &str = "read_factory_inbox";
pub const READ_HLD_PART: &str = "read_hld_part";
pub const LIST_HLD_PARTS: &str = "list_hld_parts";
pub const LIST_SPECIFICATIONS: &str = "list_specifications";
pub const REPORT_HLD_CHECK: &str = "report_hld_check";
pub const NEW_REQUIREMENT_IDS: &str = "new_requirement_ids";
pub const READ_FACTORY_SPEND: &str = "read_factory_spend";
pub const READ_RUN_FACTS: &str = "read_run_facts";
pub const PROPOSE_QUEUE_CHANGE: &str = "propose_queue_change";
pub const PROPOSE_RUN_START: &str = "propose_run_start";
pub const PROPOSE_FOCUS: &str = "propose_focus";
pub const SHOW_DECISIONS: &str = "show_decisions";
pub const SHOW_WORK_QUEUE: &str = "show_work_queue";
pub const PAUSE_FACTORY_RUNS: &str = "pause_factory_runs";
pub const READ_RUN_ACTIVITY: &str = "read_run_activity";
pub const MESSAGE_RUN: &str = "message_run";
pub const RESTART_RUN_TURN: &str = "restart_run_turn";
pub const HOLD_ITEM: &str = "hold_item";
pub const REVISE_FOLLOW_UP: &str = "revise_follow_up";

/// RTC-FR-QOPS: the names of the two tools of the task coverage check. They are
/// a set of their own (`RTC-task-coverage-tools.md`).
pub const READ_TASK_COVERAGE: &str = "read_task_coverage";
pub const REPORT_TASK_COVERAGE: &str = "report_task_coverage";

/// FTL-FR-VMCA: each name of the set, in contract order.
pub const NAMES: [&str; 21] = [
    READ_FACTORY_BRIEF,
    READ_FACTORY_STATE,
    READ_FACTORY_INBOX,
    READ_HLD_PART,
    LIST_HLD_PARTS,
    LIST_SPECIFICATIONS,
    REPORT_HLD_CHECK,
    NEW_REQUIREMENT_IDS,
    READ_FACTORY_SPEND,
    READ_RUN_FACTS,
    PROPOSE_QUEUE_CHANGE,
    PROPOSE_RUN_START,
    PROPOSE_FOCUS,
    SHOW_DECISIONS,
    SHOW_WORK_QUEUE,
    PAUSE_FACTORY_RUNS,
    READ_RUN_ACTIVITY,
    MESSAGE_RUN,
    RESTART_RUN_TURN,
    HOLD_ITEM,
    REVISE_FOLLOW_UP,
];

/// FTL contract surface: the fixed descriptions (TLC-FR-05).
pub const READ_RUN_ACTIVITY_DESCRIPTION: &str = "Read what the agent of one run does now: its newest calls with their outcomes and durations, its messages, its plan steps, and its tokens. It gives no output of a call and no source code.";
pub const MESSAGE_RUN_DESCRIPTION: &str = "Send a message to the agent of a run while its work turn is live. Use it when the work drifts, goes in circles, or misses a fact. The agent sees that you sent it. It gives no new scope and no decision of the author. A coding CLI reads it only between its calls, so it does not free a command that hangs.";
pub const RESTART_RUN_TURN_DESCRIPTION: &str = "Stop the live turn of a run and start the same phase again. Use it when a command hangs or the turn cannot recover. The work in the files stays. Say in the text what went wrong and what to do in another way. Where `done` is false, the turn stopped and could not start again: tell the author to continue the run.";
pub const HOLD_ITEM_DESCRIPTION: &str = "Hold an item that did not start until other items merge. Use it when two items change the same area, or when one needs the result of the other. The author can release it. It changes no dependency edge: propose one with `propose_queue_change` where the order must stay.";
pub const REVISE_FOLLOW_UP_DESCRIPTION: &str = "Replace the text of a follow-up of a run that waits for the author, when the author asks for a change of it. Read it first with `read_run_facts`. Give every part again, and keep what the author did not ask to change. It accepts nothing: the author reads the new text and decides. A follow-up that the author accepted is a task, which `propose_plan_changes` changes.";
pub const READ_FACTORY_BRIEF_DESCRIPTION: &str = "Read where the project stands: what changed since the last visit of the author, what runs, what waits for the author, what is stuck and why, what comes next, the work that merged outside the Factory, and the focus. Start here when the author asks where the project is or what to do next.";
pub const READ_FACTORY_STATE_DESCRIPTION: &str = "Read the state of the Factory: the autonomy level, whether new runs are paused, and each plan item with its approval, its status, the id of its task, its runs, and what it waits for. You can limit the answer to one milestone.";
pub const READ_FACTORY_INBOX_DESCRIPTION: &str =
    "Read the decision inbox: what waits for the author, in the order that the author sees it.";
pub const READ_HLD_PART_DESCRIPTION: &str = "Read one part of the HLD by its name: its text, the plan items that link it, their tasks and runs, and whether it is a gap, changed, or decided.";
pub const LIST_HLD_PARTS_DESCRIPTION: &str = "List the parts of the HLD: sections, business features, and requirements, each with its name, kind, file, the tickets that link it, and whether it is a gap or changed. It also gives the plan items that link no part, the names in links that match no part, and the findings of the last check. Give `scope`, the name of a part, to read one part of a large HLD.";
pub const LIST_SPECIFICATIONS_DESCRIPTION: &str = "List every specification of the project with its path and its title. It gives no text: read a specification with `read_file`.";
pub const REPORT_HLD_CHECK_DESCRIPTION: &str = "Record the result of a check that the author asked for: the intent that has no ticket, the requirements that the tickets deliver only in part, and the tickets that disagree with the HLD. Give `scope` where you checked one part of the HLD. Call it after you read the HLD parts and their tickets. It changes no document and no ticket.";
pub const NEW_REQUIREMENT_IDS_DESCRIPTION: &str = "Get new requirement IDs for requirements that you add to a feature ticket. An ID is unique in the project and is never used again. Do not invent an ID.";
pub const READ_FACTORY_SPEND_DESCRIPTION: &str = "Read the spend of the project, a milestone, or a release: tokens, money where the vendor reports it, and the limit that the author set. There is no forecast.";
pub const READ_RUN_FACTS_DESCRIPTION: &str = "Read the facts of one run: its state, its passes, the review verdicts, the questions and answers, the changed paths with their line counts, and the follow-ups that it proposed. It gives no source code and no diff.";
pub const PROPOSE_QUEUE_CHANGE_DESCRIPTION: &str = "Propose a change to the work queue: move an item, add or remove a dependency edge, or set a priority or a release. To propose a new feature, task, defect, or milestone, use `propose_plan_changes`. The author decides the proposal. Your turn ends after this call.";
pub const PROPOSE_RUN_START_DESCRIPTION: &str = "Propose that the author starts items that are ready. It starts nothing: the author reviews the start and confirms it. Read the Factory state first, because each item must have the status `ready`. Your turn ends after this call.";
pub const PROPOSE_FOCUS_DESCRIPTION: &str = "Propose the short-term goals of the project as one short text with the plan items that they name. The author accepts or rejects it. Your turn ends after this call.";
pub const SHOW_DECISIONS_DESCRIPTION: &str = "Show the author 1 to 3 items of the decision inbox as cards in this conversation, so that the author decides them here. It decides nothing and changes no item. Read the inbox first, because each id must be in it now. Your turn ends after this call, and the decision of the author starts your next turn.";
pub const SHOW_WORK_QUEUE_DESCRIPTION: &str = "Open the implementation queue beside this conversation: what runs now and the approved work that comes next, in order. Use it when the author asks what is being built, what comes next, or for the plan of the work. Put your short answer in the reason, because it is your message. Your turn ends after this call.";
pub const PAUSE_FACTORY_RUNS_DESCRIPTION: &str = "Pause new runs of the Factory. Runs in flight continue. Only the author can resume. Use it when new runs would add risk.";

/// RTC contract surface: the fixed descriptions (TLC-FR-05).
pub const READ_TASK_COVERAGE_DESCRIPTION: &str = "Read what the task coverage check of one feature compares: each requirement of its ticket with an id, and the tasks of the feature. It also gives the `basis` that your report must name, and the last result. Read the text of each task before you judge it: with `read_task` for the kind `task`, and with `read_file` in `openspec/changes/<id>/` for the kind `openspec`.";
pub const REPORT_TASK_COVERAGE_DESCRIPTION: &str = "Report the task coverage check of one feature: for each requirement, if a task or a specification covers it. Answer every requirement of `read_task_coverage` one time. Synthesis computes the result and shows it to the author as advice. It approves nothing and blocks nothing. Your turn goes on: tell the author the result, and propose the edits that close the gaps.";

/// FTL-FR-CWOF: the record of one call: the tool name, the outcome, and the
/// duration. No record holds a reason, an item name, or a description.
fn log_outcome<R: tauri::Runtime, T>(
    app: &tauri::AppHandle<R>,
    buffer: &'static crate::logging::LogBuffer,
    tool: &'static str,
    started: std::time::Instant,
    outcome: &Result<T, FactoryToolRefusal>,
) where
    tauri::AppHandle<R>: crate::logging::LogSink + Clone + Send + 'static,
{
    let ms = started.elapsed().as_millis() as u64;
    match outcome {
        Ok(_) => super::log_tool_success(app, buffer, tool, crate::log_fields! { "ms" => ms }),
        Err(refusal) => crate::logging::log_warn(
            app,
            buffer,
            &[crate::logging::Domain::Ai, crate::logging::Domain::Backend],
            "tool call refused",
            crate::log_fields! {
                "tool" => tool,
                "reason" => refusal.code,
                "retryable" => refusal.retryable,
                "ms" => ms,
            },
        ),
    }
}
