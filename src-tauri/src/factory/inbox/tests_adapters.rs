//! The tests of the inbound adapters of the decision inbox
//! (`DIB-decision-inbox.md` DIB-FR-YAIQ, DIB-FR-BWMG, DIB-FR-VUWC,
//! DIB-FR-VRDP, DIB-FR-IJHY).

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use super::adapters::{
    self, live_question_of, Adapter, AdapterInputs, InboundItem, LiveQuestion, ADAPTERS,
};
use super::assemble::{assemble, assemble_with, Assembled, Reads};
use super::model::{InboxGroup, InboxInputs, InboxKind};
use super::ops::{emit_if_changed, list_impl, ADAPTER_FAILED, ADAPTER_MS_PREFIX};
use super::tests::Fx;
use crate::factory::intake::model::WaitingRequest;
use crate::factory::orchestrator::go::model::PackageKind;
use crate::factory::orchestrator::model::{ApprovalState, FactoryPause, ItemStatus, PauseReason};
use crate::factory::orchestrator::status::RunFact;
use crate::factory::orchestrator::store::ItemWorkRecord;
use crate::factory::orchestrator::tests_fake::{flow_harness, FakeEffects};
use crate::graduation::{
    GraduationEscalation, GraduationEscalationOrigin, GraduationEscalationQuestion,
    GraduationEscalationRoute as Route, GraduationRun, GraduationRunState as S,
};
use crate::logging::{LogBuffer, LogFilter, LogLevel, LogRecord, BUFFER};

const LIVE_UNTIL: &str = "2026-12-20T00:30:00Z";

impl Fx {
    fn assemble(&self, live: &HashMap<String, LiveQuestion>, reads: &Reads) -> Assembled {
        let inputs = self.inputs();
        let entries = HashMap::new();
        assemble(
            &AdapterInputs {
                base: &inputs,
                live_questions: live,
                run_entries: &entries,
                waiting_requests: &[],
                conflicts: None,
                drift: &[],
            },
            reads,
        )
    }

    /// Item `t4` runs `r4`, in `state`.
    fn with_running_t4(mut self, state: S) -> Self {
        self.items[4].status = ItemStatus::Running;
        self.store.tasks.push(ItemWorkRecord {
            item_id: "t4".into(),
            runs: vec!["r4".into()],
            ..ItemWorkRecord::default()
        });
        self.runs.insert(
            "r4".into(),
            RunFact {
                state,
                updated_at: "2026-01-09T00:00:00Z".into(),
                asked_by: Some("codex".into()),
                asked_at: Some("2026-01-08T00:00:00Z".into()),
                ..RunFact::default()
            },
        );
        self
    }
}

fn live(run_id: &str, until: Option<&str>) -> HashMap<String, LiveQuestion> {
    HashMap::from([(run_id.to_string(), LiveQuestion { live_until: until.map(str::to_string) })])
}

// DIB-FR-YAIQ, DIB-FR-BWMG: the registry holds the twelve adapters of the
// spec, and each kind has exactly one adapter.
#[test]
fn each_kind_has_exactly_one_adapter() {
    let names: Vec<&str> = ADAPTERS.iter().map(|a| a.name).collect();
    assert_eq!(
        names,
        [
            "run_questions",
            "failed_runs",
            "cost_gate",
            "intake",
            "approvals",
            "hld",
            "queue_proposals",
            "focus_proposals",
            "merges",
            "follow_ups",
            "conflicts",
            "drift"
        ]
    );
    for kind in InboxKind::ALL {
        let owners: Vec<&str> =
            ADAPTERS.iter().filter(|a| a.kinds.contains(&kind)).map(|a| a.name).collect();
        assert_eq!(owners.len(), 1, "{kind:?} is owned by {owners:?}");
    }
    let owned: usize = ADAPTERS.iter().map(|a| a.kinds.len()).sum();
    assert_eq!(owned, InboxKind::ALL.len());
    use InboxKind::*;
    let of = |name: &str| ADAPTERS.iter().find(|a| a.name == name).unwrap().kinds.to_vec();
    assert_eq!(of("approvals"), [Go]);
}

fn rogue(_: &AdapterInputs<'_>) -> Vec<InboundItem> {
    vec![
        InboundItem::new(InboxKind::Merge, Some("x".into()), "M".into(), "a".into()),
        InboundItem::new(InboxKind::CostGate, None, "G".into(), "b".into()),
        InboundItem::new(InboxKind::FollowUp, Some("y".into()), "H".into(), "c".into()),
    ]
}

// DIB-FR-BWMG, DIB-FR-SHUT, DIB-FR-JBAS, DIB-FR-WQQN: the core gives each
// item its id from its kind and its source, the group of its kind, and its
// place in the order. It keeps no item of a kind that the adapter does not
// own.
#[test]
fn the_core_gives_ids_groups_and_order() {
    let fx = Fx::new();
    let inputs = InboxInputs { items: &[], ..fx.inputs() };
    let registry = [Adapter {
        name: "rogue",
        kinds: &[InboxKind::FollowUp, InboxKind::CostGate],
        items: rogue,
    }];
    let none = HashMap::new();
    let no_entries = HashMap::new();
    let sources = AdapterInputs {
        base: &inputs,
        live_questions: &none,
        run_entries: &no_entries,
        waiting_requests: &[],
        conflicts: None,
        drift: &[],
    };
    let out = assemble_with(&registry, &sources, &Reads::default());
    let shape: Vec<(&str, InboxKind, InboxGroup)> =
        out.items.iter().map(|i| (i.id.as_str(), i.kind, i.group)).collect();
    assert_eq!(
        shape,
        [
            ("cost_gate", InboxKind::CostGate, InboxGroup::BlocksWork),
            ("follow_up:y", InboxKind::FollowUp, InboxGroup::Approvals)
        ],
        "the merge is not of a kind the adapter owns"
    );
    assert_eq!(out.reports.len(), 1);
    assert_eq!((out.reports[0].name, out.reports[0].fault), ("rogue", None));
}

// DIB-FR-HYGC, DIB-FR-LREH, DIB-FR-JBAS, DIB-FR-WQQN, DIB-FR-DWWK: a request whose
// questions wait is an item before each go, with its source and with no
// recommendation. The package that answers a request names its source, and says
// what it makes.
#[test]
fn a_request_from_outside_asks_and_its_package_names_the_source() {
    let mut fx = Fx::new();
    let mut answer = super::tests::proposal("p9", &["Alerts"], None);
    answer.from = Some("claude".into());
    answer.packages[0].makes = Some(PackageKind::Task);
    answer.packages[0].ticket = Some(290);
    fx.proposals = vec![answer];
    let inputs = fx.inputs();
    let waiting = [WaitingRequest {
        id: "q1".into(),
        title: "Fix the alerts".into(),
        from: "claude".into(),
        discussion_id: "d1".into(),
        questions: 2,
        asked_at: "2026-01-02T00:00:00Z".into(),
    }];
    let sources = AdapterInputs {
        base: &inputs,
        live_questions: &HashMap::new(),
        run_entries: &HashMap::new(),
        waiting_requests: &waiting,
        conflicts: None,
        drift: &[],
    };
    let items = assemble(&sources, &Reads::default()).items;
    let at = items.iter().position(|i| i.id == "request_question:q1").expect("the request");
    let asks = serde_json::to_value(&items[at]).unwrap();
    assert_eq!((&asks["group"], &asks["title"]), (&"approvals".into(), &"Fix the alerts".into()));
    assert_eq!(
        (&asks["from"], &asks["since"]),
        (&"claude".into(), &waiting[0].asked_at.clone().into())
    );
    let request = serde_json::json!({ "id": "q1", "discussionId": "d1", "questions": 2 });
    assert_eq!(asks["request"], request);
    assert!(items[at].recommendation.is_none());
    let package = items.iter().position(|i| i.id.starts_with("go:package:p9")).expect("the go");
    let first_go = items.iter().position(|i| i.kind == InboxKind::Go).unwrap();
    assert!(at < first_go);
    let go = serde_json::to_value(&items[package]).unwrap();
    assert_eq!((&go["from"], &go["go"]["makes"]), (&"claude".into(), &"task".into()));
    assert_eq!(go["go"]["ticket"], 290);
    assert_eq!(go["go"]["withoutTask"], 0, "the text of one task is no task of its own");
}

// DIB-FR-VUWC: an adapter whose source did not read contributes no item, and
// the other adapters still answer. The report names the adapter and the
// error kind.
#[test]
fn a_fault_removes_the_items_of_its_adapter_alone() {
    let mut fx = Fx::new();
    fx.items[0].approval = ApprovalState::Proposed;
    fx.pause =
        Some(FactoryPause { reason: PauseReason::CostGate, at: "2026-03-01T00:00:00Z".into() });
    let whole = fx.assemble(&HashMap::new(), &Reads::default());
    let kinds = |a: &Assembled| a.items.iter().map(|i| i.kind).collect::<HashSet<_>>();
    assert!(kinds(&whole).contains(&InboxKind::Go));
    let mut reads = Reads::default();
    assert!(reads.timed(adapters::APPROVALS, || Err::<(), _>("io")).is_none());
    let out = fx.assemble(&HashMap::new(), &reads);
    let got = kinds(&out);
    assert!(!got.contains(&InboxKind::Go), "it is of the failed adapter");
    for kind in
        [InboxKind::RunQuestion, InboxKind::FailedRun, InboxKind::CostGate, InboxKind::Merge]
    {
        assert!(got.contains(&kind), "{kind:?} is of an adapter that read");
    }
    let faults: Vec<(&str, &str)> =
        out.reports.iter().filter_map(|r| r.fault.map(|f| (r.name, f))).collect();
    assert_eq!(faults, [("approvals", "io")]);
    assert_eq!(out.reports.len(), ADAPTERS.len());
}

// DIB-FR-VUWC, DIB-FR-IJHY: a read keeps its time under its adapter, and a
// read that succeeds keeps no fault.
#[test]
fn a_timed_read_keeps_its_value_or_its_error_kind() {
    let mut reads = Reads::default();
    assert_eq!(reads.timed(adapters::HLD, || Ok::<_, &str>(7)), Some(7));
    assert!(reads.faults.is_empty());
    assert!(reads.durations.contains_key(adapters::HLD));
    reads.durations.insert(adapters::MERGES, Duration::from_millis(40));
    let out = Fx::new().assemble(&HashMap::new(), &reads);
    let merges = out.reports.iter().find(|r| r.name == adapters::MERGES).unwrap();
    assert!(merges.duration >= Duration::from_millis(40), "the read time is part of it");
}

// DIB-FR-VRDP: an item whose `working` or `reviewing` run holds an open
// tool-form escalation makes a run question. It names the run, the item, and
// the agent that asked, and carries `liveUntil` while the escalation is live.
#[test]
fn an_open_tool_escalation_makes_a_run_question() {
    for state in [S::Working, S::Reviewing] {
        let fx = Fx::new().with_running_t4(state);
        let items = fx.assemble(&live("r4", Some(LIVE_UNTIL)), &Reads::default()).items;
        let question = items.iter().find(|i| i.id == "run_question:r4").expect("a question");
        assert_eq!(question.kind, InboxKind::RunQuestion);
        assert_eq!(question.group, InboxGroup::BlocksWork);
        assert_eq!(question.item_id.as_deref(), Some("t4"));
        assert_eq!(question.run_id.as_deref(), Some("r4"));
        assert_eq!(question.title, "T4");
        assert_eq!(question.asked_by.as_deref(), Some("codex"));
        assert_eq!(question.since, "2026-01-08T00:00:00Z");
        assert_eq!(question.live_until.as_deref(), Some(LIVE_UNTIL));
        let wire = serde_json::to_value(question).unwrap();
        assert_eq!(wire["liveUntil"], LIVE_UNTIL);
        // The rest question of `t1` and every other kind carry `null`.
        for other in items.iter().filter(|i| i.id != "run_question:r4") {
            let wire = serde_json::to_value(other).unwrap();
            assert!(wire["liveUntil"].is_null(), "{}", other.id);
            assert!(wire.as_object().unwrap().contains_key("liveUntil"), "{}", other.id);
        }
        let questions = items.iter().filter(|i| i.kind == InboxKind::RunQuestion).count();
        assert_eq!(questions, 2, "t1 rests on its question; t4 waits in its turn");
    }
}

// DIB-FR-VRDP: once the wait ends with no answer, the escalation stays open:
// the question stays, with `liveUntil` null.
#[test]
fn an_open_escalation_whose_wait_ended_keeps_its_question() {
    let fx = Fx::new().with_running_t4(S::Working);
    let items = fx.assemble(&live("r4", None), &Reads::default()).items;
    let question = items.iter().find(|i| i.id == "run_question:r4").expect("a question");
    assert_eq!(question.live_until, None);
    assert!(serde_json::to_value(question).unwrap()["liveUntil"].is_null());
}

// DIB-FR-VRDP: a run with no open tool-form escalation, and a run in a state
// other than `working` or `reviewing`, makes no live question.
#[test]
fn no_live_question_without_an_open_tool_escalation() {
    let fx = Fx::new().with_running_t4(S::Working);
    let items = fx.assemble(&HashMap::new(), &Reads::default()).items;
    assert!(!items.iter().any(|i| i.id == "run_question:r4"), "no escalation");
    let items = fx.assemble(&live("r9", Some(LIVE_UNTIL)), &Reads::default()).items;
    assert!(!items.iter().any(|i| i.id == "run_question:r4"), "another run");
    for state in [S::Queued, S::Proving, S::Blocked, S::Interrupted] {
        let fx = Fx::new().with_running_t4(state);
        let items = fx.assemble(&live("r4", Some(LIVE_UNTIL)), &Reads::default()).items;
        assert!(!items.iter().any(|i| i.id == "run_question:r4"), "{state:?}");
    }
    // The question of a run at rest carries no live wait.
    let items = Fx::new().assemble(&live("r1", Some(LIVE_UNTIL)), &Reads::default()).items;
    let rest = items.iter().find(|i| i.id == "run_question:r1").unwrap();
    assert_eq!(rest.live_until, None);
}

fn escalated(state: S, route: Route, until: Option<&str>) -> GraduationRun {
    let mut run = GraduationRun::new_for_test("run-1", "d1", "2026-01-01T00:00:00Z");
    run.state = state;
    run.escalation = Some(GraduationEscalation {
        reason: "a reason".into(),
        questions: vec![GraduationEscalationQuestion {
            position: 1,
            question: "Which one?".into(),
            options: Vec::new(),
        }],
        origin: GraduationEscalationOrigin::Work,
        raised_at: "2026-01-02T00:00:00Z".into(),
        resume: None,
        route,
        live_until: until.map(str::to_string),
    });
    run
}

// DIB-FR-VRDP: a run record holds an open tool-form escalation where the
// run is `working` or `reviewing` and the escalation came by the tool route.
#[test]
fn a_run_record_holds_a_live_question_on_the_tool_route_alone() {
    let found = live_question_of;
    assert_eq!(
        found(&escalated(S::Working, Route::Tool, Some(LIVE_UNTIL))),
        Some(LiveQuestion { live_until: Some(LIVE_UNTIL.into()) })
    );
    assert_eq!(
        found(&escalated(S::Reviewing, Route::Tool, None)),
        Some(LiveQuestion { live_until: None })
    );
    assert_eq!(found(&escalated(S::Working, Route::Envelope, None)), None);
    assert_eq!(found(&escalated(S::Working, Route::Result, None)), None);
    assert_eq!(found(&escalated(S::AwaitingAuthor, Route::Tool, None)), None);
    let mut quiet = escalated(S::Working, Route::Tool, None);
    quiet.escalation = None;
    assert_eq!(found(&quiet), None);
}

/// A harness whose task `t1` is approved and started as `run-1`, and that
/// run is `working`.
pub(super) fn started_t1() -> (crate::delivery::github::tests::fake::Harness, FakeEffects) {
    use crate::factory::hld::TaskText;
    use crate::factory::orchestrator::ops_control::get_state_impl;
    use crate::factory::orchestrator::ops_items::{approve_impl, link_task_text_impl};
    use crate::factory::orchestrator::start::start_factory_runs_impl;
    let h = flow_harness();
    let fx = FakeEffects::default();
    let app = h.handle();
    h.write("openspec/changes/c-t1/proposal.md", "## Why\nA reason.\n");
    let task_text = TaskText::Openspec { change: "c-t1".into() };
    link_task_text_impl(&app, &BUFFER, &fx, "t1", task_text).unwrap();
    for id in ["f1", "t1"] {
        let revision = get_state_impl(&app, &BUFFER, &fx).unwrap().plan_revision;
        approve_impl(&app, &BUFFER, &fx, id, &revision).unwrap();
    }
    let started = start_factory_runs_impl(&app, &BUFFER, &fx, vec!["t1".into()], vec![]).unwrap();
    assert_eq!(started.started, ["t1"]);
    fx.set_run("run-1", S::Working);
    (h, fx)
}

// DIB-FR-VRDP, DIB-FR-YWOK: `list_factory_inbox` reads the run record of a
// working run, and lists its open tool-form escalation as a run question
// with `liveUntil`. The end of the live wait changes the list, so the
// inbox event is emitted again.
#[test]
fn the_list_reads_the_live_escalation_of_a_run_record() {
    let (h, fx) = started_t1();
    let app = h.handle();
    let question = |fx: &FakeEffects| {
        list_impl(&app, &BUFFER, fx).unwrap().into_iter().find(|i| i.id == "run_question:run-1")
    };
    assert!(question(&fx).is_none(), "the run has no record yet");
    let mut run = escalated(S::Working, Route::Tool, Some(LIVE_UNTIL));
    crate::graduation::save_run(&app, &mut run).unwrap();
    let item = question(&fx).expect("a live question");
    assert_eq!(item.item_id.as_deref(), Some("t1"));
    assert_eq!(item.live_until.as_deref(), Some(LIVE_UNTIL));
    let snapshot = |fx: &FakeEffects| {
        crate::factory::orchestrator::snapshot::Snapshot::take(&app, fx).unwrap()
    };
    emit_if_changed(&app, &snapshot(&fx));
    assert!(!emit_if_changed(&app, &snapshot(&fx)), "nothing changed");
    run.escalation.as_mut().unwrap().live_until = None;
    crate::graduation::save_run(&app, &mut run).unwrap();
    assert_eq!(question(&fx).expect("the question stays").live_until, None);
    assert!(emit_if_changed(&app, &snapshot(&fx)), "the live wait ended");
    run.escalation.as_mut().unwrap().route = Route::Envelope;
    crate::graduation::save_run(&app, &mut run).unwrap();
    assert!(question(&fx).is_none(), "an envelope escalation of a working run");
}

pub(super) fn records(log: &'static LogBuffer) -> Vec<LogRecord> {
    log.query(&LogFilter { min_level: LogLevel::Debug, ..LogFilter::default() }, None, 1000)
        .unwrap()
        .records
}

// DIB-FR-VUWC, DIB-FR-IJHY: an HLD file that does not read makes the adapter
// `hld` contribute no item, and the other adapters still answer. One `WARN`
// record names the adapter and the error kind, and no item name. The record
// of the call carries the duration of each adapter.
#[test]
fn an_unreadable_source_logs_one_warning_and_the_list_still_answers() {
    static LOG: LogBuffer = LogBuffer::new();
    let h = crate::delivery::github::tests::fake::Harness::with_buffer(&LOG);
    let flow = crate::factory::orchestrator::tests_fake::FLOW;
    h.write(flow, &crate::factory::orchestrator::tests_fake::plan_body().to_string());
    h.save_delivery_settings(&crate::delivery::settings::DeliverySettings {
        source: crate::delivery::settings::DeliverySourceChoice::plan(),
        ..Default::default()
    });
    h.write("docs/HLD.md", "- **A-1 Cited.** x\n");
    let fx = FakeEffects::default();
    h.write("openspec/changes/c-t1/proposal.md", "## Why\nA reason.\n");
    let task_text = crate::factory::hld::TaskText::Openspec { change: "c-t1".into() };
    crate::factory::orchestrator::ops_items::link_task_text_impl(
        &h.handle(),
        &LOG,
        &fx,
        "t1",
        task_text,
    )
    .unwrap();
    list_impl(&h.handle(), &LOG, &fx).unwrap();
    assert!(!records(&LOG).iter().any(|r| r.message == ADAPTER_FAILED));
    h.root().write_bytes_atomic("docs/HLD.md", &[0xff, 0xfe, 0x41]).unwrap();
    let items = list_impl(&h.handle(), &LOG, &fx).unwrap();
    assert!(items.iter().any(|i| i.kind == InboxKind::Go), "approvals still answers");
    let all = records(&LOG);
    let warnings: Vec<&LogRecord> = all.iter().filter(|r| r.message == ADAPTER_FAILED).collect();
    assert_eq!(warnings.len(), 1);
    assert_eq!(warnings[0].level, LogLevel::Warn);
    assert_eq!(warnings[0].fields["adapter"], "hld");
    assert_eq!(warnings[0].fields["error_kind"], "unreadable");
    let mut keys: Vec<&str> = warnings[0].fields.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(keys, ["adapter", "error_kind", "operation"]);
    let text = serde_json::to_string(&all).unwrap();
    assert!(!text.contains("Secret feature"), "{text}");
    let done = all.iter().rev().find(|r| r.message == "factory operation done").unwrap();
    for adapter in &ADAPTERS {
        let key = format!("{ADAPTER_MS_PREFIX}{}", adapter.name);
        assert!(done.fields[&key].is_u64(), "{key}");
    }
    assert!(done.fields.values().all(|v| !v.is_object() && !v.is_array()), "flat fields");
    assert!(done.fields.contains_key("go") && done.fields.contains_key("ms"));
}

// DIB-FR-VUWC: no folder of plan proposals is no proposals. A folder that
// does not read is a fault with its error kind. A damaged proposal file is
// skipped, as the plan proposals module does.
#[test]
fn the_plan_proposals_read_tells_a_fault_from_an_empty_source() {
    let h = crate::delivery::github::tests::fake::Harness::new();
    let root = h.root();
    assert_eq!(super::reads::proposals_in(&root, None, &|_| None), Ok(Vec::new()));
    let dir = crate::comments::map_proposals_dir(&root).unwrap();
    let rel = dir.strip_prefix(root.path()).unwrap().to_string_lossy().into_owned();
    h.make_dir(&rel);
    h.write(&format!("{rel}/bad.json"), "{");
    assert_eq!(super::reads::proposals_in(&root, None, &|_| None), Ok(Vec::new()));
    let h = crate::delivery::github::tests::fake::Harness::new();
    let root = h.root();
    let dir = crate::comments::map_proposals_dir(&root).unwrap();
    let rel = dir.strip_prefix(root.path()).unwrap().to_string_lossy().into_owned();
    h.write(&rel, "not a folder");
    assert_eq!(super::reads::proposals_in(&root, None, &|_| None), Err("not_a_directory"));
}
