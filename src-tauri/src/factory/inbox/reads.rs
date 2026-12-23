//! DIB-FR-VUWC: the reads of the sources that the snapshot does not hold.
//! Each read answers the error kind where its source cannot be read, so the
//! adapter of that source contributes no item. A source that is not there
//! yet (no folder of plan proposals, no run record) is a source with nothing
//! in it, not a failure.

use std::collections::HashMap;

use tauri::{AppHandle, Runtime};

use crate::factory::hld::analysis::{gaps, PlanView};
use crate::factory::hld::index::read_index;
use crate::factory::orchestrator::snapshot::Snapshot;
use crate::factory::orchestrator::status::latest_run;
use crate::fs::{FsError, RootFs};
use crate::graduation::{GraduationRun, GraduationRunState};
use crate::project::OpenProject as _;

use super::adapters::{live_question_of, run_ids_of, LiveQuestion, RunEntries};
use super::model::{GapFact, HunkFact, PlanProposalFact};

/// DIB-FR-OSKZ: each plan proposal of the project that holds a waiting row.
/// A file that does not read is skipped, as the plan proposals module does
/// (MPR-FR-RVRN): one damaged proposal never costs the author the rest. A
/// folder that does not read is a fault.
pub fn plan_proposals<R: Runtime>(
    app: &AppHandle<R>,
) -> Result<Vec<PlanProposalFact>, &'static str> {
    let state = app.open_project_state().ok_or("no_project")?;
    let store = state.require_store().map_err(|_| "no_store")?;
    proposals_in(&store)
}

pub(super) fn proposals_in(store: &RootFs) -> Result<Vec<PlanProposalFact>, &'static str> {
    let dir = crate::comments::map_proposals_dir(store).map_err(|_| "path")?;
    let entries = match store.list_dir(&dir) {
        Ok(entries) => entries,
        // No folder is no proposals: the first recording creates it.
        Err(FsError::NotFound { .. }) => return Ok(Vec::new()),
        Err(e) => return Err(e.kind_name()),
    };
    let mut out: Vec<PlanProposalFact> = entries
        .into_iter()
        .filter(|e| e.name.ends_with(".json"))
        .filter_map(|e| store.read_text(dir.join(&e.name)).ok())
        .filter_map(|text| serde_json::from_str::<crate::map_plan::MapPlanProposal>(&text).ok())
        .filter(|p| p.rows.iter().any(|r| r.state == crate::map_plan::RowState::Waiting))
        .map(|p| PlanProposalFact { id: p.id, created_at: p.created_at })
        .collect();
    out.sort_by(|a, b| a.created_at.cmp(&b.created_at).then(a.id.cmp(&b.id)));
    Ok(out)
}

/// DIB-FR-EIXK, DIB-FR-VTNS: the pending proposals to the HLD files, with
/// the count of hunks that wait, and the gap analysis. DIB-FR-FSBB: each
/// hunk names the project-relative path of its HLD file, as the settings
/// give it. An HLD file that is there and does not read is a fault.
pub fn hld<R: Runtime>(
    app: &AppHandle<R>,
    snapshot: &Snapshot,
) -> Result<(Vec<HunkFact>, GapFact), &'static str> {
    let (index, unreadable) = read_index(&snapshot.root, &snapshot.settings);
    if !unreadable.is_empty() {
        return Err("unreadable");
    }
    let facts = crate::factory::orchestrator::facts::OrchestratorFacts::of(snapshot);
    let found = gaps(
        &index,
        &PlanView { document: &snapshot.plan.document, states: &snapshot.plan.states },
        &facts,
        &crate::factory::hld::specs::list_specification_links(app, &snapshot.root),
    );
    let gap = GapFact {
        unplanned: found.unplanned,
        off_hld_specifications: found.off_hld_specifications.len(),
        changed: found.changed_since_planned.into_iter().map(|c| c.feature_id).collect(),
    };
    let hunks = index
        .files
        .iter()
        .filter(|f| !f.missing)
        .filter_map(|f| {
            crate::prompt_proposals::pending_for(&snapshot.root, &f.path).map(|p| HunkFact {
                waiting: p.counts.pending + p.counts.discussing,
                proposal_id: p.id,
                path: f.path.clone(),
                created_at: p.created_at,
            })
        })
        .collect();
    Ok((hunks, gap))
}

/// DIB-FR-VRDP: the open tool-form escalations, by run id. Only the latest
/// run of an item that is `working` or `reviewing` can hold one, so only
/// those records are read.
pub fn live_questions<R: Runtime>(
    app: &AppHandle<R>,
    snapshot: &Snapshot,
) -> Result<HashMap<String, LiveQuestion>, &'static str> {
    let active: Vec<String> = snapshot
        .view
        .items
        .iter()
        .filter_map(|item| latest_run(&snapshot.store, &item.item_id, &snapshot.runs))
        .filter(|(_, run)| {
            matches!(run.state, GraduationRunState::Working | GraduationRunState::Reviewing)
        })
        .map(|(id, _)| id)
        .collect();
    let mut out = HashMap::new();
    if active.is_empty() {
        return Ok(out);
    }
    let fs = crate::graduation::store_fs(app).map_err(|_| "no_store")?;
    let base = crate::graduation::store_base(app).map_err(|_| "no_store")?;
    for run_id in active {
        match fs.read_toml::<GraduationRun>(base.record(&run_id)) {
            Ok(run) => {
                if let Some(question) = live_question_of(&run) {
                    out.insert(run_id, question);
                }
            }
            // A run that has no record holds no escalation.
            Err(FsError::NotFound { .. }) => {}
            Err(e) => return Err(e.kind_name()),
        }
    }
    Ok(out)
}

/// DIB-FR-PGHP, DIB-FR-OTGI: the notes and the follow-ups of each run record
/// of each Factory item, by run id. Every run of the item counts, a
/// discarded run and the merge run included, because a note and a follow-up
/// outlive their run (RNF-FR-BTXR). A record that holds neither is left out.
pub fn run_entries<R: Runtime>(
    app: &AppHandle<R>,
    snapshot: &Snapshot,
) -> Result<HashMap<String, RunEntries>, &'static str> {
    let ids: Vec<String> = snapshot
        .view
        .items
        .iter()
        .flat_map(|item| run_ids_of(&snapshot.store, &item.item_id))
        .collect();
    let mut out = HashMap::new();
    if ids.is_empty() {
        return Ok(out);
    }
    let fs = crate::graduation::store_fs(app).map_err(|_| "no_store")?;
    let base = crate::graduation::store_base(app).map_err(|_| "no_store")?;
    for run_id in ids {
        if out.contains_key(&run_id) {
            continue;
        }
        match fs.read_toml::<GraduationRun>(base.record(&run_id)) {
            Ok(run) => {
                let entries = RunEntries::of(&run);
                if !entries.is_empty() {
                    out.insert(run_id, entries);
                }
            }
            // A run that has no record holds no note and no follow-up.
            Err(FsError::NotFound { .. }) => {}
            Err(e) => return Err(e.kind_name()),
        }
    }
    Ok(out)
}
