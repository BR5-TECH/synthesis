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

pub(super) fn plan() -> FlowDocument {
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

pub(crate) fn item(
    id: &str,
    kind: FactoryItemKind,
    status: ItemStatus,
    approval: ApprovalState,
) -> FactoryItem {
    FactoryItem {
        item_id: id.into(),
        kind,
        name: None,
        approval,
        approved_at: None,
        change_request: (kind != FactoryItemKind::Feature)
            .then(|| ChangeRequestRef::Openspec { change: format!("c-{id}") }),
        task_branch: None,
        runs: Vec::new(),
        status,
        waits_on: Vec::new(),
        external_waits: Vec::new(),
        blocked_on_tracker: false,
        held_for: Vec::new(),
        hld: vec!["A-1".into()],
        off_hld: false,
        delivered_outside: false,
        level: AutonomyLevel::Step,
        profiles: ItemProfiles::default(),
        merge: None,
        merged_by: None,
        latest_run: None,
    }
}

pub(super) struct Fx {
    pub(super) doc: FlowDocument,
    pub(super) items: Vec<FactoryItem>,
    pub(super) store: StateFile,
    pub(super) runs: HashMap<String, RunFact>,
    pub(super) pause: Option<FactoryPause>,
    pub(super) reached: Vec<SpendScope>,
    pub(super) proposals: Vec<PlanProposalFact>,
    pub(super) hunks: Vec<HunkFact>,
    pub(super) gaps: GapFact,
    pub(super) queue: Vec<QueueProposal>,
}

impl Fx {
    pub(super) fn new() -> Self {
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
            unpublished: &self.store.unpublished,
            now: "2026-12-20T00:00:00Z",
        })
    }
}

fn kinds(items: &[InboxItem]) -> Vec<InboxKind> {
    items.iter().map(|i| i.kind).collect()
}

// DIB-FR-VBRZ, DIB-FR-JBAS, DIB-FR-WQQN: one reminder for each feature with
// change requests that have no task yet, with their count.
#[test]
fn change_requests_with_no_task_make_one_reminder_for_each_feature() {
    use crate::factory::orchestrator::store::UnpublishedChangeRequest as Change;
    let mut fx = Fx::new();
    fx.store.unpublished =
        vec![Change::new("f1", "d-1"), Change::new("f2", "d-2"), Change::new("f1", "d-3")];
    // A change request whose task exists does not wait for one.
    let made = |f: &str, d: &str| Change { item_id: Some("t".into()), ..Change::new(f, d) };
    fx.store.unpublished.extend([made("f1", "d-4"), made("f3", "d-5")]);
    fx.gaps.unplanned = vec!["A-9".into()];
    let items = fx.derive();
    let set = items.iter().find(|i| i.kind == InboxKind::ChangeSet).unwrap();
    let cited = &fx.items.iter().find(|i| i.item_id == "f1").unwrap().hld;
    assert_eq!((set.title.as_str(), &set.feature_ids), ("F1", cited));
    let reminders: Vec<(InboxKind, Option<&str>, usize)> = items
        .iter()
        .filter(|i| i.group == InboxGroup::Reminders)
        .map(|i| (i.kind, i.item_id.as_deref(), i.waiting_count))
        .collect();
    assert_eq!(
        reminders,
        [
            (InboxKind::HldGaps, None, 0),
            (InboxKind::ChangeSet, Some("f1"), 2),
            (InboxKind::ChangeSet, Some("f2"), 1),
        ]
    );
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

// DIB-FR-HNCP: a feature and a task that GitHub reports as done wait for no
// approval and are not started, so a feature or a task with the approval
// `proposed` makes no feature item, no change request item, and no batch start
// item once it is delivered outside the Factory. The same items make them
// before.
#[test]
fn work_delivered_outside_makes_no_approval_or_start_item() {
    let mut fx = Fx::new();
    fx.items[0].approval = ApprovalState::Proposed;
    fx.items[5].approval = ApprovalState::Proposed;
    let before = kinds(&fx.derive());
    for kind in [InboxKind::Feature, InboxKind::ChangeRequest, InboxKind::BatchStart] {
        assert!(before.contains(&kind), "{kind:?} is made by open work");
    }
    // The feature, the task that waits for an approval, and the ready task.
    for index in [0, 4, 5] {
        fx.items[index].delivered_outside = true;
    }
    let after = kinds(&fx.derive());
    for kind in [InboxKind::Feature, InboxKind::ChangeRequest, InboxKind::BatchStart] {
        assert!(!after.contains(&kind), "{kind:?} is made by work delivered outside: {after:?}");
    }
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
    fx.gaps = GapFact {
        unplanned: vec!["A-2".into()],
        changed: vec!["A-1".into()],
        off_hld_specifications: 0,
    };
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
    assert_eq!(gaps.title, "1 unplanned, 1 changed since planned");
    // The specifications with no HLD line add their count, and make no item alone.
    for (count, end) in
        [(1, "1 specification not in the HLD"), (3, "3 specifications not in the HLD")]
    {
        fx.gaps.off_hld_specifications = count;
        let items = fx.derive();
        let gaps = items.iter().find(|i| i.kind == InboxKind::HldGaps).unwrap();
        assert_eq!(gaps.title, format!("1 unplanned, 1 changed since planned, {end}"));
    }
    fx.gaps = GapFact { off_hld_specifications: 3, ..GapFact::default() };
    assert!(!kinds(&fx.derive()).contains(&InboxKind::HldGaps));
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
    fx.gaps = GapFact { unplanned: vec!["A-2".into()], ..GapFact::default() };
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
    h.write("specifications/core/A-a.md", "# Alpha\n**HLD:** A-1\n");
    h.write("specifications/core/B-b.md", "# Beta\n");
    let fx = FakeEffects::default();
    let items = list_impl(&h.handle(), &LOG, &fx).unwrap();
    let feature = items.iter().find(|i| i.kind == InboxKind::Feature).unwrap();
    assert_eq!(feature.item_ids, ["f1"]);
    // DIB-FR-VTNS: A-9 is unplanned, and B-b.md has no HLD line.
    let gaps = items.iter().find(|i| i.kind == InboxKind::HldGaps).unwrap();
    assert!(gaps.title.ends_with(", 1 specification not in the HLD"), "{}", gaps.title);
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

fn queue(id: &str, at: &str) -> QueueProposal {
    QueueProposal {
        id: id.into(),
        change: vec![QueueStep::AddEdge { from: "t1".into(), to: "t4".into() }],
        agent_id: "agent-7".into(),
        comment_ref: "c".into(),
        plan_revision: "r".into(),
        at: at.into(),
    }
}

// DIB-FR-WQQN, DIB-FR-JBAS: with all ten kinds at once, the list is ordered
// by group, then by kind in the order of the spec. Items of one kind are
// ordered by their instant, the oldest first, and not by their id.
#[test]
fn all_ten_kinds_are_ordered_by_group_kind_and_age() {
    let mut fx = Fx::new();
    fx.items[0].approval = ApprovalState::Proposed;
    fx.pause =
        Some(FactoryPause { reason: PauseReason::CostGate, at: "2026-03-01T00:00:00Z".into() });
    fx.reached = vec![SpendScope::Project];
    // `feature:m1` waits since the call; the plan proposal is older, and its
    // id sorts after `feature:m1`.
    fx.proposals
        .push(PlanProposalFact { id: "p1".into(), created_at: "2026-01-02T00:00:00Z".into() });
    fx.hunks.push(HunkFact {
        proposal_id: "pp1".into(),
        path: "docs/HLD.md".into(),
        waiting: 1,
        created_at: "2026-01-04T00:00:00Z".into(),
    });
    // The newer proposal comes first in the source and has the lower id.
    fx.queue.push(queue("qa", "2026-02-01T00:00:00Z"));
    fx.queue.push(queue("qz", "2026-01-01T00:00:00Z"));
    fx.gaps = GapFact { unplanned: vec!["A-2".into()], ..GapFact::default() };
    let items = fx.derive();
    use InboxKind::*;
    assert_eq!(
        kinds(&items),
        [
            RunQuestion,
            FailedRun,
            CostGate,
            Feature,
            Feature,
            ChangeRequest,
            BatchStart,
            HldHunk,
            QueueProposal,
            QueueProposal,
            Merge,
            HldGaps
        ]
    );
    let ids: Vec<&str> = items.iter().map(|i| i.id.as_str()).collect();
    assert_eq!(&ids[3..5], ["feature:plan:p1", "feature:m1"]);
    assert_eq!(&ids[8..10], ["queue_proposal:qz", "queue_proposal:qa"]);
    let groups: Vec<InboxGroup> = items.iter().map(|i| i.group).collect();
    use InboxGroup::*;
    assert_eq!(
        groups,
        [
            BlocksWork, BlocksWork, BlocksWork, Approvals, Approvals, Approvals, Approvals,
            Approvals, Approvals, Approvals, Merges, Reminders
        ]
    );
}

// DIB-FR-UJNE: a change request item exists for each feature that holds a
// task or a defect with a change request in `proposed` or `scope_changed`,
// and names those items. A task with no change request, an approved change
// request, and a feature make no change request item.
#[test]
fn change_request_items_name_the_items_that_wait_by_feature() {
    use ApprovalState::*;
    use FactoryItemKind::*;
    let mut fx = Fx::new();
    fx.doc = parse_valid(
        &json!({ "version": 3, "items": [
            { "id": "m1", "kind": "milestone", "name": "M1" },
            { "id": "f1", "kind": "feature", "name": "F1", "parentId": "m1" },
            { "id": "t1", "kind": "task", "name": "T1", "parentId": "f1" },
            { "id": "d1", "kind": "defect", "name": "D1", "parentId": "f1" },
            { "id": "t2", "kind": "task", "name": "T2", "parentId": "f1" },
            { "id": "t3", "kind": "task", "name": "T3", "parentId": "f1" },
            { "id": "f2", "kind": "feature", "name": "F2", "parentId": "m1" },
            { "id": "t4", "kind": "task", "name": "T4", "parentId": "f2" }
        ] })
        .to_string(),
    )
    .unwrap();
    let mut no_request = item("t4", Task, ItemStatus::NoChangeRequest, Proposed);
    no_request.change_request = None;
    fx.items = vec![
        item("f1", Feature, ItemStatus::Waiting, Proposed),
        item("t1", Task, ItemStatus::NotApproved, Proposed),
        item("d1", Defect, ItemStatus::NotApproved, ScopeChanged),
        item("t2", Task, ItemStatus::Waiting, Approved),
        item("t3", Task, ItemStatus::NotApproved, ScopeChanged),
        item("f2", Feature, ItemStatus::Waiting, Approved),
        no_request,
    ];
    fx.store = StateFile::default();
    fx.runs.clear();
    let requests: Vec<InboxItem> =
        fx.derive().into_iter().filter(|i| i.kind == InboxKind::ChangeRequest).collect();
    assert_eq!(requests.len(), 1, "f2 holds only a task with no change request");
    assert_eq!(requests[0].id, "change_request:f1");
    assert_eq!(requests[0].item_id.as_deref(), Some("f1"));
    assert_eq!(requests[0].title, "F1");
    assert_eq!(requests[0].item_ids, ["t1", "d1", "t3"]);
    assert_eq!(requests[0].group, InboxGroup::Approvals);
}

// DIB-FR-ODMQ: an item carries no action. Its wire shape holds exactly the
// fields of the contract, and the merge fields on a merge item alone.
#[test]
fn an_item_carries_only_the_contract_fields() {
    let mut fx = Fx::new();
    fx.items[0].approval = ApprovalState::Proposed;
    fx.pause =
        Some(FactoryPause { reason: PauseReason::CostGate, at: "2026-03-01T00:00:00Z".into() });
    fx.proposals.push(PlanProposalFact { id: "p1".into(), created_at: "a".into() });
    fx.hunks.push(HunkFact {
        proposal_id: "pp1".into(),
        path: "docs/HLD.md".into(),
        waiting: 1,
        created_at: "a".into(),
    });
    fx.queue.push(queue("q1", "a"));
    fx.gaps = GapFact { unplanned: vec!["A-2".into()], ..GapFact::default() };
    let items = fx.derive();
    assert_eq!(items.len(), 11, "each kind is present");
    let contract = [
        "id",
        "kind",
        "group",
        "title",
        "itemId",
        "itemIds",
        "featureIds",
        "runId",
        "proposalRef",
        "askedBy",
        "waitingCount",
        "liveUntil",
        "since",
    ];
    for item in &items {
        let wire = serde_json::to_value(item).unwrap();
        let mut keys: Vec<&str> = wire.as_object().unwrap().keys().map(String::as_str).collect();
        keys.sort_unstable();
        let mut expected: Vec<&str> = contract.to_vec();
        if item.kind == InboxKind::Merge {
            expected.extend(["reviewVerdict", "reviewCount", "proofAttached"]);
        }
        expected.sort_unstable();
        assert_eq!(keys, expected, "{}", item.id);
        if let Some(reference) = wire["proposalRef"].as_object() {
            let mut keys: Vec<&str> = reference.keys().map(String::as_str).collect();
            keys.sort_unstable();
            assert_eq!(keys, ["id", "kind"], "{}", item.id);
        }
    }
}

// DIB-FR-ODMQ: the module offers one command, and it only reads. There is no
// command to decide or to dismiss an inbox item.
#[test]
fn the_inbox_offers_no_command_that_decides() {
    let inbox: Vec<&str> = crate::command_names::COMMAND_NAMES
        .iter()
        .copied()
        .filter(|n| n.contains("inbox"))
        .collect();
    let factory_inbox: Vec<&str> = inbox.into_iter().filter(|n| n.contains("factory")).collect();
    assert_eq!(factory_inbox, ["list_factory_inbox"]);
}

// DIB-FR-ODMQ, DIB-FR-RPGJ: the author decides an item through the operation
// that owns its source. The list itself changes nothing, and the item leaves
// the list when its source changes.
#[test]
fn an_item_leaves_the_list_when_its_source_changes() {
    use crate::factory::orchestrator::ops_control::get_state_impl;
    use crate::factory::orchestrator::ops_items::{approve_impl, link_change_request_impl};
    let h = flow_harness();
    let fx = FakeEffects::default();
    let app = h.handle();
    let revision = |fx: &FakeEffects| get_state_impl(&app, &BUFFER, fx).unwrap().plan_revision;
    let ids = |fx: &FakeEffects| -> Vec<String> {
        list_impl(&app, &BUFFER, fx).unwrap().into_iter().map(|i| i.id).collect()
    };
    let flow = h.read(crate::factory::orchestrator::tests_fake::FLOW);
    let first = ids(&fx);
    assert!(first.contains(&"feature:m1".to_string()), "{first:?}");
    // A read does not decide: the item stays, and the plan is not written.
    assert_eq!(ids(&fx), first);
    assert_eq!(h.read(crate::factory::orchestrator::tests_fake::FLOW), flow);
    approve_impl(&app, &BUFFER, &fx, "f1", &revision(&fx)).unwrap();
    assert!(!ids(&fx).contains(&"feature:m1".to_string()));
    // DIB-FR-UJNE: t1 has no change request, so no item; a linked change
    // request makes one, and its approval removes it.
    assert!(!ids(&fx).contains(&"change_request:f1".to_string()));
    let cr = ChangeRequestRef::Openspec { change: "c-t1".into() };
    link_change_request_impl(&app, &BUFFER, &fx, "t1", cr).unwrap();
    let items = list_impl(&app, &BUFFER, &fx).unwrap();
    let request = items.iter().find(|i| i.id == "change_request:f1").unwrap();
    assert_eq!(request.item_ids, ["t1"]);
    approve_impl(&app, &BUFFER, &fx, "t1", &revision(&fx)).unwrap();
    assert!(!ids(&fx).contains(&"change_request:f1".to_string()));
}
