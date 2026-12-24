//! The tests of the adapters `follow_ups` and `agent_notes` of the decision
//! inbox (`DIB-decision-inbox.md` DIB-FR-YAIQ, DIB-FR-PGHP, DIB-FR-OTGI,
//! DIB-FR-JBAS, DIB-FR-WQQN, DIB-FR-SHUT, DIB-FR-VUWC).

use std::collections::{HashMap, HashSet};

use super::adapters::{self, note_title, AdapterInputs, RunEntries, ADAPTERS, NOTE_TITLE_CHARS};
use super::assemble::{assemble, Assembled, Reads};
use super::model::PlanProposalFact;
use super::model::{GapFact, HunkFact, InboxGroup, InboxInputs, InboxItem, InboxKind};
use super::ops::{emit_if_changed, list_impl, ADAPTER_FAILED};
use super::tests::Fx;
use super::tests_adapters::{records, started_t1};
use crate::factory::orchestrator::model::{ApprovalState, FactoryPause, PauseReason};
use crate::factory::orchestrator::model::{QueueProposal, QueueStep};
use crate::factory::orchestrator::store::UnpublishedChangeRequest;
use crate::factory::orchestrator::tests_fake::FakeEffects;
use crate::factory::spend::model::SpendScope;
use crate::graduation::{
    AgentNote, AgentNoteLevel as Level, AgentNoteState as NoteState, FollowUp, FollowUpKind,
    FollowUpState as FState, GraduationRun, GraduationRunState as S,
};
use crate::logging::{LogBuffer, LogLevel, LogRecord, BUFFER};

fn follow_up(id: &str, state: FState, at: &str) -> FollowUp {
    FollowUp {
        id: id.into(),
        kind: FollowUpKind::Task,
        title: format!("Follow-up {id}"),
        description: "A private description".into(),
        reason: "A private reason".into(),
        turn_kind: "work".into(),
        pass: 1,
        at: at.into(),
        state,
        decided_at: None,
        draft_id: None,
        change_request_feature_id: None,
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
        draft_id: None,
        change_request_feature_id: None,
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
        let inputs = InboxInputs {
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
        };
        let live = HashMap::new();
        assemble(&AdapterInputs { base: &inputs, live_questions: &live, run_entries }, reads)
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
    assert!(of_kind(&items, InboxKind::AgentNote).is_empty(), "the run has no note");
}

// DIB-FR-OTGI, DIB-FR-JBAS, DIB-FR-SHUT: a note of the level `warning` in the
// state `new` makes one agent note item in the group `reminders`. Its title
// is the first 120 characters of the text, counted as characters and not as
// bytes. A note of the level `info`, and an acknowledged note, make no item.
#[test]
fn a_new_warning_makes_an_agent_note_item() {
    let fx = Fx::new();
    let long: String = "é".repeat(NOTE_TITLE_CHARS) + "ü tail";
    let map = HashMap::from([(
        "r2".to_string(),
        entries(
            vec![
                note("n1", Level::Warning, NoteState::New, &long, "2026-02-05T00:00:00Z"),
                note("n2", Level::Info, NoteState::New, "info", "2026-02-06T00:00:00Z"),
                note("n3", Level::Warning, NoteState::Acknowledged, "seen", "2026-02-07T00:00:00Z"),
                note("n4", Level::Info, NoteState::Acknowledged, "both", "2026-02-08T00:00:00Z"),
            ],
            Vec::new(),
        ),
    )]);
    let items = fx.items_with(&map);
    let found = of_kind(&items, InboxKind::AgentNote);
    assert_eq!(found.len(), 1, "only the new warning waits");
    let item = found[0];
    assert_eq!(item.id, "agent_note:r2:n1");
    assert_eq!(item.group, InboxGroup::Reminders);
    assert_eq!(item.title, "é".repeat(NOTE_TITLE_CHARS));
    assert_eq!(item.title.chars().count(), 120);
    assert_eq!(item.since, "2026-02-05T00:00:00Z");
    assert_eq!(item.run_id.as_deref(), Some("r2"));
    assert_eq!(item.item_id.as_deref(), Some("t2"));
    assert_eq!(item.feature_ids, ["A-1"]);
    let reference = item.proposal_ref.as_ref().unwrap();
    assert_eq!((reference.kind, reference.id.as_str()), ("note", "n1"));
    assert!(of_kind(&items, InboxKind::FollowUp).is_empty(), "the run has no follow-up");
}

// DIB-FR-OTGI: a short text is the whole title, and a text of exactly 120
// characters is kept whole.
#[test]
fn a_short_note_text_is_the_whole_title() {
    assert_eq!(note_title("Tests skipped"), "Tests skipped");
    assert_eq!(note_title(""), "");
    let exact = "a".repeat(NOTE_TITLE_CHARS);
    assert_eq!(note_title(&exact), exact);
    assert_eq!(note_title(&format!("{exact}b")), exact);
}

// DIB-FR-PGHP, DIB-FR-OTGI: every run of a Factory item counts, an older run
// included, because a note and a follow-up outlive their run. A run of no
// Factory item makes no item.
#[test]
fn every_run_of_a_factory_item_counts_and_no_other_run() {
    let mut fx = Fx::new();
    let task = fx.store.tasks.iter_mut().find(|t| t.item_id == "t3").unwrap();
    task.runs.insert(0, "r3-old".into());
    task.runs.push("r3-new".into());
    let warning = |id: &str| note(id, Level::Warning, NoteState::New, "w", "2026-02-01T00:00:00Z");
    let proposed = |id: &str| follow_up(id, FState::Proposed, "2026-02-01T00:00:00Z");
    let map = HashMap::from([
        ("r3-old".to_string(), entries(vec![warning("n1")], vec![proposed("f1")])),
        ("r3-new".to_string(), entries(vec![warning("n1")], vec![proposed("f1")])),
        ("r9".to_string(), entries(vec![warning("n1")], vec![proposed("f1")])),
    ]);
    let items = fx.items_with(&map);
    let ids: HashSet<&str> = items
        .iter()
        .filter(|i| matches!(i.kind, InboxKind::FollowUp | InboxKind::AgentNote))
        .map(|i| i.id.as_str())
        .collect();
    assert_eq!(
        ids,
        HashSet::from([
            "follow_up:r3-old:f1",
            "follow_up:r3-new:f1",
            "agent_note:r3-old:n1",
            "agent_note:r3-new:n1",
        ]),
        "r9 is a run of no Factory item"
    );
    for item in items.iter().filter(|i| i.kind == InboxKind::FollowUp) {
        assert_eq!(item.item_id.as_deref(), Some("t3"));
    }
}

// DIB-FR-SHUT: the same entry keeps the same id from one call to the next,
// and the same entry id in two runs makes two ids.
#[test]
fn the_ids_of_entries_are_stable_and_name_the_run() {
    let fx = Fx::new();
    let one = || {
        entries(
            vec![note("n1", Level::Warning, NoteState::New, "w", "2026-02-01T00:00:00Z")],
            vec![follow_up("f1", FState::Proposed, "2026-02-01T00:00:00Z")],
        )
    };
    let map = HashMap::from([("r1".to_string(), one()), ("r2".to_string(), one())]);
    let ids = |items: Vec<InboxItem>| -> Vec<String> {
        items
            .into_iter()
            .filter(|i| matches!(i.kind, InboxKind::FollowUp | InboxKind::AgentNote))
            .map(|i| i.id)
            .collect()
    };
    let first = ids(fx.items_with(&map));
    assert_eq!(
        first,
        ["follow_up:r1:f1", "follow_up:r2:f1", "agent_note:r1:n1", "agent_note:r2:n1"]
    );
    assert_eq!(ids(fx.items_with(&map)), first);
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

// DIB-FR-WQQN, DIB-FR-JBAS: with every kind at once, a follow-up comes
// after a queue proposal and before a merge, in the group `approvals`, and an
// agent note comes after the HLD gaps, in the group `reminders`. Items of
// one kind are ordered by their instant, the oldest first, and not by their
// id or their place in the source.
#[test]
fn every_kind_is_ordered_by_group_kind_and_age() {
    let mut fx = Fx::new();
    fx.items[0].approval = ApprovalState::Proposed;
    fx.pause =
        Some(FactoryPause { reason: PauseReason::CostGate, at: "2026-03-01T00:00:00Z".into() });
    fx.reached = vec![SpendScope::Project];
    fx.proposals
        .push(PlanProposalFact { id: "p1".into(), created_at: "2026-01-02T00:00:00Z".into() });
    fx.hunks.push(HunkFact {
        proposal_id: "pp1".into(),
        path: "docs/HLD.md".into(),
        waiting: 1,
        created_at: "2026-01-04T00:00:00Z".into(),
    });
    fx.queue.push(queue("q1", "2026-01-01T00:00:00Z"));
    fx.gaps = GapFact { unplanned: vec!["A-2".into()], ..GapFact::default() };
    fx.store.unpublished = vec![UnpublishedChangeRequest::new("f1", "d-1")];
    // The newer entry comes first in the source and has the lower id.
    let map = HashMap::from([(
        "r1".to_string(),
        entries(
            vec![
                note("n1", Level::Warning, NoteState::New, "w1", "2026-04-02T00:00:00Z"),
                note("n2", Level::Warning, NoteState::New, "w2", "2025-01-01T00:00:00Z"),
            ],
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
            Feature,
            Feature,
            ChangeRequest,
            BatchStart,
            HldHunk,
            QueueProposal,
            FollowUp,
            FollowUp,
            Merge,
            HldGaps,
            ChangeSet,
            AgentNote,
            AgentNote
        ]
    );
    let ids: Vec<&str> = items.iter().map(|i| i.id.as_str()).collect();
    assert_eq!(&ids[9..11], ["follow_up:r1:f2", "follow_up:r1:f1"]);
    assert_eq!(&ids[14..16], ["agent_note:r1:n2", "agent_note:r1:n1"]);
    use InboxGroup::*;
    let groups: Vec<InboxGroup> = items.iter().map(|i| i.group).collect();
    assert_eq!(
        groups,
        [
            BlocksWork, BlocksWork, BlocksWork, Approvals, Approvals, Approvals, Approvals,
            Approvals, Approvals, Approvals, Approvals, Merges, Reminders, Reminders, Reminders,
            Reminders
        ]
    );
    assert_eq!(InboxKind::ALL.len(), 13);
    let ordered: Vec<InboxKind> = InboxKind::ALL.to_vec();
    let mut sorted = ordered.clone();
    sorted.sort();
    assert_eq!(sorted, ordered, "ALL is in the order of DIB-FR-WQQN");
}

// DIB contract surface: the wire `kind` of the two kinds is `follow_up` and
// `agent_note`, their `proposalRef` kinds are `follow_up` and `note`, and
// each carries the contract fields alone.
#[test]
fn the_two_kinds_carry_the_contract_fields() {
    let fx = Fx::new();
    let map = HashMap::from([(
        "r1".to_string(),
        entries(
            vec![note("n1", Level::Warning, NoteState::New, "w", "2026-02-01T00:00:00Z")],
            vec![follow_up("f1", FState::Proposed, "2026-02-01T00:00:00Z")],
        ),
    )]);
    let items = fx.items_with(&map);
    let contract = [
        "askedBy",
        "featureIds",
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
    for (kind, group, reference) in [
        (InboxKind::FollowUp, "approvals", "follow_up"),
        (InboxKind::AgentNote, "reminders", "note"),
    ] {
        let item = items.iter().find(|i| i.kind == kind).unwrap();
        let wire = serde_json::to_value(item).unwrap();
        assert_eq!(wire["kind"], kind.as_str());
        assert_eq!(wire["group"], group);
        assert_eq!(wire["proposalRef"]["kind"], reference);
        let mut keys: Vec<&str> = wire.as_object().unwrap().keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(keys, contract, "{}", item.id);
    }
    assert_eq!(InboxKind::FollowUp.as_str(), "follow_up");
    assert_eq!(InboxKind::AgentNote.as_str(), "agent_note");
}

// DIB-FR-VUWC: the two adapters share the read of the run records. A read
// that fails removes the items of both, and the other adapters still answer.
// Each report names its adapter and the error kind.
#[test]
fn a_failed_read_of_the_run_records_removes_both_kinds_alone() {
    let fx = Fx::new();
    let map = HashMap::from([(
        "r1".to_string(),
        entries(
            vec![note("n1", Level::Warning, NoteState::New, "w", "2026-02-01T00:00:00Z")],
            vec![follow_up("f1", FState::Proposed, "2026-02-01T00:00:00Z")],
        ),
    )]);
    let mut reads = Reads::default();
    let shared = [adapters::FOLLOW_UPS, adapters::AGENT_NOTES];
    let read: Option<HashMap<String, RunEntries>> = reads.timed_shared(&shared, || Err("toml"));
    assert!(read.is_none());
    for name in shared {
        assert!(reads.durations.contains_key(name), "{name} keeps the read time");
    }
    let out = fx.assemble_entries(&map, &reads);
    let got: HashSet<InboxKind> = out.items.iter().map(|i| i.kind).collect();
    assert!(!got.contains(&InboxKind::FollowUp) && !got.contains(&InboxKind::AgentNote));
    for kind in [InboxKind::RunQuestion, InboxKind::FailedRun, InboxKind::Merge] {
        assert!(got.contains(&kind), "{kind:?} is of an adapter that read");
    }
    let faults: Vec<(&str, &str)> =
        out.reports.iter().filter_map(|r| r.fault.map(|f| (r.name, f))).collect();
    assert_eq!(faults, [("follow_ups", "toml"), ("agent_notes", "toml")]);
    assert_eq!(out.reports.len(), ADAPTERS.len());
    let mut ok = Reads::default();
    assert_eq!(ok.timed_shared(&shared, || Ok::<_, &str>(3)), Some(3));
    assert!(ok.faults.is_empty());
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

// DIB-FR-PGHP, DIB-FR-OTGI, DIB-FR-YAIQ: `list_factory_inbox` reads the run
// record of a run of a Factory item, and lists its proposed follow-up and its
// new warning. A decided follow-up and an acknowledged note leave the list.
#[test]
fn the_list_reads_the_notes_and_follow_ups_of_a_run_record() {
    let (h, fx) = started_t1();
    fx.set_run("run-1", S::Completed);
    let app = h.handle();
    let entry_ids = |fx: &FakeEffects| -> Vec<String> {
        list_impl(&app, &BUFFER, fx)
            .unwrap()
            .into_iter()
            .filter(|i| matches!(i.kind, InboxKind::FollowUp | InboxKind::AgentNote))
            .map(|i| i.id)
            .collect()
    };
    assert!(entry_ids(&fx).is_empty(), "the run has no record yet");
    let mut run = record_with_entries();
    crate::graduation::save_run(&app, &mut run).unwrap();
    assert_eq!(entry_ids(&fx), ["follow_up:run-1:f1", "agent_note:run-1:n1"]);
    let items = list_impl(&app, &BUFFER, &fx).unwrap();
    let follow = items.iter().find(|i| i.id == "follow_up:run-1:f1").unwrap();
    assert_eq!(follow.item_id.as_deref(), Some("t1"));
    assert_eq!(follow.run_id.as_deref(), Some("run-1"));
    let snapshot = |fx: &FakeEffects| {
        crate::factory::orchestrator::snapshot::Snapshot::take(&app, fx).unwrap()
    };
    emit_if_changed(&app, &snapshot(&fx));
    run.follow_ups[0].state = FState::Accepted;
    run.agent_notes[0].state = NoteState::Acknowledged;
    crate::graduation::save_run(&app, &mut run).unwrap();
    assert!(entry_ids(&fx).is_empty(), "both are decided");
    assert!(emit_if_changed(&app, &snapshot(&fx)), "the list changed");
}

// DIB-FR-VUWC, DIB-FR-IJHY: a run record that does not read makes the two
// adapters contribute no item, and the list still answers. One `WARN` record
// for each adapter names the adapter and the error kind, and no note text
// and no follow-up title.
#[test]
fn an_unreadable_run_record_logs_a_warning_for_each_adapter() {
    static LOG: LogBuffer = LogBuffer::new();
    let (h, fx) = started_t1();
    fx.set_run("run-1", S::Completed);
    let app = h.handle();
    let mut run = record_with_entries();
    crate::graduation::save_run(&app, &mut run).unwrap();
    let read = list_impl(&app, &LOG, &fx).unwrap();
    assert!(read.iter().any(|i| i.kind == InboxKind::AgentNote));
    let text = serde_json::to_string(&records(&LOG)).unwrap();
    assert!(!text.contains("Secret note text"), "{text}");
    assert!(!text.contains("Follow-up f1"), "{text}");
    let store = crate::graduation::store_fs(&app).unwrap();
    let base = crate::graduation::store_base(&app).unwrap();
    store.write_text_atomic(base.record("run-1"), "not = [toml").unwrap();
    // The list still answers: the call does not refuse.
    let items = list_impl(&app, &LOG, &fx).unwrap();
    assert!(!items.iter().any(|i| matches!(i.kind, InboxKind::FollowUp | InboxKind::AgentNote)));
    let all = records(&LOG);
    let warnings: Vec<&LogRecord> = all.iter().filter(|r| r.message == ADAPTER_FAILED).collect();
    let named: Vec<(&str, &str)> = warnings
        .iter()
        .map(|r| (r.fields["adapter"].as_str().unwrap(), r.fields["error_kind"].as_str().unwrap()))
        .collect();
    assert_eq!(named, [("follow_ups", "toml"), ("agent_notes", "toml")]);
    assert!(warnings.iter().all(|r| r.level == LogLevel::Warn));
    let text = serde_json::to_string(&all).unwrap();
    assert!(!text.contains("Secret note text") && !text.contains("A private"), "{text}");
}
