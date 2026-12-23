//! The typed errors of the plan proposals (`MPR-map-plan-proposals.md`, Contract
//! surface) and the events and logs of the module.

use crate::project_scope::events::EmitToProject;
use serde_json::json;

use super::model::{MapPlanError, RowState};
use crate::logging::{Domain, BUFFER};

pub const ERR_NO_PROJECT_OPEN: &str = "no_project_open";
pub const ERR_PROPOSAL_NOT_FOUND: &str = "proposal_not_found";
pub const ERR_ROW_NOT_FOUND: &str = "row_not_found";
pub const ERR_ROW_DECIDED: &str = "row_decided";
pub const ERR_ROW_NOT_REJECTED: &str = "row_not_rejected";
pub const ERR_ROW_NOT_RETRYABLE: &str = "row_not_retryable";
pub const ERR_RETRY_FIRST: &str = "retry_first";
pub const ERR_NOTHING_FAILED: &str = "nothing_failed";
pub const ERR_REPREPARE_REQUESTED: &str = "reprepare_requested";
pub const ERR_PARENT_NOT_ACCEPTED: &str = "parent_not_accepted";
pub const ERR_PROPOSAL_OPEN: &str = "proposal_open";
pub const ERR_DRAFT_CREATE_FAILED: &str = "draft_create_failed";
/// MPR-FR-INZT: the draft is no unpublished change request any more, has a
/// task, or is held by a run.
pub const ERR_CHANGE_UNAVAILABLE: &str = "change_unavailable";
pub const ERR_DISCUSSION_NOT_FOUND: &str = "discussion_not_found";
pub const ERR_STORE_UNAVAILABLE: &str = "store_unavailable";
pub const ERR_NO_OPEN_PROPOSAL: &str = "no_open_proposal";
pub const ERR_KIND_CHANGED: &str = "kind_changed";
pub const ERR_KEY_TAKEN: &str = "key_taken";
pub const ERR_NO_ROW_LEFT: &str = "no_row_left";
pub const ERR_PARENT_WITHDRAWN: &str = "parent_withdrawn";
/// MPR-FR-MDEP.
pub const ERR_MILESTONE_NOT_ACCEPTED: &str = "milestone_not_accepted";
/// MPR-FR-MWDR.
pub const ERR_MILESTONE_WITHDRAWN: &str = "milestone_withdrawn";
/// MPR-FR-EDVL: an edit with a value that the row cannot take.
/// MPR-FR-NGSK, MPR-FR-EDVL.
pub const ERR_LABEL_UNKNOWN_CODE: &str = "label_unknown";
/// MPR-FR-GOHN, MPR-FR-EDVL.
pub const ERR_STATUS_UNKNOWN_CODE: &str = "status_unknown";
pub const ERR_FIELD_INVALID: &str = "field_invalid";
/// A stored row whose change cannot be read as a write.
pub const ERR_ROW_INVALID: &str = "row_invalid";
/// MPR-FR-VMXC: the source kind is not the one that the proposal recorded.
pub const ERR_SOURCE_CHANGED: &str = "source_changed";
/// MPR-FR-VMXC, DSR-FR-AECK: the source resolves to `none`.
pub const ERR_NO_DELIVERY_SOURCE: &str = "no_delivery_source";
/// MPR-FR-BUTS: the Flow after the row would not be valid.
pub const ERR_FLOW_INVALID: &str = "flow_invalid";
/// MPR-FR-MYEN: a changed field of the item is not the value before.
pub const ERR_CHANGED_ON_TRACKER: &str = "changed_on_tracker";
/// MPR-FR-MYEN: the item is gone.
pub const ERR_TRACKER_ITEM_NOT_FOUND: &str = "tracker_item_not_found";
/// MPR-FR-BUTS: the save path of PST-FR-10 refused the write of the Flow.
pub const ERR_FLOW_WRITE_FAILED: &str = "write_failed";

/// MPR-FR-SGYA: the Tauri event of a change of a proposal. Kebab-case, because
/// Tauri refuses a space in an event name at `emit`.
pub const MAP_PLAN_PROPOSALS_CHANGED: &str = "map-plan-proposals-changed";

pub fn error(code: &str, message: &str) -> MapPlanError {
    MapPlanError { code: code.to_string(), message: message.to_string() }
}

pub fn no_project() -> MapPlanError {
    error(ERR_NO_PROJECT_OPEN, "No project is open.")
}

pub fn store_unavailable() -> MapPlanError {
    error(ERR_STORE_UNAVAILABLE, "The store of the plan proposals is not available.")
}

/// MPR-FR-YLKL: the refusal of a row whose parent row is not accepted. The
/// message names the reason: `waiting`, `rejected`, or `failed`.
pub fn parent_not_accepted(reason: RowState) -> MapPlanError {
    let word = match reason {
        RowState::Waiting => "waiting",
        RowState::Rejected => "rejected",
        RowState::Failed => "failed",
        RowState::Accepted => "accepted",
    };
    error(ERR_PARENT_NOT_ACCEPTED, &format!("The parent row is {word}."))
}

/// MPR-FR-MDEP: the refusal of a row whose milestone row is not accepted.
pub fn milestone_not_accepted(reason: RowState) -> MapPlanError {
    let word = match reason {
        RowState::Waiting => "waiting",
        RowState::Rejected => "rejected",
        RowState::Failed => "failed",
        RowState::Accepted => "accepted",
    };
    error(ERR_MILESTONE_NOT_ACCEPTED, &format!("The milestone row is {word}."))
}

/// MPR-FR-SGYA: announce a change of a proposal of the discussion. A dropped
/// event costs a redraw, and the next read corrects it.
pub fn announce<R: tauri::Runtime>(app: &tauri::AppHandle<R>, discussion_id: &str) {
    let _ = app.emit_project(MAP_PLAN_PROPOSALS_CHANGED, json!({ "discussionId": discussion_id }));
}

/// MPR-FR-KZRN: one record of an operation. It names the operation, the
/// outcome, the row kind, and the typed error. It never carries a title, a
/// body, a label name, a draft name, or a token.
pub fn log_operation<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    refused: bool,
    operation: &str,
    outcome: &str,
    kind: &str,
    code: &str,
) {
    let fields = crate::log_fields! {
        "operation" => operation,
        "outcome" => outcome,
        "kind" => kind,
        "error" => code,
    };
    if refused {
        crate::logging::log_warn(
            app,
            &BUFFER,
            &[Domain::Backend],
            "map plan operation refused",
            fields,
        );
    } else {
        crate::logging::log_info(
            app,
            &BUFFER,
            &[Domain::Backend],
            "map plan operation done",
            fields,
        );
    }
}

/// MPR-FR-EDVL: the refusal of an edit. The message names the field and the
/// rule, never the value.
pub fn field_invalid(field: &str, reason: &str) -> MapPlanError {
    error(ERR_FIELD_INVALID, &format!("The edit of {field} is not valid: {reason}."))
}
