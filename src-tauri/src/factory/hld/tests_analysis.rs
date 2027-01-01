//! The tests of the trace of a part and of the gap analysis
//! (`HLI-hld-index.md` HLI-FR-RIGY, HLI-FR-YBBI, HLI-FR-KMWT, HLI-FR-MCKV,
//! HLI-FR-XBRW, HLI-FR-VICT). Everything here is pure.

use std::collections::HashMap;

use serde_json::json;

use super::analysis::{gaps, trace, FeatureItems, PlanView};
use super::index::index_of;
use super::report::record;
use super::store::{CheckFinding, FindingKind, HldStore, PartDecision};
use super::*;
use crate::flow_delivery::tests::task;
use crate::flow_delivery::{
    delivery_state, delivery_state_with_tracker, IssueReference, ItemTrackerFacts, TrackerFacts,
};
use crate::flow_validation::model::{parse_valid, FlowDocument};
use crate::project_settings::factory_settings::{ShelfEntry, ShelfTarget};
use crate::tasks::TaskStatus;

const HLD: &str = "\
## Core

- A-1 It shall one.
- A-2 It shall two.
- A-3 It shall three.

## Views

- **Export.** The user takes a view. See #7.
  - A-4 It shall four.
";

fn index_from(text: &str) -> HldIndex {
    index_of(vec![("docs/HLD.md".into(), Some(text.into()))], &[])
}

fn index() -> HldIndex {
    index_from(HLD)
}

/// A plan: feature f1 links A-1, its task t1 (task d1, a run) and defect x1
/// inherit it; task t2 links A-2 itself; t3 names the missing part Z-9;
/// feature f2 links nothing; task t4 in f2 links nothing; feature f3 links A-3
/// and is dropped through its only task t5; issue-7 is named in the HLD, and
/// its task t7 (task d7, a run) has no link of its own.
fn plan() -> FlowDocument {
    let body = json!({ "version": 3, "items": [
        { "id": "m1", "kind": "milestone", "name": "M" },
        { "id": "f1", "kind": "feature", "name": "F1", "parentId": "m1", "hld": ["A-1"] },
        { "id": "t1", "kind": "task", "name": "T1", "parentId": "f1", "draftId": "d1" },
        { "id": "x1", "kind": "defect", "name": "X1", "parentId": "f1" },
        { "id": "t2", "kind": "task", "name": "T2", "parentId": "f1", "hld": ["A-2"] },
        { "id": "t3", "kind": "task", "name": "T3", "parentId": "m1", "hld": ["Z-9", "A-2"] },
        { "id": "f2", "kind": "feature", "name": "F2", "parentId": "m1" },
        { "id": "t4", "kind": "task", "name": "T4", "parentId": "f2" },
        { "id": "f3", "kind": "feature", "name": "F3", "hld": ["A-3"] },
        { "id": "t5", "kind": "task", "name": "T5", "parentId": "f3", "draftId": "d5" },
        { "id": "issue-7", "kind": "feature", "name": "F7" },
        { "id": "t7", "kind": "task", "name": "T7", "parentId": "issue-7", "draftId": "d7" }
    ] });
    parse_valid(&body.to_string()).unwrap()
}

fn states(doc: &FlowDocument) -> Vec<crate::flow_delivery::ItemDeliveryState> {
    let tasks = vec![
        task("d1", TaskStatus::Active, Some(crate::graduation::GraduationRunState::Working)),
        task("d5", TaskStatus::Archived, None),
        task("d7", TaskStatus::Active, Some(crate::graduation::GraduationRunState::Working)),
    ];
    delivery_state(doc, &tasks).items
}

/// Facts of a Factory state, with statuses, a commit, and recorded hashes.
struct Recorded(HashMap<(String, String), String>);

impl FactoryFacts for Recorded {
    fn status(&self, item_id: &str) -> Option<String> {
        Some(format!("status-{item_id}"))
    }
    fn task_text(&self, item: &crate::flow_delivery::ItemDeliveryState) -> Option<TaskText> {
        PlanFacts.task_text(item)
    }
    fn runs(&self, item: &crate::flow_delivery::ItemDeliveryState) -> Vec<ItemRun> {
        PlanFacts.runs(item)
    }
    fn merge_commit(&self, item_id: &str) -> Option<String> {
        (item_id == "t1").then(|| "abc123".to_string())
    }
    fn recorded_hash(&self, item_id: &str, part: &str) -> Option<String> {
        self.0.get(&(item_id.to_string(), part.to_string())).cloned()
    }
}

/// HLI-FR-RIGY, HLI-FR-YBBI: the trace of a part holds each item that links it
/// in plan order, a task and a defect through their feature too, the text of
/// each task and defect, their runs, and their commits.
#[test]
fn the_trace_follows_the_links_to_runs_and_commits() {
    let doc = plan();
    let st = states(&doc);
    let view = PlanView { document: &doc, states: &st };
    let found = trace(&index(), &view, &PlanFacts, "A-1").unwrap();
    assert_eq!((found.feature.id.as_str(), found.feature.line), ("A-1", 3));
    assert_eq!(found.feature.path, "docs/HLD.md");
    let items: Vec<&str> = found.items.iter().map(|i| i.item_id.as_str()).collect();
    assert_eq!(items, ["f1", "t1", "x1"], "t2 links A-2 of its own");
    assert!(found.items.iter().all(|i| i.status.is_none()), "no Factory state yet");
    assert_eq!(found.tasks.len(), 1);
    assert_eq!(
        serde_json::to_value(&found.tasks[0].task_text).unwrap(),
        json!({ "kind": "task", "taskId": "d1" })
    );
    assert_eq!((found.runs[0].item_id.as_str(), found.runs[0].run_id.as_str()), ("t1", "run-d1"));
    assert!(found.commits.is_empty());

    let facts = Recorded(HashMap::new());
    let found = trace(&index(), &view, &facts, "A-1").unwrap();
    assert_eq!(found.items[0].status.as_deref(), Some("status-f1"));
    assert_eq!(found.commits[0].commit, "abc123");

    // HLI-FR-RIGY, HLI-FR-EKPW: a task under a feature that the HLD alone
    // names takes the link of that feature, with its text and its runs.
    let found = trace(&index(), &view, &PlanFacts, "Export").unwrap();
    let items: Vec<&str> = found.items.iter().map(|i| i.item_id.as_str()).collect();
    assert_eq!(items, ["issue-7", "t7"]);
    assert_eq!((found.runs[0].item_id.as_str(), found.runs[0].run_id.as_str()), ("t7", "run-d7"));

    let refused = trace(&index(), &view, &PlanFacts, "Z-9").unwrap_err();
    assert_eq!(refused.code, crate::factory::error::ERR_UNKNOWN_FEATURE);

    // HLI-FR-EKPW: the issue of an item of a GitHub plan gives the repository
    // that the address of an issue page must name.
    let issue = IssueReference {
        host: "github.com".into(),
        owner: "a".into(),
        repo: "b".into(),
        number: 12,
    };
    let facts = ItemTrackerFacts { issue: Some(issue), ..ItemTrackerFacts::default() };
    let tracker = TrackerFacts::from([("f2".to_string(), facts)]);
    let st = delivery_state_with_tracker(&doc, &tracker, &[]).items;
    let view = PlanView { document: &doc, states: &st };
    let addressed = index_from(
        "## Own\n\nhttps://github.com/a/b/issues/12\n\n## Other\n\nhttps://github.com/c/d/issues/12\n",
    );
    for (part, expected) in [("Own", vec!["f2", "t4"]), ("Other", vec![])] {
        let found = trace(&addressed, &view, &PlanFacts, part).unwrap();
        let items: Vec<&str> = found.items.iter().map(|i| i.item_id.as_str()).collect();
        assert_eq!(items, expected, "{part}");
    }
}

fn entry(name: &str, items: &[&str]) -> FeatureItems {
    FeatureItems {
        feature_id: name.into(),
        item_ids: items.iter().map(|i| i.to_string()).collect(),
    }
}

/// HLI-FR-KMWT, HLI-FR-XBRW, HLI-FR-EKPW: the gaps are the requirements that
/// no item links, also through a dropped item alone. A link that a person wrote
/// in the HLD counts. A part with no ID is no gap.
#[test]
fn the_gap_analysis_lists_gaps_off_hld_and_unknown_names() {
    let doc = plan();
    let st = states(&doc);
    let view = PlanView { document: &doc, states: &st };
    let (found, fresh) = gaps(&index(), &view, &PlanFacts, &HldStore::default(), &[]);
    assert_eq!(found.unplanned, ["A-3", "A-4"]);
    assert!(found.changed_since_planned.is_empty(), "nothing is recorded");
    assert_eq!(found.off_hld, ["f2", "t4"], "issue-7 is named in the HLD, t7 with it");
    assert_eq!(found.unknown_citations, [entry("Z-9", &["t3"])]);
    assert!(found.linked.contains(&entry("Export", &["issue-7", "t7"])));
    assert!(fresh.contains_key("f1|A-1"), "a link that is seen first gets a baseline");
    let wire = serde_json::to_value(&found).unwrap();
    assert!(wire.get("offHld").is_some() && wire.get("unknownCitations").is_some());
}

/// HLI-FR-MCKV, HLI-FR-AOLT: the baseline of a link is the recorded hash, and
/// else the hash of the store.
#[test]
fn a_changed_part_is_one_whose_text_differs_from_the_baseline() {
    let doc = plan();
    let st = states(&doc);
    let view = PlanView { document: &doc, states: &st };
    let index = index();
    let now = index.resolve("A-1").unwrap().1.text_hash.clone();
    let recorded = Recorded(HashMap::from([
        (("f1".to_string(), "A-1".to_string()), "old-hash".to_string()),
        (("t1".to_string(), "A-1".to_string()), now),
    ]));
    let store = HldStore {
        links: [("t2|A-2", "old-hash"), ("f1|A-1", "ignored")]
            .into_iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
        ..HldStore::default()
    };
    let (found, fresh) = gaps(&index, &view, &recorded, &store, &[]);
    assert_eq!(found.changed_since_planned, [entry("A-1", &["f1"]), entry("A-2", &["t2"])]);
    assert!(fresh.contains_key("t3|A-2") && !fresh.contains_key("t2|A-2"));
    let wire = serde_json::to_value(&found).unwrap();
    assert_eq!(wire["changedSincePlanned"][0]["itemIds"], json!(["f1"]));

    // HLI-FR-QSNE: a part that the author kept as a gap shows its changes, also
    // in a section that needs no ticket.
    let mut kept = store.clone();
    kept.decide("Core", Some(PartDecision::NoTicket));
    kept.decide("A-2", Some(PartDecision::Gap));
    let (found, _) = gaps(&index, &view, &recorded, &kept, &[]);
    assert_eq!(found.changed_since_planned, [entry("A-2", &["t2"])]);
}

fn shelf(name: &str) -> ShelfEntry {
    ShelfEntry {
        target: ShelfTarget::HldFeature { feature_id: name.into() },
        note: None,
        until: None,
        at: String::new(),
    }
}

/// HLI-FR-QSNE, HLI-FR-AZCB, HLI-FR-LWSD: a decision or a shelf entry covers
/// each part inside it. A marked part is a gap. A name that matches no part is
/// reported, and kept.
#[test]
fn decisions_and_the_shelf_cover_their_parts() {
    let doc = FlowDocument::default();
    let view = PlanView { document: &doc, states: &[] };
    let index = index();
    let found = |store: &HldStore, shelved: &[ShelfEntry]| {
        gaps(&index, &view, &PlanFacts, store, shelved).0
    };
    assert_eq!(found(&HldStore::default(), &[]).unplanned, ["A-1", "A-2", "A-3", "A-4"]);

    let mut store = HldStore::default();
    store.decide("Core", Some(PartDecision::NoTicket));
    assert_eq!(found(&store, &[]).unplanned, ["A-4"]);
    assert!(found(&store, &[shelf("Export")]).unplanned.is_empty());

    store.decide("Export", Some(PartDecision::Gap));
    store.decide("Gone", Some(PartDecision::NoTicket));
    let got = found(&store, &[shelf("Removed")]);
    assert_eq!(got.unplanned, ["Export", "A-4"], "a marked feature is a gap");
    assert_eq!(got.missing_decisions, ["Gone", "Removed"]);
    assert!(got.off_hld.is_empty());

    // HLI-FR-QSNE: which of a mark and a cover of the marked part wins.
    for (name, part, quiet_part, shelved, is_gap) in [
        ("marked part on the shelf", "Export", None, Some("Export"), false),
        ("marked part in a section on the shelf", "A-1", None, Some("Core"), false),
        ("marked part in a section with no ticket", "A-1", Some("Core"), None, true),
    ] {
        let mut store = HldStore::default();
        store.decide(part, Some(PartDecision::Gap));
        if let Some(quiet_part) = quiet_part {
            store.decide(quiet_part, Some(PartDecision::NoTicket));
        }
        let shelved: Vec<ShelfEntry> = shelved.into_iter().map(shelf).collect();
        let got = found(&store, &shelved).unplanned;
        assert_eq!(got.contains(&part.to_string()), is_gap, "{name}");
    }

    // HLI-FR-DNWK: a mark under an earlier name of a part still marks it.
    let mut earlier = HldStore::default();
    earlier.decide("Views > Export", Some(PartDecision::Gap));
    assert!(found(&earlier, &[]).unplanned.contains(&"Export".to_string()));
}

/// HLI-FR-PFNE, HLI-FR-RGZJ: a check of a scope replaces its findings and
/// section versions. A finding of intent that has a link now is not shown, and
/// a section that changed after the check is named.
#[test]
fn a_check_keeps_its_findings_until_they_are_settled() {
    let doc = plan();
    let st = states(&doc);
    let view = PlanView { document: &doc, states: &st };
    let finding = |kind, part: &str| CheckFinding {
        kind,
        part: part.into(),
        ticket: None,
        text: "found".into(),
    };
    let index = index();
    let mut store = HldStore::default();
    let all = vec![finding(FindingKind::NoTicket, "A-1"), finding(FindingKind::Partial, "A-1")];
    record(&mut store, &index, None, all, "t1").unwrap();
    record(&mut store, &index, Some("Views"), vec![finding(FindingKind::NoTicket, "A-4")], "t2")
        .unwrap();
    assert!(record(&mut store, &index, Some("Nope"), vec![], "t3").is_err());
    // FTL-FR-RMNT: one finding with a part that the HLD does not hold refuses
    // the whole check, and the store does not change.
    let before = store.clone();
    let wrong =
        vec![finding(FindingKind::Partial, "A-1"), finding(FindingKind::NoTicket, "Nowhere")];
    let refused = record(&mut store, &index, None, wrong, "t3").unwrap_err();
    assert_eq!(refused.key.as_deref(), Some("Nowhere"));
    assert_eq!(store, before);

    let (found, _) = gaps(&index, &view, &PlanFacts, &store, &[]);
    let shown: Vec<(FindingKind, &str)> =
        found.findings.iter().map(|f| (f.kind, f.part.as_str())).collect();
    assert_eq!(shown, [(FindingKind::Partial, "A-1"), (FindingKind::NoTicket, "A-4")]);
    assert_eq!(found.checked_at.as_deref(), Some("t2"));
    assert!(found.changed_sections.is_empty());

    let edited = index_from(&format!("{}\n## New\n", HLD.replace("shall four", "shall five")));
    let (found, _) = gaps(&edited, &view, &PlanFacts, &store, &[]);
    assert_eq!(found.changed_sections, ["Views", "New"]);
}

/// HLI-FR-KMWT, HLI-FR-RGZJ: in an HLD with no requirement IDs, the intent that
/// the last check reports with no ticket is a gap, under the name of its part.
#[test]
fn reported_intent_with_no_ticket_is_a_gap() {
    let doc = FlowDocument::default();
    let view = PlanView { document: &doc, states: &[] };
    let index = index_from(
        "## Views\n\n- **Export.** The user takes a view.\n- **Replay.** The user sees a run.\n",
    );
    let mut store = HldStore::default();
    assert!(gaps(&index, &view, &PlanFacts, &store, &[]).0.unplanned.is_empty());
    let finding = CheckFinding {
        kind: FindingKind::NoTicket,
        part: "views > replay".into(),
        ticket: None,
        text: "No ticket delivers it.".into(),
    };
    record(&mut store, &index, None, vec![finding], "t1").unwrap();
    let (found, _) = gaps(&index, &view, &PlanFacts, &store, &[]);
    assert_eq!(found.unplanned, ["Replay"]);
    assert_eq!(found.findings[0].part, "Replay");
}

/// HLI-FR-VICT: the gap analysis and the trace read their inputs and change
/// none of them.
#[test]
fn a_gap_changes_nothing() {
    let doc = plan();
    let st = states(&doc);
    let before = (doc.clone(), st.clone());
    let view = PlanView { document: &doc, states: &st };
    let _ = gaps(&index(), &view, &PlanFacts, &HldStore::default(), &[]);
    let _ = trace(&index(), &view, &PlanFacts, "A-1");
    assert_eq!((doc, st), before);
}
