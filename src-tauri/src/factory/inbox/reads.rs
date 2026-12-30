//! DIB-FR-VUWC: the reads of the sources that the snapshot does not hold.
//! Each read answers the error kind where its source cannot be read, so the
//! adapter of that source contributes no item. A source that is not there
//! yet (no folder of plan proposals, no run record) is a source with nothing
//! in it, not a failure.

use std::collections::HashMap;

use tauri::{AppHandle, Runtime};

use crate::delivery::settings::DeliverySettings;
use crate::factory::hld::index::read_index;
use crate::factory::orchestrator::go::package::{kind_of_row, ticket_of_row};
use crate::factory::orchestrator::snapshot::Snapshot;
use crate::factory::orchestrator::status::latest_run;
use crate::fs::{FsError, RootFs};
use crate::graduation::{GraduationRun, GraduationRunState};
use crate::project::OpenProject as _;

use super::adapters::{live_question_of, run_ids_of, LiveQuestion, RunEntries};
use super::model::{
    DriftEntry, HunkFact, PackageFact, PlanProposalFact, WaitingDrift, WaitingRows,
};
use crate::map_plan::{MapPlanProposal, MapPlanRow, RowFields, RowState};

/// DIB-FR-OSKZ: each plan proposal of the project that holds a waiting row.
/// A file that does not read is skipped, as the plan proposals module does
/// (MPR-FR-RVRN): one damaged proposal never costs the author the rest. A
/// folder that does not read is a fault.
pub fn plan_proposals<R: Runtime>(
    app: &AppHandle<R>,
    snapshot: &Snapshot,
) -> Result<Vec<PlanProposalFact>, &'static str> {
    let state = app.open_project_state().ok_or("no_project")?;
    let store = state.require_store().map_err(|_| "no_store")?;
    let settings = crate::delivery::source::load_settings(&snapshot.root).ok();
    let mut found = proposals_in(&store, settings.as_ref(), &|row| over_in(snapshot, row))?;
    // DIB-FR-LREH: only where there is a proposal to name a source for.
    if !found.is_empty() {
        let sources = crate::factory::intake::reading::sources_by_thread(app);
        for proposal in &mut found {
            proposal.from = sources.get(&proposal.discussion_id).cloned();
        }
    }
    Ok(found)
}

/// DIB-FR-NPYY: why the work of a row is over, where it is.
fn over_in(snapshot: &Snapshot, row: &MapPlanRow) -> Option<String> {
    let gone = |task_id: &str| {
        let record = crate::tasks::task_record(&snapshot.root, task_id).ok()?;
        (record.status != crate::tasks::TaskStatus::Active)
            .then(|| format!("The task {} is not active any more.", record.name))
    };
    match &row.fields {
        RowFields::NewTask(fields) => {
            let item = fields.item.as_ref()?;
            let now = snapshot.view.items.iter().find(|i| i.item_id == item.id)?;
            (now.delivered_outside || now.status.is_finished())
                .then(|| format!("{} is done or dropped already.", item.name))
        }
        RowFields::ModifyTask(fields) => gone(&fields.task_id),
        RowFields::DropTask(fields) => gone(&fields.task_id),
        _ => None,
    }
}

/// Why the work of one row is over, where it is.
type Over<'a> = &'a dyn Fn(&MapPlanRow) -> Option<String>;

/// DIB-FR-HYGC.
pub fn waiting_requests<R: Runtime>(
    app: &AppHandle<R>,
) -> Result<Vec<crate::factory::intake::model::WaitingRequest>, &'static str> {
    crate::factory::intake::reading::waiting_requests(app).map_err(|_| "unreadable")
}

/// DIB-FR-QWEN. A project with no `synthesis` branch has none.
pub fn conflicts<R: Runtime>(
    app: &AppHandle<R>,
) -> Result<Option<super::model::WaitingConflicts>, &'static str> {
    use crate::synthesis_store::conflicts::desk::{Desk, ERR_NO_STORE};
    let desk = match Desk::open(app) {
        Ok(desk) => desk,
        Err(reason) if reason == ERR_NO_STORE => return Ok(None),
        Err(_) => return Err("unreadable"),
    };
    let ledger = desk.book.read().map_err(|_| "unreadable")?;
    let open: Vec<_> =
        ledger.conflicts.iter().filter(|c| c.is_open() && c.is_in(&desk.offset)).collect();
    let Some(since) = open.iter().map(|c| c.waiting.at.clone()).min() else { return Ok(None) };
    let others = open.iter().flat_map(|c| [&c.in_use, &c.waiting]).filter(|v| !v.you);
    let names: std::collections::BTreeSet<String> = others.map(|v| v.by.clone()).collect();
    let answered = |c: &&&crate::synthesis_store::conflicts::ledger::Conflict| {
        c.suggestion.as_ref().is_some_and(|s| s.answer.is_some())
    };
    Ok(Some(super::model::WaitingConflicts {
        entry: super::model::ConflictEntry {
            open: open.len(),
            suggested: open.iter().filter(answered).count(),
        },
        names: names.into_iter().filter(|name| !name.is_empty()).collect(),
        since,
    }))
}

pub(super) fn proposals_in(
    store: &RootFs,
    settings: Option<&DeliverySettings>,
    over: Over<'_>,
) -> Result<Vec<PlanProposalFact>, &'static str> {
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
        .map(|p| proposal_fact(&p, settings, over))
        .collect();
    out.sort_by(|a, b| a.created_at.cmp(&b.created_at).then(a.id.cmp(&b.id)));
    Ok(out)
}

/// The rows of `rows`, which all wait, as one decision.
fn waiting_rows(rows: &[&MapPlanRow], over: Over<'_>) -> WaitingRows {
    let whys: Vec<Option<String>> = rows.iter().map(|r| over(r)).collect();
    WaitingRows {
        keys: rows.iter().map(|r| r.key.clone()).collect(),
        basis: serde_json::to_string(&rows.iter().map(|r| &r.fields).collect::<Vec<_>>())
            .unwrap_or_default(),
        over: whys.into_iter().collect::<Option<Vec<_>>>().and_then(|w| w.into_iter().next()),
    }
}

/// Whether `row` makes the milestone of a row outside `package` that can still be
/// accepted.
fn others_need(proposal: &MapPlanProposal, package: &[&str], milestone: &str) -> bool {
    proposal.rows.iter().any(|r| {
        let names = match &r.fields {
            RowFields::CreateIssue(f) => f.milestone_row.as_deref() == Some(milestone),
            // Another row names it in its changes.
            RowFields::ModifyIssue(_) => serde_json::to_string(&r.fields)
                .is_ok_and(|text| text.contains(&format!("\"{milestone}\""))),
            _ => false,
        };
        names && r.state == RowState::Waiting && !package.contains(&r.key.as_str())
    })
}

/// DIB-FR-OSKZ, DIB-FR-UJNE: the packages of a proposal that hold a waiting row,
/// and its waiting rows outside each package.
fn proposal_fact(
    proposal: &MapPlanProposal,
    settings: Option<&DeliverySettings>,
    over: Over<'_>,
) -> PlanProposalFact {
    let waits = |r: &MapPlanRow| r.state == RowState::Waiting;
    let of = |r: &MapPlanRow| match &r.fields {
        RowFields::NewTask(f) => f.parent_row.clone(),
        _ => None,
    };
    let mut packages = Vec::new();
    let mut covered: Vec<&str> = Vec::new();
    for row in &proposal.rows {
        let RowFields::CreateIssue(feature) = &row.fields else { continue };
        let changes: Vec<&MapPlanRow> = proposal
            .rows
            .iter()
            .filter(|r| of(r).as_deref() == Some(row.key.as_str()) && r.state != RowState::Rejected)
            .collect();
        if changes.is_empty() || row.state == RowState::Rejected {
            continue;
        }
        covered.push(&row.key);
        covered.extend(changes.iter().map(|r| r.key.as_str()));
        covered.extend(feature.milestone_row.as_deref());
        if waits(row) || changes.iter().any(|r| waits(r)) {
            let mut own = vec![row];
            own.extend(&changes);
            let keys: Vec<&str> = own.iter().map(|r| r.key.as_str()).collect();
            // A new milestone goes with the last package that needs it.
            let milestone = feature.milestone_row.as_deref();
            own.extend(proposal.rows.iter().filter(|r| {
                milestone == Some(r.key.as_str()) && !others_need(proposal, &keys, &r.key)
            }));
            own.retain(|r| waits(r));
            packages.push(PackageFact {
                row_key: row.key.clone(),
                title: feature.title.clone(),
                feature_ids: feature.hld.clone().unwrap_or_default(),
                changes: changes.len(),
                makes: settings.and_then(|settings| kind_of_row(row, settings)),
                ticket: ticket_of_row(row),
                waiting: waiting_rows(&own, over),
            });
        }
    }
    let lone = |r: &&MapPlanRow| waits(r) && !covered.contains(&r.key.as_str());
    let loose: Vec<&MapPlanRow> = proposal.rows.iter().filter(lone).collect();
    PlanProposalFact {
        id: proposal.id.clone(),
        discussion_id: proposal.discussion_id.clone(),
        created_at: proposal.created_at.clone(),
        packages,
        loose: loose.first().map(|r| (r.title().to_string(), waiting_rows(&loose, over))),
        from: None,
    }
}

/// What the list reads of the tasks.
pub struct Tasks {
    /// DIB-FR-FSBB: the instant of each active task, by its id.
    pub instants: HashMap<String, String>,
    /// DIB-FR-HNCP: the ids of the archived tasks.
    pub archived: Vec<String>,
    /// DIB-FR-ZAAZ: the titles of the open plan items and of the active tasks.
    pub open_titles: Vec<String>,
}

pub fn tasks_and_titles(snapshot: &Snapshot) -> Tasks {
    let done = |id: &str| {
        snapshot
            .view
            .status(id)
            .is_some_and(crate::factory::orchestrator::model::ItemStatus::is_finished)
    };
    let mut open_titles: Vec<String> = snapshot
        .plan
        .document
        .items
        .iter()
        .filter(|i| {
            !i.kind.is_container() || i.kind == crate::flow_validation::model::Kind::Feature
        })
        .filter(|i| !done(&i.id))
        .map(|i| i.name.clone())
        .collect();
    let (mut instants, mut archived) = (HashMap::new(), Vec::new());
    for task in crate::tasks::list_tasks_impl(&snapshot.root).tasks {
        match task.status {
            crate::tasks::TaskStatus::Active => {
                open_titles.push(task.name.clone());
                instants.insert(task.id, task.updated_at);
            }
            crate::tasks::TaskStatus::Archived => archived.push(task.id),
            _ => {}
        }
    }
    Tasks { instants, archived, open_titles }
}

/// DIB-FR-EIXK: the pending proposals to the HLD files, with the count of hunks
/// that wait. DIB-FR-FSBB: each
/// hunk names the project-relative path of its HLD file, as the settings
/// give it. An HLD file that is there and does not read is a fault.
pub fn hld<R: Runtime>(
    app: &AppHandle<R>,
    snapshot: &Snapshot,
) -> Result<Vec<HunkFact>, &'static str> {
    use crate::project::OpenProject as _;
    let store = app.open_project_state().and_then(|project| project.require_store().ok());
    let Some(store) = store else { return Ok(Vec::new()) };
    let (index, unreadable) = read_index(&snapshot.root, &snapshot.settings);
    if !unreadable.is_empty() {
        return Err("unreadable");
    }
    let hunks = index
        .files
        .iter()
        .filter(|f| !f.missing)
        .filter_map(|f| {
            crate::prompt_proposals::pending_for(&store, &f.path).map(|p| HunkFact {
                waiting: p.counts.pending + p.counts.discussing,
                discussing: p.counts.discussing,
                basis: crate::prompt_proposals::pending_basis(&p),
                proposal_id: p.id,
                path: f.path.clone(),
                created_at: p.created_at,
                reason: crate::comments::without_spoken_tags(&p.rationale).into_owned(),
            })
        })
        .collect();
    Ok(hunks)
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

/// DIB-FR-PGHP, FBR-FR-HWAJ: the notes and the follow-ups of each run record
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

/// DIB-FR-UZID: the drift checks that hold an open difference or work to plan.
pub fn drift(snapshot: &Snapshot) -> Result<Vec<WaitingDrift>, &'static str> {
    use crate::factory::drift::model::DifferenceState;
    let file = crate::factory::drift::load(&snapshot.home).map_err(|_| "unreadable")?;
    let waiting = file.checks.iter().map(|check| WaitingDrift {
        check_id: check.id.clone(),
        title: check.request.split_whitespace().collect::<Vec<_>>().join(" "),
        entry: DriftEntry {
            open: check.open_counts(),
            to_plan: check.count_in(DifferenceState::ToPlan),
        },
        since: check.found_at.clone().unwrap_or_else(|| check.created_at.clone()),
    });
    Ok(waiting.filter(|check| check.entry.open.total() + check.entry.to_plan > 0).collect())
}
