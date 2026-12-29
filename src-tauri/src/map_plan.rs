//! The plan proposals of the Map discussions (`MPR-map-plan-proposals.md`).
//!
//! An agent in a Map discussion records a proposal of rows. The author decides
//! each row on its own. Nothing reaches GitHub, and no task is created, before
//! the author accepts the row that does it. A rejected row can be reopened, and
//! where a row failed because the issue changed on GitHub, the module asks the
//! agent to propose again. While a proposal is open, the agent can update it:
//! change, add, and withdraw rows.

mod applying;
pub mod catalog;
mod commands;
mod deciding;
mod edits;
mod errors;
mod fingerprints;
mod flow_apply;
pub mod flow_rows;
pub mod follow_up;
mod model;
pub mod owner;
mod plan_number;
mod recording;
mod reprepare;
mod rules;
mod store;
mod task_rows;
mod ticket;
mod updating;

#[cfg(test)]
mod tests;

pub use commands::*;
pub use deciding::{
    accept_row, accept_row_in_go, accept_row_with_edits, made_item, reject_row, reject_rows,
    reopen_row, request_reprepare, retry_row,
};
pub use edits::{edited_fields, RowEdits};
pub use errors::MAP_PLAN_PROPOSALS_CHANGED;
pub use fingerprints::{
    fingerprint_of, read_fingerprints, write_fingerprints, FingerprintRecord, ReferenceFingerprint,
};
pub use flow_rows::{field_value, kind_of_type, mapped_types, type_of_kind};
pub use follow_up::follow_up_of;
pub use model::*;
pub use owner::{ProposalDiscussion, ProposalOwner};
pub use recording::*;
#[cfg(test)]
pub use reprepare::{DispatchSeam, TurnRequest};
pub use rules::retryable_failure;
pub use updating::{apply_updates, read_open_proposal, update_map_plan_proposal, MapPlanUpdate};
