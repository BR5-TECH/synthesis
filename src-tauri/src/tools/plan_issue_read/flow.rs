//! The plan read tools for a `file` source (`PIR-plan-issue-read-tools.md`
//! PIR-FR-RBCZ, PIR-FR-ERTZ).
//!
//! The tools read the Flow file of the source from disk and contact no
//! network. A plan issue is each item that is not a milestone: its number is
//! its item id, its title its name, its body its description, and its state
//! the delivery state of `FDL-flow-delivery.md`. A Flow has no label, no
//! Status, no close reason, and no URL.

use std::collections::HashMap;

use super::milestones::{ListPlanMilestonesOutput, PlanMilestoneRowOut, DESCRIPTION_MAX_CHARS};
use super::{
    read_refusal, text_of, CatalogMilestoneOut, CatalogOut, ListPlanIssuesArgs,
    ListPlanIssuesOutput, PlanIssueRowOut, ReadPlanIssueOutput, SearchHitOut,
    SearchPlanIssuesOutput,
};
use crate::delivery::settings::DeliverySettings;
use crate::flow_delivery::ItemState;
use crate::flow_validation::model::{FlowDocument, Hierarchy, Item, Kind};
use crate::map_plan::flow_rows::{milestone_of, parent_issue_of, type_of_kind};
use crate::map_plan::{mapped_types, PlanNumber};
use crate::tools::plan_refusals::PlanRefusal;

/// The longest snippet of a search hit, in characters.
const SNIPPET_CHARS: usize = 160;

/// One read of a Flow plan: the document, the Type mapping, the delivery
/// state of each item, and the instant of the read.
pub struct FlowRead {
    pub doc: FlowDocument,
    pub settings: DeliverySettings,
    pub states: HashMap<String, ItemState>,
    pub read_at: String,
}

/// PIR-FR-RBCZ: the Flow plan where the source is a `file`, read from disk, or
/// `None` for a GitHub source. A Flow that is not valid is the refusal of a
/// plan that is not available.
pub async fn read<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
) -> Result<Option<FlowRead>, PlanRefusal> {
    let worker = app.clone();
    crate::delivery::source::off_thread(move || {
        let app = worker;
        let root = crate::delivery::source::project_root(&app)?;
        let (settings, resolved) = crate::delivery::source::resolve_local(&root)?;
        let crate::delivery::source::Resolved::File { flow_id } = resolved else {
            return Ok(None);
        };
        let doc = crate::delivery::source::publish::read_valid_flow(&root, &flow_id)?;
        let states = crate::flow_delivery::compute_delivery_state(
            &app,
            &root,
            &doc,
            &crate::flow_delivery::TrackerFacts::new(),
        )
        .items
        .into_iter()
        .map(|s| (s.item_id, s.state))
        .collect();
        Ok(Some(FlowRead { doc, settings, states, read_at: crate::notes::now_rfc3339() }))
    })
    .await
    .map_err(|e| {
        // A Flow that is not valid is a plan that is not available (MPR-FR-ZCAM).
        if e.code == crate::delivery::source::ERR_FLOW_INVALID {
            read_refusal(
                app,
                &crate::delivery::DeliveryError::new(
                    crate::delivery::source::ERR_NOT_GITHUB_SOURCE,
                    "The Flow is not valid.",
                ),
            )
        } else {
            read_refusal(app, &e)
        }
    })
}

/// The delivery state of an item as text, `not_started` where none is known.
fn state_of(plan: &FlowRead, id: &str) -> ItemState {
    plan.states.get(id).copied().unwrap_or(ItemState::NotStarted)
}

fn state_text(state: ItemState) -> String {
    serde_json::to_value(state)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default()
}

/// Whether a state is closed for a filter: `done` or `dropped`.
fn closed(state: ItemState) -> bool {
    matches!(state, ItemState::Done | ItemState::Dropped)
}

/// A filter `open` or `closed` on a delivery state.
fn state_matches(filter: Option<&str>, state: ItemState) -> bool {
    match filter {
        Some("open") => !closed(state),
        Some("closed") => closed(state),
        _ => true,
    }
}

/// PIR-FR-RBCZ: the plan issues, in the order of the document.
fn plan_issues(doc: &FlowDocument) -> impl Iterator<Item = &Item> {
    doc.items.iter().filter(|i| i.kind != Kind::Milestone)
}

fn row_of(plan: &FlowRead, item: &Item) -> PlanIssueRowOut {
    PlanIssueRowOut {
        number: item.id.as_str().into(),
        title: item.name.clone(),
        issue_type: type_of_kind(&plan.settings, item.kind),
        state: state_text(state_of(plan, &item.id)),
        close_reason: None,
        milestone: milestone_of(&plan.doc, &item.id).map(|m| m.name.clone()),
        parent: parent_issue_of(&plan.doc, item).map(|p| PlanNumber::from(p.id.as_str())),
        status: None,
    }
}

/// MPR-FR-MYVF, PIR-FR-DFKG: the catalog of a Flow plan: the milestone items
/// with their delivery state, the Types that map to a kind, no Status option,
/// and no label.
pub fn catalog(plan: &FlowRead) -> CatalogOut {
    CatalogOut {
        milestones: plan
            .doc
            .items
            .iter()
            .filter(|i| i.kind == Kind::Milestone)
            .map(|m| CatalogMilestoneOut {
                number: m.id.as_str().into(),
                title: m.name.clone(),
                state: state_text(state_of(plan, &m.id)),
            })
            .collect(),
        types: mapped_types(&plan.settings),
        statuses: Vec::new(),
        labels: Some(Vec::new()),
    }
}

/// PIR-FR-JPMU, PIR-FR-RBCZ: a page of the plan issues of a Flow. A filter on
/// a Status or a label matches no issue, because a Flow has neither.
pub fn list(
    plan: &FlowRead,
    args: &ListPlanIssuesArgs,
    limit: usize,
    offset: usize,
) -> ListPlanIssuesOutput {
    let state = text_of(&args.state).map(|s| s.to_lowercase());
    let issue_type = text_of(&args.issue_type);
    let milestone = text_of(&args.milestone);
    let none_match = text_of(&args.status).is_some() || text_of(&args.label).is_some();
    let parent = args.parent.as_ref().map(|p| p.as_id());
    let matching: Vec<PlanIssueRowOut> = plan_issues(&plan.doc)
        .filter(|_| !none_match)
        .filter(|i| state_matches(state.as_deref(), state_of(plan, &i.id)))
        .map(|i| row_of(plan, i))
        .filter(|r| issue_type.as_ref().is_none_or(|t| r.issue_type.as_ref() == Some(t)))
        .filter(|r| milestone.as_ref().is_none_or(|m| r.milestone.as_ref() == Some(m)))
        .filter(|r| {
            parent.as_ref().is_none_or(|p| r.parent.as_ref().and_then(PlanNumber::as_id) == Some(p))
        })
        .collect();
    ListPlanIssuesOutput {
        total: matching.len(),
        offset,
        read_at: plan.read_at.clone(),
        stale: false,
        issues: matching.into_iter().skip(offset).take(limit).collect(),
        catalog: (offset == 0).then(|| catalog(plan)),
    }
}

/// PIR-FR-APBD, PIR-FR-RBCZ: the plan issues whose name or description holds
/// every word of `query`, without case.
pub fn search(plan: &FlowRead, query: &str, limit: usize) -> SearchPlanIssuesOutput {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    let hits: Vec<SearchHitOut> = plan_issues(&plan.doc)
        .filter(|i| {
            let text =
                format!("{}\n{}", i.name, i.description.as_deref().unwrap_or("")).to_lowercase();
            words.iter().all(|w| text.contains(w))
        })
        .map(|i| SearchHitOut {
            row: row_of(plan, i),
            snippet: i.description.as_deref().unwrap_or("").chars().take(SNIPPET_CHARS).collect(),
        })
        .collect();
    SearchPlanIssuesOutput {
        total: hits.len(),
        read_at: plan.read_at.clone(),
        stale: false,
        issues: hits.into_iter().take(limit).collect(),
    }
}

/// PIR-FR-GYHA, PIR-FR-RBCZ: one plan issue in full, or `None` where `id`
/// names no plan issue. A Flow item has no label, no Status, and no URL.
pub fn read_issue(plan: &FlowRead, id: &str, body_max: usize) -> Option<ReadPlanIssueOutput> {
    let item = plan_issues(&plan.doc).find(|i| i.id == id)?;
    let row = row_of(plan, item);
    let body = item.description.clone().unwrap_or_default();
    let body_cut = body.chars().count() > body_max;
    let body = if body_cut { body.chars().take(body_max).collect() } else { body };
    let hierarchy = Hierarchy::new(&plan.doc.items);
    let sub_issues = hierarchy.children(&item.id).iter().map(|c| PlanNumber::from(*c)).collect();
    let blocked_by = plan
        .doc
        .edges
        .iter()
        .filter(|e| {
            e.to == item.id && e.edge_type == crate::flow_validation::model::EdgeType::Blocks
        })
        .map(|e| PlanNumber::from(e.from.as_str()))
        .collect();
    Some(ReadPlanIssueOutput {
        number: row.number,
        title: row.title,
        body,
        body_cut,
        issue_type: row.issue_type,
        state: row.state,
        close_reason: None,
        milestone: row.milestone,
        parent: row.parent,
        sub_issues,
        labels: Vec::new(),
        status: None,
        blocked_by,
        updated_at: String::new(),
        url: String::new(),
        stale: false,
        read_at: None,
    })
}

/// PIR-FR-ERTZ: the milestone items of a Flow, with the id in place of the
/// number, no URL, and the count of the open plan issues as the items under the
/// milestone that are not `done` or `dropped`.
pub fn milestones(
    plan: &FlowRead,
    state: Option<&str>,
    limit: usize,
    offset: usize,
) -> ListPlanMilestonesOutput {
    let hierarchy = Hierarchy::new(&plan.doc.items);
    let rows: Vec<PlanMilestoneRowOut> = plan
        .doc
        .items
        .iter()
        .filter(|i| i.kind == Kind::Milestone)
        .filter(|m| state_matches(state, state_of(plan, &m.id)))
        .map(|m| {
            let under: Vec<&Item> =
                plan_issues(&plan.doc).filter(|i| hierarchy.is_ancestor(&m.id, &i.id)).collect();
            let closed_count = under.iter().filter(|i| closed(state_of(plan, &i.id))).count();
            let description = m.description.clone().unwrap_or_default();
            let description_cut = description.chars().count() > DESCRIPTION_MAX_CHARS;
            PlanMilestoneRowOut {
                number: m.id.as_str().into(),
                title: m.name.clone(),
                description: if description_cut {
                    description.chars().take(DESCRIPTION_MAX_CHARS).collect()
                } else {
                    description
                },
                description_cut,
                due: m.due.clone(),
                state: state_text(state_of(plan, &m.id)),
                open_issues: (under.len() - closed_count) as u64,
                closed_issues: closed_count as u64,
                url: String::new(),
            }
        })
        .collect();
    ListPlanMilestonesOutput {
        total: rows.len(),
        offset,
        read_at: plan.read_at.clone(),
        stale: false,
        error: None,
        milestones: rows.into_iter().skip(offset).take(limit).collect(),
    }
}
