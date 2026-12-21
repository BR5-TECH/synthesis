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
/// The project settings store could not be read or written (PSS-FR-10).
pub const ERR_SETTINGS_UNAVAILABLE: &str = "settings_unavailable";
/// FOR-FR-UTFO.
pub const ERR_STALE_PLAN: &str = "stale_plan";
/// FOR-FR-QIHM, FOR-FR-SDXP, FOR-FR-KNKB.
pub const ERR_NOT_APPROVABLE: &str = "not_approvable";
/// FOR-FR-QIHM.
pub const ERR_NO_CHANGE_REQUEST: &str = "no_change_request";
/// The item is not in the plan.
pub const ERR_UNKNOWN_ITEM: &str = "unknown_item";
/// FOR-FR-OEMA.
pub const ERR_PAUSED: &str = "paused";
/// FOR-FR-OEMA, SPL-FR-VSIM.
pub const ERR_COST_GATE: &str = "cost_gate";
/// FOR-FR-BBHQ.
pub const ERR_FLOW_INVALID: &str = "flow_invalid";
/// FOR-FR-OANR.
pub const ERR_MAIN_BRANCH_WRITE_UNCONFIRMED: &str = "main_branch_write_unconfirmed";
/// FOR-FR-JNZO.
pub const ERR_UNKNOWN_PROPOSAL: &str = "unknown_proposal";
/// FOR-FR-EXVF.
pub const ERR_NOT_A_FEATURE: &str = "not_a_feature";
/// FOR-FR-HUXS: the OpenSpec change of a link is not in the project.
pub const ERR_UNKNOWN_CHANGE: &str = "unknown_change";
/// FOR-FR-HUXS: the draft of a link is not in the project.
pub const ERR_UNKNOWN_DRAFT: &str = "unknown_draft";
/// FOR-FR-NVRM: the plan is not on GitHub, so a change request has no task
/// to be published as.
pub const ERR_PUBLISH_UNSUPPORTED: &str = "publish_unsupported";
/// FOR-FR-JWAH: the task is created and its draft link failed.
pub const ERR_LINK_FAILED: &str = "link_failed";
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
    /// FOR-FR-CIIC, FOR-FR-UXLQ: the parts of a merge refusal, as the
    /// fields `writes` and `guard` of the error. Boxed, so the error stays
    /// small on every other path.
    #[serde(flatten, skip_serializing_if = "Option::is_none")]
    pub merge: Option<Box<MergeRefusal>>,
}

/// The parts of a refusal beside its code: those of a merge refusal, and the
/// item of `link_failed`.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MergeRefusal {
    /// FOR-FR-JWAH: the item id of the new task, on `link_failed`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item_id: Option<String>,
    /// FOR-FR-CIIC: the writes of the merge.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub writes: Option<Vec<crate::factory::orchestrator::model::MergeWrite>>,
    /// FOR-FR-UXLQ, MBW-FR-YSMC: the guard of the branch that needs the
    /// confirmation, on `main_branch_write_unconfirmed`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guard: Option<crate::git::write_guard::BranchWriteGuard>,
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

    /// FOR-FR-CIIC: the refusal of a merge, with the writes of the merge.
    pub fn with_writes(self, writes: Vec<crate::factory::orchestrator::model::MergeWrite>) -> Self {
        let mut merge = self.merge.unwrap_or_default();
        merge.writes = Some(writes);
        Self { merge: Some(merge), ..self }
    }

    /// FOR-FR-JWAH: the refusal names the item id of a new task.
    pub fn with_item_id(self, item_id: &str) -> Self {
        let mut merge = self.merge.unwrap_or_default();
        merge.item_id = Some(item_id.to_string());
        Self { merge: Some(merge), ..self }
    }

    /// FOR-FR-JWAH: the item id of a `link_failed` refusal.
    pub fn item_id(&self) -> Option<&str> {
        self.merge.as_ref()?.item_id.as_deref()
    }

    /// FOR-FR-CIIC: the writes of a merge refusal.
    pub fn writes(&self) -> Option<&[crate::factory::orchestrator::model::MergeWrite]> {
        self.merge.as_ref()?.writes.as_deref()
    }

    /// FOR-FR-UXLQ: the guard of a refused write.
    pub fn guard(&self) -> Option<&crate::git::write_guard::BranchWriteGuard> {
        self.merge.as_ref()?.guard.as_ref()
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
        // FOR-FR-UXLQ: the refusal of the write check carries its guard as
        // JSON after the code (GTC-FR-JWOL).
        let guard = (code == ERR_MAIN_BRANCH_WRITE_UNCONFIRMED)
            .then(|| reason.split_once(": "))
            .flatten()
            .and_then(|(_, json)| serde_json::from_str(json).ok());
        let merge = guard
            .map(|guard| Box::new(MergeRefusal { guard: Some(guard), ..MergeRefusal::default() }));
        Self { merge, ..Self::new(code, reason.to_string()) }
    }
}
