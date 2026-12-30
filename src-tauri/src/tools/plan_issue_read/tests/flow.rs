//! PIR-FR-RBCZ, PIR-FR-ERTZ, PIR-FR-HRXN: the read tools where the delivery
//! source is a Flow file. They read the file and contact no network.

use super::*;
use crate::delivery::settings::DeliverySourceChoice;
use crate::tools::plan_issue_read::milestones::ListPlanMilestonesTool;

const FLOW: &str = ".synthesis/plan.flow";

const BODY: &str = r#"{
  "version": 3,
  "items": [
    { "id": "m1", "kind": "milestone", "name": "First", "description": "Goal", "due": "2027-01-01" },
    { "id": "f1", "kind": "feature", "name": "Login", "parentId": "m1" },
    { "id": "t1", "kind": "task", "name": "Form", "description": "Build the form", "parentId": "f1" },
    { "id": "x1", "kind": "defect", "name": "Crash", "parentId": "m1" }
  ],
  "edges": [{ "id": "e1", "from": "x1", "to": "t1", "type": "blocks" }]
}"#;

fn flow_fixture() -> PlanFixture {
    let f = PlanFixture::new();
    f.h.write(FLOW, BODY);
    f.h.save_delivery_settings(&DeliverySettings {
        source: DeliverySourceChoice::plan(),
        ..DeliverySettings::default()
    });
    f.h.fake.lock().calls.clear();
    f
}

fn ids(output: &Value, key: &str) -> Vec<String> {
    output[key]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["number"].as_str().unwrap().to_string())
        .collect()
}

/// PIR-FR-RBCZ: a plan issue is each item that is not a milestone, with its id
/// as its number, its name as its title, and its state from FDL. The first page
/// holds the catalog of the Flow. GitHub is not called.
#[test]
fn a_list_reads_the_items_of_the_flow() {
    let f = flow_fixture();
    let out = run(&list(&f), json!({})).unwrap();
    assert_eq!(ids(&out, "issues"), ["f1", "t1", "x1"]);
    let t1 = &out["issues"][1];
    assert_eq!(t1["title"], "Form");
    assert_eq!(t1["type"], "Task");
    assert_eq!(t1["state"], "not_started");
    assert_eq!(t1["milestone"], "First");
    assert_eq!(t1["parent"], "f1");
    assert_eq!(
        out["catalog"]["milestones"],
        json!([{ "number": "m1", "title": "First", "state": "not_started" }])
    );
    assert_eq!(out["catalog"]["statuses"], json!([]));
    let only = run(&list(&f), json!({ "parent": "f1" })).unwrap();
    assert_eq!(ids(&only, "issues"), ["t1"]);
    let typed = run(&list(&f), json!({ "type": "Bug" })).unwrap();
    assert_eq!(ids(&typed, "issues"), ["x1"]);
    assert!(f.h.fake.calls().is_empty(), "{:?}", f.h.fake.calls());
}

/// PIR-FR-RBCZ: a search matches the name and the description, and a read gives
/// one item in full, with its sub-items and its blockers. An id that names no
/// plan issue, or names a milestone, is **not a plan issue**.
#[test]
fn a_search_and_a_read_answer_from_the_flow() {
    let f = flow_fixture();
    let found = run(&search(&f), json!({ "query": "build form" })).unwrap();
    assert_eq!(ids(&found, "issues"), ["t1"]);
    let one = run(&read(&f), json!({ "number": "t1" })).unwrap();
    assert_eq!(one["body"], "Build the form");
    assert_eq!(one["blockedBy"], json!(["x1"]));
    assert_eq!(one["url"], "");
    let feature = run(&read(&f), json!({ "number": "f1" })).unwrap();
    assert_eq!(feature["subIssues"], json!(["t1"]));
    for missing in ["m1", "z9"] {
        let refusal = run(&read(&f), json!({ "number": missing })).unwrap_err();
        assert_eq!(refusal.code, "not_a_plan_issue");
    }
    assert!(f.h.fake.calls().is_empty(), "{:?}", f.h.fake.calls());
}

/// PIR-FR-ERTZ: the milestones are the milestone items, with the id in place of
/// the number, no URL, and the count of open plan issues as the items under the
/// milestone that are not `done` or `dropped`.
#[test]
fn the_milestones_are_the_milestone_items() {
    let f = flow_fixture();
    let tool = ListPlanMilestonesTool::<Mock>::new(f.app(), f.origin());
    let out = run(&tool, json!({})).unwrap();
    assert_eq!(ids(&out, "milestones"), ["m1"]);
    let m1 = &out["milestones"][0];
    assert_eq!(m1["url"], "");
    assert_eq!(m1["due"], "2027-01-01");
    assert_eq!(m1["description"], "Goal");
    assert_eq!((m1["openIssues"].as_u64(), m1["closedIssues"].as_u64()), (Some(3), Some(0)));
    assert!(f.h.fake.calls().is_empty(), "{:?}", f.h.fake.calls());
}

/// PIR-FR-HRXN, PIR-FR-NTWD: a Flow that does not pass validation is the
/// **plan unavailable** refusal, which says so.
#[test]
fn an_invalid_flow_is_the_plan_unavailable() {
    let f = flow_fixture();
    f.h.write(FLOW, r#"{ "version": 3, "items": [{ "id": "t1" }] }"#);
    let refusal = run(&list(&f), json!({})).unwrap_err();
    assert_eq!(refusal.code, "plan_unavailable");
    assert_eq!(refusal.message, unavailable("The plan file does not pass validation."));
}
