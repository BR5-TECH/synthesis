//! The tests of the decision inbox (`DIB-decision-inbox.md`).

use std::collections::HashMap;

use serde_json::json;

use super::model::{
    derive, GapFact, HunkFact, InboxGroup, InboxInputs, InboxItem, InboxKind, PlanProposalFact,
};
use super::ops::{list_impl, FACTORY_INBOX_CHANGED};
use crate::delivery::github::tests::fake::listen;
use crate::factory::hld::ChangeRequestRef;
use crate::factory::orchestrator::model::{
    ApprovalState, FactoryItem, FactoryItemKind, FactoryPause, ItemProfiles, ItemStatus,
    PauseReason, QueueProposal, QueueStep,
};
use crate::factory::orchestrator::status::RunFact;
use crate::factory::orchestrator::store::{StateFile, TaskRecord};
use crate::factory::orchestrator::tests_fake::{flow_harness, FakeEffects};
use crate::factory::spend::model::SpendScope;
use crate::flow_validation::model::{parse_valid, FlowDocument};
use crate::graduation::GraduationRunState as S;
use crate::logging::{LogBuffer, LogFilter, LogLevel, BUFFER};
use crate::project_settings::factory_settings::AutonomyLevel;

fn plan() -> FlowDocument {
    parse_valid(
        &json!({ "version": 3, "items": [
        { "id": "m1", "kind": "milestone", "name": "M1" },
        { "id": "f1", "kind": "feature", "name": "F1", "parentId": "m1" },
        { "id": "t1", "kind": "task", "name": "T1", "parentId": "f1" },
        { "id": "t2", "kind": "task", "name": "T2", "parentId": "f1" },
        { "id": "t3", "kind": "task", "name": "T3", "parentId": "f1" },
        { "id": "t4", "kind": "task", "name": "T4", "parentId": "f1" },
        { "id": "t5", "kind": "task", "name": "T5", "parentId": "f1" }
    ] })
        .to_string(),
    )
    .unwrap()
}

fn item(
    id: &str,
    kind: FactoryItemKind,
    status: ItemStatus,
    approval: ApprovalState,
) -> FactoryItem {
    FactoryItem {
        item_id: id.into(),
        kind,
        approval,
        approved_at: None,
        change_request: (kind != FactoryItemKind::Feature)
            .then(|| ChangeRequestRef::Openspec { change: format!("c-{id}") }),
        task_branch: None,
        runs: Vec::new(),
        status,
        waits_on: Vec::new(),
        held_for: Vec::new(),
        hld: vec!["A-1".into()],
        off_hld: false,
        level: AutonomyLevel::Step,
        profiles: ItemProfiles::default(),
        latest_run: None,
    }
}

struct Fx {
    doc: FlowDocument,
    items: Vec<FactoryItem>,
    store: StateFile,
    runs: HashMap<String, RunFact>,
    pause: Option<FactoryPause>,
    reached: Vec<SpendScope>,
    proposals: Vec<PlanProposalFact>,
    hunks: Vec<HunkFact>,
    gaps: GapFact,
    queue: Vec<QueueProposal>,
}

impl Fx {
    fn new() -> Self {
        use ApprovalState::*;
        use FactoryItemKind::*;
        let mut fx = Fx {
            doc: plan(),
            items: vec![
                item("f1", Feature, ItemStatus::Waiting, Approved),
                item("t1", Task, ItemStatus::AwaitingAuthor, Approved),
                item("t2", Task, ItemStatus::Failed, Approved),
                item("t3", Task, ItemStatus::AwaitingMerge, Approved),
                item("t4", Task, ItemStatus::Ready, Approved),
                item("t5", Task, ItemStatus::NotApproved, ScopeChanged),
            ],
            store: StateFile::default(),
            runs: HashMap::new(),
            pause: None,
            reached: Vec::new(),
            proposals: Vec::new(),
            hunks: Vec::new(),
            gaps: GapFact::default(),
            queue: Vec::new(),
        };
        fx.items[4].waits_on = vec!["t2".into()];
        for (id, run, state) in
            [("t1", "r1", S::AwaitingAuthor), ("t2", "r2", S::Failed), ("t3", "r3", S::Completed)]
        {
            fx.store.tasks.push(TaskRecord {
                item_id: id.into(),
                runs: vec![run.into()],
                ..TaskRecord::default()
            });
            fx.runs.insert(
                run.into(),
                RunFact {
                    state,
                    updated_at: format!("2026-01-0{}T00:00:00Z", &run[1..]),
                    asked_by: Some("claude_code".into()),
                    asked_at: Some("2026-01-05T00:00:00Z".into()),
                    review_verdict: Some("ready".into()),
                    review_count: 2,
                    proof_saved: true,
                    ..RunFact::default()
                },
            );
        }
        fx
    }

    fn derive(&self) -> Vec<InboxItem> {
        derive(&InboxInputs {
            document: &self.doc,
            items: &self.items,
            store: &self.store,
            runs: &self.runs,
            pause: self.pause.as_ref(),
            reached: &self.reached,
            plan_proposals: &self.proposals,
            hunks: &self.hunks,
            gaps: &self.gaps,
            queue_proposals: &self.queue,
            now: "2026-12-20T00:00:00Z",
        })
    }
}

fn kinds(items: &[InboxItem]) -> Vec<InboxKind> {
    items.iter().map(|i| i.kind).collect()
}

// DIB-FR-VRDP, DIB-FR-IJDO, DIB-FR-OVFP: a run question, a failed run with
// the count of items that wait on it, and a merge, each naming its run.
#[test]
fn runs_that_wait_make_items() {
    let items = Fx::new().derive();
    let question = items.iter().find(|i| i.kind == InboxKind::RunQuestion).unwrap();
    assert_eq!(question.run_id.as_deref(), Some("r1"));
    assert_eq!(question.item_id.as_deref(), Some("t1"));
    assert_eq!(question.asked_by.as_deref(), Some("claude_code"));
    assert_eq!(question.since, "2026-01-05T00:00:00Z");
    assert_eq!(question.title, "T1");
    let failed = items.iter().find(|i| i.kind == InboxKind::FailedRun).unwrap();
    assert_eq!((failed.run_id.as_deref(), failed.waiting_count), (Some("r2"), 1));
    let merge = items.iter().find(|i| i.kind == InboxKind::Merge).unwrap();
    assert_eq!(merge.run_id.as_deref(), Some("r3"));
    assert_eq!(merge.group, InboxGroup::Merges);
    // DIB-FR-OVFP: the merge names the review verdict and the proof.
    assert_eq!(merge.review_verdict.as_deref(), Some("ready"));
    assert_eq!(merge.review_count, Some(2));
    assert_eq!(merge.proof_attached, Some(true));
    let wire = serde_json::to_value(merge).unwrap();
    assert_eq!(wire["reviewVerdict"], "ready");
    assert_eq!(wire["reviewCount"], 2);
    assert_eq!(wire["proofAttached"], true);
    assert!(serde_json::to_value(question).unwrap().get("proofAttached").is_none());
}

// DIB-FR-NVLC: the cost gate names each scope whose limit is reached.
#[test]
fn the_cost_gate_makes_one_item() {
    let mut fx = Fx::new();
    fx.reached = vec![
        SpendScope::Milestone { item_id: "m1".into() },
        SpendScope::Release { name: "1.0".into() },
    ];
    assert!(!kinds(&fx.derive()).contains(&InboxKind::CostGate), "no pause");
    fx.pause =
        Some(FactoryPause { reason: PauseReason::CostGate, at: "2026-02-01T00:00:00Z".into() });
    let items = fx.derive();
    let gate = items.iter().find(|i| i.kind == InboxKind::CostGate).unwrap();
    assert_eq!(gate.title, "M1, 1.0");
    assert_eq!(gate.item_ids, ["m1"]);
    fx.pause = Some(FactoryPause { reason: PauseReason::Author, at: "x".into() });
    assert!(!kinds(&fx.derive()).contains(&InboxKind::CostGate), "another reason");
}

// DIB-FR-OSKZ, DIB-FR-UJNE: a plan proposal with a waiting row, a milestone
// with features to approve, and a feature with change requests to approve.
#[test]
fn approvals_make_items_by_container() {
    let mut fx = Fx::new();
    fx.items[0].approval = ApprovalState::Proposed;
    fx.proposals
        .push(PlanProposalFact { id: "p1".into(), created_at: "2026-01-02T00:00:00Z".into() });
    let items = fx.derive();
    let features: Vec<&InboxItem> = items.iter().filter(|i| i.kind == InboxKind::Feature).collect();
    assert_eq!(features.len(), 2);
    assert_eq!(
        features
            .iter()
            .find(|i| i.id == "feature:plan:p1")
            .unwrap()
            .proposal_ref
            .as_ref()
            .unwrap()
            .kind,
        "plan"
    );
    let by_milestone = features.iter().find(|i| i.id == "feature:m1").unwrap();
    assert_eq!(by_milestone.item_ids, ["f1"]);
    assert_eq!(by_milestone.feature_ids, ["A-1"]);
    let requests = items.iter().find(|i| i.kind == InboxKind::ChangeRequest).unwrap();
    assert_eq!(requests.id, "change_request:f1");
    assert_eq!(requests.item_ids, ["t5"]);
}

// DIB-FR-WLAM: ready items at `step` or `batch` make a batch start; at
// `next_gate` they make none.
#[test]
fn ready_items_make_a_batch_start_below_next_gate() {
    let mut fx = Fx::new();
    let batch = fx.derive().into_iter().find(|i| i.kind == InboxKind::BatchStart).unwrap();
    assert_eq!(
        (batch.id.as_str(), batch.item_ids.clone()),
        ("batch_start:m1", vec!["t4".to_string()])
    );
    fx.items[4].level = AutonomyLevel::NextGate;
    assert!(!kinds(&fx.derive()).contains(&InboxKind::BatchStart));
}

// DIB-FR-EIXK, DIB-FR-HEOW, DIB-FR-VTNS: HLD hunks that wait, queue
// proposals, and one HLD gaps reminder.
#[test]
fn hunks_queue_proposals_and_gaps_make_items() {
    let mut fx = Fx::new();
    fx.hunks.push(HunkFact {
        proposal_id: "pp1".into(),
        path: "docs/HLD.md".into(),
        waiting: 2,
        created_at: "a".into(),
    });
    fx.hunks.push(HunkFact {
        proposal_id: "pp2".into(),
        path: "x.md".into(),
        waiting: 0,
        created_at: "a".into(),
    });
    fx.queue.push(QueueProposal {
        id: "q1".into(),
        change: vec![QueueStep::AddEdge { from: "t1".into(), to: "t4".into() }],
        agent_id: "agent-7".into(),
        comment_ref: "c".into(),
        plan_revision: "r".into(),
        at: "2026-01-03T00:00:00Z".into(),
    });
    fx.gaps = GapFact { unplanned: vec!["A-2".into()], changed: vec!["A-1".into()] };
    let items = fx.derive();
    let hunks: Vec<&InboxItem> = items.iter().filter(|i| i.kind == InboxKind::HldHunk).collect();
    assert_eq!(hunks.len(), 1);
    assert_eq!(hunks[0].title, "docs/HLD.md");
    let queue = items.iter().find(|i| i.kind == InboxKind::QueueProposal).unwrap();
    assert_eq!(queue.asked_by.as_deref(), Some("agent-7"));
    assert_eq!(queue.item_ids, ["t1", "t4"]);
    let gaps = items.iter().find(|i| i.kind == InboxKind::HldGaps).unwrap();
    assert_eq!(gaps.group, InboxGroup::Reminders);
    assert_eq!(gaps.feature_ids, ["A-2", "A-1"]);
    assert!(gaps.title.starts_with("1 unplanned, 1 changed"));
}

// DIB-FR-FSBB: a feature, change request, or batch start item waits since its
// earliest approval instant, and since the call where no item has one. An HLD
// hunk item is titled by its HLD path, and a plan proposal item has no title.
#[test]
fn instants_and_titles_follow_their_sources() {
    let mut fx = Fx::new();
    fx.items[0].approval = ApprovalState::Proposed;
    fx.proposals
        .push(PlanProposalFact { id: "p1".into(), created_at: "2026-01-02T00:00:00Z".into() });
    fx.hunks.push(HunkFact {
        proposal_id: "pp1".into(),
        path: "docs/hld/core.md".into(),
        waiting: 1,
        created_at: "2026-01-04T00:00:00Z".into(),
    });
    // t4 is ready and approved; t5 waits for its change request approval.
    fx.store.approvals.push(crate::factory::orchestrator::store::Approval {
        item_id: "t4".into(),
        fingerprint: "fp".into(),
        hld_hashes: Default::default(),
        at: "2026-01-07T00:00:00Z".into(),
    });
    let items = fx.derive();
    let batch = items.iter().find(|i| i.kind == InboxKind::BatchStart).unwrap();
    assert_eq!(batch.since, "2026-01-07T00:00:00Z");
    let feature = items.iter().find(|i| i.id == "feature:m1").unwrap();
    assert_eq!(feature.since, "2026-12-20T00:00:00Z", "no approval: the call instant");
    let request = items.iter().find(|i| i.kind == InboxKind::ChangeRequest).unwrap();
    assert_eq!(request.since, "2026-12-20T00:00:00Z");
    let plan = items.iter().find(|i| i.id == "feature:plan:p1").unwrap();
    assert_eq!(plan.title, "");
    assert_eq!(plan.since, "2026-01-02T00:00:00Z");
    let hunk = items.iter().find(|i| i.kind == InboxKind::HldHunk).unwrap();
    assert_eq!(hunk.title, "docs/hld/core.md");
    // DIB-FR-OVFP: items of other kinds leave the merge fields out.
    for item in items.iter().filter(|i| i.kind != InboxKind::Merge) {
        let wire = serde_json::to_value(item).unwrap();
        for key in ["reviewVerdict", "reviewCount", "proofAttached"] {
            assert!(wire.get(key).is_none(), "{} carries {key}", item.id);
        }
    }
}

// DIB-FR-JBAS, DIB-FR-WQQN, DIB-FR-SHUT: the list is ordered by group, then
// by kind, then the oldest first, and each id is stable.
#[test]
fn the_list_is_ordered_and_its_ids_are_stable() {
    let mut fx = Fx::new();
    fx.pause =
        Some(FactoryPause { reason: PauseReason::CostGate, at: "2026-03-01T00:00:00Z".into() });
    fx.gaps = GapFact { unplanned: vec!["A-2".into()], changed: vec![] };
    let items = fx.derive();
    assert_eq!(
        kinds(&items),
        [
            InboxKind::RunQuestion,
            InboxKind::FailedRun,
            InboxKind::CostGate,
            InboxKind::ChangeRequest,
            InboxKind::BatchStart,
            InboxKind::Merge,
            InboxKind::HldGaps
        ]
    );
    let ids: Vec<String> = items.iter().map(|i| i.id.clone()).collect();
    assert_eq!(ids, fx.derive().iter().map(|i| i.id.clone()).collect::<Vec<_>>());
    let wire = serde_json::to_value(&items[0]).unwrap();
    assert_eq!(wire["kind"], "run_question");
    assert_eq!(wire["group"], "blocks_work");
    assert_eq!(wire["runId"], "r1");
}

// DIB-FR-RPGJ, DIB-FR-ECNU, DIB-FR-IJHY: the list reads the project and logs
// its counts with no item name; it refuses with no project.
#[test]
fn list_reads_the_project_and_logs_counts() {
    static LOG: LogBuffer = LogBuffer::new();
    let h = crate::delivery::github::tests::fake::Harness::with_buffer(&LOG);
    h.write(
        crate::factory::orchestrator::tests_fake::FLOW,
        &crate::factory::orchestrator::tests_fake::plan_body().to_string(),
    );
    h.save_delivery_settings(&crate::delivery::settings::DeliverySettings {
        source: crate::delivery::settings::DeliverySourceChoice::File {
            flow_id: crate::factory::orchestrator::tests_fake::FLOW.into(),
        },
        ..Default::default()
    });
    h.write("docs/HLD.md", "- **A-1 Cited.** x\n- **A-9 Free.** y\n");
    let fx = FakeEffects::default();
    let items = list_impl(&h.handle(), &LOG, &fx).unwrap();
    let feature = items.iter().find(|i| i.kind == InboxKind::Feature).unwrap();
    assert_eq!(feature.item_ids, ["f1"]);
    assert!(items.iter().any(|i| i.kind == InboxKind::HldGaps), "A-9 is unplanned");
    let page = LOG
        .query(&LogFilter { min_level: LogLevel::Debug, ..LogFilter::default() }, None, 1000)
        .unwrap();
    let text = serde_json::to_string(&page.records).unwrap();
    assert!(!text.contains("Secret feature"), "{text}");
    let done = page.records.iter().find(|r| r.message == "factory operation done").unwrap();
    assert!(done.fields.contains_key("feature"));
    h.close();
    assert_eq!(list_impl(&h.handle(), &BUFFER, &fx).unwrap_err().code, "no_project_open");
}

// DIB-FR-YWOK: `"factory inbox changed"` is emitted where the list differs
// from the list of the last emission.
#[test]
fn the_inbox_event_is_emitted_on_a_change() {
    let h = flow_harness();
    let fx = FakeEffects::default();
    let app = h.handle();
    let seen = listen(&app, FACTORY_INBOX_CHANGED);
    let snapshot = crate::factory::orchestrator::snapshot::Snapshot::take(&app, &fx).unwrap();
    assert!(super::ops::emit_if_changed(&app, &snapshot));
    assert!(!super::ops::emit_if_changed(&app, &snapshot));
    crate::factory::orchestrator::ops_control::set_pause(&app, PauseReason::CostGate).unwrap();
    let snapshot = crate::factory::orchestrator::snapshot::Snapshot::take(&app, &fx).unwrap();
    assert!(super::ops::emit_if_changed(&app, &snapshot));
    let events = seen.lock().unwrap().clone();
    assert_eq!(events.len(), 2);
    assert!(events[1].contains("\"count\""));
}
