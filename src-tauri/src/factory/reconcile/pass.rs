//! RCN-FR-EEIF to RCN-FR-SSRC: a reconcile pass. It first makes the
//! deterministic findings, then posts one Synthesis comment in the
//! `reconcile` Factory discussion, which starts one turn of the agent of the
//! `reconcile` slot. The pass ends when that turn ends.

use tauri::{AppHandle, Runtime};

use crate::agent_conversations::AgentTurnState;
use crate::comments::{self, DiscussionTarget, FactorySelection, FactorySurface, Participant};
use crate::factory::discussions::sees::{self, Assembled, Reader};
use crate::factory::orchestrator::effects::{FactoryEffects, LiveEffects};
use crate::factory::orchestrator::oplog::Op;
use crate::factory::orchestrator::snapshot::Snapshot;
use crate::factory::orchestrator::store::home;
use crate::factory::FactoryError;
use crate::logging::{LogBuffer, BUFFER};
use crate::project::OpenProject as _;

use super::model::{
    deterministic_findings, in_sync_finding, in_sync_items, new_finding_id, same_finding,
    FindingKind, MergedItem, ProposalRef, RunningPass, StoredFinding,
};
use super::{emit_changed, load, update};

/// The facts of each merged item of the pass, read from the snapshot and the
/// run store.
pub(super) fn merged_items<R: Runtime>(
    app: &AppHandle<R>,
    snapshot: &Snapshot,
    pending: &[super::model::PendingMerge],
) -> Vec<MergedItem> {
    let index = crate::factory::hld::index::read_index(&snapshot.root, &snapshot.settings).0;
    pending
        .iter()
        .map(|p| {
            // FDL-FR-LKBF: the citation of the delivery state, as the Factory
            // item shows it.
            let cites = snapshot.plan.state(&p.item_id).map(|s| s.hld.clone()).unwrap_or_default();
            // RCN-FR-MUTP: the hash at the approval, against the hash now.
            let approval = snapshot.store.approval(&p.item_id);
            let changed = cites
                .iter()
                .filter(|f| {
                    let now = index.feature(f).map(|(_, feature)| feature.text_hash.clone());
                    let then = approval.and_then(|a| a.hld_hashes.get(*f).cloned());
                    matches!((now, then), (Some(now), Some(then)) if now != then)
                })
                .cloned()
                .collect();
            let task = snapshot.store.task(&p.item_id);
            let run_id = task.and_then(|t| t.runs.last().cloned());
            let run = run_id.as_deref().and_then(|id| crate::graduation::load_run(app, id).ok());
            let mut commits: Vec<String> =
                run.as_ref().map(|r| r.commits.clone()).unwrap_or_default();
            if let Some(merge) = task.and_then(|t| t.merge_commit.clone()).filter(|c| !c.is_empty())
            {
                commits.push(merge);
            }
            let proof_path = run.as_ref().and_then(|r| {
                (r.proof.state == crate::graduation::ProofState::Saved)
                    .then(|| r.proof.path.clone())
                    .flatten()
            });
            MergedItem {
                item_id: p.item_id.clone(),
                cites,
                changed,
                commits,
                run_id,
                proof_path,
                merged_at: p.merged_at.clone(),
            }
        })
        .collect()
}

/// The reconcile discussion target.
fn reconcile_target() -> DiscussionTarget {
    DiscussionTarget::Factory { surface: FactorySurface::Reconcile, subject: None }
}

/// RCN-FR-NERN: the Synthesis comment that names the merged items.
fn request_body(items: &[MergedItem], names: &dyn Fn(&str) -> String) -> String {
    let named: Vec<String> =
        items.iter().map(|i| format!("{} ({})", i.item_id, names(&i.item_id))).collect();
    format!(
        "Reconcile these merged items with the HLD: {}. Compare the delivered work with the HLD features that each one cites, and propose a change to the HLD where it no longer states what was built.",
        named.join(", ")
    )
}

/// RCN-FR-EEIF, RCN-FR-NERN: start a pass over each pending merge. Answers
/// false where a pass runs or no merge is pending.
pub fn start_pass<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
) -> Result<bool, FactoryError> {
    let op = Op::start(app, buffer, "start_reconcile");
    let run = || {
        let home = home(app)?;
        let began = process_start();
        // Milliseconds, so a merge in the same second as the start is ordered.
        let started_at = crate::notes::now_rfc3339_millis();
        let pending = update(&home, |state| {
            // A pass that an earlier process of the application started has no
            // turn that can end it any more, so it is dropped.
            if state.pass.as_ref().is_some_and(|p| p.started_at < began) {
                state.pass = None;
            }
            if state.pass.is_some() || state.pending.is_empty() {
                return Ok(None);
            }
            state.pass = Some(RunningPass {
                item_ids: state.pending.iter().map(|p| p.item_id.clone()).collect(),
                turn_id: None,
                started_at: started_at.clone(),
            });
            Ok(Some(state.pending.clone()))
        })?;
        let Some(pending) = pending else { return Ok(None) };
        let ran = run_pass(app, effects, &home, &pending, &started_at);
        if ran.is_err() {
            // A pass that could not run does not stay: the merges stay pending.
            let _ = update(&home, |state| {
                state.pass = None;
                Ok(())
            });
        }
        ran.map(Some)
    };
    let outcome = run().map_err(|e| op.refuse(e))?;
    op.done(crate::log_fields! {
        "merges" => outcome.map(|o| o.0).unwrap_or(0),
        "started" => outcome.is_some(),
        "turn" => outcome.is_some_and(|o| o.1),
    });
    Ok(outcome.is_some())
}

/// The instant of the first Reconcile operation of this process. A pass that
/// started before it belongs to an earlier process.
pub(super) fn process_start() -> String {
    static STARTED: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    STARTED.get_or_init(crate::notes::now_rfc3339_millis).clone()
}

/// The steps of a pass after it is stored: the deterministic findings, the
/// request, and the turn. Answers the count of merges and whether a turn runs.
fn run_pass<R: Runtime>(
    app: &AppHandle<R>,
    effects: &dyn FactoryEffects<R>,
    home: &crate::factory::orchestrator::store::FactoryHome,
    pending: &[super::model::PendingMerge],
    started_at: &str,
) -> Result<(usize, bool), FactoryError> {
    {
        let snapshot = Snapshot::take(app, effects);
        let items = match &snapshot {
            Ok(s) => merged_items(app, s, pending),
            Err(_) => Vec::new(),
        };
        // RCN-FR-UJVB, RCN-FR-MUTP: the deterministic findings first. A pass
        // that covers a merge again adds no second finding.
        let state = update(home, |state| {
            for found in deterministic_findings(&items) {
                if !state.findings.iter().any(|f| !f.closed && same_finding(f, &found)) {
                    state.findings.push(found);
                }
            }
            Ok(state.clone())
        })?;
        emit_changed(app, &state);
        let names = |id: &str| {
            snapshot
                .as_ref()
                .ok()
                .and_then(|s| s.plan.item(id).map(|i| i.name.clone()))
                .unwrap_or_else(|| id.to_string())
        };
        let turn = request_turn(app, &request_body(&items, &names));
        let state = match turn {
            // The turn can end before its id is stored; `on_turn_ended` then
            // ended the pass already, and this changes nothing.
            Ok(turn_id) => update(home, |state| {
                if let Some(pass) = state.pass.as_mut().filter(|p| p.started_at == started_at) {
                    pass.turn_id.get_or_insert(turn_id.clone());
                }
                Ok(state.clone())
            })?,
            // RCN-FR-SSRC: a refused turn ends the pass with its deterministic
            // findings alone, and the merges stay pending.
            Err(_) => update(home, |state| {
                state.pass = None;
                Ok(state.clone())
            })?,
        };
        emit_changed(app, &state);
        Ok((pending.len(), state.pass.is_some()))
    }
}

/// RCN-FR-NERN: post the request in the reconcile discussion and start the
/// turn of the slot agent. Answers the turn id.
fn request_turn<R: Runtime>(app: &AppHandle<R>, body: &str) -> Result<String, String> {
    let store = app
        .open_project_state()
        .and_then(|p| p.require_store().ok())
        .ok_or_else(|| "no_project_open".to_string())?;
    let target = reconcile_target();
    let by = Participant::synthesis();
    let at = crate::notes::now_rfc3339();
    let line = crate::factory::discussions::opening_line(FactorySurface::Reconcile, None);
    let (thread, _) = comments::open_factory_discussion_in(
        &store,
        &target,
        &line,
        comments::Stamp { by: &by, at: &at },
    )?;
    let comment_id = crate::notes::new_note_id();
    let thread = comments::append_agent_comment_with(
        &store,
        thread.log_ref(),
        &thread.id,
        comment_id.clone(),
        body.to_string(),
        Vec::new(),
        comments::Stamp { by: &by, at: &at },
    )?;
    comments::emit_discussion_changed(app, &thread);
    crate::factory::discussions::routing::dispatch_slot_turn(app, &thread, &comment_id)
}

/// RCN-FR-EEIF: start a pass on a thread of its own, so the merge that added
/// the pending merge does not wait for it. A test drives [`start_pass`]
/// itself.
pub(super) fn schedule<R: Runtime>(app: &AppHandle<R>) {
    #[cfg(not(test))]
    {
        let app = app.clone();
        crate::project_scope::context::thread_spawn(move || {
            let _ = start_pass(&app, &BUFFER, &LiveEffects);
        });
    }
    #[cfg(test)]
    let _ = app;
}

/// RCN-FR-OKWL, RCN-FR-SSRC: the end of the reconcile turn `turn_id` ends its
/// pass. A delivered turn, or one that ended on a proposal or a question,
/// clears the merges of the pass. A delivered turn also gives an `in_sync`
/// finding to each merged item with no `off_hld` and no `hld_hunk` finding. A
/// turn that failed or was cancelled keeps the merges pending.
/// `reconcile` says whether the turn is on the `reconcile` surface: such a
/// turn ends a pass whose turn id is not stored yet.
pub fn on_turn_ended<R: Runtime>(
    app: &AppHandle<R>,
    turn_id: &str,
    ended: AgentTurnState,
    reconcile: bool,
) {
    let Ok(home) = home(app) else { return };
    let Ok(current) = load(&home) else { return };
    let Some(pass) = current.pass.clone() else { return };
    let ours = match pass.turn_id.as_deref() {
        Some(id) => id == turn_id,
        None => reconcile,
    };
    if !ours {
        return;
    }
    let op = Op::start(app, &BUFFER, "end_reconcile_pass");
    let succeeded = matches!(ended, AgentTurnState::Delivered | AgentTurnState::AwaitingReply);
    let items = if ended == AgentTurnState::Delivered {
        let pending: Vec<_> = current
            .pending
            .iter()
            .filter(|p| pass.item_ids.contains(&p.item_id))
            .cloned()
            .collect();
        Snapshot::take(app, &LiveEffects)
            .map(|s| merged_items(app, &s, &pending))
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let result = update(&home, |state| {
        if ended == AgentTurnState::Delivered {
            let synced: Vec<StoredFinding> =
                in_sync_items(&items, &state.findings).into_iter().map(in_sync_finding).collect();
            state.findings.extend(synced);
        }
        if succeeded {
            // A merge of the same item after the pass started waits for the
            // next pass.
            state.pending.retain(|p| {
                !(pass.item_ids.contains(&p.item_id) && p.merged_at <= pass.started_at)
            });
        }
        state.pass = None;
        Ok(state.clone())
    });
    match result {
        Ok(state) => {
            emit_changed(app, &state);
            op.done(crate::log_fields! {
                "outcome" => ended.as_str(),
                "merges" => pass.item_ids.len(),
                "pending" => state.pending.len(),
            });
            // RCN-FR-EEIF: a merge that completed during the pass waits for
            // the next pass, which starts now.
            if succeeded && !state.pending.is_empty() {
                schedule(app);
            }
        }
        Err(e) => {
            let _ = op.refuse(e);
        }
    }
}

/// RCN-FR-RXQO: the proposal that a reconcile turn recorded on an HLD file
/// gets one `hld_hunk` finding, resting on the merged items of the pass. The
/// feature is the one feature whose text the proposal changes, where it
/// changes the text of one feature alone.
pub fn note_hld_proposal<R: Runtime>(app: &AppHandle<R>, proposal_id: &str, path: &str) {
    let op = Op::start(app, &BUFFER, "record_hld_hunk_finding");
    let run = || {
        let home = home(app)?;
        let current = load(&home)?;
        if current
            .findings
            .iter()
            .any(|f| f.proposal_ref.as_ref().is_some_and(|p| p.proposal_id == proposal_id))
        {
            return Ok(false);
        }
        let item_ids = current.pass.as_ref().map(|p| p.item_ids.clone()).unwrap_or_default();
        let pending: Vec<_> =
            current.pending.iter().filter(|p| item_ids.contains(&p.item_id)).cloned().collect();
        let items = Snapshot::take(app, &LiveEffects)
            .map(|s| merged_items(app, &s, &pending))
            .unwrap_or_default();
        let latest = items.iter().max_by(|a, b| a.merged_at.cmp(&b.merged_at));
        let finding = StoredFinding {
            id: new_finding_id(),
            kind: FindingKind::HldHunk,
            feature_id: feature_of_proposal(app, proposal_id, path),
            item_ids: items.iter().map(|i| i.item_id.clone()).collect(),
            commits: items.iter().flat_map(|i| i.commits.clone()).collect(),
            run_id: latest.and_then(|i| i.run_id.clone()),
            proof_path: latest.and_then(|i| i.proof_path.clone()),
            proposal_ref: Some(ProposalRef {
                proposal_id: proposal_id.to_string(),
                path: path.to_string(),
            }),
            merged_at: latest
                .map(|i| i.merged_at.clone())
                .unwrap_or_else(crate::notes::now_rfc3339),
            closed: false,
        };
        let state = update(&home, |state| {
            state.findings.push(finding.clone());
            Ok(state.clone())
        })?;
        emit_changed(app, &state);
        Ok(true)
    };
    match run() {
        Ok(added) => op.done(crate::log_fields! { "added" => added }),
        Err(e) => {
            let _ = op.refuse(e);
        }
    }
}

/// RCN-FR-RXQO: the one feature whose text each hunk of the proposal changes.
fn feature_of_proposal<R: Runtime>(
    app: &AppHandle<R>,
    proposal_id: &str,
    path: &str,
) -> Option<String> {
    let root = crate::factory::settings::project_root(app).ok()?;
    let proposal = crate::prompt_proposals::read_prompt_proposal_changes(&root, proposal_id)?;
    let text = root.read_text(path).ok()?;
    let features = crate::factory::hld::parse::parse_features(&text);
    let lines: Vec<&str> = text.split('\n').collect();
    let mut found: Option<String> = None;
    for change in &proposal.changes {
        let before = &change.before;
        if before.trim().is_empty() {
            return None;
        }
        let holder = features.iter().find(|f| {
            let start = f.line.saturating_sub(1);
            let end = f.end_line.saturating_sub(1).min(lines.len());
            lines.get(start..end).is_some_and(|l| l.join("\n").contains(before.trim()))
        })?;
        match &found {
            Some(id) if *id != holder.id => return None,
            _ => found = Some(holder.id.clone()),
        }
    }
    found
}

/// FDS-FR-SOHD, RCN-FR-TQFI: the Sees entries of Reconcile: the merged items
/// of the running pass with their run facts, proof text, and HLD passages,
/// then the open findings with their evidence and the HLD passages that they
/// cite. A selected finding comes first among the findings.
pub fn sees_entries<R: Runtime>(
    reader: &Reader<'_, R>,
    selection: &FactorySelection,
) -> Vec<Assembled> {
    let mut out = Vec::new();
    let Ok(home) = home(reader.app) else { return out };
    let Ok(state) = load(&home) else { return out };
    if let Some(pass) = &state.pass {
        for item_id in &pass.item_ids {
            out.extend(sees::merged_item_entries(reader, item_id));
        }
    }
    let mut findings = super::open_findings(reader.app, &state);
    if let Some(selected) = &selection.finding_id {
        findings.sort_by_key(|f| f.id != *selected);
    }
    let mut cited: Vec<String> = Vec::new();
    for f in &findings {
        let mut text = format!("Kind {}. Items: {}.\n", f.kind.as_str(), f.item_ids.join(", "));
        if let Some(feature) = &f.feature_id {
            text.push_str(&format!("HLD feature: {feature}.\n"));
            if !cited.contains(feature) {
                cited.push(feature.clone());
            }
        }
        if let Some(p) = &f.proposal_ref {
            text.push_str(&format!("Proposal {} on {}.\n", p.proposal_id, p.path));
        }
        text.push_str(&format!("Commits: {}.\n", f.evidence.commits.join(", ")));
        if let Some(run) = &f.evidence.run_id {
            text.push_str(&format!("Run: {run}.\n"));
        }
        for a in &f.evidence.answers {
            text.push_str(&format!(
                "Question (pass {}): {}\nAnswer: {}\n",
                a.pass, a.question, a.answer
            ));
        }
        out.push(sees::entry_of(
            "finding",
            format!("Finding: {}", f.kind.as_str()),
            Some(f.id.clone()),
            text,
        ));
    }
    for feature in cited {
        out.extend(sees::hld_entry(reader, &feature));
    }
    out
}
