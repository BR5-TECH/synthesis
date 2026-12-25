//! MNT-FR-NRTR, MNT-FR-FFOX: the facts that the signals are found from: the
//! latest run of each Factory item, the token ledger, and the statuses.

use std::collections::HashMap;

use tauri::{AppHandle, Runtime};

use crate::factory::brief::derive;
use crate::factory::brief::model::RootBlocker;
use crate::factory::orchestrator::model::{ApprovalState, FactoryItemKind, ItemStatus};
use crate::factory::orchestrator::snapshot::Snapshot;
use crate::factory::orchestrator::status::latest_run;
use crate::factory::spend::ledger::read_records;
use crate::graduation::{GraduationRun, GraduationRunState, ReviewOutcome};
use crate::statistics::time::parse_instant_ms;

use super::signals::{Facts, LiveFacts, ReviewedPass, RunFacts, StuckFacts};

/// The cause that stands for a spent pass budget.
const CAUSE_PASS_BUDGET: &str = "pass_budget_spent";

/// MNT contract surface `run_stopped`: why the run is stopped. A question, a
/// permission, and a pause are no such cause.
pub(super) fn stopped_cause(run: &GraduationRun, budget_spent: bool) -> Option<String> {
    use GraduationRunState as S;
    match run.state {
        S::Failed => {
            Some(run.failure.as_ref().map_or_else(|| "failed".to_string(), |f| f.code.clone()))
        }
        S::Interrupted => run
            .interruption
            .as_ref()
            .filter(|i| i.reason.is_failure())
            .map(|i| i.reason.as_str().to_string()),
        S::Blocked => run.blocker.as_ref().map(|b| b.code.clone()),
        S::AwaitingAuthor if run.escalation.is_some() => None,
        S::AwaitingAuthor if budget_spent => Some(CAUSE_PASS_BUDGET.to_string()),
        S::AwaitingAuthor => run
            .rest
            .as_ref()
            .map(|r| r.reason.clone())
            .or_else(|| run.blocker.as_ref().map(|b| b.code.clone())),
        _ => None,
    }
}

/// MNT-FR-CEDX: the live turn of the run, where one works and waits for nobody.
fn live_facts<R: Runtime>(app: &AppHandle<R>, run: &GraduationRun, now: &str) -> Option<LiveFacts> {
    if run.live_turn.is_none() || !crate::graduation::waits_for_nobody(run) {
        return None;
    }
    let activity = crate::graduation::run_activity(app, run, None).ok()?;
    let step = activity.last_step?;
    let idle_ms = u64::try_from(parse_instant_ms(now)? - parse_instant_ms(&step.at)?).unwrap_or(0);
    let of_turn = || activity.rows.iter().filter(|r| r.sequence > activity.turn_sequence);
    let called = |outcome: &'static str| of_turn().filter(move |r| r.outcome == Some(outcome));
    Some(LiveFacts {
        last_step_at: step.at,
        idle_ms,
        running: called("running")
            .next_back()
            .and_then(|r| Some((r.tool.clone()?, r.duration_ms?))),
        turn_sequence: activity.turn_sequence,
        failed_calls: called("failed")
            .filter_map(|r| Some((r.tool.clone()?, r.target.clone().unwrap_or_default())))
            .collect(),
    })
}

fn reviews_of(run: &GraduationRun) -> Vec<ReviewedPass> {
    run.observability
        .passes
        .iter()
        .filter_map(|p| {
            let revise = p.verdict? == ReviewOutcome::Revise && !p.advisory;
            Some(ReviewedPass { pass: p.pass, revise, findings: p.findings.len() })
        })
        .collect()
}

/// The words of a status in a signal.
fn words(status: ItemStatus) -> String {
    status.as_str().replace('_', " ")
}

/// MNT contract surface `item_stuck`: the stuck items whose root blocker is no
/// run. The author sees a run that waits in the decision inbox, and a stopped
/// run has a signal of its own.
fn stuck_facts(snapshot: &Snapshot, name_of: &dyn Fn(&str) -> String) -> Vec<StuckFacts> {
    derive::stuck(&snapshot.plan.document, &snapshot.view.items)
        .into_iter()
        .filter_map(|stuck| {
            let (root, root_state) = match stuck.root {
                RootBlocker::Item { item_id, status } => match status {
                    ItemStatus::Failed | ItemStatus::AwaitingAuthor | ItemStatus::AwaitingMerge => {
                        return None
                    }
                    status => (item_id, words(status)),
                },
                // The title is text of a tracker, so the signal does not hold it.
                RootBlocker::External(wait) => (wait.url, "an open issue".to_string()),
                RootBlocker::TrackerStatus { item_id } => {
                    (item_id, "blocked on the tracker".to_string())
                }
            };
            Some(StuckFacts { item_name: name_of(&stuck.item_id), root, root_state })
        })
        .collect()
}

/// The facts of the open project now.
pub fn read_facts<R: Runtime>(app: &AppHandle<R>, snapshot: &Snapshot) -> Facts {
    let now = crate::notes::now_rfc3339_millis();
    let name_of = |id: &str| {
        snapshot
            .plan
            .item(id)
            .map(|i| i.name.clone())
            .or_else(|| snapshot.store.adhoc_item(id).map(|a| a.name.clone()))
            .unwrap_or_else(|| id.to_string())
    };
    let mut tokens: HashMap<String, u64> = HashMap::new();
    for record in read_records(&snapshot.home) {
        if let Some(run_id) = record.run_id {
            *tokens.entry(run_id).or_default() += record.input + record.output;
        }
    }
    let work =
        |i: &&crate::factory::orchestrator::model::FactoryItem| i.kind != FactoryItemKind::Feature;
    let mut facts = Facts {
        finished_tokens: snapshot
            .runs
            .iter()
            .filter(|(_, r)| {
                matches!(r.state, GraduationRunState::Completed | GraduationRunState::Waiting)
            })
            .filter_map(|(id, _)| tokens.get(id).copied().filter(|t| *t > 0))
            .collect(),
        work_left: snapshot.view.items.iter().filter(work).any(|i| {
            use ItemStatus as S;
            i.approval == ApprovalState::Approved
                && matches!(i.status, S::Ready | S::Waiting | S::Held)
        }),
        stuck: stuck_facts(snapshot, &name_of),
        ..Facts::default()
    };
    for item in snapshot.view.items.iter().filter(work) {
        let Some((run_id, fact)) = latest_run(&snapshot.store, &item.item_id, &snapshot.runs)
        else {
            continue;
        };
        if item.status == ItemStatus::Merged {
            facts.merged.push((item.item_id.clone(), name_of(&item.item_id)));
            continue;
        }
        let Ok(run) = crate::graduation::load_run(app, &run_id) else { continue };
        facts.runs.push(RunFacts {
            item_id: item.item_id.clone(),
            item_name: name_of(&item.item_id),
            state: run.state.as_str().to_string(),
            pass: run.pass(),
            open: !run.state.is_terminal() && !run.state.work_is_done(),
            stopped: stopped_cause(&run, fact.budget_spent),
            live: live_facts(app, &run, &now),
            reviews: reviews_of(&run),
            tokens: tokens.get(&run_id).copied().unwrap_or(0),
            run_id,
        });
    }
    facts
}
