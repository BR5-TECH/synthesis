//! MPR-FR-SDHR, MPR-FR-GOKE: the rows of a package, as a Go reads them.

use tauri::{AppHandle, Runtime};

use crate::delivery::settings::DeliverySettings;
use crate::factory::error::ERR_UNKNOWN_ITEM;
use crate::factory::FactoryError;
use crate::flow_validation::model::Kind;
use crate::map_plan::{MapPlanError, MapPlanProposal, MapPlanRow, RowFields, RowState};

use super::super::snapshot::Snapshot;
use super::model::{GoScope, PackageEdits, PackageKind};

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
    /// The row of the feature, or of the defect.
    pub head_row: String,
    pub makes: PackageKind,
}

impl Package {
    pub fn row(&self, key: &str) -> Option<&MapPlanRow> {
        self.proposal.rows.iter().find(|r| r.key == key)
    }

    pub fn head(&self) -> &MapPlanRow {
        self.row(&self.head_row).expect("a package has its first row")
    }

    /// FOR-FR-LPUN, FOR-FR-GNME: the fingerprint of the first row. A new
    /// milestone that the Go also creates is part of it, and so is the task
    /// text of a defect, which has no line of its own.
    pub fn head_fingerprint(&self) -> String {
        let of_head = |r: &&MapPlanRow| match r.fields {
            RowFields::CreateMilestone(_) => true,
            RowFields::NewTask(_) => self.makes.is_single(),
            _ => false,
        };
        let own = row_fingerprint(self.head());
        let rows = self.rows.iter().filter_map(|key| self.row(key));
        rows.filter(of_head).fold(own, |all, row| {
            crate::fs::sha256_bytes(format!("{all}:{}", row_fingerprint(row)).as_bytes())
        })
    }

    /// FOR-FR-FQXE: the plan item of the ticket that the package takes, where the
    /// ticket was in the plan at the proposal.
    pub fn ticket_item(&self) -> Option<String> {
        let RowFields::CreateIssue(fields) = &self.head().fields else { return None };
        let ticket = fields.ticket.as_ref().filter(|t| t.in_plan)?;
        Some(crate::map_plan::PlanNumber::from(ticket.number).item_id())
    }

    /// The task rows of the package, in proposal order.
    pub fn changes(&self) -> impl Iterator<Item = &MapPlanRow> {
        self.rows
            .iter()
            .filter_map(|key| self.row(key))
            .filter(|r| matches!(r.fields, RowFields::NewTask(_)))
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

/// MPR-FR-SDHR: the package whose feature or defect is the row `row_key`.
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
    let head = proposal.rows.iter().find(|r| r.key == row_key);
    let head = head.filter(|r| r.state != RowState::Rejected);
    let makes = head.and_then(|r| kind_of_row(r, settings));
    let (Some(head), Some(makes)) = (head, makes) else {
        return Err(FactoryError::new(ERR_UNKNOWN_ITEM, "The proposal holds no such work."));
    };
    let milestone = match &head.fields {
        RowFields::CreateIssue(f) => f.milestone_row.clone(),
        _ => None,
    };
    let rows: Vec<String> = proposal
        .rows
        .iter()
        .filter(|r| {
            r.key == row_key
                || milestone.as_ref() == Some(&r.key)
                || (r.state != RowState::Rejected
                    && matches!(&r.fields, RowFields::NewTask(f) if f.parent_row.as_deref() == Some(row_key)))
        })
        .map(|r| r.key.clone())
        .collect();
    let package = Package { rows, head_row: row_key.to_string(), makes, proposal };
    // A defect with no task has nothing to start.
    if makes.is_single() && package.changes().next().is_none() {
        return Err(FactoryError::new(ERR_UNKNOWN_ITEM, "The proposal holds no such work."));
    }
    Ok(package)
}

/// MPR-FR-SDHR: what a package makes that has this row first, or `None` where
/// the row starts no package.
pub fn kind_of_row(row: &MapPlanRow, settings: &DeliverySettings) -> Option<PackageKind> {
    let RowFields::CreateIssue(fields) = &row.fields else { return None };
    let named = fields.issue_type.as_deref();
    let kind = match named {
        Some(name) => crate::map_plan::kind_of_type(settings, name),
        // PPT-FR-MADM: a ticket with no Type has the untyped choice as its kind.
        None => {
            fields.ticket.as_ref().and_then(|_| crate::tools::read_ticket::kind_of(settings, None))
        }
    };
    match kind? {
        Kind::Feature => Some(PackageKind::Feature),
        Kind::Defect => Some(PackageKind::Defect),
        Kind::Task if fields.ticket.is_some() => Some(PackageKind::Task),
        _ => None,
    }
}

/// The number of the ticket that a row takes into the plan.
pub fn ticket_of_row(row: &MapPlanRow) -> Option<u64> {
    let RowFields::CreateIssue(fields) = &row.fields else { return None };
    fields.ticket.as_ref().map(|t| t.number)
}

/// What the package of a scope makes, and the ticket that it takes, or two `None` for
/// another scope.
pub fn made_by<R: Runtime>(
    app: &AppHandle<R>,
    snapshot: &Snapshot,
    scope: &GoScope,
) -> Result<(Option<PackageKind>, Option<u64>), FactoryError> {
    let Some((discussion, proposal, row, _)) = parts(scope) else { return Ok((None, None)) };
    let settings = crate::delivery::source::load_settings(&snapshot.root)
        .map_err(FactoryError::from_delivery)?;
    let proposal = proposal_of(app, discussion, proposal)?;
    let row = proposal.rows.iter().find(|r| r.key == row);
    Ok((row.and_then(|r| kind_of_row(r, &settings)), row.and_then(ticket_of_row)))
}

/// The task that an accepted change row made, or `None`.
pub fn made_task(row: &MapPlanRow) -> Option<String> {
    row.result.as_ref()?.task_id.clone()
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
