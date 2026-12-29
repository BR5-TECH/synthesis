//! The tests of the adapter `follow_ups` of the decision inbox
//! (`DIB-decision-inbox.md` DIB-FR-YAIQ, DIB-FR-PGHP, DIB-FR-JBAS, DIB-FR-WQQN,
//! DIB-FR-SHUT, DIB-FR-VUWC), and of the whole list with each kind.

use std::collections::{HashMap, HashSet};

use super::adapters::{AdapterInputs, RunEntries};
use super::assemble::{assemble, Assembled, Reads};
use super::model::{InboxGroup, InboxItem, InboxKind, RecommendedAnswer};
use super::ops::{emit_if_changed, list_impl, ADAPTER_FAILED};
use super::tests::Fx;
use super::tests_adapters::{records, started_t1};
use crate::factory::orchestrator::tests_fake::FakeEffects;
use crate::graduation::{
    AgentNote, AgentNoteLevel as Level, AgentNoteState as NoteState, FollowUp, FollowUpKind,
    FollowUpState as FState, GraduationRun, GraduationRunState as S,
};
use crate::logging::{LogBuffer, LogLevel, LogRecord, BUFFER};

pub(super) fn follow_up(id: &str, state: FState, at: &str) -> FollowUp {
    FollowUp {
        id: id.into(),
        kind: FollowUpKind::Task,
        title: format!("Follow-up {id}"),
        description: "A private description".into(),
        revision: 0,
        reason: "A private reason".into(),
        turn_kind: "work".into(),
        pass: 1,
        at: at.into(),
        state,
        decided_at: None,
        task_id: None,
        task_feature_id: None,
    }
}

fn note(id: &str, level: Level, state: NoteState, text: &str, at: &str) -> AgentNote {
    AgentNote {
        id: id.into(),
        level,
        text: text.into(),
        turn_kind: "work".into(),
        pass: 1,
        at: at.into(),
        state,
        acknowledged_at: None,
        task_id: None,
        task_feature_id: None,
    }
}

fn entries(notes: Vec<AgentNote>, follow_ups: Vec<FollowUp>) -> RunEntries {
    RunEntries { notes, follow_ups }
}

impl Fx {
    fn assemble_entries(
        &self,
        run_entries: &HashMap<String, RunEntries>,
        reads: &Reads,
    ) -> Assembled {
        let inputs = self.inputs();
        let live = HashMap::new();
        {
            let sources = AdapterInputs {
                base: &inputs,
                live_questions: &live,
                run_entries,
                waiting_requests: &[],
                conflicts: None,
                drift: &[],
            };
            assemble(&sources, reads)
        }
    }

    fn items_with(&self, run_entries: &HashMap<String, RunEntries>) -> Vec<InboxItem> {
        self.assemble_entries(run_entries, &Reads::default()).items
    }
}

fn of_kind(items: &[InboxItem], kind: InboxKind) -> Vec<&InboxItem> {
    items.iter().filter(|i| i.kind == kind).collect()
}

// DIB-FR-PGHP, DIB-FR-JBAS, DIB-FR-SHUT: a follow-up in `proposed` makes one
// follow-up item in the group `approvals`. It names the run, the item, the
// features of the item, and the follow-up id. Its title is the title of the
// follow-up, and its instant is the instant of the follow-up. An accepted
// and a dismissed follow-up make no item.
#[test]
fn a_proposed_follow_up_makes_an_item() {
    let fx = Fx::new();
    let map = HashMap::from([(
        "r1".to_string(),
        entries(
            Vec::new(),
            vec![
                follow_up("f1", FState::Proposed, "2026-02-01T00:00:00Z"),
                follow_up("f2", FState::Accepted, "2026-02-02T00:00:00Z"),
                follow_up("f3", FState::Dismissed, "2026-02-03T00:00:00Z"),
            ],
        ),
    )]);
    let items = fx.items_with(&map);
    let found = of_kind(&items, InboxKind::FollowUp);
    assert_eq!(found.len(), 1, "only the proposed follow-up waits");
    let item = found[0];
    assert_eq!(item.id, "follow_up:r1:f1");
    assert_eq!(item.group, InboxGroup::Approvals);
    assert_eq!(item.title, "Follow-up f1");
    assert_eq!(item.since, "2026-02-01T00:00:00Z");
    assert_eq!(item.run_id.as_deref(), Some("r1"));
    assert_eq!(item.item_id.as_deref(), Some("t1"));
    assert_eq!(item.item_ids, ["t1"]);
    assert_eq!(item.feature_ids, ["A-1"]);
    let reference = item.proposal_ref.as_ref().unwrap();
    assert_eq!((reference.kind, reference.id.as_str()), ("follow_up", "f1"));
    assert_eq!(item.asked_by, None);
    assert_eq!(item.waiting_count, 0);
    assert_eq!(item.live_until, None);
}

// DIB-FR-ZAAZ: a follow-up is recommended with its reason. One whose title an
// open plan item or an active task has already is dismissed.
#[test]
fn a_follow_up_that_exists_already_is_recommended_for_dismissal() {
    let mut fx = Fx::new();
    fx.titles = vec!["follow-up F2 ".into()];
    let proposed = |id: &str| follow_up(id, FState::Proposed, "2026-02-01T00:00:00Z");
    let map = HashMap::from([(
        "r1".to_string(),
        entries(Vec::new(), vec![proposed("f1"), proposed("f2")]),
    )]);
    let items = fx.items_with(&map);
    let answer = |id: &str| {
        let item = items.iter().find(|i| i.id == id).unwrap();
        item.recommendation.as_ref().map(|r| r.answer)
    };
    assert_eq!(answer("follow_up:r1:f1"), None, "the author reads it and gives the Go");
    assert_eq!(answer("follow_up:r1:f2"), Some(RecommendedAnswer::Dismiss));
}

// DIB-FR-PGHP, DIB-FR-SHUT: every run of a Factory item counts, an older run
// included, because a follow-up outlives its run, and the id names the run. A run of no
// Factory item makes no item.
#[test]
fn every_run_of_a_factory_item_counts_and_no_other_run() {
    let mut fx = Fx::new();
    let task = fx.store.tasks.iter_mut().find(|t| t.item_id == "t3").unwrap();
    task.runs.insert(0, "r3-old".into());
    task.runs.push("r3-new".into());
    let proposed = |id: &str| follow_up(id, FState::Proposed, "2026-02-01T00:00:00Z");
    let map = HashMap::from([
        ("r3-old".to_string(), entries(Vec::new(), vec![proposed("f1")])),
        ("r3-new".to_string(), entries(Vec::new(), vec![proposed("f1")])),
        ("r9".to_string(), entries(Vec::new(), vec![proposed("f1")])),
    ]);
    let items = fx.items_with(&map);
    let ids: HashSet<&str> =
        items.iter().filter(|i| i.kind == InboxKind::FollowUp).map(|i| i.id.as_str()).collect();
    assert_eq!(
        ids,
        HashSet::from(["follow_up:r3-old:f1", "follow_up:r3-new:f1",]),
        "r9 is a run of no Factory item"
    );
    for item in items.iter().filter(|i| i.kind == InboxKind::FollowUp) {
        assert_eq!(item.item_id.as_deref(), Some("t3"));
    }
}

// DIB-FR-WQQN, DIB-FR-JBAS, DIB-FR-SHUT: with every kind at once, the list is
// ordered by group and then by kind, and each id is stable.
#[test]
fn every_kind_is_ordered_by_group_and_kind() {
    let fx = Fx::new().with_each_proposal();
    let map = HashMap::from([(
        "r1".to_string(),
        entries(
            Vec::new(),
            vec![
                follow_up("f1", FState::Proposed, "2026-04-02T00:00:00Z"),
                follow_up("f2", FState::Proposed, "2025-01-01T00:00:00Z"),
            ],
        ),
    )]);
    let items = fx.items_with(&map);
    use InboxKind::*;
    let kinds: Vec<InboxKind> = items.iter().map(|i| i.kind).collect();
    assert_eq!(
        kinds,
        [
            RunQuestion,
            FailedRun,
            CostGate,
            Go,
            Go,
            Go,
            HldHunk,
            QueueProposal,
            FocusProposal,
            FollowUp,
            FollowUp,
            Merge
        ]
    );
    let ids = |items: &[InboxItem]| items.iter().map(|i| i.id.clone()).collect::<Vec<_>>();
    let first = ids(&items);
    assert_eq!(first[9..11], ["follow_up:r1:f2", "follow_up:r1:f1"], "the oldest first");
    assert_eq!(ids(&fx.items_with(&map)), first);
    for (item, group) in items.iter().zip([InboxGroup::BlocksWork; 3]) {
        assert_eq!(item.group, group);
    }
    assert!(items[3..11].iter().all(|i| i.group == InboxGroup::Approvals));
    assert_eq!(items[11].group, InboxGroup::Merges);
    let mut sorted = InboxKind::ALL.to_vec();
    sorted.sort();
    assert_eq!(sorted, InboxKind::ALL, "ALL is in the order of DIB-FR-WQQN");
}

// DIB contract surface: each kind carries the common fields, and the fields of
// its kind alone.
#[test]
fn an_item_carries_only_the_contract_fields() {
    let fx = Fx::new().with_each_proposal();
    let proposed = follow_up("f1", FState::Proposed, "2026-02-01T00:00:00Z");
    let map = HashMap::from([("r1".to_string(), entries(Vec::new(), vec![proposed]))]);
    let contract = [
        "askedBy",
        "featureIds",
        "from",
        "group",
        "id",
        "itemId",
        "itemIds",
        "kind",
        "liveUntil",
        "proposalRef",
        "runId",
        "since",
        "title",
        "waitingCount",
    ];
    for item in fx.items_with(&map) {
        let wire = serde_json::to_value(&item).unwrap();
        assert_eq!(wire["kind"], item.kind.as_str());
        let mut expected: Vec<&str> = contract.to_vec();
        match item.kind {
            // The rows outside each package have no Go of their own.
            InboxKind::Go if item.id != "go:plan:p1" => expected.push("go"),
            InboxKind::Merge => expected.extend(["reviewVerdict", "reviewCount", "proofAttached"]),
            _ if item.recommendation.is_some() => expected.push("recommendation"),
            _ => {}
        }
        // DIB-FR-XORQ.
        use InboxKind::{FocusProposal, FollowUp, Go, HldHunk, QueueProposal};
        if matches!(item.kind, Go | HldHunk | QueueProposal | FocusProposal | FollowUp) {
            expected.push("reject");
            let reject = wire["reject"].as_object().unwrap();
            assert!(reject.keys().eq(["archives", "shelves", "basis"]), "{reject:?}");
        }
        expected.sort_unstable();
        let mut keys: Vec<&str> = wire.as_object().unwrap().keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(keys, expected, "{}", item.id);
    }
}

/// The run record `run-1` of item `t1`, with a warning, an info note, and a
/// proposed follow-up.
fn record_with_entries() -> GraduationRun {
    let mut run = GraduationRun::new_for_test("run-1", "d1", "2026-01-01T00:00:00Z");
    run.state = S::Completed;
    run.agent_notes = vec![
        note("n1", Level::Warning, NoteState::New, "Secret note text", "2026-02-01T00:00:00Z"),
        note("n2", Level::Info, NoteState::New, "An info", "2026-02-02T00:00:00Z"),
    ];
    run.follow_ups = vec![follow_up("f1", FState::Proposed, "2026-02-03T00:00:00Z")];
    run
}

// DIB-FR-PGHP, DIB-FR-YAIQ: `list_factory_inbox` reads the run record of a run of
// a Factory item, and lists its proposed follow-up. A decided follow-up leaves
// the list, and a note is a reminder of the brief alone.
#[test]
fn the_list_reads_the_follow_ups_of_a_run_record() {
    let (h, fx) = started_t1();
    fx.set_run("run-1", S::Completed);
    let app = h.handle();
    let entry_ids = |fx: &FakeEffects| -> Vec<String> {
        list_impl(&app, &BUFFER, fx)
            .unwrap()
            .into_iter()
            .filter(|i| i.kind == InboxKind::FollowUp)
            .map(|i| i.id)
            .collect()
    };
    assert!(entry_ids(&fx).is_empty(), "the run has no record yet");
    let mut run = record_with_entries();
    crate::graduation::save_run(&app, &mut run).unwrap();
    assert_eq!(entry_ids(&fx), ["follow_up:run-1:f1"]);
    let items = list_impl(&app, &BUFFER, &fx).unwrap();
    let follow = items.iter().find(|i| i.id == "follow_up:run-1:f1").unwrap();
    assert_eq!(follow.item_id.as_deref(), Some("t1"));
    assert_eq!(follow.run_id.as_deref(), Some("run-1"));
    let snapshot = |fx: &FakeEffects| {
        crate::factory::orchestrator::snapshot::Snapshot::take(&app, fx).unwrap()
    };
    emit_if_changed(&app, &snapshot(&fx));
    run.follow_ups[0].state = FState::Accepted;
    crate::graduation::save_run(&app, &mut run).unwrap();
    assert!(entry_ids(&fx).is_empty(), "it is decided");
    assert!(emit_if_changed(&app, &snapshot(&fx)), "the list changed");
}

// DIB-FR-VUWC, DIB-FR-IJHY: a run record that does not read makes the adapter
// contribute no item, and the list still answers. One `WARN` record names the
// adapter and the error kind, and no note text and no follow-up title.
#[test]
fn an_unreadable_run_record_logs_a_warning() {
    static LOG: LogBuffer = LogBuffer::new();
    let (h, fx) = started_t1();
    fx.set_run("run-1", S::Completed);
    let app = h.handle();
    let mut run = record_with_entries();
    crate::graduation::save_run(&app, &mut run).unwrap();
    let read = list_impl(&app, &LOG, &fx).unwrap();
    assert!(read.iter().any(|i| i.kind == InboxKind::FollowUp));
    let text = serde_json::to_string(&records(&LOG)).unwrap();
    assert!(!text.contains("Secret note text"), "{text}");
    assert!(!text.contains("Follow-up f1"), "{text}");
    let store = crate::graduation::store_fs(&app).unwrap();
    let base = crate::graduation::store_base(&app).unwrap();
    store.write_text_atomic(base.record("run-1"), "not = [toml").unwrap();
    // The list still answers: the call does not refuse.
    let items = list_impl(&app, &LOG, &fx).unwrap();
    assert!(!items.iter().any(|i| i.kind == InboxKind::FollowUp));
    let all = records(&LOG);
    let warnings: Vec<&LogRecord> = all.iter().filter(|r| r.message == ADAPTER_FAILED).collect();
    let named: Vec<(&str, &str)> = warnings
        .iter()
        .map(|r| (r.fields["adapter"].as_str().unwrap(), r.fields["error_kind"].as_str().unwrap()))
        .collect();
    assert_eq!(named, [("follow_ups", "toml")]);
    assert!(warnings.iter().all(|r| r.level == LogLevel::Warn));
    let text = serde_json::to_string(&all).unwrap();
    assert!(!text.contains("Secret note text") && !text.contains("A private"), "{text}");
}
