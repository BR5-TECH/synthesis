//! The typed error of the Factory operations (`FOR-factory-orchestrator.md`,
//! `HLI-hld-index.md`). Each error is a fixed code with a message for the
//! author. A refused settings save also names the key of the value that is not
//! valid (PSS-FR-YIKN).

use serde::Serialize;

/// FOR-FR-AXZY, HLI-FR-XVSQ.
pub const ERR_NO_PROJECT_OPEN: &str = "no_project_open";
/// PSS-FR-YIKN.
pub use crate::project_settings::factory_settings::ERR_FACTORY_SETTINGS_INVALID;
/// HLI-FR-YBBI.
pub const ERR_UNKNOWN_FEATURE: &str = "unknown_feature";
/// The HLD file or the store of the HLD decisions cannot be written or read.
pub const ERR_HLD_NOT_WRITTEN: &str = "hld_not_written";
/// The project settings store could not be read or written (PSS-FR-10).
pub const ERR_SETTINGS_UNAVAILABLE: &str = "settings_unavailable";
/// FOR-FR-UTFO.
pub const ERR_STALE_PLAN: &str = "stale_plan";
/// FOR-FR-LPUN: an item of a Go is not as the author saw it.
pub const ERR_SCOPE_CHANGED: &str = "scope_changed";
/// FOR-FR-TNRU: another Go runs.
pub const ERR_GO_IN_PROGRESS: &str = "go_in_progress";
/// FOR-FR-LPUN: a task waits for one that the Go leaves out.
pub const ERR_WAITS_FOR_LEFT_OUT: &str = "waits_for_left_out";
/// DIB-FR-YYFM: the list holds no such item that the author can reject.
pub const ERR_ITEM_GONE: &str = "item_gone";
/// DIB-FR-YYFM: the item is not as the author saw it.
pub const ERR_ITEM_CHANGED: &str = "item_changed";
/// DIB-FR-EEKX.
pub const ERR_NOT_RECOMMENDED: &str = "not_recommended";
/// FMR-FR-QHIS.
pub const ERR_NOT_GREEN: &str = "not_green";
/// FOR-FR-YVJQ.
pub const ERR_NOTE_TOO_LONG: &str = "note_too_long";
/// FOR-FR-YVJQ: the date of a shelf entry is no calendar date.
pub const ERR_DATE_INVALID: &str = "date_invalid";
/// FOR-FR-QIHM, FOR-FR-SDXP, FOR-FR-KNKB.
pub const ERR_NOT_APPROVABLE: &str = "not_approvable";
/// FOR-FR-RBYU.
pub const ERR_DELIVERED_OUTSIDE: &str = "delivered_outside";
/// FOR-FR-QIHM.
pub const ERR_NO_TASK_TEXT: &str = "no_text";
/// The item is not in the plan.
pub const ERR_UNKNOWN_ITEM: &str = "unknown_item";
/// FOR-FR-OEMA.
pub const ERR_PAUSED: &str = "paused";
/// FOR-FR-OEMA, SPL-FR-VSIM.
pub const ERR_COST_GATE: &str = "cost_gate";
/// FOR-FR-SDCO: the item has no hold.
pub const ERR_NOT_HELD: &str = "not_held";
/// FOR-FR-QZJR: the hold would never end.
pub const ERR_HOLD_CYCLE: &str = "hold_cycle";
/// FOR-FR-BBHQ.
pub const ERR_FLOW_INVALID: &str = "flow_invalid";
/// FOR-FR-OANR.
pub const ERR_MAIN_BRANCH_WRITE_UNCONFIRMED: &str = "main_branch_write_unconfirmed";
/// FOR-FR-JNZO.
pub const ERR_UNKNOWN_PROPOSAL: &str = "unknown_proposal";
/// FBR-FR-BJEJ.
pub const ERR_FOCUS_TOO_LONG: &str = "focus_too_long";
/// FOR-FR-EXVF.
pub const ERR_NOT_A_FEATURE: &str = "not_a_feature";
/// FOR-FR-HUXS: the OpenSpec change of a link is not in the project.
pub const ERR_UNKNOWN_CHANGE: &str = "unknown_change";
/// FOR-FR-HUXS, FOR-FR-YOFQ: the task of a link is not in the project.
pub const ERR_UNKNOWN_TASK: &str = "unknown_task";
/// FOR-FR-NVRM: the feature has no unpublished task.
pub const ERR_NOTHING_TO_CREATE: &str = "nothing_to_create";
/// FOR-FR-NVRM: the tasks wait for each other.
pub const ERR_ORDER_CYCLE: &str = "order_cycle";
/// FOR-FR-YOFQ: the name of an ad-hoc item is blank.
pub const ERR_BLANK_NAME: &str = "blank_name";
/// FOR-FR-YOFQ: the OpenSpec change name of an ad-hoc item is not valid.
pub const ERR_INVALID_CHANGE_NAME: &str = "invalid_change_name";
/// FOR-FR-VSBY: the task is already the task of an ad-hoc item.
pub const ERR_TASK_ALREADY_ADHOC: &str = "task_already_adhoc";
/// A refusal of another module whose reason holds no code.
pub const ERR_REFUSED: &str = "refused";
/// FOR-FR-NBWQ, SPL-FR-NCAH: the Factory state or the spend records could not
/// be read or written.
pub const ERR_STATE_UNAVAILABLE: &str = "factory_state_unavailable";
/// SPL-FR-OPOU.
pub use crate::project_settings::factory_settings::{
    ERR_LIMIT_INVALID, ERR_LIMIT_SCOPE_UNSUPPORTED,
};

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct FactoryError {
    pub code: String,
    pub message: String,
    /// PSS-FR-YIKN: the key of the setting that is not valid.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// `flow_invalid`: the report of `FGV-flow-graph-validation.md`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub report: Option<crate::flow_validation::ValidationReport>,
    /// MBW-FR-YSMC: the part of a refusal beside its code, as the field
    /// `guard` of the error. Boxed, so the error stays small on every other
    /// path.
    #[serde(flatten, skip_serializing_if = "Option::is_none")]
    pub merge: Option<Box<MergeRefusal>>,
}

/// The part of a refusal beside its code: the guard of a main branch write, or what
/// changed a text.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MergeRefusal {
    /// MBW-FR-YSMC: the guard of the branch that needs the
    /// confirmation, on `main_branch_write_unconfirmed`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guard: Option<crate::git::write_guard::BranchWriteGuard>,
    /// DRF-FR-BXQE: what changed the text, on `text_changed`: `answer` or `other`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by: Option<&'static str>,
}

impl FactoryError {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.to_string(),
            message: message.into(),
            key: None,
            report: None,
            merge: None,
        }
    }

    /// MBW-FR-YSMC: the guard of a refused write.
    pub fn guard(&self) -> Option<&crate::git::write_guard::BranchWriteGuard> {
        self.merge.as_ref()?.guard.as_ref()
    }

    /// DRF-FR-BXQE: the same error, with what changed the text.
    pub fn changed_by(self, by: &'static str) -> Self {
        let merge = MergeRefusal { by: Some(by), ..MergeRefusal::default() };
        Self { merge: Some(Box::new(merge)), ..self }
    }

    pub fn no_project() -> Self {
        Self::new(ERR_NO_PROJECT_OPEN, "No project is open.")
    }

    /// PSS-FR-YIKN.
    pub fn settings_invalid(key: &str, message: impl Into<String>) -> Self {
        Self { key: Some(key.to_string()), ..Self::new(ERR_FACTORY_SETTINGS_INVALID, message) }
    }

    /// PSS-FR-10: the project settings store could not be read or written.
    /// A malformed `project.toml` keeps the code of PSS-FR-10.
    pub fn store(cause: &str) -> Self {
        if cause == crate::project_settings::ERR_MALFORMED_PROJECT_CONFIG {
            return Self::new(cause, "The project settings file cannot be read.");
        }
        Self::new(ERR_SETTINGS_UNAVAILABLE, "The project settings could not be read or written.")
    }

    /// An error of `DSR-delivery-source.md` or `GDP-github-delivery-plan.md`
    /// that a Factory operation passes on, with its code and its report.
    pub fn from_delivery(error: crate::delivery::DeliveryError) -> Self {
        Self { report: error.report, ..Self::new(&error.code, error.message) }
    }

    /// HLI-FR-YBBI.
    pub fn unknown_feature() -> Self {
        Self::new(ERR_UNKNOWN_FEATURE, "No HLD file holds this feature.")
    }

    /// FTL-FR-RMNT: a finding of a check names a part that no HLD file holds.
    /// `key` is that name.
    pub fn unknown_finding_part(part: &str) -> Self {
        FactoryError { key: Some(part.to_string()), ..Self::unknown_feature() }
    }

    /// The item is not in the plan.
    pub fn unknown_item() -> Self {
        Self::new(ERR_UNKNOWN_ITEM, "The plan holds no such item.")
    }

    /// FOR-FR-UTFO.
    pub fn stale_plan() -> Self {
        Self::new(ERR_STALE_PLAN, "The plan changed. Read it again.")
    }

    /// FOR-FR-NBWQ, SPL-FR-NCAH.
    pub fn state_unavailable() -> Self {
        Self::new(ERR_STATE_UNAVAILABLE, "The Factory state could not be read or written.")
    }

    /// FOR-FR-BBHQ: the plan that a queue change makes is not valid.
    pub fn flow_invalid(report: crate::flow_validation::ValidationReport) -> Self {
        Self {
            report: Some(report),
            ..Self::new(ERR_FLOW_INVALID, "The change makes a plan that is not valid.")
        }
    }

    /// A refusal of another module, passed on with the code before its first
    /// colon.
    pub fn passed_on(reason: &str) -> Self {
        // A reason with no code before its colon is free text, which can name
        // a branch or a change. It is not used as a code.
        let head = reason.split(':').next().unwrap_or_default().trim();
        let is_code = !head.is_empty()
            && head.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
        let code = if is_code { head } else { ERR_REFUSED };
        // MBW-FR-YSMC: the refusal of the write check carries its guard as
        // JSON after the code (GTC-FR-JWOL).
        let guard = (code == ERR_MAIN_BRANCH_WRITE_UNCONFIRMED)
            .then(|| reason.split_once(": "))
            .flatten()
            .and_then(|(_, json)| serde_json::from_str(json).ok());
        let merge = guard.map(|guard| Box::new(MergeRefusal { guard: Some(guard), by: None }));
        Self { merge, ..Self::new(code, reason.to_string()) }
    }
}
