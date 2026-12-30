//! `RCN-reconcile.md`: the Reconcile stage of the Factory. After each Factory
//! merge, a reconcile pass compares the delivered work with the HLD and lists
//! **findings**. The agent of the `reconcile` slot proposes HLD hunks, and the
//! author decides each one. Reconcile writes no HLD file, no plan item, no
//! edge, and no approval (RCN-FR-VKUG).
//!
//! The pending merges, the running pass, and the findings are one file in the
//! Factory folder of the project, beside the Factory state (RCN-FR-FUYK). The
//! file holds ids, hashes, and instants, and no HLD text, no proposal text,
//! and no item name.

pub mod model;
mod pass;

#[cfg(test)]
mod tests;

use std::sync::{Arc, Mutex};

use tauri::{AppHandle, Runtime};

use crate::factory::orchestrator::effects::FactoryEffects;
use crate::factory::orchestrator::oplog::Op;
use crate::factory::orchestrator::store::{home, lock_for, FactoryHome};
use crate::factory::FactoryError;
use crate::logging::LogBuffer;
use crate::project_scope::events::EmitToProject as _;

use model::{Evidence, FindingsChanged, ReconcileFile, StoredFinding};
pub use model::{Finding, FindingKind, Findings, ReconcileStart};
pub use pass::{note_hld_proposal, on_turn_ended, sees_entries, start_pass};

/// RCN-FR-YMXX: `"reconcile findings changed"`.
pub const RECONCILE_FINDINGS_CHANGED: &str = "reconcile-findings-changed";
/// RCN contract surface.
pub const ERR_FINDING_NOT_FOUND: &str = "finding_not_found";
/// RCN-FR-OMRR.
pub const ERR_NOT_DISMISSABLE: &str = "not_dismissable";

const RECONCILE_FILE: &str = "reconcile.json";
const RECONCILE_VERSION: u32 = 1;

fn file_path(home: &FactoryHome) -> std::path::PathBuf {
    home.dir.path().join(RECONCILE_FILE)
}

fn lock(home: &FactoryHome) -> Arc<Mutex<()>> {
    lock_for(&format!("reconcile:{}", home.project_key))
}

/// RCN-FR-FUYK: the stored Reconcile state. No file is the empty state.
pub fn load(home: &FactoryHome) -> Result<ReconcileFile, FactoryError> {
    let path = file_path(home);
    if !home.dir.is_file(&path) {
        return Ok(ReconcileFile::default());
    }
    let text = home.dir.read_text(&path).map_err(|_| FactoryError::state_unavailable())?;
    serde_json::from_str(&text).map_err(|_| FactoryError::state_unavailable())
}

/// Read, change, and write the Reconcile state under its lock. A change that
/// returns an error writes nothing.
pub fn update<T>(
    home: &FactoryHome,
    change: impl FnOnce(&mut ReconcileFile) -> Result<T, FactoryError>,
) -> Result<T, FactoryError> {
    let lock = lock(home);
    let _held = lock.lock().unwrap_or_else(|p| p.into_inner());
    let mut state = load(home)?;
    let before = state.clone();
    let out = change(&mut state)?;
    if state != before {
        state.version = RECONCILE_VERSION;
        let text =
            serde_json::to_string_pretty(&state).map_err(|_| FactoryError::state_unavailable())?;
        home.dir
            .write_text_atomic(file_path(home), &text)
            .map_err(|_| FactoryError::state_unavailable())?;
    }
    Ok(out)
}

/// PCP-FR-01: the store that holds the proposals of the open project.
pub(in crate::factory) fn proposal_store<R: Runtime>(
    app: &AppHandle<R>,
) -> Option<crate::fs::RootFs> {
    use crate::project::OpenProject as _;
    app.open_project_state()?.require_store().ok()
}

/// RCN-FR-MYZI: whether a finding is open. An `hld_hunk` finding is open
/// while its proposal waits for a decision on a hunk.
fn is_open<R: Runtime>(app: &AppHandle<R>, finding: &StoredFinding) -> bool {
    if finding.closed || finding.kind == FindingKind::InSync {
        return false;
    }
    if finding.kind != FindingKind::HldHunk {
        return true;
    }
    let Some(proposal) = &finding.proposal_ref else { return false };
    let Some(store) = proposal_store(app) else { return false };
    crate::prompt_proposals::read_proposal(&store, &proposal.proposal_id)
        .is_ok_and(|p| p.state == crate::prompt_proposals::PromptProposalState::Pending)
}

/// The evidence of a finding, with the answers of the decision ledger of its
/// run read now.
fn evidence_of<R: Runtime>(app: &AppHandle<R>, finding: &StoredFinding) -> Evidence {
    let answers = finding
        .run_id
        .as_deref()
        .and_then(|id| crate::graduation::load_run(app, id).ok())
        .map(|run| crate::factory::run_facts::answers_of(&run))
        .unwrap_or_default();
    Evidence {
        commits: finding.commits.clone(),
        run_id: finding.run_id.clone(),
        has_proof: finding.has_proof,
        answers,
    }
}

/// RCN-FR-GKGH: the open findings of `state`, in the order of the list.
pub fn open_findings<R: Runtime>(app: &AppHandle<R>, state: &ReconcileFile) -> Vec<Finding> {
    let mut out: Vec<Finding> = state
        .findings
        .iter()
        .filter(|f| is_open(app, f))
        .map(|f| Finding {
            id: f.id.clone(),
            kind: f.kind,
            feature_id: f.feature_id.clone(),
            item_ids: f.item_ids.clone(),
            evidence: evidence_of(app, f),
            proposal_ref: f.proposal_ref.clone(),
            merged_at: f.merged_at.clone(),
        })
        .collect();
    model::sort_findings(&mut out);
    out
}

/// RCN-FR-YMXX: emit `"reconcile findings changed"` with the count of open
/// findings and whether a pass runs.
pub fn emit_changed<R: Runtime>(app: &AppHandle<R>, state: &ReconcileFile) {
    let payload =
        FindingsChanged { open: open_findings(app, state).len(), running: state.pass.is_some() };
    let _ = app.emit_project(RECONCILE_FINDINGS_CHANGED, payload);
}

/// The count of open findings of each kind, for a log record (RCN-FR-SAWR).
fn counts(findings: &[Finding]) -> crate::logging::Fields {
    let count = |k: FindingKind| findings.iter().filter(|f| f.kind == k).count();
    crate::log_fields! {
        "hld_hunk" => count(FindingKind::HldHunk),
        "off_hld" => count(FindingKind::OffHld),
        "changed_since_planned" => count(FindingKind::ChangedSincePlanned),
    }
}

/// RCN-FR-GKGH: `list_reconcile_findings()` on the calling thread.
pub fn list_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
) -> Result<Findings, FactoryError> {
    let op = Op::start(app, buffer, "list_reconcile_findings");
    let run = || {
        let state = load(&home(app)?)?;
        Ok(Findings { findings: open_findings(app, &state), in_sync: state.in_sync })
    };
    let found = run().map_err(|e| op.refuse(e))?;
    let mut fields = counts(&found.findings);
    fields.insert("in_sync".to_string(), found.in_sync.into());
    op.done(fields);
    Ok(found)
}

/// RCN-FR-EBQW: add a completed merge to the pending merges. Where no pass
/// runs, a pass starts on its own (RCN-FR-EEIF).
pub fn add_pending_merge<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    item_id: &str,
) {
    let op = Op::start(app, buffer, "add_reconcile_merge");
    pass::process_start();
    let run = || {
        let home = home(app)?;
        update(&home, |state| {
            state.pending.retain(|p| p.item_id != item_id);
            state.pending.push(model::PendingMerge {
                item_id: item_id.to_string(),
                merged_at: crate::notes::now_rfc3339_millis(),
            });
            Ok(state.pass.is_none())
        })
    };
    match run() {
        Ok(idle) => {
            op.done(crate::log_fields! { "item_id" => item_id, "pass_running" => !idle });
            if idle {
                pass::schedule(app);
            }
        }
        Err(e) => {
            let _ = op.refuse(e);
        }
    }
}

/// RCN-FR-EEIF: `start_reconcile()` on the calling thread. `started` is false
/// where a pass runs or no merge is pending.
pub fn start_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
) -> Result<ReconcileStart, FactoryError> {
    start_pass(app, buffer, effects).map(|started| ReconcileStart { started })
}

/// RCN-FR-OMRR, RCN-FR-BAEO: `dismiss_reconcile_finding(id)` on the calling
/// thread. A dismissed `changed_since_planned` finding records an HLD review
/// of its items, and changes no approval.
pub fn dismiss_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
    id: &str,
) -> Result<Vec<Finding>, FactoryError> {
    let op = Op::start(app, buffer, "dismiss_reconcile_finding");
    let run = || {
        let home = home(app)?;
        let current = load(&home)?;
        let found =
            current.findings.iter().find(|f| f.id == id && is_open(app, f)).cloned().ok_or_else(
                || FactoryError::new(ERR_FINDING_NOT_FOUND, "No open finding has this id."),
            )?;
        if found.kind == FindingKind::HldHunk {
            return Err(FactoryError::new(
                ERR_NOT_DISMISSABLE,
                "An HLD hunk closes when each of its hunks is decided.",
            ));
        }
        if found.kind == FindingKind::ChangedSincePlanned {
            crate::factory::orchestrator::ops_items::record_hld_review(
                app,
                buffer,
                effects,
                &found.item_ids,
            )?;
        }
        let state = update(&home, |state| {
            if let Some(f) = state.findings.iter_mut().find(|f| f.id == id) {
                f.closed = true;
            }
            Ok(state.clone())
        })?;
        emit_changed(app, &state);
        Ok((found.kind, open_findings(app, &state)))
    };
    let (kind, found) = run().map_err(|e| op.refuse(e))?;
    let mut fields = counts(&found);
    fields.insert("kind".to_string(), serde_json::json!(kind.as_str()));
    op.done(fields);
    Ok(found)
}

/// RCN-FR-MYZI, RCN-FR-YMXX: a decision on a prompt proposal can close an
/// `hld_hunk` finding, so the change is announced where a finding rests on
/// the proposal.
pub fn on_proposal_changed<R: Runtime>(app: &AppHandle<R>, proposal_id: &str) {
    let Ok(home) = home(app) else { return };
    let Ok(state) = load(&home) else { return };
    let rests = state
        .findings
        .iter()
        .any(|f| f.proposal_ref.as_ref().is_some_and(|p| p.proposal_id == proposal_id));
    if rests {
        emit_changed(app, &state);
    }
}
