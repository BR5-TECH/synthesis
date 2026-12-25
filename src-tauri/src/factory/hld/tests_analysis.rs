//! The tests of the trace of a feature and of the gap analysis
//! (`HLI-hld-index.md` HLI-FR-RIGY, HLI-FR-YBBI, HLI-FR-KMWT, HLI-FR-XBRW,
//! HLI-FR-VICT). Everything here is pure.

use std::collections::HashMap;

use serde_json::json;

use super::analysis::{gaps, trace, FeatureItems, PlanView};
use super::index::index_of;
use super::*;
use crate::drafts::DraftStatus;
use crate::flow_delivery::delivery_state;
use crate::flow_delivery::tests::draft;
use crate::flow_validation::model::{parse_valid, FlowDocument};

const HLD: &str = "- **A-1 One.** x\n- **A-2 Two.** y\n- **A-3 Three.** z\n- **A-4 Four.** w";

fn index() -> HldIndex {
    index_of(vec![("docs/HLD.md".into(), Some(HLD.into()))], &[])
}

/// A plan: feature f1 cites A-1, its task t1 (draft d1, a run) and defect x1
/// inherit it; task t2 cites A-2 itself; t3 cites the unknown Z-9; feature f2
/// cites nothing; task t4 in f2 cites nothing; feature f3 cites A-3 and is
/// dropped through its only task t5.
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
        { "id": "t5", "kind": "task", "name": "T5", "parentId": "f3", "draftId": "d5" }
    ] });
    parse_valid(&body.to_string()).unwrap()
}

fn states(doc: &FlowDocument) -> Vec<crate::flow_delivery::ItemDeliveryState> {
    let drafts = vec![
        draft("d1", DraftStatus::Active, Some(crate::graduation::GraduationRunState::Working)),
        draft("d5", DraftStatus::Archived, None),
    ];
    delivery_state(doc, &drafts).items
}

/// Facts of a Factory state, with statuses, a commit, and recorded hashes.
struct Recorded(HashMap<(String, String), String>);

impl FactoryFacts for Recorded {
    fn status(&self, item_id: &str) -> Option<String> {
        Some(format!("status-{item_id}"))
    }
    fn change_request(
        &self,
        item: &crate::flow_delivery::ItemDeliveryState,
    ) -> Option<ChangeRequestRef> {
        PlanFacts.change_request(item)
    }
    fn runs(&self, item: &crate::flow_delivery::ItemDeliveryState) -> Vec<ItemRun> {
        PlanFacts.runs(item)
    }
    fn merge_commit(&self, item_id: &str) -> Option<String> {
        (item_id == "t1").then(|| "abc123".to_string())
    }
    fn recorded_hash(&self, item_id: &str, feature_id: &str) -> Option<String> {
        self.0.get(&(item_id.to_string(), feature_id.to_string())).cloned()
    }
}

/// HLI-FR-RIGY, HLI-FR-YBBI: the trace of a feature holds each item that
/// cites it in plan order, a task and a defect through their feature too, the
/// change request of each task and defect, their runs, and their commits.
#[test]
fn the_trace_follows_the_citations_to_runs_and_commits() {
    let doc = plan();
    let st = states(&doc);
    let view = PlanView { document: &doc, states: &st };
    let found = trace(&index(), &view, &PlanFacts, "A-1").unwrap();
    assert_eq!(
        (found.feature.id.as_str(), found.feature.title.as_str(), found.feature.path.as_str()),
        ("A-1", "One", "docs/HLD.md")
    );
    assert_eq!(found.feature.line, 1);
    let items: Vec<&str> = found.items.iter().map(|i| i.item_id.as_str()).collect();
    assert_eq!(items, ["f1", "t1", "x1"], "t2 cites A-2 of its own");
    assert!(found.items.iter().all(|i| i.status.is_none()), "no Factory state yet");
    assert_eq!(found.change_requests.len(), 1);
    assert_eq!(found.change_requests[0].item_id, "t1");
    assert_eq!(
        serde_json::to_value(&found.change_requests[0].change_request).unwrap(),
        json!({ "kind": "draft", "draftId": "d1" })
    );
    assert_eq!(found.runs.len(), 1);
    assert_eq!((found.runs[0].item_id.as_str(), found.runs[0].run_id.as_str()), ("t1", "run-d1"));
    assert!(found.commits.is_empty());

    let facts = Recorded(HashMap::new());
    let found = trace(&index(), &view, &facts, "A-1").unwrap();
    assert_eq!(found.items[0].status.as_deref(), Some("status-f1"));
    assert_eq!(found.commits[0].commit, "abc123");

    let refused = trace(&index(), &view, &PlanFacts, "Z-9").unwrap_err();
    assert_eq!(refused.code, crate::factory::error::ERR_UNKNOWN_FEATURE);
}

/// HLI-FR-KMWT, HLI-FR-XBRW: the gaps. A-4 is cited by no item and A-3 only
/// by dropped items, so both are unplanned. An item whose recorded hash
/// differs from the current hash marks its feature changed. f2 and t4 cite no
/// feature. Z-9 is in no HLD file.
#[test]
fn the_gap_analysis_lists_unplanned_changed_off_hld_and_unknown() {
    let doc = plan();
    let st = states(&doc);
    let view = PlanView { document: &doc, states: &st };
    let index = index();
    let found = gaps(&index, &view, &PlanFacts, &[]);
    assert_eq!(found.unplanned, ["A-3", "A-4"]);
    assert!(found.changed_since_planned.is_empty(), "nothing is recorded");
    assert_eq!(found.off_hld, ["f2", "t4"]);
    assert_eq!(
        found.unknown_citations,
        [FeatureItems { feature_id: "Z-9".into(), item_ids: vec!["t3".into()] }]
    );

    let a1 = index.feature("A-1").unwrap().1.text_hash.clone();
    let recorded = Recorded(HashMap::from([
        (("f1".to_string(), "A-1".to_string()), "old-hash".to_string()),
        (("t1".to_string(), "A-1".to_string()), a1),
        (("t2".to_string(), "A-2".to_string()), "old-hash".to_string()),
        (("t3".to_string(), "A-2".to_string()), "old-hash".to_string()),
    ]));
    let found = gaps(&index, &view, &recorded, &[]);
    assert_eq!(
        found.changed_since_planned,
        [
            FeatureItems { feature_id: "A-1".into(), item_ids: vec!["f1".into()] },
            FeatureItems { feature_id: "A-2".into(), item_ids: vec!["t2".into(), "t3".into()] },
        ]
    );
    // HLI-FR-AZCB: a feature on the shelf is no gap.
    let shelf = crate::project_settings::factory_settings::ShelfEntry {
        target: crate::project_settings::factory_settings::ShelfTarget::HldFeature {
            feature_id: "A-1".into(),
        },
        note: None,
        until: None,
        at: String::new(),
    };
    let shelved = found.clone().without_shelf(&[shelf]);
    assert_eq!(shelved.changed_since_planned.len(), 1);
    assert_eq!(shelved.changed_since_planned[0].feature_id, "A-2");
    let wire = serde_json::to_value(&found).unwrap();
    assert_eq!(wire["changedSincePlanned"][0]["itemIds"], json!(["f1"]));
    assert!(wire.get("offHld").is_some() && wire.get("unknownCitations").is_some());
}

/// HLI-FR-VICT: the gap analysis and the trace read their inputs and change
/// none of them.
#[test]
fn a_gap_changes_nothing() {
    let doc = plan();
    let st = states(&doc);
    let before = (doc.clone(), st.clone());
    let view = PlanView { document: &doc, states: &st };
    let _ = gaps(&index(), &view, &PlanFacts, &[]);
    let _ = trace(&index(), &view, &PlanFacts, "A-1");
    assert_eq!((doc, st), before);
}

/// HLI-FR-KMWT: with no plan, every feature is unplanned, and nothing is off
/// the HLD.
#[test]
fn with_no_plan_every_feature_is_unplanned() {
    let doc = FlowDocument::default();
    let found = gaps(&index(), &PlanView { document: &doc, states: &[] }, &PlanFacts, &[]);
    assert_eq!(found.unplanned, ["A-1", "A-2", "A-3", "A-4"]);
    assert!(found.off_hld.is_empty() && found.unknown_citations.is_empty());
}
