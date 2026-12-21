//! The tests of spend and limits (`SPL-spend-and-limits.md`) and of the
//! spend of a turn (`GXD-graduation-execution.md` GXD-FR-FIUG, GXD-FR-GXIA).

use serde_json::json;

use super::ledger::{append, read_records};
use super::model::{
    gated_items, scopes_of, spend_of, SpendLimit, SpendRecord, SpendScope, TurnKind,
};
use super::ops::{load_impl, record_spend, set_limit_impl, FACTORY_SPEND_CHANGED};
use super::turn::{turn_kind, usage_of};

use super::usage::{usage_of_stdout, TurnUsage};
use crate::delivery::github::tests::fake::listen;
use crate::factory::orchestrator::model::PauseReason;
use crate::factory::orchestrator::store::{home, load};
use crate::factory::orchestrator::tests_fake::flow_harness;
use crate::flow_validation::model::parse_valid;
use crate::logging::BUFFER;
use crate::project_settings::factory_settings::{FactoryLimit, LimitScope};
use crate::tools::agent_exec::{AgentExecution, ProcessOutcome};

fn record(
    run: &str,
    milestone: Option<&str>,
    release: Option<&str>,
    tokens: (u64, u64),
    money: Option<f64>,
) -> SpendRecord {
    SpendRecord {
        at: "2026-01-01T00:00:00Z".into(),
        turn: TurnKind::Work,
        run_id: Some(run.into()),
        item_id: Some("t1".into()),
        conversation_id: None,
        milestone: milestone.map(str::to_string),
        release: release.map(str::to_string),
        input: tokens.0,
        output: tokens.1,
        money,
    }
}

/// A run record with the fields that have no default.
fn run(id: &str) -> crate::graduation::GraduationRun {
    serde_json::from_value(json!({
        "id": id, "state": "queued", "createdAt": "", "updatedAt": "",
        "input": { "draftId": "", "draftName": "", "prompt": "", "promptChecksum": "", "capturedAt": "" }
    }))
    .expect("a run record")
}

fn milestone(id: &str) -> SpendScope {
    SpendScope::Milestone { item_id: id.into() }
}

// GXD-FR-FIUG, SPL-FR-MKSC: Claude Code reports the tokens with the cache
// and the cost in US dollars; the last result event counts.
#[test]
fn claude_code_reports_tokens_and_money() {
    let stdout = [
        json!({ "type": "assistant", "message": {} }).to_string(),
        json!({ "type": "result", "usage": { "input_tokens": 1 }, "total_cost_usd": 0.5 })
            .to_string(),
        json!({ "type": "result", "subtype": "success", "total_cost_usd": 0.25,
            "usage": { "input_tokens": 10, "cache_creation_input_tokens": 5,
                       "cache_read_input_tokens": 100, "output_tokens": 7 } })
        .to_string(),
    ]
    .join("\n");
    assert_eq!(
        usage_of_stdout(&stdout),
        Some(TurnUsage { input: 115, output: 7, money: Some(0.25) })
    );
}

// GXD-FR-FIUG, SPL-FR-MKSC: Codex reports tokens alone, summed over its
// turns, and no money is estimated.
#[test]
fn codex_reports_tokens_alone() {
    let stdout = [
        "not json",
        &json!({ "type": "turn.completed", "usage": { "input_tokens": 20, "cached_input_tokens": 5, "output_tokens": 3 } }).to_string(),
        &json!({ "type": "turn.completed", "usage": { "input_tokens": 2, "output_tokens": 1 } }).to_string(),
    ]
    .join("\n");
    assert_eq!(usage_of_stdout(&stdout), Some(TurnUsage { input: 22, output: 4, money: None }));
    assert_eq!(usage_of_stdout("plain text\n"), None);
}

// GXD-FR-GXIA: a turn that ran and stopped records what it reported, zero
// where it reported nothing; a turn that never ran records nothing.
#[test]
fn a_stopped_turn_records_what_it_reported() {
    let execution = |stdout: &str| AgentExecution {
        process_outcome: ProcessOutcome::Cancelled,
        exit_code: None,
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
    };
    let line =
        json!({ "type": "turn.completed", "usage": { "input_tokens": 4, "output_tokens": 2 } })
            .to_string();
    assert_eq!(
        usage_of(&Ok(execution(&line))),
        Some(TurnUsage { input: 4, output: 2, money: None })
    );
    assert_eq!(usage_of(&Ok(execution(""))), Some(TurnUsage::default()));
}

// SPL-FR-VTQE: the kind of a turn follows the part of the loop.
#[test]
fn the_turn_kind_follows_the_part() {
    let run = run("g-1");
    assert_eq!(turn_kind(&run, "work"), TurnKind::Work);
    assert_eq!(turn_kind(&run, "review"), TurnKind::Review);
    assert_eq!(turn_kind(&run, "proof"), TurnKind::Proof);
    assert_eq!(turn_kind(&run, "semantic_merge"), TurnKind::Merge);
}

// SPL-FR-TNGS, SPL-FR-HYLY: the spend of a scope sums its records; money is
// null where no record holds money; a run with a record with no money is
// counted; the limit is reached at or above a value.
#[test]
fn spend_sums_the_records_of_the_scope() {
    let records = vec![
        record("r1", Some("m1"), Some("1.0"), (10, 5), Some(0.5)),
        record("r1", Some("m1"), Some("1.0"), (1, 1), None),
        record("r2", Some("m2"), Some("1.0"), (100, 0), None),
        SpendRecord {
            turn: TurnKind::Discussion,
            run_id: None,
            item_id: None,
            ..record("x", None, None, (3, 3), Some(1.0))
        },
    ];
    let limits = vec![FactoryLimit {
        scope: LimitScope::Milestone { item_id: "m1".into() },
        money: Some(0.5),
        tokens: None,
    }];
    let m1 = spend_of(&records, &milestone("m1"), &limits);
    assert_eq!((m1.tokens.input, m1.tokens.output), (11, 6));
    assert_eq!(m1.money, Some(0.5));
    assert_eq!(m1.currency, Some("USD"));
    assert_eq!((m1.runs, m1.runs_without_money), (1, 1));
    assert!(m1.reached, "0.5 is at the limit");
    let m2 = spend_of(&records, &milestone("m2"), &limits);
    assert_eq!(m2.money, None);
    assert_eq!(m2.currency, None);
    assert!(!m2.reached && m2.limit.is_none());
    let release = spend_of(&records, &SpendScope::Release { name: "1.0".into() }, &limits);
    assert_eq!(release.tokens.input, 111);
    // SPL-FR-QAOP: a discussion counts in the project scope alone.
    let project = spend_of(&records, &SpendScope::Project, &limits);
    assert_eq!(project.tokens.input, 114);
    assert_eq!(project.runs, 2);
}

// SPL-FR-KZPE: the scope of an item is its nearest milestone and the release
// of that milestone; a defect with a release of its own has no milestone.
#[test]
fn the_scope_of_an_item_is_its_milestone_and_release() {
    let doc = parse_valid(
        &json!({ "version": 3, "items": [
        { "id": "m1", "kind": "milestone", "name": "M1", "release": "1.0" },
        { "id": "t1", "kind": "task", "name": "T1", "parentId": "m1" },
        { "id": "d1", "kind": "defect", "name": "D1", "release": "2.0" },
        { "id": "t2", "kind": "task", "name": "T2" }
    ] })
        .to_string(),
    )
    .unwrap();
    assert_eq!(scopes_of(&doc, "t1"), (Some("m1".into()), Some("1.0".into())));
    assert_eq!(scopes_of(&doc, "d1"), (None, Some("2.0".into())));
    assert_eq!(scopes_of(&doc, "t2"), (None, None));
    let gated = gated_items(&doc, &[SpendScope::Release { name: "2.0".into() }]);
    assert_eq!(gated.into_iter().collect::<Vec<_>>(), ["d1"]);
}

// SPL-FR-NCAH: the records are appended to one file and read back; a damaged
// line is skipped.
#[test]
fn records_are_appended_and_read_back() {
    let h = flow_harness();
    let home = home(&h.handle()).unwrap();
    append(&home, &record("r1", None, None, (1, 2), None)).unwrap();
    home.dir.append_lines(home.spend_path(), &["{ damaged".to_string()]).unwrap();
    append(&home, &record("r2", None, None, (3, 4), Some(0.1))).unwrap();
    let records = read_records(&home);
    assert_eq!(records.len(), 2);
    assert_eq!(records[1].money, Some(0.1));
}

// SPL-FR-OPOU, SPL-FR-ZZMH: a limit is stored for a milestone or a release;
// the project scope, a value that is not positive, and a limit with no value
// are refused; a null removes the limit.
#[test]
fn set_limit_stores_and_refuses() {
    let h = flow_harness();
    let app = h.handle();
    let limit = |money: Option<f64>, tokens: Option<u64>| Some(SpendLimit { money, tokens });
    let err =
        set_limit_impl(&app, &BUFFER, SpendScope::Project, limit(Some(1.0), None)).unwrap_err();
    assert_eq!(err.code, "limit_scope_unsupported");
    assert_eq!(
        set_limit_impl(&app, &BUFFER, milestone("m1"), limit(Some(0.0), None)).unwrap_err().code,
        "limit_invalid"
    );
    assert_eq!(
        set_limit_impl(&app, &BUFFER, milestone("m1"), limit(None, None)).unwrap_err().code,
        "limit_invalid"
    );
    assert_eq!(
        set_limit_impl(&app, &BUFFER, milestone("f1"), limit(Some(1.0), None)).unwrap_err().code,
        "unknown_item"
    );
    let spend =
        set_limit_impl(&app, &BUFFER, milestone("m1"), limit(Some(2.0), Some(100))).unwrap();
    assert_eq!(spend.limit, Some(SpendLimit { money: Some(2.0), tokens: Some(100) }));
    let release = SpendScope::Release { name: "1.0".into() };
    set_limit_impl(&app, &BUFFER, release.clone(), limit(None, Some(5))).unwrap();
    let stored = crate::factory::settings::read_record(&h.root()).unwrap().limits;
    assert_eq!(stored.len(), 2);
    let spend = set_limit_impl(&app, &BUFFER, milestone("m1"), None).unwrap();
    assert!(spend.limit.is_none());
    assert_eq!(
        load_impl(&app, &BUFFER, release).unwrap().limit,
        Some(SpendLimit { money: None, tokens: Some(5) })
    );
}

// SPL-FR-VSIM, SPL-FR-FAEL: a record that reaches a limit pauses the Factory
// with `cost_gate` and emits the scopes; a pause with another reason stays.
#[test]
fn a_record_at_the_limit_pauses_the_factory() {
    let h = flow_harness();
    let app = h.handle();
    let seen = listen(&app, FACTORY_SPEND_CHANGED);
    set_limit_impl(
        &app,
        &BUFFER,
        milestone("m1"),
        Some(SpendLimit { money: None, tokens: Some(10) }),
    )
    .unwrap();
    assert!(
        !record_spend(&app, &BUFFER, record("r1", Some("m1"), Some("1.0"), (4, 4), None)).unwrap()
    );
    assert!(load(&home(&app).unwrap()).unwrap().pause.is_none());
    assert!(
        record_spend(&app, &BUFFER, record("r1", Some("m1"), Some("1.0"), (1, 1), None)).unwrap()
    );
    let pause = load(&home(&app).unwrap()).unwrap().pause.unwrap();
    assert_eq!(pause.reason, PauseReason::CostGate);
    let events = seen.lock().unwrap().clone();
    assert_eq!(events.len(), 3, "a limit and two records");
    assert!(
        events[2].contains("\"kind\":\"milestone\"") && events[2].contains("\"kind\":\"release\"")
    );
    assert!(
        !record_spend(&app, &BUFFER, record("r1", Some("m1"), None, (1, 1), None)).unwrap(),
        "already paused"
    );
}

// SPL-FR-NYMY: a limit after which no scope is reached clears a `cost_gate`
// pause; a pause with another reason stays.
#[test]
fn raising_the_limit_clears_the_cost_gate() {
    let h = flow_harness();
    let app = h.handle();
    set_limit_impl(
        &app,
        &BUFFER,
        milestone("m1"),
        Some(SpendLimit { money: None, tokens: Some(2) }),
    )
    .unwrap();
    record_spend(&app, &BUFFER, record("r1", Some("m1"), None, (2, 0), None)).unwrap();
    assert!(load(&home(&app).unwrap()).unwrap().pause.is_some());
    set_limit_impl(
        &app,
        &BUFFER,
        milestone("m1"),
        Some(SpendLimit { money: None, tokens: Some(3) }),
    )
    .unwrap();
    assert!(load(&home(&app).unwrap()).unwrap().pause.is_none());
    crate::factory::orchestrator::ops_control::set_pause(&app, PauseReason::Author).unwrap();
    set_limit_impl(&app, &BUFFER, milestone("m1"), None).unwrap();
    assert_eq!(load(&home(&app).unwrap()).unwrap().pause.unwrap().reason, PauseReason::Author);
}

// SPL-FR-HLVV: each operation refuses with `no_project_open`.
#[test]
fn spend_operations_refuse_without_a_project() {
    let h = flow_harness();
    h.close();
    let app = h.handle();
    assert_eq!(load_impl(&app, &BUFFER, SpendScope::Project).unwrap_err().code, "no_project_open");
    assert_eq!(
        set_limit_impl(&app, &BUFFER, milestone("m1"), None).unwrap_err().code,
        "no_project_open"
    );
    assert_eq!(
        record_spend(&app, &BUFFER, record("r", None, None, (0, 0), None)).unwrap_err().code,
        "no_project_open"
    );
}

/// A turn that ran and wrote `stdout`.
fn ran(stdout: &str) -> Result<AgentExecution, crate::tools::agent_exec::AgentExecutionError> {
    Ok(AgentExecution {
        process_outcome: ProcessOutcome::Timeout,
        exit_code: None,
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

// GXD-FR-FIUG, GXD-FR-GXIA, SPL-FR-VTQE, SPL-FR-KZPE: the record of a turn
// that timed out holds the item, its scopes, the tokens, and the money that
// the backend reported; a turn that never ran makes no record.
#[test]
fn a_turn_makes_a_record_of_its_item() {
    let stdout = json!({ "type": "result", "total_cost_usd": 0.4,
        "usage": { "input_tokens": 3, "output_tokens": 2 } })
    .to_string();
    let scopes = (Some("m1".to_string()), Some("1.0".to_string()));
    let run = run("g-1");
    let record =
        super::turn::spend_record_of("t1", &run, "review", &ran(&stdout), scopes.clone()).unwrap();
    assert_eq!(record.turn, TurnKind::Review);
    assert_eq!((record.item_id.as_deref(), record.run_id.as_deref()), (Some("t1"), Some("g-1")));
    assert_eq!((record.milestone.as_deref(), record.release.as_deref()), (Some("m1"), Some("1.0")));
    assert_eq!((record.input, record.output, record.money), (3, 2, Some(0.4)));
    let never = Err(crate::tools::agent_exec::AgentExecutionError::RuntimeUnavailable);
    assert!(super::turn::spend_record_of("t1", &run, "work", &never, scopes).is_none());
}

// FOR-FR-BIPY, GXD-FR-FIUG: a run belongs to the task record that lists it,
// to the record of its task branch, or to the record of the run it was
// restarted from; any other run belongs to no item and records nothing.
#[test]
fn a_run_belongs_to_its_task_record() {
    use crate::factory::orchestrator::store::{StateFile, TaskRecord};
    let mut state = StateFile::default();
    state.tasks.push(TaskRecord {
        item_id: "t1".into(),
        stream_id: Some("s1".into()),
        runs: vec!["g-1".into()],
        merge_run: Some("m-1".into()),
        ..TaskRecord::default()
    });
    let item = |run: &crate::graduation::GraduationRun| super::turn::item_of_run(&state, run);
    assert_eq!(item(&run("g-1")).as_deref(), Some("t1"));
    assert_eq!(item(&run("m-1")).as_deref(), Some("t1"));
    let mut on_branch = run("g-2");
    on_branch.stream_id = "s1".into();
    assert_eq!(item(&on_branch).as_deref(), Some("t1"));
    let mut restarted = run("g-3");
    restarted.restarted_from_run_id = Some("g-1".into());
    assert_eq!(item(&restarted).as_deref(), Some("t1"));
    assert_eq!(item(&run("other")), None);
    let h = flow_harness();
    let app = h.handle();
    let line =
        json!({ "type": "turn.completed", "usage": { "input_tokens": 4, "output_tokens": 2 } });
    super::turn::record_turn(&app, &run("other"), "work", &ran(&line.to_string()));
    assert!(read_records(&home(&app).unwrap()).is_empty());
}

// FOR-FR-KOML, SPL-FR-VSIM: a stored limit makes the orchestrator compute
// the gated items again.
#[test]
fn a_stored_limit_makes_a_pass() {
    let h = flow_harness();
    let before = crate::factory::orchestrator::recompute::scheduled_for_test();
    set_limit_impl(
        &h.handle(),
        &BUFFER,
        milestone("m1"),
        Some(SpendLimit { money: Some(1.0), tokens: None }),
    )
    .unwrap();
    assert_eq!(crate::factory::orchestrator::recompute::scheduled_for_test(), before + 1);
}
