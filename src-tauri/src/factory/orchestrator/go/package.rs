//! MPR-FR-SDHR, MPR-FR-GOKE: the rows of a package, as a Go reads them.

use tauri::{AppHandle, Runtime};

use crate::delivery::settings::DeliverySettings;
use crate::factory::error::ERR_UNKNOWN_ITEM;
use crate::factory::FactoryError;
use crate::flow_validation::model::Kind;
use crate::map_plan::{MapPlanError, MapPlanProposal, MapPlanRow, RowFields, RowState};

use super::model::{GoScope, PackageEdits};

pub fn from_map(error: MapPlanError) -> FactoryError {
    FactoryError::new(&error.code, error.message)
}

/// The rows of one package of a proposal.
pub struct Package {
    /// The proposal with the edits of the author over the rows of the package.
    pub proposal: MapPlanProposal,
    /// The keys of the rows, in proposal order, less the rejected changes. The
    /// milestone row that the feature row names is one of them.
    pub rows: Vec<String>,
    pub feature_row: String,
}

impl Package {
    pub fn row(&self, key: &str) -> Option<&MapPlanRow> {
        self.proposal.rows.iter().find(|r| r.key == key)
    }

    pub fn feature(&self) -> &MapPlanRow {
        self.row(&self.feature_row).expect("a package has its feature row")
    }

    /// FOR-FR-LPUN: the fingerprint of the feature row. A new milestone that the
    /// Go also creates is part of it.
    pub fn feature_fingerprint(&self) -> String {
        let own = row_fingerprint(self.feature());
        let milestone = self.rows.iter().filter_map(|key| self.row(key));
        let mut milestone = milestone.filter(|r| matches!(r.fields, RowFields::CreateMilestone(_)));
        match milestone.next() {
            None => own,
            Some(row) => {
                let both = format!("{own}:{}", row_fingerprint(row));
                crate::fs::sha256_bytes(both.as_bytes())
            }
        }
    }

    /// The change rows of the package, in proposal order.
    pub fn changes(&self) -> impl Iterator<Item = &MapPlanRow> {
        self.rows
            .iter()
            .filter_map(|key| self.row(key))
            .filter(|r| matches!(r.fields, RowFields::NewDraft(_)))
    }
}

/// The proposal of a package now, with no edit over it.
pub fn proposal_of<R: Runtime>(
    app: &AppHandle<R>,
    discussion_id: &str,
    proposal_id: &str,
) -> Result<MapPlanProposal, FactoryError> {
    crate::map_plan::list_proposals(app, discussion_id)
        .map_err(from_map)?
        .into_iter()
        .find(|p| p.id == proposal_id)
        .ok_or_else(|| FactoryError::new("proposal_not_found", "The proposal does not exist."))
}

/// MPR-FR-SDHR: the package whose feature is the row `row_key`.
pub fn package_of(
    mut proposal: MapPlanProposal,
    row_key: &str,
    edits: &[PackageEdits],
    settings: &DeliverySettings,
) -> Result<Package, FactoryError> {
    for edit in edits {
        let Some(at) = proposal.rows.iter().position(|r| r.key == edit.row_key) else { continue };
        if matches!(proposal.rows[at].state, RowState::Waiting) {
            proposal.rows[at].fields =
                crate::map_plan::edited_fields(&proposal.rows, at, &edit.edits)
                    .map_err(from_map)?;
        }
    }
    let feature = proposal.rows.iter().find(|r| r.key == row_key).filter(|r| {
        r.state != RowState::Rejected
            && matches!(&r.fields, RowFields::CreateIssue(f) if is_feature(f.issue_type.as_deref(), settings))
    });
    let Some(feature) = feature else {
        return Err(FactoryError::new(ERR_UNKNOWN_ITEM, "The proposal holds no such feature."));
    };
    let milestone = match &feature.fields {
        RowFields::CreateIssue(f) => f.milestone_row.clone(),
        _ => None,
    };
    let rows = proposal
        .rows
        .iter()
        .filter(|r| {
            r.key == row_key
                || milestone.as_ref() == Some(&r.key)
                || (r.state != RowState::Rejected
                    && matches!(&r.fields, RowFields::NewDraft(f) if f.parent_row.as_deref() == Some(row_key)))
        })
        .map(|r| r.key.clone())
        .collect();
    Ok(Package { rows, feature_row: row_key.to_string(), proposal })
}

fn is_feature(issue_type: Option<&str>, settings: &DeliverySettings) -> bool {
    issue_type.and_then(|name| crate::map_plan::kind_of_type(settings, name)) == Some(Kind::Feature)
}

/// The draft that an accepted change row made, or `None`.
pub fn made_draft(row: &MapPlanRow) -> Option<String> {
    row.result.as_ref()?.draft_id.clone()
}

/// FOR-FR-LPUN: the fingerprint of a row: the hash of what it proposes, with
/// the edits of the author.
pub fn row_fingerprint(row: &MapPlanRow) -> String {
    let text = serde_json::to_string(&row.fields).unwrap_or_default();
    crate::fs::sha256_bytes(text.as_bytes())
}

/// The parts of a package scope, or `None` for another scope.
pub fn parts(scope: &GoScope) -> Option<(&str, &str, &str, &[PackageEdits])> {
    match scope {
        GoScope::Package { discussion_id, proposal_id, row_key, edits } => {
            Some((discussion_id, proposal_id, row_key, edits))
        }
        _ => None,
    }
}
