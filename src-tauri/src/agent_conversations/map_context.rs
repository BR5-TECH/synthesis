//! The material of a Map turn (AGC-FR-UOPJ, MPR-FR-PMLX, MPR-FR-NXDX).
//!
//! The builder of the `map` kind emits one `map_context` section. It holds
//! the focus of the turn and the rows of the plan proposals of the discussion.
//! It is pure over its roots, as the other builders are. The dispatch path
//! then adds the short summary of the delivery plan, because the summary needs
//! the application handle (see [`extend_map_material`]). The summary is read
//! from the read cache of the GitHub plan and makes no request.

use super::*;
use crate::comments::{Attachment, MapNodeRef};
use crate::delivery::github::plan::BuiltPlan;
use crate::flow_validation::model::{Hierarchy, Kind};

/// The most milestones the plan summary names. A plan with more is cut and says so.
const SUMMARY_MILESTONES_MAX: usize = 30;

/// MPR-FR-PMLX: what a turn of a Map thread is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Focus<'a> {
    /// One node of the Map.
    Node(&'a MapNodeRef),
    /// No node: the whole Map.
    WholeMap,
}

/// MPR-FR-PMLX: the focus of the turn that `trigger_comment_id` starts.
///
/// It is the node reference of the latest **human** comment that carries one,
/// else the node reference of the thread, else the whole Map. Only the comments
/// up to the trigger count, as in the history. A trigger that the thread does
/// not hold counts every comment.
pub(crate) fn focus_of<'a>(discussion: &'a Discussion, trigger_comment_id: &str) -> Focus<'a> {
    let upto = discussion
        .comments
        .iter()
        .position(|c| c.id == trigger_comment_id)
        .map_or(discussion.comments.len(), |at| at + 1);
    let from_comment = discussion.comments[..upto]
        .iter()
        .rev()
        .filter(|c| matches!(c.author, Participant::Human { .. }))
        .find_map(|c| {
            c.attachments.iter().find_map(|a| match a {
                Attachment::MapNode { node } => Some(node),
                _ => None,
            })
        });
    match from_comment.or(discussion.map_node.as_ref()) {
        Some(node) => Focus::Node(node),
        None => Focus::WholeMap,
    }
}

/// A node reference as one line of text, for the focus and for the history.
pub(crate) fn node_line(node: &MapNodeRef) -> String {
    format!(
        "[focus: {} {} \"{}\" (id {})]",
        node.lens.as_str(),
        node.kind.as_str(),
        node.label,
        node.id
    )
}

/// MPR-FR-NXDX: what a row is about, in a few words. The text is the agent's
/// own, from the row it recorded.
fn row_subject(fields: &crate::map_plan::RowFields) -> String {
    use crate::map_plan::RowFields;
    match fields {
        // MPR-FR-CPGZ.
        RowFields::CreateIssue(f) => match &f.ticket {
            Some(ticket) => format!("takes ticket #{} \"{}\"", ticket.number, f.title),
            None => format!("new issue \"{}\"", f.title),
        },
        RowFields::ModifyIssue(f) => format!("change to issue {} \"{}\"", f.number, f.title),
        RowFields::CreateMilestone(f) => format!("new milestone \"{}\"", f.title),
        RowFields::ModifyMilestone(f) => {
            format!("change to milestone {} \"{}\"", f.number, f.title)
        }
        // MPR-FR-OUMM: a new task of a package names the row of its feature.
        RowFields::NewTask(f) => match &f.parent_row {
            Some(row) => format!("new task \"{}\" of the feature of row {row}", f.name),
            None => format!("new task \"{}\"", f.name),
        },
        RowFields::ModifyTask(f) => format!("update of task {} \"{}\"", f.task_id, f.name),
        RowFields::DropTask(f) => format!("drop of task {} \"{}\"", f.task_id, f.name),
    }
}

/// MPR-FR-NXDX: one line for each row of the plan proposals of the discussion,
/// with the state of the row, so the agent knows what the author decided.
///
/// The lines come from the Map folder of `roots.store`, oldest proposal first.
/// Each line holds the row key, what the row is, its state, the issue number
/// or the task of an accepted row, the typed error of a failed row, and the
/// reason that a waiting row is blocked.
pub(crate) fn proposal_rows_summary(roots: Roots<'_>, discussion_id: &str) -> Vec<String> {
    use crate::map_plan::RowState;
    let state_word = |state: RowState| match state {
        RowState::Waiting => "waiting",
        RowState::Accepted => "accepted",
        RowState::Rejected => "rejected",
        RowState::Failed => "failed",
    };
    let mut lines = Vec::new();
    for (index, proposal) in
        crate::map_plan::proposals_in(roots.store, discussion_id).iter().enumerate()
    {
        for row in &proposal.rows {
            let mut line = format!(
                "proposal {} row \"{}\": {}: {}",
                index + 1,
                row.key,
                row_subject(&row.fields),
                state_word(row.state)
            );
            // MPR-FR-CPGZ: an accepted row names what it made, so a later
            // turn can name the new issue as a parent.
            if row.state == RowState::Accepted {
                let result = row.result.as_ref();
                match (&row.fields, result.and_then(|r| r.issue_number.clone())) {
                    (crate::map_plan::RowFields::NewTask(_), _) => {
                        match result.and_then(|r| r.task_id.as_deref()) {
                            Some(id) => line.push_str(&format!(" (task created, id {id})")),
                            None => line.push_str(" (task created)"),
                        }
                    }
                    // MPR-FR-HXPF.
                    (crate::map_plan::RowFields::ModifyTask(_), _) => {
                        line.push_str(" (task updated)")
                    }
                    (crate::map_plan::RowFields::DropTask(_), _) => {
                        line.push_str(" (task archived)")
                    }
                    (
                        crate::map_plan::RowFields::CreateMilestone(_)
                        | crate::map_plan::RowFields::ModifyMilestone(_),
                        _,
                    ) => {
                        if let Some(number) = result.and_then(|r| r.milestone_number.clone()) {
                            line.push_str(&format!(" (milestone {number})"));
                        }
                    }
                    (_, Some(number)) => line.push_str(&format!(" (issue #{number})")),
                    _ => {}
                }
            }
            // MPR-FR-CPGZ: the row shows the applied values and the mark
            // `edited`, with the names of the fields, never their text.
            if let Some(names) = row.result.as_ref().and_then(|r| r.edited_fields.as_ref()) {
                line.push_str(&format!(" (edited: {})", names.join(", ")));
            }
            if row.state == RowState::Accepted
                && row
                    .result
                    .as_ref()
                    .and_then(|r| r.applied_changes.as_ref())
                    .is_some_and(Vec::is_empty)
            {
                line.push_str(" (no change applied)");
            }
            if let Some(error) = &row.error {
                line.push_str(&format!(" (error {})", error.code));
            }
            if let Some(block) = &row.blocked_by {
                let on = match block.on {
                    crate::map_plan::BlockOn::Parent => "",
                    crate::map_plan::BlockOn::Milestone => " milestone",
                };
                line.push_str(&format!(
                    " (blocked: row \"{}\"{on} is {})",
                    block.row_key,
                    state_word(block.reason)
                ));
            }
            lines.push(line);
        }
    }
    lines
}

/// AGC-FR-UOPJ: the `map_context` section of a Map thread. It holds the short
/// summary of the delivery plan, which [`extend_map_material`] adds. The focus
/// and the rows of the plan proposals change from turn to turn, so they are in
/// `discussion_state` (see [`map_state_text`]).
pub(super) fn map_context_section(discussion: &Discussion) -> InputSection {
    let attributes = vec![("thread_id".to_string(), discussion.id.clone())];
    section(TAG_MAP_CONTEXT, attributes, MAP_CONTEXT_LINE.to_string())
}

/// The first line of the `map_context` section.
pub(super) const MAP_CONTEXT_LINE: &str = "This thread discusses the Map of the delivery plan.";

/// AGC-FR-UOPJ, MPR-FR-PMLX, MPR-FR-NXDX: the part of `discussion_state` of a
/// Map turn: its focus, and the state of each row of the plan proposals of the
/// discussion.
pub(super) fn map_state_text(
    roots: Roots<'_>,
    discussion: &Discussion,
    trigger_comment_id: &str,
) -> String {
    let mut body = match focus_of(discussion, trigger_comment_id) {
        Focus::Node(node) => format!(
            "Focus: the {} {} \"{}\" (id {}).",
            node.lens.as_str(),
            node.kind.as_str(),
            node.label,
            node.id
        ),
        Focus::WholeMap => "Focus: the whole Map.".to_string(),
    };
    body.push_str("\n\n");
    body.push_str(&proposal_rows_text(
        PROPOSALS_HEADING,
        &proposal_rows_summary(roots, &discussion.id),
    ));
    body
}

/// The heading of the rows of the plan proposals in `discussion_state`.
const PROPOSALS_HEADING: &str = "Plan proposals of this discussion:";

/// MPR-FR-NXDX: the rows of the plan proposals under their heading, one line
/// each, or `none`. Pure.
fn proposal_rows_text(heading: &str, rows: &[String]) -> String {
    let mut body = format!("{heading}\n");
    if rows.is_empty() {
        body.push_str("none\n");
    }
    for row in rows {
        body.push_str(&format!("- {row}\n"));
    }
    body
}

/// MPR-FR-VYPE: the part of `discussion_state` of a turn of a discussion that
/// is not a Map thread: the rows of the plan proposals of the discussion, or
/// `None` where the discussion holds no proposal.
///
/// Each proposal posts a comment with a `map_plan_proposal` attachment in its
/// discussion, so a discussion with no such comment holds no proposal, and the
/// proposals folder is not read for it.
pub(super) fn proposal_state_text(roots: Roots<'_>, discussion: &Discussion) -> Option<String> {
    let announced = discussion.comments.iter().any(|c| {
        c.attachments
            .iter()
            .any(|a| matches!(a, crate::comments::Attachment::MapPlanProposal { .. }))
    });
    if !announced {
        return None;
    }
    let rows = proposal_rows_summary(roots, &discussion.id);
    (!rows.is_empty()).then(|| proposal_rows_text(PROPOSALS_HEADING, &rows))
}

/// MPR-FR-NXDX: the short summary of a plan, as text. Pure.
///
/// It names each milestone with the count of open and closed plan issues under
/// it, the issues in no milestone, and the Types that map to no plan kind.
pub(super) fn plan_summary_text(plan: &BuiltPlan) -> String {
    let hierarchy = Hierarchy::new(&plan.document.items);
    let mut milestones: Vec<(&str, &str, usize, usize)> = plan
        .document
        .items
        .iter()
        .filter(|item| item.kind == Kind::Milestone)
        .map(|item| (item.id.as_str(), item.name.as_str(), 0, 0))
        .collect();
    let (mut loose_open, mut loose_closed) = (0usize, 0usize);
    for facts in plan.tracker.iter().filter(|f| f.reference.kind == "issue") {
        let closed = facts.state == "closed";
        let owner = hierarchy
            .ancestors(&facts.item_id)
            .into_iter()
            .find(|ancestor| hierarchy.kind(ancestor) == Some(Kind::Milestone));
        let slot = owner.and_then(|id| milestones.iter_mut().find(|m| m.0 == id));
        match (slot, closed) {
            (Some(m), true) => m.3 += 1,
            (Some(m), false) => m.2 += 1,
            (None, true) => loose_closed += 1,
            (None, false) => loose_open += 1,
        }
    }
    let mut out = String::from(
        "\n\nDelivery plan summary (from the last read of GitHub, which can be older than GitHub):\n",
    );
    if milestones.is_empty() {
        out.push_str("Milestones: none\n");
    } else {
        out.push_str(&format!("Milestones: {}\n", milestones.len()));
        for (id, name, open, closed) in milestones.iter().take(SUMMARY_MILESTONES_MAX) {
            out.push_str(&format!(
                "- {id} \"{name}\": {open} open issues, {closed} closed issues\n"
            ));
        }
        if milestones.len() > SUMMARY_MILESTONES_MAX {
            out.push_str(&format!(
                "- and {} more milestones\n",
                milestones.len() - SUMMARY_MILESTONES_MAX
            ));
        }
    }
    out.push_str(&format!(
        "Issues in no milestone: {loose_open} open issues, {loose_closed} closed issues\n"
    ));
    if !plan.notices.unmapped_types.is_empty() {
        let types: Vec<String> = plan
            .notices
            .unmapped_types
            .iter()
            .map(|t| {
                format!("{} ({} issues)", t.type_name.as_deref().unwrap_or("no Type"), t.count)
            })
            .collect();
        out.push_str(&format!("Types with no plan kind (not in the plan): {}\n", types.join(", ")));
    }
    out
}

/// MPR-FR-NXDX, AGC-FR-UOPJ: add the plan summary to the `map_context` section.
///
/// It reads the read cache of the GitHub plan (`GDP-github-delivery-plan.md`
/// GDP-FR-LKXA) and makes no request. Where the delivery source is not a GitHub
/// Project, or no read is cached, it adds nothing. The text counts against the
/// bound of the section, and a section that was cut gets none.
pub(super) fn extend_map_material<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    roots: Roots<'_>,
    budget: &DocumentBudget,
    sections: &mut [InputSection],
) {
    let Some(section) = sections.iter_mut().find(|s| s.tag == TAG_MAP_CONTEXT) else { return };
    let Some(plan) = crate::delivery::github::cached_delivery_plan(app, roots.worktree) else {
        logging::log_debug(
            app,
            &logging::BUFFER,
            &[Domain::Ai],
            "map plan summary not added",
            log_fields! { "reason" => "no cached github plan" },
        );
        return;
    };
    let extra = plan_summary_text(&plan);
    let added = super::flow_context::append_within(section, &extra, budget.bound_chars());
    logging::log_debug(
        app,
        &logging::BUFFER,
        &[Domain::Ai],
        "map plan summary for a turn",
        log_fields! { "items" => plan.document.items.len(), "added" => added },
    );
}
