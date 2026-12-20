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
}

impl FactoryError {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Self { code: code.to_string(), message: message.into(), key: None, report: None }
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
}
