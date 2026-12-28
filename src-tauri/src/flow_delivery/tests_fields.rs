//! The tests of the plan fields that each item's delivery state reports: its
//! release, its priority, and its HLD citation (`FDL-flow-delivery.md`
//! FDL-FR-GYWL, FDL-FR-SWOI, FDL-FR-LKBF).

use serde_json::json;

use super::tests::{container, doc, plan_item, state_of};
use super::*;

/// FDL-FR-GYWL: an item takes the release of its nearest milestone, which is
/// the item itself for a milestone. A defect that names a release is in that
/// release directly. An item with neither has no release.
#[test]
fn each_item_reports_its_release() {
    let mut m1 = container("m1", "milestone", None);
    m1["release"] = json!("R1");
    let mut x1 = json!({ "id": "x1", "kind": "defect", "name": "x1", "parentId": "f1" });
    x1["release"] = json!("R9");
    let x2 = json!({ "id": "x2", "kind": "defect", "name": "x2", "parentId": "f1" });
    let x3 = json!({ "id": "x3", "kind": "defect", "name": "x3" });
    let d = doc(
        vec![
            m1,
            container("e1", "epic", Some("m1")),
            container("f1", "feature", Some("e1")),
            plan_item("t1", "f1", None),
            x1,
            x2,
            container("m2", "milestone", None),
            plan_item("t2", "m2", None),
            x3,
        ],
        json!([]),
    );
    let s = delivery_state(&d, &[]);
    let release = |id: &str| state_of(&s, id).release.clone();
    for id in ["m1", "e1", "f1", "t1", "x2"] {
        assert_eq!(release(id).as_deref(), Some("R1"), "{id}");
    }
    assert_eq!(release("x1").as_deref(), Some("R9"), "the defect's own release");
    assert_eq!(release("m2"), None);
    assert_eq!(release("t2"), None, "a milestone with no release");
    assert_eq!(release("x3"), None, "no milestone and no release");
}

/// FDL-FR-SWOI: an item's own priority, `normal` where it has none. A
/// priority changes no state and blocks nothing.
#[test]
fn each_item_reports_its_priority() {
    let mut t1 = plan_item("t1", "f1", None);
    t1["priority"] = json!("high");
    let mut t2 = plan_item("t2", "f1", None);
    t2["priority"] = json!("low");
    let d = doc(
        vec![container("m1", "milestone", None), container("f1", "feature", Some("m1")), t1, t2],
        json!([]),
    );
    let s = delivery_state(&d, &[]);
    assert_eq!(state_of(&s, "t1").priority, Priority::High);
    assert_eq!(state_of(&s, "t2").priority, Priority::Low);
    assert_eq!(state_of(&s, "f1").priority, Priority::Normal);
    assert_eq!(state_of(&s, "m1").priority, Priority::Normal);
    assert!(!state_of(&s, "t1").blocked && !state_of(&s, "t2").blocked);
    assert_eq!(state_of(&s, "t1").state, state_of(&s, "t2").state);
}

/// FDL-FR-LKBF: an item's own `hld`; a task or a defect with none takes the
/// list of its nearest feature ancestor and reports `hld_inherited`. A
/// container never inherits.
#[test]
fn each_item_reports_its_hld_citation() {
    let mut f1 = container("f1", "feature", Some("e1"));
    f1["hld"] = json!(["PAY-3", "PAY-4"]);
    let mut e1 = container("e1", "epic", Some("m1"));
    e1["hld"] = json!(["EPIC-1"]);
    let mut t2 = plan_item("t2", "f1", None);
    t2["hld"] = json!(["PAY-9"]);
    let x1 = json!({ "id": "x1", "kind": "defect", "name": "x1", "parentId": "f1" });
    let d = doc(
        vec![
            container("m1", "milestone", None),
            e1,
            f1,
            plan_item("t1", "f1", None),
            t2,
            x1,
            container("f2", "feature", Some("e1")),
            plan_item("t3", "f2", None),
            plan_item("t4", "e1", None),
        ],
        json!([]),
    );
    let s = delivery_state(&d, &[]);
    let hld = |id: &str| {
        let st = state_of(&s, id);
        (st.hld.clone(), st.hld_inherited)
    };
    let list = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(hld("f1"), (list(&["PAY-3", "PAY-4"]), false));
    assert_eq!(hld("t1"), (list(&["PAY-3", "PAY-4"]), true));
    assert_eq!(hld("x1"), (list(&["PAY-3", "PAY-4"]), true));
    assert_eq!(hld("t2"), (list(&["PAY-9"]), false), "its own list wins");
    assert_eq!(hld("f2"), (Vec::new(), false), "a feature with none");
    assert_eq!(hld("t3"), (Vec::new(), false), "a feature ancestor with none");
    assert_eq!(hld("t4"), (Vec::new(), false), "an epic is no feature");
    assert_eq!(hld("m1"), (Vec::new(), false));

    let wire = serde_json::to_value(state_of(&s, "t1")).unwrap();
    assert_eq!(wire["hld"], json!(["PAY-3", "PAY-4"]));
    assert_eq!(wire["hldInherited"], json!(true));
    assert_eq!(wire["priority"], json!("normal"));
    assert_eq!(wire["release"], json!(null));
}
