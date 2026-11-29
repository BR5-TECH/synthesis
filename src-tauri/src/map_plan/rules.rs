//! The rules that read a proposal: which rows are blocked (MPR-FR-YLKL) and
//! whether a discussion has an open row (MPR-FR-SBYA). Pure.

use super::model::{
    milestone_row_of, parent_row_of, BlockOn, MapPlanProposal, MapPlanRow, RowBlock, RowFields,
    RowState,
};

/// MPR-FR-YLKL, MPR-FR-MDEP: why the row at `at` cannot be accepted yet. A row
/// that names a parent row, or a milestone row, is blocked while that row is
/// `waiting`, `rejected`, or `failed`. The parent row decides first. A row that
/// is decided is not blocked.
pub fn block_of(rows: &[MapPlanRow], at: usize) -> Option<RowBlock> {
    let row = rows.get(at)?;
    if row.state != RowState::Waiting {
        return None;
    }
    let blocked_by = |key: Option<&str>, on: BlockOn| {
        let named = rows.iter().find(|r| Some(r.key.as_str()) == key)?;
        (named.state != RowState::Accepted).then(|| RowBlock {
            row_key: named.key.clone(),
            reason: named.state,
            on,
        })
    };
    blocked_by(parent_row_of(&row.fields), BlockOn::Parent)
        .or_else(|| blocked_by(milestone_row_of(&row.fields), BlockOn::Milestone))
}

/// MPR-FR-YLKL: the proposal with `blocked_by` computed for each row.
pub fn with_blocks(mut proposal: MapPlanProposal) -> MapPlanProposal {
    let blocks: Vec<Option<RowBlock>> =
        (0..proposal.rows.len()).map(|at| block_of(&proposal.rows, at)).collect();
    for (row, block) in proposal.rows.iter_mut().zip(blocks) {
        row.blocked_by = block;
    }
    proposal
}

/// MPR-FR-SBYA: whether any row of the proposals is `waiting`.
pub fn has_open_row(proposals: &[MapPlanProposal]) -> bool {
    proposals.iter().flat_map(|p| &p.rows).any(|r| r.state == RowState::Waiting)
}

/// The word for a row kind in a log record.
pub fn kind_name(fields: &RowFields) -> &'static str {
    match fields {
        RowFields::CreateIssue(_) => "create_issue",
        RowFields::ModifyIssue(_) => "modify_issue",
        RowFields::CreateMilestone(_) => "create_milestone",
        RowFields::ModifyMilestone(_) => "modify_milestone",
        RowFields::NewDraft(_) => "new_draft",
    }
}
