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
use crate::graduation::live_turn::TurnClock;
use crate::graduation::{GraduationRun, GraduationRunState, ReviewOutcome, RunActivity};
use crate::statistics::time::parse_instant_ms;

use super::signals::{Facts, LiveFacts, ReviewedPass, RunFacts, Stopped, StuckFacts};

/// The cause that stands for a spent pass budget.
const CAUSE_PASS_BUDGET: &str = "pass_budget_spent";

/// MNT contract surface `run_stopped`: why the run is stopped. A question, a
/// permission, and a pause are no such cause.
pub(super) fn stopped_cause(run: &GraduationRun, budget_spent: bool) -> Option<Stopped> {
    use GraduationRunState as S;
    // What tells two stops of one pass with one cause from each other.
    let mark = match run.state {
        S::Interrupted => run.interruption.as_ref().map(|i| i.at.clone()),
        S::Blocked => run.blocker.as_ref().map(|b| b.attempt.to_string()),
        S::AwaitingAuthor => run.rest.as_ref().map(|r| r.at.clone()),
        _ => None,
    };
    let cause = match run.state {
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
    };
    cause.map(|cause| Stopped { cause, mark: mark.unwrap_or_default() })
}

/// MNT-FR-CEDX: the live turn of the run, where one works and waits for nobody.
/// `awake_since` is the last end of a sleep of the machine.
fn live_facts<R: Runtime>(
    app: &AppHandle<R>,
    run: &GraduationRun,
    now: &str,
    awake_since: Option<i64>,
) -> Option<LiveFacts> {
    if run.live_turn.is_none() || !crate::graduation::waits_for_nobody(run) {
        return None;
    }
    let clock = crate::graduation::live_turn::clock_of(&run.id)?;
    let activity = crate::graduation::run_activity(app, run, None).ok()?;
    of_activity(&activity, &clock, parse_instant_ms(now)?, awake_since)
}

/// MNT-FR-CEDX: the facts of a live turn. The time with no step counts from the
/// newest of the last step, the start of the turn, the end of a wait for the
/// author, and the end of a sleep of the machine.
pub(super) fn of_activity(
    activity: &RunActivity,
    clock: &TurnClock,
    now: i64,
    awake_since: Option<i64>,
) -> Option<LiveFacts> {
    let started = parse_instant_ms(&clock.started_at)?;
    let step = activity.last_step.as_ref().and_then(|s| parse_instant_ms(&s.at));
    let still_since = [step, parse_instant_ms(&clock.resumed_at), awake_since]
        .into_iter()
        .flatten()
        .fold(started, i64::max);
    let of_turn =
        || activity.rows.iter().filter(|r| parse_instant_ms(&r.at).is_some_and(|at| at >= started));
    Some(LiveFacts {
        still_since,
        idle_ms: u64::try_from(now - still_since).unwrap_or(0),
        running: of_turn()
            .rfind(|r| r.outcome == Some("running"))
            .and_then(|r| Some((r.tool.clone()?, r.duration_ms?))),
        turn: clock.started_at.clone(),
        failed_commands: of_turn()
            .filter(|r| r.outcome == Some("failed"))
            .filter_map(|r| r.command.clone())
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
fn stuck_facts(snapshot: &Snapshot) -> Vec<StuckFacts> {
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
            Some(StuckFacts { item_id: stuck.item_id, root, root_state })
        })
        .collect()
}

/// The facts of the open project now.
pub fn read_facts<R: Runtime>(
    app: &AppHandle<R>,
    snapshot: &Snapshot,
    awake_since: Option<i64>,
) -> Facts {
    let now = crate::notes::now_rfc3339_millis();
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
        stuck: stuck_facts(snapshot),
        ..Facts::default()
    };
    // MNT-FR-JDKX: a dropped item wakes nobody, and its run keeps no key.
    let kept = |i: &&crate::factory::orchestrator::model::FactoryItem| {
        i.status != ItemStatus::Dropped && work(i)
    };
    for item in snapshot.view.items.iter().filter(kept) {
        let Some((run_id, fact)) = latest_run(&snapshot.store, &item.item_id, &snapshot.runs)
        else {
            continue;
        };
        if item.status == ItemStatus::Merged {
            facts.merged.push(item.item_id.clone());
            continue;
        }
        let Ok(run) = crate::graduation::load_run(app, &run_id) else { continue };
        facts.runs.push(RunFacts {
            item_id: item.item_id.clone(),
            state: run.state.as_str().to_string(),
            pass: run.pass(),
            open: !run.state.is_terminal() && !run.state.work_is_done(),
            stopped: stopped_cause(&run, fact.budget_spent),
            live: live_facts(app, &run, &now, awake_since),
            reviews: reviews_of(&run),
            tokens: tokens.get(&run_id).copied().unwrap_or(0),
            run_id,
        });
    }
    facts
}
