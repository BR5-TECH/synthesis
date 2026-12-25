//! `FTL-factory-tools.md`: the tools of a Factory agent in a Factory
//! discussion. They are the Factory operations that the desktop uses, seen
//! from an agent, and they hold no Factory logic of their own.
//!
//! The eight read tools change nothing (FTL-FR-NCWT). `propose_queue_change`
//! records one queue proposal and appends one comment, and ends the turn
//! (FTL-FR-MLYJ, FTL-FR-JQRI). `propose_run_start` appends one comment that names
//! ready items for the author to start, and ends the turn (FTL-FR-ESQL). `pause_factory_runs` pauses new runs and
//! appends one comment (FTL-FR-YNUZ). No tool of the set approves, starts,
//! resumes, sets a level or a limit, answers a run question, merges,
//! publishes a proof, or writes to a main branch (FTL-FR-JCGI).

mod coverage;
mod focus;
mod queue;
mod reads;
mod refusal;
mod run_start;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_adhoc;
#[cfg(test)]
mod tests_coverage;
#[cfg(test)]
mod tests_facts;
#[cfg(test)]
mod tests_state;

pub use coverage::{ReadTaskCoverageTool, ReportTaskCoverageTool};
pub use focus::{ProposeFocusTool, ReadFactoryBriefTool};
pub use queue::{PauseFactoryRunsTool, ProposeQueueChangeTool, StepArg};
pub use reads::{
    ListHldFeaturesTool, ListSpecificationsTool, ReadFactoryInboxTool, ReadFactorySpendTool,
    ReadFactoryStateTool, ReadHldFeatureTool, ReadRunFactsTool,
};
pub use refusal::FactoryToolRefusal;
pub use run_start::ProposeRunStartTool;

/// FTL-FR-VMCA: the names of the set.
pub const READ_FACTORY_BRIEF: &str = "read_factory_brief";
pub const READ_FACTORY_STATE: &str = "read_factory_state";
pub const READ_FACTORY_INBOX: &str = "read_factory_inbox";
pub const READ_HLD_FEATURE: &str = "read_hld_feature";
pub const LIST_HLD_FEATURES: &str = "list_hld_features";
pub const LIST_SPECIFICATIONS: &str = "list_specifications";
pub const READ_FACTORY_SPEND: &str = "read_factory_spend";
pub const READ_RUN_FACTS: &str = "read_run_facts";
pub const PROPOSE_QUEUE_CHANGE: &str = "propose_queue_change";
pub const PROPOSE_RUN_START: &str = "propose_run_start";
pub const PROPOSE_FOCUS: &str = "propose_focus";
pub const PAUSE_FACTORY_RUNS: &str = "pause_factory_runs";

/// RTC-FR-QOPS: the names of the two tools of the task coverage check. They are
/// a set of their own (`RTC-task-coverage-tools.md`).
pub const READ_TASK_COVERAGE: &str = "read_task_coverage";
pub const REPORT_TASK_COVERAGE: &str = "report_task_coverage";

/// FTL-FR-VMCA: each name of the set, in contract order.
pub const NAMES: [&str; 12] = [
    READ_FACTORY_BRIEF,
    READ_FACTORY_STATE,
    READ_FACTORY_INBOX,
    READ_HLD_FEATURE,
    LIST_HLD_FEATURES,
    LIST_SPECIFICATIONS,
    READ_FACTORY_SPEND,
    READ_RUN_FACTS,
    PROPOSE_QUEUE_CHANGE,
    PROPOSE_RUN_START,
    PROPOSE_FOCUS,
    PAUSE_FACTORY_RUNS,
];

/// FTL contract surface: the fixed descriptions (TLC-FR-05).
pub const READ_FACTORY_BRIEF_DESCRIPTION: &str = "Read where the project stands: what changed since the last visit of the author, what runs, what waits for the author, what is stuck and why, what comes next, the work that merged outside the Factory, and the focus. Start here when the author asks where the project is or what to do next.";
pub const READ_FACTORY_STATE_DESCRIPTION: &str = "Read the state of the Factory: the autonomy level, whether new runs are paused, and each plan item with its approval, its status, its change request, its runs, and what it waits for. You can limit the answer to one milestone.";
pub const READ_FACTORY_INBOX_DESCRIPTION: &str =
    "Read the decision inbox: what waits for the author, in the order that the author sees it.";
pub const READ_HLD_FEATURE_DESCRIPTION: &str = "Read one feature of the HLD by its id: its text, the plan items that deliver it, the specifications that cite it, and whether it has a plan item.";
pub const LIST_HLD_FEATURES_DESCRIPTION: &str = "List every feature of the HLD with its id, title, capability, and file, the specifications that cite it, and whether it has a plan item or changed since it was planned. It also lists the plan items that cite no HLD feature. Use it to compare the HLD with the plan and with the specifications.";
pub const LIST_SPECIFICATIONS_DESCRIPTION: &str = "List every specification of the project with its path, its title, and the HLD features that it states. A specification with no HLD line names no feature yet. Use it to find what is specified and is not in the HLD. It gives no text: read a specification with `read_file`.";
pub const READ_FACTORY_SPEND_DESCRIPTION: &str = "Read the spend of the project, a milestone, or a release: tokens, money where the vendor reports it, and the limit that the author set. There is no forecast.";
pub const READ_RUN_FACTS_DESCRIPTION: &str = "Read the facts of one run: its state, its passes, the review verdicts, the questions and answers, and the changed paths with their line counts. It gives no source code and no diff.";
pub const PROPOSE_QUEUE_CHANGE_DESCRIPTION: &str = "Propose a change to the work queue: move an item, add or remove a dependency edge, or set a priority or a release. To propose a new feature, task, defect, or milestone, use `propose_plan_changes`. The author decides the proposal. Your turn ends after this call.";
pub const PROPOSE_RUN_START_DESCRIPTION: &str = "Propose that the author starts items that are ready. It starts nothing: the author reviews the start and confirms it. Read the Factory state first, because each item must have the status `ready`. Your turn ends after this call.";
pub const PROPOSE_FOCUS_DESCRIPTION: &str = "Propose the short-term goals of the project as one short text with the plan items that they name. The author accepts or rejects it. Your turn ends after this call.";
pub const PAUSE_FACTORY_RUNS_DESCRIPTION: &str = "Pause new runs of the Factory. Runs in flight continue. Only the author can resume. Use it when new runs would add risk.";

/// RTC contract surface: the fixed descriptions (TLC-FR-05).
pub const READ_TASK_COVERAGE_DESCRIPTION: &str = "Read what the task coverage check of one feature compares: each requirement of its ticket with an id, and the change requests of the feature. It also gives the `basis` that your report must name, and the last result. Read the text of each change request before you judge it: with `read_change` for the kind `draft`, and with `read_file` in `openspec/changes/<id>/` for the kind `openspec`.";
pub const REPORT_TASK_COVERAGE_DESCRIPTION: &str = "Report the task coverage check of one feature: for each requirement, if a change request or a specification covers it. Answer every requirement of `read_task_coverage` one time. Synthesis computes the result and shows it to the author as advice. It approves nothing and blocks nothing. Your turn goes on: tell the author the result, and propose the changes that close the gaps.";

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
