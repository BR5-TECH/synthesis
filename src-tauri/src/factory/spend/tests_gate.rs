//! The tests of the cost gate (`SPL-spend-and-limits.md` SPL-FR-HYLY,
//! SPL-FR-VSIM, SPL-FR-NYMY): a spend file that cannot be read, the record
//! of a turn on disk before the next start, limits in more than one scope,
//! the release scope, and the starts that the orchestrator makes by itself.

use serde_json::json;

use super::ledger::{append, read_records};
use super::model::{SpendLimit, SpendRecord, SpendScope, TurnKind};
use super::ops::{load_impl, record_spend, set_limit_impl};
use crate::delivery::github::tests::fake::Harness;
use crate::factory::hld::ChangeRequestRef;
use crate::factory::orchestrator::model::{AutonomyScope, PauseReason, Refused, StartResult};
use crate::factory::orchestrator::ops_control::{get_state_impl, set_autonomy_impl};
use crate::factory::orchestrator::ops_items::{approve_impl, link_change_request_impl};
use crate::factory::orchestrator::start::{start_due, start_factory_runs_impl};
use crate::factory::orchestrator::store::{home, load, update};
use crate::factory::orchestrator::tests_fake::{flow_harness, plan_body, FakeEffects, FLOW};
use crate::logging::BUFFER;
use crate::project_settings::factory_settings::AutonomyLevel;
use crate::tools::agent_exec::{AgentExecution, AgentExecutionError, ProcessOutcome};

fn record(milestone: Option<&str>, release: Option<&str>, tokens: u64) -> SpendRecord {
    SpendRecord {
        at: "2026-01-01T00:00:00Z".into(),
        turn: TurnKind::Work,
        run_id: Some("r1".into()),
        item_id: Some("t9".into()),
        conversation_id: None,
        milestone: milestone.map(str::to_string),
        release: release.map(str::to_string),
        input: tokens,
        output: 0,
        money: None,
    }
}

fn milestone(id: &str) -> SpendScope {
    SpendScope::Milestone { item_id: id.into() }
}

fn release(name: &str) -> SpendScope {
    SpendScope::Release { name: name.into() }
}

fn tokens(limit: u64) -> Option<SpendLimit> {
    Some(SpendLimit { money: None, tokens: Some(limit) })
}

fn pause_of(h: &Harness) -> Option<PauseReason> {
    load(&home(&h.handle()).unwrap()).unwrap().pause.map(|p| p.reason)
}

fn refused(id: &str, reason: &str) -> Refused {
    Refused { item_id: id.into(), reason: reason.into() }
}

/// Approve `f1`, and link and approve `t1`, `t2`, and `d1`.
fn ready(h: &Harness, fx: &FakeEffects) {
    let app = h.handle();
    let rev = || get_state_impl(&app, &BUFFER, fx).unwrap().plan_revision;
    for id in ["t1", "t2", "d1"] {
        let cr = ChangeRequestRef::Openspec { change: format!("c-{id}") };
        link_change_request_impl(&app, &BUFFER, fx, id, cr).unwrap();
    }
    for id in ["f1", "t1", "t2", "d1"] {
        approve_impl(&app, &BUFFER, fx, id, &rev()).unwrap();
    }
}

/// Replace the spend file with bytes that are not UTF-8, so the file is
/// there and cannot be read.
fn damage_spend_file(h: &Harness) {
    let home = home(&h.handle()).unwrap();
    home.dir.write_bytes_atomic(home.spend_path(), &[0xff, 0xfe, b'{', 0xc3]).unwrap();
}

/// A turn that ran and wrote `stdout`.
fn ran(stdout: &str) -> Result<AgentExecution, AgentExecutionError> {
    Ok(AgentExecution {
        process_outcome: ProcessOutcome::Completed,
        exit_code: Some(0),
        response: None,
        stdout: crate::tools::agent_exec::runtime::CapturedStream {
            bytes: stdout.as_bytes().to_vec(),
            truncated: false,
        },
        stderr: Default::default(),
        duration_ms: 0,
        resume_unavailable: false,
        session: None,
        refusal: None,
        vendor_failure: None,
        container_removed: true,
    })
}

/// A run record with the fields that have no default.
fn run(id: &str) -> crate::graduation::GraduationRun {
    serde_json::from_value(json!({
        "id": id, "state": "working", "createdAt": "", "updatedAt": "",
        "input": { "draftId": "", "draftName": "", "prompt": "", "promptChecksum": "", "capturedAt": "" }
    }))
    .expect("a run record")
}

// SPL-FR-NCAH, SPL-FR-HYLY: while the spend file is there and cannot be
// read, each scope with a limit is `reached`, and a scope with no limit is
// not. SPL-FR-NYMY, SPL-FR-VSIM: a raised limit does not clear the
// `cost_gate` pause while the spend cannot be read.
#[test]
fn an_unreadable_spend_file_counts_each_limit_as_reached() {
    let h = flow_harness();
    let app = h.handle();
    set_limit_impl(&app, &BUFFER, milestone("m1"), tokens(2)).unwrap();
    assert!(record_spend(&app, &BUFFER, record(Some("m1"), None, 2)).unwrap());
    assert_eq!(pause_of(&h), Some(PauseReason::CostGate));
    damage_spend_file(&h);
    let m1 = load_impl(&app, &BUFFER, milestone("m1")).unwrap();
    assert!(m1.reached, "a scope with a limit fails closed");
    assert_eq!((m1.tokens.input, m1.tokens.output), (0, 0));
    assert!(!load_impl(&app, &BUFFER, release("1.0")).unwrap().reached, "no limit");
    assert!(!load_impl(&app, &BUFFER, SpendScope::Project).unwrap().reached);
    let raised = set_limit_impl(&app, &BUFFER, milestone("m1"), tokens(1_000)).unwrap();
    assert!(raised.reached);
    assert_eq!(pause_of(&h), Some(PauseReason::CostGate), "the pause stays");
}

// SPL-FR-NCAH, SPL-FR-HYLY, SPL-FR-VSIM, FOR-FR-OEMA: while the spend file
// cannot be read, a start refuses each item in a scope with a limit with
// `cost_gate`; an item in no limited scope starts.
#[test]
fn an_unreadable_spend_file_gates_the_starts() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    ready(&h, &fx);
    let app = h.handle();
    set_limit_impl(&app, &BUFFER, milestone("m1"), tokens(1_000)).unwrap();
    damage_spend_file(&h);
    let result =
        start_factory_runs_impl(&app, &BUFFER, &fx, vec!["t1".into(), "d1".into()], vec![])
            .unwrap();
    assert_eq!(result.started, ["d1"]);
    assert_eq!(result.refused, [refused("t1", "cost_gate")]);
    assert_eq!(pause_of(&h), None, "a start does not pause the Factory");
}

// SPL-FR-VSIM, GXD-FR-FIUG, SPL-FR-KZPE: when `record_turn` returns, the
// record of the turn is on disk with the milestone and the release of its
// item, and a record at the limit has paused the Factory with `cost_gate`.
#[test]
fn a_turn_record_is_on_disk_when_record_turn_returns() {
    let h = flow_harness();
    let app = h.handle();
    let home = home(&app).unwrap();
    update(&home, |state| {
        state.task_mut("t1").runs.push("g-1".into());
        Ok(())
    })
    .unwrap();
    set_limit_impl(&app, &BUFFER, milestone("m1"), tokens(10)).unwrap();
    let stdout =
        json!({ "type": "turn.completed", "usage": { "input_tokens": 8, "output_tokens": 4 } })
            .to_string();
    super::turn::record_turn(&app, &run("g-1"), "work", &ran(&stdout));
    let records = read_records(&home);
    assert_eq!(records.len(), 1);
    let r = &records[0];
    assert_eq!((r.item_id.as_deref(), r.run_id.as_deref()), (Some("t1"), Some("g-1")));
    assert_eq!((r.milestone.as_deref(), r.release.as_deref()), (Some("m1"), Some("1.0")));
    assert_eq!((r.input, r.output, r.money), (8, 4, None));
    assert_eq!(pause_of(&h), Some(PauseReason::CostGate));
}

// SPL-FR-NYMY, SPL-FR-VSIM: with two scopes reached, a limit raised in one
// scope keeps the `cost_gate` pause; the limit raised in the second scope
// clears it.
#[test]
fn the_cost_gate_stays_while_any_scope_is_reached() {
    let h = flow_harness();
    let app = h.handle();
    set_limit_impl(&app, &BUFFER, milestone("m1"), tokens(5)).unwrap();
    set_limit_impl(&app, &BUFFER, release("2.0"), tokens(5)).unwrap();
    assert!(record_spend(&app, &BUFFER, record(Some("m1"), None, 5)).unwrap());
    assert!(!record_spend(&app, &BUFFER, record(None, Some("2.0"), 5)).unwrap(), "paused");
    assert!(load_impl(&app, &BUFFER, release("2.0")).unwrap().reached);
    let m1 = set_limit_impl(&app, &BUFFER, milestone("m1"), tokens(100)).unwrap();
    assert!(!m1.reached);
    assert_eq!(pause_of(&h), Some(PauseReason::CostGate), "release 2.0 is still reached");
    set_limit_impl(&app, &BUFFER, release("2.0"), tokens(100)).unwrap();
    assert_eq!(pause_of(&h), None);
}

/// Start `t1` and `d1` of a plan whose defect `d1` belongs to release `2.0`
/// directly, with the limit of release `name` reached.
fn start_with_release_reached(name: &str) -> StartResult {
    let h = flow_harness();
    let mut body = plan_body();
    body["items"][4]["release"] = json!("2.0");
    h.write(FLOW, &body.to_string());
    let fx = FakeEffects::default();
    ready(&h, &fx);
    let app = h.handle();
    set_limit_impl(&app, &BUFFER, release(name), tokens(3)).unwrap();
    append(&home(&app).unwrap(), &record(None, Some(name), 3)).unwrap();
    assert_eq!(pause_of(&h), None, "the record was appended without the gate check");
    start_factory_runs_impl(&app, &BUFFER, &fx, vec!["t1".into(), "d1".into()], vec![]).unwrap()
}

// SPL-FR-VSIM, FOR-FR-OEMA, SPL-FR-KZPE: a reached release limit refuses
// with `cost_gate` each item of the release: a task through the release of
// its milestone, and a defect that names the release itself (FGV-FR-ZUMC).
#[test]
fn a_release_limit_gates_the_items_of_the_release() {
    let one = start_with_release_reached("1.0");
    assert_eq!(one.started, ["d1"]);
    assert_eq!(one.refused, [refused("t1", "cost_gate")]);
    let two = start_with_release_reached("2.0");
    assert_eq!(two.started, ["t1"]);
    assert_eq!(two.refused, [refused("d1", "cost_gate")]);
}

// FOR-FR-KOML, SPL-FR-VSIM: at `next_gate`, the orchestrator starts no item
// whose limit is reached, also while the Factory is not paused; once the
// limit is raised, it starts the item.
#[test]
fn next_gate_starts_no_gated_item() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    ready(&h, &fx);
    let app = h.handle();
    let scope = AutonomyScope::Milestone { item_id: "m1".into() };
    set_autonomy_impl(&app, &BUFFER, &fx, scope, Some(AutonomyLevel::NextGate)).unwrap();
    set_limit_impl(&app, &BUFFER, milestone("m1"), tokens(3)).unwrap();
    append(&home(&app).unwrap(), &record(Some("m1"), None, 3)).unwrap();
    assert_eq!(pause_of(&h), None);
    assert!(start_due(&app, &BUFFER, &fx).unwrap().is_empty(), "t1 is at the cost gate");
    assert!(fx.calls().is_empty());
    set_limit_impl(&app, &BUFFER, milestone("m1"), tokens(100)).unwrap();
    assert_eq!(start_due(&app, &BUFFER, &fx).unwrap(), ["t1"]);
}
