//! The merges and the rule (`FMR-factory-merge-rule.md` FMR-FR-FJRP to
//! FMR-FR-RNPS).

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use tauri::{AppHandle, Runtime};

use crate::factory::error::{ERR_NOT_A_FEATURE, ERR_NOT_GREEN};
use crate::factory::orchestrator::effects::{FactoryEffects, LiveEffects};
use crate::factory::orchestrator::go::run::{put_feature_rule, save_settings};
use crate::factory::orchestrator::model::{
    AutonomyScope, FactoryItem, FactoryState, ItemStatus, PauseReason,
};
use crate::factory::orchestrator::oplog::Op;
use crate::factory::orchestrator::ops_control::state_after;
use crate::factory::orchestrator::snapshot::Snapshot;
use crate::factory::orchestrator::status::latest_run;
use crate::factory::orchestrator::store::{home, lock_for, update};
use crate::factory::FactoryError;
use crate::flow_validation::model::Kind;
use crate::git::pull_requests::merge::{ERR_HEAD_MOVED, ERR_MERGE_REFUSED};
use crate::logging::{log_info, log_warn, Domain, LogBuffer, BUFFER};
use crate::project_settings::factory_settings::MergeRule;

use super::model::{MergeColor, MergeReason, MergeRecord, MergeRefusal, MergeState, MergedBy};

/// FMR-FR-FJRP: `set_factory_merge_rule(scope, rule)`.
pub fn set_rule_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
    scope: AutonomyScope,
    rule: Option<MergeRule>,
) -> Result<FactoryState, FactoryError> {
    let op = Op::start(app, buffer, "set_factory_merge_rule");
    let run = || {
        let snapshot = Snapshot::take(app, effects)?;
        let mut record = snapshot.settings.clone();
        match &scope {
            AutonomyScope::Project => record.merge_rule = rule.unwrap_or_default(),
            AutonomyScope::Item { item_id } => {
                let kind = snapshot.plan.item(item_id).map(|i| i.kind);
                // The rule of an item that is gone can still be removed.
                if rule.is_some() || kind.is_some() {
                    match kind {
                        None => return Err(FactoryError::unknown_item()),
                        Some(Kind::Feature) => {}
                        Some(_) => {
                            return Err(FactoryError::new(
                                ERR_NOT_A_FEATURE,
                                "Only a feature has a merge rule of its own.",
                            ))
                        }
                    }
                }
                put_feature_rule(&mut record, item_id, rule);
            }
        }
        save_settings(&snapshot, &record)?;
        crate::factory::orchestrator::recompute::schedule(app);
        state_after(app, effects, true)
    };
    let state = run().map_err(|e| op.refuse(e))?;
    op.done(crate::log_fields! {
        "scope" => match scope { AutonomyScope::Project => "project", AutonomyScope::Item { .. } => "feature" },
        "rule" => rule.map(MergeRule::as_str).unwrap_or("none"),
    });
    Ok(state)
}

fn codes(state: &MergeState) -> String {
    state.reasons.iter().map(|r| r.code.as_str()).collect::<Vec<_>>().join(",")
}

/// FMR-FR-AEPS: one record for each change of a merge state. It holds the codes
/// alone.
fn log_changes<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    key: &str,
    items: &[FactoryItem],
) {
    static LAST: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    let mut last = LAST.get_or_init(Default::default).lock().unwrap_or_else(|p| p.into_inner());
    for (item, state) in items.iter().filter_map(|i| Some((i, i.merge.as_ref()?))) {
        let line = format!("{:?} {}", state.state, codes(state));
        if last.insert(format!("{key} {}", item.item_id), line.clone()).as_ref() == Some(&line) {
            continue;
        }
        log_info(
            app,
            buffer,
            &[Domain::Backend],
            "factory merge state changed",
            crate::log_fields! {
                "item_id" => &item.item_id,
                "state" => match state.state {
                    MergeColor::Green => "green",
                    MergeColor::Pending => "pending",
                    MergeColor::NotGreen => "not_green",
                },
                "rule" => state.rule.as_str(),
                "reasons" => codes(state),
            },
        );
    }
}

/// FMR-FR-VQLT, FMR-FR-FQVU, FMR-FR-HXTN: send one merge, and keep what came of
/// it. The caller holds the merge lock.
fn send<R: Runtime>(
    app: &AppHandle<R>,
    effects: &dyn FactoryEffects<R>,
    snapshot: &Snapshot,
    item_id: &str,
    head: &str,
    by: MergedBy,
    accepted: Vec<MergeReason>,
) -> Result<(), FactoryError> {
    let (run_id, _) = latest_run(&snapshot.store, item_id, &snapshot.runs)
        .ok_or_else(FactoryError::unknown_item)?;
    if by == MergedBy::Rule {
        // Kept before the request, so a crash never sends a second one.
        update(&snapshot.home, |state| {
            state.task_mut(item_id).merge_sent = Some(head.to_string());
            Ok(())
        })?;
    }
    let sent = effects.merge_pull_request(app, &run_id, head);
    update(&snapshot.home, |state| {
        let record = state.task_mut(item_id);
        match &sent {
            Ok(()) => {
                record.merge_refusal = None;
                record.merged_by = Some(MergeRecord {
                    by,
                    head: head.to_string(),
                    at: crate::notes::now_rfc3339(),
                    accepted,
                });
            }
            Err(error) if error.code == ERR_MERGE_REFUSED => {
                let message = error.message.split_once(": ").map(|(_, m)| m.to_string());
                record.merge_refusal = Some(MergeRefusal { head: head.to_string(), message });
            }
            // No answer of GitHub about the merge: the next read decides again.
            Err(_) if by == MergedBy::Rule => record.merge_sent = None,
            Err(_) => {}
        }
        Ok(())
    })?;
    sent
}

/// FMR-FR-QHIS: `merge_factory_item(item_id, expected_head, accept_reasons)`.
pub fn merge_item_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
    item_id: &str,
    expected_head: &str,
    accept: Vec<MergeReason>,
) -> Result<FactoryItem, FactoryError> {
    let op = Op::start(app, buffer, "merge_factory_item");
    let run = || {
        let key = home(app)?.project_key;
        let lock = lock_for(&format!("merge:{key}"));
        let _held = lock.lock().unwrap_or_else(|p| p.into_inner());
        let snapshot = Snapshot::take(app, effects)?;
        let item = snapshot.view.item(item_id).ok_or_else(FactoryError::unknown_item)?;
        let state = match (&item.merge, item.status) {
            (Some(state), ItemStatus::AwaitingMerge) => state.clone(),
            (_, status) => return Err(FactoryError::passed_on(status.as_str())),
        };
        if state.head.as_deref() != Some(expected_head) {
            return Err(FactoryError::new(
                ERR_HEAD_MOVED,
                "New commits arrived. Look at the pull request again.",
            ));
        }
        let open: Vec<&str> = state
            .reasons
            .iter()
            .filter(|r| !accept.contains(&r.code))
            .map(|r| r.code.as_str())
            .collect();
        if !open.is_empty() {
            return Err(FactoryError {
                key: Some(open.join(",")),
                ..FactoryError::new(ERR_NOT_GREEN, "The pull request is not ready to merge.")
            });
        }
        let accepted: Vec<MergeReason> = state.reasons.iter().map(|r| r.code).collect();
        let sent =
            send(app, effects, &snapshot, item_id, expected_head, MergedBy::Author, accepted);
        crate::factory::orchestrator::recompute::schedule(app);
        let after = Snapshot::take(app, effects)?;
        crate::factory::orchestrator::events::emit_if_changed(app, &after, true);
        sent?;
        after.view.item(item_id).cloned().ok_or_else(FactoryError::unknown_item)
    };
    let item = run().map_err(|e| op.refuse(e))?;
    op.done(crate::log_fields! {
        "item_id" => item_id,
        "number" => item_number(app, effects, item_id),
        "by" => MergedBy::Author.as_str(),
    });
    Ok(item)
}

/// The number of the pull request of an item, for a log record.
fn item_number<R: Runtime>(
    app: &AppHandle<R>,
    effects: &dyn FactoryEffects<R>,
    item_id: &str,
) -> u64 {
    let Ok(snapshot) = Snapshot::take(app, effects) else { return 0 };
    let run = latest_run(&snapshot.store, item_id, &snapshot.runs);
    run.and_then(|(_, run)| run.pull_request.as_ref().map(|p| p.number)).unwrap_or(0)
}

/// FMR-FR-NSTX: merge what the rule merges, of the runs whose pull request the
/// watch read now. Answers the merged items.
pub fn merge_when_green_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
    read: &[String],
) -> Vec<String> {
    let mut merged = Vec::new();
    if read.is_empty() {
        return merged;
    }
    let warn = |item_id: &str, code: &str| {
        log_warn(
            app,
            buffer,
            &[Domain::Backend, Domain::Remote],
            "factory merge by the rule refused",
            crate::log_fields! { "item_id" => item_id, "code" => code },
        )
    };
    let key = match home(app) {
        Ok(home) => home.project_key,
        Err(e) => {
            warn("", &e.code);
            return merged;
        }
    };
    let lock = lock_for(&format!("merge:{key}"));
    let _held = lock.lock().unwrap_or_else(|p| p.into_inner());
    let mut logged = false;
    let mut tried: Vec<String> = Vec::new();
    loop {
        // FMR-FR-FZHU: the rule and the pause are read again before each merge.
        let snapshot = match Snapshot::take(app, effects) {
            Ok(snapshot) => snapshot,
            Err(e) => {
                warn("", &e.code);
                return merged;
            }
        };
        if !logged {
            log_changes(app, buffer, &key, &snapshot.view.items);
            logged = true;
        }
        let stopped =
            snapshot.store.pause.as_ref().is_some_and(|p| p.reason != PauseReason::CostGate);
        if stopped {
            return merged;
        }
        let next = snapshot.view.order.iter().find_map(|id| {
            let item = snapshot.view.item(id).filter(|_| !tried.contains(id))?;
            let state = item.merge.as_ref()?;
            let head = state.head.clone()?;
            let run = item.latest_run.as_ref()?;
            let sent = snapshot.store.task(id).and_then(|r| r.merge_sent.as_deref());
            let due = state.rule == MergeRule::WhenGreen
                && state.state == MergeColor::Green
                && read.contains(&run.run_id)
                && sent != Some(head.as_str());
            due.then(|| (id.clone(), head))
        });
        let Some((item_id, head)) = next else { return merged };
        tried.push(item_id.clone());
        match send(app, effects, &snapshot, &item_id, &head, MergedBy::Rule, Vec::new()) {
            Ok(()) => {
                log_info(
                    app,
                    buffer,
                    &[Domain::Backend, Domain::Remote],
                    "factory item merged by the rule",
                    crate::log_fields! {
                        "item_id" => &item_id,
                        "number" => item_number(app, effects, &item_id),
                    },
                );
                merged.push(item_id);
                crate::factory::orchestrator::recompute::schedule(app);
            }
            Err(e) => {
                warn(&item_id, &e.code);
                if let Ok(after) = Snapshot::take(app, effects) {
                    crate::factory::orchestrator::events::emit_if_changed(app, &after, false);
                }
            }
        }
    }
}

/// `merge_when_green()`: called after each watch read of `AWK-assisted-work.md`.
pub fn merge_when_green<R: Runtime>(app: &AppHandle<R>, read: &[String]) {
    merge_when_green_impl(app, &BUFFER, &LiveEffects, read);
}
