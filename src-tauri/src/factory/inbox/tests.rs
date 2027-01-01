//! The tests of the decision inbox (`DIB-decision-inbox.md`).

use std::collections::HashMap;

use serde_json::json;

use super::model::{
    derive, HunkFact, InboxGroup, InboxInputs, InboxItem, InboxKind, PackageFact, PlanProposalFact,
    RecommendedAnswer, WaitingRows,
};
use super::ops::{list_impl, FACTORY_INBOX_CHANGED};
use crate::delivery::github::tests::fake::listen;
use crate::factory::brief::model::FocusProposal;
use crate::factory::hld::TaskText;
use crate::factory::merge_rule::model::{MergeColor, MergeState};
use crate::factory::orchestrator::go::model::GoScope;
use crate::factory::orchestrator::model::{
    ApprovalState, FactoryItem, FactoryItemKind, FactoryPause, ItemProfiles, ItemStatus,
    PauseReason, QueueProposal, QueueStep,
};
use crate::factory::orchestrator::ops_items::link_task_text_impl;
use crate::factory::orchestrator::status::RunFact;
use crate::factory::orchestrator::store::{ItemWorkRecord, StateFile};
use crate::factory::orchestrator::tests_fake::{flow_harness, FakeEffects};
use crate::factory::spend::model::SpendScope;
use crate::flow_validation::model::{parse_valid, FlowDocument};
use crate::graduation::GraduationRunState as S;
use crate::logging::{LogBuffer, LogFilter, LogLevel, BUFFER};
use crate::project_settings::factory_settings::{AutonomyLevel, MergeRule};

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
        task_text: (kind != FactoryItemKind::Feature)
            .then(|| TaskText::Openspec { change: format!("c-{id}") }),
        task_branch: None,
        runs: Vec::new(),
        status,
        waits_on: Vec::new(),
        external_waits: Vec::new(),
        blocked_on_tracker: false,
        held_for: Vec::new(),
        held_by: None,
        waits_for_slot: false,
        start_accepted: false,
        waits_after_discard: false,
        hld: vec!["A-1".into()],
        linked: vec!["A-1".into()],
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
    pub(super) queue: Vec<QueueProposal>,
    pub(super) focus: Option<FocusProposal>,
    pub(super) focus_items: Vec<String>,
    pub(super) instants: HashMap<String, String>,
    pub(super) titles: Vec<String>,
    pub(super) archived: Vec<String>,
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
            queue: Vec::new(),
            focus: None,
            focus_items: Vec::new(),
            instants: HashMap::new(),
            titles: Vec::new(),
            archived: Vec::new(),
        };
        fx.items[4].waits_on = vec!["t2".into()];
        for (id, run, state) in
            [("t1", "r1", S::AwaitingAuthor), ("t2", "r2", S::Failed), ("t3", "r3", S::Completed)]
        {
            fx.store.tasks.push(ItemWorkRecord {
                item_id: id.into(),
                runs: vec![run.into()],
                ..ItemWorkRecord::default()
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

    pub(super) fn inputs(&self) -> InboxInputs<'_> {
        InboxInputs {
            document: &self.doc,
            items: &self.items,
            store: &self.store,
            runs: &self.runs,
            pause: self.pause.as_ref(),
            reached: &self.reached,
            plan_proposals: &self.proposals,
            hunks: &self.hunks,
            queue_proposals: &self.queue,
            focus_proposal: self.focus.as_ref(),
            focus_items: &self.focus_items,
            unpublished: &self.store.unpublished,
            task_instants: &self.instants,
            archived_tasks: &self.archived,
            open_titles: &self.titles,
            now: "2026-12-20T00:00:00Z",
        }
    }

    fn derive(&self) -> Vec<InboxItem> {
        derive(&self.inputs())
    }

    /// One source for each kind that needs no run.
    pub(super) fn with_each_proposal(mut self) -> Self {
        self.pause =
            Some(FactoryPause { reason: PauseReason::CostGate, at: "2026-03-01T00:00:00Z".into() });
        self.reached = vec![SpendScope::Project];
        self.proposals.push(proposal("p1", &["F9"], Some("A lone row")));
        self.hunks.push(hunk("pp1", 1, 0));
        self.queue.push(queue("q1", "2026-01-01T00:00:00Z"));
        self.focus = Some(FocusProposal {
            id: "fp1".into(),
            text: "Finish the\nimport.".into(),
            item_ids: vec!["t1".into()],
            agent_id: "agent-7".into(),
            comment_ref: "c".into(),
            at: "2026-01-03T00:00:00Z".into(),
        });
        self
    }
}

/// One item of the inbox.
pub(crate) fn a_question() -> InboxItem {
    Fx::new().derive().remove(0)
}

fn waiting(key: &str) -> WaitingRows {
    WaitingRows { keys: vec![key.into()], basis: "text".into(), over: None }
}

/// A plan proposal with one package for each title, and a loose row.
pub(super) fn proposal(id: &str, packages: &[&str], loose: Option<&str>) -> PlanProposalFact {
    PlanProposalFact {
        from: None,
        id: id.into(),
        discussion_id: "disc".into(),
        created_at: "2026-01-02T00:00:00Z".into(),
        packages: packages
            .iter()
            .map(|title| PackageFact {
                makes: Some(crate::factory::orchestrator::go::model::PackageKind::Feature),
                ticket: None,
                row_key: format!("row-{title}"),
                title: title.to_string(),
                feature_ids: vec!["A-3".into()],
                changes: 2,
                waiting: waiting(&format!("row-{title}")),
            })
            .collect(),
        loose: loose.map(|title| (title.to_string(), waiting("lone"))),
    }
}

pub(super) fn hunk(id: &str, waiting: u32, discussing: u32) -> HunkFact {
    HunkFact {
        proposal_id: id.into(),
        path: "docs/HLD.md".into(),
        waiting,
        discussing,
        created_at: "2026-01-04T00:00:00Z".into(),
        reason: "The merge\n made it true.".into(),
        basis: "h1:1".into(),
    }
}

pub(super) fn queue(id: &str, at: &str) -> QueueProposal {
    QueueProposal {
        id: id.into(),
        change: vec![QueueStep::AddEdge { from: "t1".into(), to: "t4".into() }],
        agent_id: "agent-7".into(),
        comment_ref: "c".into(),
        plan_revision: "r".into(),
        at: at.into(),
    }
}

fn go_of<'a>(items: &'a [InboxItem], id: &str) -> &'a InboxItem {
    items.iter().find(|i| i.id == id).unwrap_or_else(|| panic!("no {id}"))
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
    // DIB-FR-OVFP: the merge fields are on a merge item alone.
    let wire = serde_json::to_value(question).unwrap();
    for key in ["reviewVerdict", "reviewCount", "proofAttached", "merge", "go"] {
        assert!(wire.get(key).is_none(), "{key}");
    }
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

// DIB-FR-OSKZ, DIB-FR-WLAM, DIB-FR-FSBB: one feature is one go item, from its
// approval to its start. It names what the Go approves, what starts, and the
// count of the tasks that are not in the plan, and waits since the newest of them.
#[test]
fn a_feature_makes_one_go_item() {
    use crate::factory::orchestrator::store::UnpublishedTask as Change;
    let mut fx = Fx::new();
    let made = Change { item_id: Some("t5".into()), ..Change::new("f1", "d-3") };
    fx.store.unpublished = vec![Change::new("f1", "d-1"), Change::new("f1", "d-2"), made];
    fx.instants.insert("d-1".into(), "2026-02-01T00:00:00Z".into());
    fx.instants.insert("d-2".into(), "2026-02-03T00:00:00Z".into());
    let items = fx.derive();
    assert_eq!(kinds(&items).iter().filter(|k| **k == InboxKind::Go).count(), 1);
    let item = go_of(&items, "go:f1");
    let go = item.go.as_ref().unwrap();
    assert_eq!(go.scope, GoScope::Feature { item_id: "f1".into() });
    assert_eq!((&go.approves[..], &go.starts[..]), (&["t5".into()][..], &["t4".into()][..]));
    assert_eq!(go.without_task, 2, "the task of d-3 exists");
    assert_eq!((item.title.as_str(), &item.feature_ids[..]), ("F1", &["A-1".into()][..]));
    assert_eq!(item.item_ids, ["f1", "t5", "t4"]);
    assert_eq!(item.since, "2026-02-03T00:00:00Z");
    // A feature that is not approved is approved first: nothing of it starts.
    fx.items[0].approval = ApprovalState::Proposed;
    fx.store.unpublished.clear();
    let items = fx.derive();
    let item = go_of(&items, "go:f1");
    assert_eq!(item.go.as_ref().unwrap().approves, ["f1", "t5"]);
    assert_eq!(item.since, "2026-12-20T00:00:00Z", "no instant: the call");
    // At `next_gate` the ready issue starts on its own.
    fx.items[0].approval = ApprovalState::Approved;
    fx.items[4].level = AutonomyLevel::NextGate;
    fx.items.remove(5);
    assert!(!kinds(&fx.derive()).contains(&InboxKind::Go), "nothing to decide");
    // DIB-FR-RRRB: after a discard, only the author starts it.
    fx.items[4].waits_after_discard = true;
    assert_eq!(go_of(&fx.derive(), "go:f1").go.as_ref().unwrap().starts, ["t4"]);
}

// DIB-FR-HNCP: work on the shelf, and work delivered outside the Factory, waits
// for no Go. A merge and a run question of it stay.
#[test]
fn work_on_the_shelf_or_done_outside_makes_no_go_item() {
    let change: [fn(&mut FactoryItem); 2] =
        [|i| i.status = ItemStatus::Shelved, |i| i.delivered_outside = true];
    for set in change {
        let mut fx = Fx::new();
        for index in [4, 5] {
            set(&mut fx.items[index]);
        }
        let after = kinds(&fx.derive());
        assert!(!after.contains(&InboxKind::Go), "{after:?}");
        assert!(after.contains(&InboxKind::Merge) && after.contains(&InboxKind::RunQuestion));
        let mut fx = Fx::new();
        set(&mut fx.items[0]);
        assert!(!kinds(&fx.derive()).contains(&InboxKind::Go), "the feature closes its tasks");
    }
}

// DIB-FR-UJNE: a defect and an ad-hoc item with no feature are items of their
// own. A task that is not in the plan is not one: the brief names it.
#[test]
fn what_has_no_feature_makes_its_own_go_item() {
    use ApprovalState::*;
    use FactoryItemKind::*;
    let mut fx = Fx::new();
    fx.doc = parse_valid(
        &json!({ "version": 3, "items": [
            { "id": "d1", "kind": "defect", "name": "D1" },
            { "id": "f2", "kind": "feature", "name": "F2" },
            { "id": "t9", "kind": "task", "name": "T9", "parentId": "f2" }
        ] })
        .to_string(),
    )
    .unwrap();
    let mut empty = item("t9", Task, ItemStatus::NoTaskText, Proposed);
    empty.task_text = None;
    let mut adhoc = item("AH-1", Adhoc, ItemStatus::Ready, Approved);
    adhoc.name = Some("Logo".into());
    adhoc.task_text = Some(TaskText::Task { task_id: "d-logo".into() });
    fx.items = vec![
        item("d1", Defect, ItemStatus::NotApproved, ScopeChanged),
        item("f2", Feature, ItemStatus::NoTaskText, Proposed),
        empty,
        adhoc,
    ];
    let items: Vec<InboxItem> =
        fx.derive().into_iter().filter(|i| i.kind == InboxKind::Go).collect();
    let shape: Vec<(&str, &str, &GoScope)> = items
        .iter()
        .map(|i| (i.id.as_str(), i.title.as_str(), &i.go.as_ref().unwrap().scope))
        .collect();
    let own = |id: &str| GoScope::Items { item_ids: vec![id.into()] };
    assert_eq!(shape, [("go:AH-1", "Logo", &own("AH-1")), ("go:d1", "D1", &own("d1"))]);
    // DIB-FR-AHJO, DIB-FR-XORQ.
    let does = |i: &InboxItem| i.reject.as_ref().map(|r| (r.archives, r.shelves)).unwrap();
    assert_eq!(items.iter().map(does).collect::<Vec<_>>(), [(1, 0), (0, 1)]);
    // DIB-FR-HNCP.
    fx.archived.push("d-logo".into());
    assert!(!fx.derive().iter().any(|i| i.id == "go:AH-1"));
}

// DIB-FR-OSKZ, DIB-FR-UJNE, DIB-FR-FSBB: each package of a plan proposal is one
// go item with the title of its feature row, and the rows outside each package
// are one item with no Go.
#[test]
fn a_plan_proposal_makes_an_item_for_each_package_and_one_for_the_rest() {
    let mut fx = Fx::new();
    fx.proposals.push(proposal("p1", &["F8", "F9"], Some("A lone row")));
    fx.proposals.push(proposal("p2", &["F7"], None));
    let items = fx.derive();
    let package = go_of(&items, "go:package:p1:row-F8");
    assert_eq!((package.title.as_str(), package.since.as_str()), ("F8", "2026-01-02T00:00:00Z"));
    assert_eq!(package.feature_ids, ["A-3"]);
    let go = package.go.as_ref().unwrap();
    assert_eq!(go.without_task, 2);
    let GoScope::Package { discussion_id, proposal_id, row_key, .. } = &go.scope else {
        panic!("a package")
    };
    assert_eq!(
        (discussion_id.as_str(), proposal_id.as_str(), row_key.as_str()),
        ("disc", "p1", "row-F8")
    );
    let rest = go_of(&items, "go:plan:p1");
    assert_eq!((rest.title.as_str(), rest.go.is_none()), ("A lone row", true));
    // INB-FR-LFYP: the page of the proposal needs its discussion.
    let reference = serde_json::to_value(rest.proposal_ref.as_ref().unwrap()).unwrap();
    assert_eq!(reference["discussionId"], "disc");
    let count = |p: &str| {
        items.iter().filter(|i| i.proposal_ref.as_ref().is_some_and(|r| r.id == p)).count()
    };
    assert_eq!((count("p1"), count("p2")), (3, 1));
}

// DIB-FR-OVFP: a merge needs the author where it is not green, or where it is
// green and the rule asks. A merge with no finding needs the author too.
#[test]
fn a_merge_item_exists_where_the_merge_needs_the_author() {
    let state =
        |state, rule| Some(MergeState { state, head: Some("abc".into()), reasons: vec![], rule });
    for (merge, shown) in [
        (None, true),
        (state(MergeColor::NotGreen, MergeRule::WhenGreen), true),
        (state(MergeColor::Green, MergeRule::Ask), true),
        (state(MergeColor::Green, MergeRule::WhenGreen), false),
        (state(MergeColor::Pending, MergeRule::Ask), false),
    ] {
        let mut fx = Fx::new();
        fx.items[3].merge = merge.clone();
        let items = fx.derive();
        let found = items.iter().find(|i| i.kind == InboxKind::Merge);
        assert_eq!(found.is_some(), shown, "{merge:?}");
        assert_eq!(found.and_then(|i| i.merge.clone()), merge.filter(|_| shown));
    }
}

// DIB-FR-EIXK, DIB-FR-HEOW, DIB-FR-ZAAZ, DIB-FR-MPTN, DIB-FR-DWWK: hunks that wait, queue
// proposals, and a focus proposal make items with a recommendation in one line.
// A hunk that the author discusses has none, and no other kind has one.
#[test]
fn proposals_of_agents_carry_a_recommendation() {
    let mut fx = Fx::new().with_each_proposal();
    fx.hunks.push(hunk("pp2", 0, 0));
    fx.hunks.push(hunk("pp3", 2, 1));
    let items = fx.derive();
    let of = |id: &str| go_of(&items, id).recommendation.as_ref();
    let hunk = of("hld_hunk:pp1").unwrap();
    assert_eq!(hunk.answer, RecommendedAnswer::Accept);
    assert_eq!(hunk.reason, "The merge made it true.");
    assert_eq!(go_of(&items, "hld_hunk:pp1").title, "docs/HLD.md");
    assert!(of("hld_hunk:pp3").is_none());
    assert!(!items.iter().any(|i| i.id == "hld_hunk:pp2"), "no hunk of it waits");
    let queue = go_of(&items, "queue_proposal:q1");
    assert_eq!(queue.asked_by.as_deref(), Some("agent-7"));
    assert_eq!(queue.item_ids, ["t1", "t4"]);
    // The author must know what an accept changes.
    assert_eq!(queue.recommendation.as_ref().unwrap().reason, "T4 waits for T1.");
    let focus = go_of(&items, "focus_proposal:fp1");
    assert_eq!(
        (focus.title.as_str(), &focus.item_ids[..]),
        ("Finish the import.", &["t1".into()][..])
    );
    assert_eq!(focus.proposal_ref.as_ref().unwrap().kind, "focus");
    use InboxKind::*;
    for item in &items {
        let can = matches!(item.kind, HldHunk | QueueProposal | FocusProposal | FollowUp);
        assert_eq!(item.recommendation.is_some(), can && item.id != "hld_hunk:pp3", "{}", item.id);
    }
}

// DIB-FR-WQQN: of one kind, what the focus names comes first, and then the
// oldest.
#[test]
fn the_focus_comes_first_in_its_kind() {
    let mut fx = Fx::new();
    let mut late = queue("qa", "2026-02-01T00:00:00Z");
    late.change = vec![QueueStep::AddEdge { from: "t2".into(), to: "t3".into() }];
    fx.queue = vec![late, queue("qm", "2026-01-15T00:00:00Z"), queue("qz", "2026-01-01T00:00:00Z")];
    let ids = |fx: &Fx| -> Vec<String> {
        let items = fx.derive().into_iter().filter(|i| i.kind == InboxKind::QueueProposal);
        items.map(|i| i.id).collect()
    };
    assert_eq!(ids(&fx), ["queue_proposal:qz", "queue_proposal:qm", "queue_proposal:qa"]);
    fx.focus_items = vec!["t3".into()];
    assert_eq!(ids(&fx), ["queue_proposal:qa", "queue_proposal:qz", "queue_proposal:qm"]);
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
        source: crate::delivery::settings::DeliverySourceChoice::plan(),
        ..Default::default()
    });
    h.write("docs/HLD.md", "- **A-1 Cited.** x\n- **A-9 Free.** y\n");
    h.write("specifications/core/A-a.md", "# Alpha\n**HLD:** A-1\n");
    h.write("specifications/core/B-b.md", "# Beta\n");
    let fx = FakeEffects::default();
    let items = list_impl(&h.handle(), &LOG, &fx).unwrap();
    // DIB-FR-WLAM: a feature with no task is work to plan, and not a Go.
    assert!(items.is_empty(), "{items:?}");
    h.write("openspec/changes/c-t1/proposal.md", "## Why\nA reason.\n");
    let task_text = TaskText::Openspec { change: "c-t1".into() };
    link_task_text_impl(&h.handle(), &LOG, &fx, "t1", task_text).unwrap();
    let items = list_impl(&h.handle(), &LOG, &fx).unwrap();
    assert_eq!(items[0].go.as_ref().unwrap().approves, ["f1", "t1"]);
    let page = LOG
        .query(&LogFilter { min_level: LogLevel::Debug, ..LogFilter::default() }, None, 1000)
        .unwrap();
    let text = serde_json::to_string(&page.records).unwrap();
    assert!(!text.contains("Secret feature"), "{text}");
    let done = page.records.iter().rfind(|r| r.message == "factory operation done").unwrap();
    assert_eq!(done.fields["go"], 1);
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

// DIB-FR-ODMQ, DIB-FR-RPGJ: the author decides an item through the operation
// that owns its source. The list itself changes nothing, and the item leaves
// the list when its source changes.
#[test]
fn an_item_leaves_the_list_when_its_source_changes() {
    use crate::factory::orchestrator::ops_control::get_state_impl;
    use crate::factory::orchestrator::ops_items::approve_impl;
    let h = flow_harness();
    let fx = FakeEffects::default();
    let app = h.handle();
    let revision = |fx: &FakeEffects| get_state_impl(&app, &BUFFER, fx).unwrap().plan_revision;
    let ids = |fx: &FakeEffects| -> Vec<String> {
        list_impl(&app, &BUFFER, fx).unwrap().into_iter().map(|i| i.id).collect()
    };
    assert!(ids(&fx).is_empty(), "no task, so nothing to decide");
    let task_text = TaskText::Openspec { change: "c-t1".into() };
    link_task_text_impl(&app, &BUFFER, &fx, "t1", task_text).unwrap();
    // A read does not decide: the item stays, and the plan is not written.
    let flow = h.read(crate::factory::orchestrator::tests_fake::FLOW);
    let go = |fx: &FakeEffects| {
        let items = list_impl(&app, &BUFFER, fx).unwrap();
        items.into_iter().find(|i| i.id == "go:f1").map(|i| i.go.unwrap())
    };
    let first = go(&fx).unwrap();
    assert_eq!(go(&fx).unwrap(), first);
    assert_eq!(h.read(crate::factory::orchestrator::tests_fake::FLOW), flow);
    assert_eq!(first.approves, ["f1", "t1"]);
    // Each approval leaves the item with what still waits.
    approve_impl(&app, &BUFFER, &fx, "f1", &revision(&fx)).unwrap();
    assert_eq!(go(&fx).unwrap().approves, ["t1"]);
    approve_impl(&app, &BUFFER, &fx, "t1", &revision(&fx)).unwrap();
    let last = go(&fx).unwrap();
    assert_eq!((last.approves.len(), &last.starts[..]), (0, &["t1".into()][..]));
}
