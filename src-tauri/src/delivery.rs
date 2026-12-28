//! The project's delivery: where the plan lives, and the per-machine state
//! around it.
//!
//! - [`settings`] is the model of the delivery settings
//!   (`DSR-delivery-source.md` DSR-FR-HOEW, DSR-FR-ZJMC). The project-public
//!   store keeps them (`crate::project_settings::delivery_settings`,
//!   PSS-FR-KZGG).
//! - [`source`] resolves the delivery source and moves the plan between its
//!   homes (`DSR-delivery-source.md`).
//! - [`github`] reads and writes the plan of a GitHub Project
//!   (`GDP-github-delivery-plan.md`).
//! - [`machine_state`] is the per-machine state of
//!   `DMS-delivery-machine-state.md`: the layout of each plan, the overlay of
//!   a GitHub plan, and the publish journal of a Flow file. All of it is in the
//!   repository store (`RMS-repository-machine-storage.md` RMS-FR-OCPB), so
//!   Git never sees it.

use serde::Serialize;

use crate::flow_validation::ValidationReport;

pub mod github;
pub mod machine_state;
pub mod plan_file;
pub mod plan_watch;
pub mod settings;
pub mod source;

/// RMS-FR-OCPB: the folder of the repository store that holds the delivery
/// records.
pub const DELIVERY_DIRNAME: &str = "delivery";

/// DMS-FR-IHML: no project is open.
pub const ERR_NO_PROJECT_OPEN: &str = "no_project_open";
/// DMS-FR-IHML, RMS-FR-HAJC: the repository store is not available.
pub const ERR_STORE_UNAVAILABLE: &str = crate::repository_store::ERR_STORE_UNAVAILABLE;
/// DMS-FR-TJSJ: a scope, a position, or a size that is not valid.
pub const ERR_INVALID_LAYOUT: &str = "invalid_layout";
/// DMS-FR-TICX: a scope or a status of a view that is not valid.
pub const ERR_INVALID_VIEW: &str = "invalid_view";
/// DMS-FR-QFEA: an overlay that breaks a field rule of FGV.
pub const ERR_INVALID_OVERLAY: &str = "invalid_overlay";

/// The typed error of the delivery operations (DMS, and later DSR and GDP).
/// The serde form is the frontend's `DeliveryError` of `src/types/delivery.ts`.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeliveryError {
    pub code: String,
    pub message: String,
    /// The violations of a refused document or overlay.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub report: Option<ValidationReport>,
    /// DSR-FR-ULON, GDP-FR-MSVS: the tracker items a failed call created.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub created_urls: Option<Vec<String>>,
    /// GDP-FR-MSVS, GDP-FR-WIJB: why an edit stopped and what it wrote
    /// before. Boxed, so the error stays small. In process only.
    #[serde(skip)]
    pub stop: Option<Box<EditStop>>,
    /// GDP-FR-GBDF: for `changed_on_tracker` of one field, the value that the
    /// tracker holds now. Boxed, so the error stays small.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub conflict: Option<Box<FieldConflict>>,
}

/// GDP-FR-GBDF: the value of a field on the tracker, or `None` where the field
/// is empty.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct FieldConflict {
    pub current: Option<String>,
    /// MPR-FR-RTGH: the field of a proposal row, in process only.
    #[serde(skip)]
    pub field: Option<String>,
}

/// GDP-FR-MSVS, GDP-FR-WIJB: why an edit of several writes stopped, and what
/// it wrote before it stopped.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EditStop {
    /// The code of the error that stopped a `partial_edit`.
    pub cause: Option<String>,
    /// What an issue edit wrote before it stopped.
    pub partial: Option<crate::delivery::github::edits::PartialWrite>,
}

impl DeliveryError {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.to_string(),
            message: message.into(),
            report: None,
            created_urls: None,
            stop: None,
            conflict: None,
        }
    }

    /// GDP-FR-MSVS: the code of the error that stopped a `partial_edit`.
    pub fn cause(&self) -> Option<&str> {
        self.stop.as_ref().and_then(|s| s.cause.as_deref())
    }

    pub fn set_cause(&mut self, cause: String) {
        self.stop.get_or_insert_with(Box::default).cause = Some(cause);
    }

    /// GDP-FR-WIJB: what an issue edit wrote before it stopped.
    pub fn set_partial(&mut self, partial: crate::delivery::github::edits::PartialWrite) {
        self.stop.get_or_insert_with(Box::default).partial = Some(partial);
    }

    pub fn take_partial(&mut self) -> Option<crate::delivery::github::edits::PartialWrite> {
        self.stop.as_mut().and_then(|s| s.partial.take())
    }

    pub fn no_project() -> Self {
        Self::new(ERR_NO_PROJECT_OPEN, "No project is open.")
    }

    pub fn store_unavailable() -> Self {
        Self::new(ERR_STORE_UNAVAILABLE, "The machine store of this repository is not available.")
    }

    pub fn with_report(mut self, report: ValidationReport) -> Self {
        self.report = Some(report);
        self
    }
}

/// DMS-FR-IHML: the repository store of the open project, or the typed
/// refusal. No project is `no_project_open`; a store that cannot be resolved
/// or created is `store_unavailable`.
pub fn machine_store(
    project: &crate::project::ProjectState,
) -> Result<crate::fs::RootFs, DeliveryError> {
    if project.root().is_none() {
        return Err(DeliveryError::no_project());
    }
    project.require_store().map_err(|_| DeliveryError::store_unavailable())
}
