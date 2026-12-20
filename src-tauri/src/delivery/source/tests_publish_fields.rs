//! The tests of the plan fields that a publish writes (`DSR-delivery-source.md`
//! DSR-FR-TDKJ): the HLD citation, the release, and the priority of each
//! created item, through the edits of `GDP-github-delivery-plan.md`. Against
//! the fake tracker adapter; no test reaches a network.

use serde_json::json;

use super::publish::{field_writes, publish_impl, FieldWrite};
use super::*;
use crate::delivery::github::tests::fake::*;
use crate::delivery::machine_state::read_publish_journal;
use crate::flow_validation::model::{Item, Kind, Priority};

const FLOW: &str = "plans/fields.flow";

fn file_source(h: &Harness, body: &serde_json::Value) {
    h.write(FLOW, &body.to_string());
    h.save_delivery_settings(&DeliverySettings {
        source: DeliverySourceChoice::File { flow_id: FLOW.into() },
        ..DeliverySettings::default()
    });
}

fn strings(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

/// The number of the issue whose title is `title`.
fn number_of(h: &Harness, title: &str) -> u64 {
    h.fake.lock().issues.iter().find(|i| i.title == title).map(|i| i.number).unwrap()
}

fn body_of(h: &Harness, title: &str) -> String {
    h.fake.lock().issues.iter().find(|i| i.title == title).map(|i| i.body.clone()).unwrap()
}

fn labels_of(h: &Harness, title: &str) -> Vec<String> {
    let n = number_of(h, title);
    let mut labels = h.fake.lock().issue_labels.get(&n).cloned().unwrap_or_default();
    labels.sort();
    labels
}

/// A milestone with a release, a feature that cites the HLD with a priority,
/// and a defect with a release, a priority, and a citation of its own.
fn plan_with_fields(defect_release: &str) -> serde_json::Value {
    json!({ "version": 3, "name": "Plan", "items": [
        { "id": "m1", "kind": "milestone", "name": "M1", "release": "R1" },
        { "id": "f1", "kind": "feature", "name": "Feature", "parentId": "m1",
          "hld": ["A-1"], "priority": "high" },
        { "id": "d1", "kind": "defect", "name": "Defect", "parentId": "f1",
          "hld": ["B-2"], "priority": "low", "release": defect_release }
    ], "edges": [] })
}

fn item(kind: Kind) -> Item {
    serde_json::from_value(json!({ "id": "x", "kind": "task", "name": "X" }))
        .map(|mut i: Item| {
            i.kind = kind;
            i.hld = Some(strings(&["A-1"]));
            i.release = Some("R1".into());
            i.priority = Some(Priority::High);
            i
        })
        .unwrap()
}

/// DSR-FR-TDKJ, GDP-FR-OSBK, FGV-FR-MZIA: a publish sends each field edit only
/// for a kind that holds that field, so no edit is refused for its kind. An
/// empty value writes nothing.
#[test]
fn a_publish_writes_each_field_only_for_a_kind_that_holds_it() {
    let hld = FieldWrite::Hld(strings(&["A-1"]));
    let release = FieldWrite::Release("R1".into());
    let priority = FieldWrite::Priority(Priority::High);
    assert_eq!(field_writes(&item(Kind::Milestone)), std::slice::from_ref(&release));
    assert_eq!(field_writes(&item(Kind::Epic)), std::slice::from_ref(&hld));
    assert_eq!(field_writes(&item(Kind::Feature)), [hld.clone(), priority.clone()]);
    assert_eq!(field_writes(&item(Kind::Task)), [hld.clone(), priority.clone()]);
    assert_eq!(field_writes(&item(Kind::Defect)), [hld, release, priority]);

    let mut empty = item(Kind::Defect);
    empty.hld = Some(Vec::new());
    empty.release = Some("  ".into());
    empty.priority = None;
    assert!(field_writes(&empty).is_empty());
}

/// DSR-FR-TDKJ: a publish writes the release line of a milestone, the HLD
/// line of each issue, the release label of a defect, and the priority label
/// of each issue.
#[test]
fn a_publish_writes_the_hld_the_release_and_the_priority() {
    let h = Harness::new();
    h.select_project(Some(PROJECT));
    h.fake.lock().labels.extend(strings(&["release:R1", "priority:high", "priority:low"]));
    file_source(&h, &plan_with_fields("R1"));

    let result = publish_impl(&h.handle()).expect("the publish completes");
    assert_eq!((result.milestones, result.issues), (1, 2));

    let milestone = h.fake.lock().milestones.iter().find(|m| m.title == "M1").cloned().unwrap();
    assert!(milestone.description.ends_with("Release: R1"), "{}", milestone.description);
    assert!(body_of(&h, "Feature").ends_with("HLD: A-1"), "{}", body_of(&h, "Feature"));
    assert!(body_of(&h, "Defect").ends_with("HLD: B-2"), "{}", body_of(&h, "Defect"));
    assert!(labels_of(&h, "Feature").contains(&"priority:high".to_string()));
    let defect = labels_of(&h, "Defect");
    assert!(defect.contains(&"release:R1".to_string()), "{defect:?}");
    assert!(defect.contains(&"priority:low".to_string()), "{defect:?}");
    let journal =
        read_publish_journal(&h.handle(), &crate::logging::BUFFER, &h.machine_store(), FLOW)
            .unwrap();
    assert!(journal.fields.is_empty() && journal.items.is_empty(), "the journal goes");
}

/// DSR-FR-TDKJ: a release label or a priority that the repository does not
/// hold skips that field and does not stop the publish. The other fields are
/// written, and the source moves to GitHub.
#[test]
fn a_field_that_the_repository_cannot_take_does_not_stop_the_publish() {
    let h = Harness::new();
    h.select_project(Some(PROJECT));
    h.fake.lock().labels.extend(strings(&["priority:low"]));
    file_source(&h, &plan_with_fields("R9"));

    publish_impl(&h.handle()).expect("the publish completes");
    let defect = labels_of(&h, "Defect");
    assert_eq!(defect.iter().filter(|l| l.starts_with("release:")).count(), 0, "{defect:?}");
    assert!(defect.contains(&"priority:low".to_string()), "{defect:?}");
    assert!(!labels_of(&h, "Feature").iter().any(|l| l.starts_with("priority:")));
    assert!(body_of(&h, "Feature").ends_with("HLD: A-1"));
    assert_eq!(h.delivery_settings().source, DeliverySourceChoice::Github);
}

/// DSR-FR-TDKJ, DSR-FR-ULON: a publish that fails in the field writes keeps
/// the journal, which marks the items whose fields it wrote. A resumed
/// publish creates nothing again and writes only the fields of the rest.
#[test]
fn a_resumed_publish_writes_only_the_fields_not_written() {
    let h = Harness::new();
    h.select_project(Some(PROJECT));
    h.fake.lock().labels.extend(strings(&["priority:high"]));
    file_source(
        &h,
        &json!({ "version": 3, "name": "Plan", "items": [
            { "id": "t1", "kind": "task", "name": "One", "priority": "high" },
            { "id": "t2", "kind": "task", "name": "Two", "priority": "high" }
        ], "edges": [] }),
    );
    // Two creates and two adds to the Project, then the label of t1. The
    // label of t2 fails.
    h.fake.lock().writes_before_failure = Some(5);
    publish_impl(&h.handle()).unwrap_err();
    let journal =
        read_publish_journal(&h.handle(), &crate::logging::BUFFER, &h.machine_store(), FLOW)
            .unwrap();
    assert_eq!(journal.fields.iter().collect::<Vec<_>>(), ["t1"]);
    assert_eq!(journal.items.len(), 2);

    h.fake.lock().writes_before_failure = None;
    h.fake.lock().calls.clear();
    publish_impl(&h.handle()).expect("the resumed publish completes");
    let two = number_of(&h, "Two");
    assert_eq!(h.fake.writes(), [format!("add_labels {two} priority:high")]);
    assert!(labels_of(&h, "One").contains(&"priority:high".to_string()));
}
