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

    /// FTL-FR-PXOO: **unknown feature**.
    pub fn unknown_feature() -> Self {
        Self::invalid(
            "unknown_feature",
            "No HLD file holds a feature with this id. Read the Factory state or the HLD for the ids.",
        )
    }

    /// FTL-FR-LIFX: **unknown run**.
    pub fn unknown_run() -> Self {
        Self::invalid(
            "unknown_run",
            "No run has this id. Read the Factory state for the run ids of each item.",
        )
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
            "The ticket or a change request changed after you read them. Call `read_task_coverage` again, and judge what changed.",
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
