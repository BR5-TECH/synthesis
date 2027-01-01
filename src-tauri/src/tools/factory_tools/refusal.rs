//! FTL contract surface "Refusals": the refusals of the Factory tools, in the
//! terms of `TLC-tool-conventions.md` (TLC-FR-09, TLC-FR-11).

use rig::tool::{ToolErrorKind, ToolExecutionError};

use crate::tools::refusals::ToolRefusal;

/// One refusal: a stable code for the log record, plain sentences for the
/// model, and whether a further call can succeed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FactoryToolRefusal {
    pub code: &'static str,
    pub message: String,
    pub kind: ToolErrorKind,
    pub retryable: bool,
}

impl FactoryToolRefusal {
    fn invalid(code: &'static str, message: impl Into<String>) -> Self {
        FactoryToolRefusal {
            code,
            message: message.into(),
            kind: ToolErrorKind::InvalidArgs,
            retryable: true,
        }
    }

    /// FTL-FR-CWOF, TLC-FR-09: the shared **no open project** refusal.
    pub fn no_project() -> Self {
        let shared = ToolRefusal::NoProjectOpen;
        FactoryToolRefusal {
            code: shared.reason(),
            message: shared.to_string(),
            kind: shared.kind(),
            retryable: shared.retryable(),
        }
    }

    /// FTL-FR-PXOO: **unknown part**.
    pub fn unknown_part() -> Self {
        Self::invalid(
            "unknown_part",
            "No HLD file holds a part with this name. Read `list_hld_parts` for the names.",
        )
    }

    /// FTL-FR-RMNT: **unknown part** of a finding, with the name at fault.
    pub fn unknown_finding_part(part: &str) -> Self {
        let part = crate::tools::bounded_argument(part, 120);
        Self::invalid(
            "unknown_part",
            format!("No HLD file holds the part {part} of a finding, so the check is not recorded. Read `list_hld_parts` for the names and send the whole check again."),
        )
    }

    /// FTL-FR-RMNT: **bad findings**.
    pub fn bad_findings() -> Self {
        Self::invalid("bad_findings", "Each finding needs the name of a part and a text.")
    }

    /// FTL-FR-GDXL: **bad count**.
    pub fn bad_count() -> Self {
        Self::invalid("bad_count", "Give a count of 1 to 50.")
    }

    /// FTL-FR-LIFX: **unknown run**.
    pub fn unknown_run() -> Self {
        Self::invalid(
            "unknown_run",
            "No run has this id. Read the Factory state for the run ids of each item.",
        )
    }

    /// FTL-FR-UOWA: **not allowed**, in a turn that the author did not start.
    pub fn not_asked() -> Self {
        FactoryToolRefusal {
            retryable: false,
            ..Self::invalid(
                "not_allowed",
                "Only a message of the author can ask for another text of a follow-up. Tell the author what you would change.",
            )
        }
    }

    /// FTL-FR-UOWA: **bad follow-up**, with the part at fault.
    pub fn bad_follow_up(cause: String) -> Self {
        Self::invalid("bad_follow_up", cause)
    }

    /// FTL-FR-UOWA: the refusals of `revise_follow_up` of the run notes.
    pub fn of_follow_up(code: &str) -> Self {
        use crate::graduation::{ERR_FOLLOW_UP_DECIDED, ERR_RUN_NOT_FOUND, ERR_UNKNOWN_FOLLOW_UP};
        match code {
            ERR_FOLLOW_UP_DECIDED => FactoryToolRefusal {
                retryable: false,
                ..Self::invalid(
                    "follow_up_decided",
                    "The author decided this follow-up already, or decides it now. An accepted one is a task: change it with `propose_plan_changes`.",
                )
            },
            ERR_UNKNOWN_FOLLOW_UP => Self::invalid(
                "unknown_follow_up",
                "The run holds no follow-up with this id. Read the run with `read_run_facts` for the ids.",
            ),
            ERR_RUN_NOT_FOUND => Self::unknown_run(),
            _ => Self::failed(&crate::factory::FactoryError::state_unavailable()),
        }
    }

    /// FTL-FR-ZVSR, FTL-FR-NGMM: **unknown milestone**.
    pub fn unknown_milestone() -> Self {
        Self::invalid(
            "unknown_milestone",
            "The plan holds no milestone with this id. Read the Factory state for the milestone ids.",
        )
    }

    /// FTL-FR-BGAJ: **invalid change**, with the step and the cause.
    pub fn invalid_change(step: usize, cause: &str) -> Self {
        Self::invalid(
            "invalid_change",
            format!(
                "Step {step} of the change is not valid: {cause} Correct the step and call again."
            ),
        )
    }

    /// FTL contract surface: **blank reason**.
    pub fn blank_reason() -> Self {
        Self::invalid("blank_reason", "The reason is blank. Give the reason for the author.")
    }

    /// FTL-FR-JHGR: a change with no step.
    pub fn no_steps() -> Self {
        Self::invalid("invalid_change", "The change has no step. Give at least one step.")
    }

    /// FTL-FR-PPBB: **bad items**.
    pub fn bad_items() -> Self {
        Self::invalid("bad_items", "Give 1 to 20 item ids.")
    }

    /// FTL-FR-HDGD: **bad items** of a focus.
    pub fn bad_focus_items() -> Self {
        Self::invalid("bad_items", "Give at most 10 item ids, and only ids that the plan holds.")
    }

    /// FTL-FR-BXFR: a count of inbox ids that is not 1 to 3.
    pub fn bad_inbox_ids() -> Self {
        Self::invalid("bad_items", "Give 1 to 3 inbox ids.")
    }

    /// FTL-FR-PIQM: **unknown decision**, with the id.
    pub fn unknown_decision(inbox_id: &str) -> Self {
        let id = crate::tools::bounded_argument(inbox_id, 120);
        Self::invalid(
            "unknown_decision",
            format!("The decision inbox does not hold {id} now. Read the inbox again, and give only ids that it returns."),
        )
    }

    /// FTL-FR-HDGD: **focus too long**.
    pub fn focus_too_long() -> Self {
        Self::invalid("focus_too_long", "Give a text of 1 to 500 characters.")
    }

    /// FTL-FR-PPBB: **not ready**, with the item and its status.
    pub fn not_ready(item_id: &str, status: &str) -> Self {
        let item = crate::tools::bounded_argument(item_id, 80);
        Self::invalid(
            "not_ready",
            format!("The item {item} cannot start: its status is {status}. Name only items with the status `ready`, and tell the author what the other items wait for."),
        )
    }

    /// FTL-FR-RLUN: a refused action of the Maintainer, with the cause in words.
    /// Only a wrong argument can be corrected in a further call.
    pub fn of_action(error: &crate::factory::FactoryError) -> Self {
        let fixed = |code, message: &str| FactoryToolRefusal {
            code,
            message: message.to_string(),
            kind: ToolErrorKind::PermissionDenied,
            retryable: false,
        };
        match error.code.as_str() {
            "no_project_open" => Self::no_project(),
            "unknown_run" => Self::unknown_run(),
            "blank_reason" => Self::blank_reason(),
            "text_too_long" => {
                Self::invalid("text_too_long", "The text is too long. Use at most 2000 characters.")
            }
            "action_not_allowed" => fixed(
                "not_allowed",
                "This turn cannot take an action: neither the author nor an event of the Factory started it.",
            ),
            "budget_spent" => fixed(
                "budget_spent",
                "The actions for this run are spent. Tell the author what you see and what you recommend.",
            ),
            "not_a_work_turn" => fixed(
                "not_a_work_turn",
                "The live turn does no work of the task, so it takes no message. A review stays independent.",
            ),
            "run_state_not_permitted" | "no_live_turn" | "steering_unsupported" => fixed(
                "run_state",
                "The run does not take this action now: no turn of it is live, the author paused it, or it waits for the author.",
            ),
            "unknown_item" => Self::invalid(
                "hold_refused",
                "Name one task, defect, or ad-hoc item, and 1 to 10 tasks or defects to wait for. Read the Factory state for the ids.",
            ),
            "hold_cycle" => Self::invalid(
                "hold_refused",
                "The hold would never end: an item to wait for is finished, or it waits for this item itself.",
            ),
            status if crate::factory::orchestrator::model::ItemStatus::is_word(status) => fixed(
                "hold_refused",
                &format!("The item cannot be held: its status is {status}. Only an item that did not start can be held."),
            ),
            _ => Self::failed(error),
        }
    }

    /// RTC contract surface: an operation of the coverage check on one feature:
    /// **no open project**, **unknown feature**, or a read that failed.
    pub fn of_feature(error: &crate::factory::FactoryError) -> Self {
        use crate::factory::error::{ERR_NOT_A_FEATURE, ERR_NO_PROJECT_OPEN, ERR_UNKNOWN_ITEM};
        match error.code.as_str() {
            ERR_NO_PROJECT_OPEN => Self::no_project(),
            ERR_UNKNOWN_ITEM | ERR_NOT_A_FEATURE => Self::invalid(
                "unknown_feature",
                "The plan holds no feature with this id. Read the Factory state for the ids of the features.",
            ),
            _ => Self::failed(error),
        }
    }

    /// TCV-FR-OBKM: **stale basis**.
    pub fn stale_basis() -> Self {
        Self::invalid(
            "stale_basis",
            "The ticket or a task changed after you read them. Call `read_task_coverage` again, and judge what changed.",
        )
    }

    /// RTC-FR-BVJB: **bad report**, with each problem.
    pub fn bad_report(problems: &[String]) -> Self {
        const SHOWN: usize = 40;
        let mut message =
            "The report was not stored. Correct these answers and send the whole report again:"
                .to_string();
        for problem in problems.iter().take(SHOWN) {
            message.push_str(&format!("\n- {problem}"));
        }
        if problems.len() > SHOWN {
            message.push_str(&format!("\n- and {} more", problems.len() - SHOWN));
        }
        Self::invalid("bad_report", message)
    }

    /// A Factory operation that could not be done. The code of the operation
    /// is kept, and a further call can succeed.
    pub fn failed(error: &crate::factory::FactoryError) -> Self {
        let code = match error.code.as_str() {
            crate::factory::error::ERR_STALE_PLAN => "stale_plan",
            _ => "factory_unavailable",
        };
        FactoryToolRefusal {
            code,
            message: "The Factory could not answer now. Call again in a moment.".to_string(),
            kind: ToolErrorKind::Other,
            retryable: true,
        }
    }

    pub fn to_execution_error(&self) -> ToolExecutionError {
        ToolExecutionError::new(self.kind, self.message.clone())
            .with_code(self.code)
            .with_retryable(self.retryable)
    }
}

impl std::fmt::Display for FactoryToolRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for FactoryToolRefusal {}
