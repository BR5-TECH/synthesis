//! The tests of the structural rules of a Flow document and of its typed model
//! (`../../specifications/core/FGV-flow-graph-validation.md`).

use serde_json::{json, Value};

use super::model::{parse_valid, EdgeType, Hierarchy, Kind, WaitGraph};
use super::tests::{codes, doc, edge, item, shared, CANONICAL};
use super::*;

/// A valid skeleton: milestone m1 > features f1, f2, f3, each with one task
/// (t1, t2, t3).
fn skeleton() -> Vec<Value> {
    vec![
        item("m1", "milestone", None),
        item("f1", "feature", Some("m1")),
        item("f2", "feature", Some("m1")),
        item("f3", "feature", Some("m1")),
        item("t1", "task", Some("f1")),
        item("t2", "task", Some("f2")),
        item("t3", "task", Some("f3")),
    ]
}

fn plan(edges: Value) -> String {
    doc(Value::Array(skeleton()), edges)
}

fn edge_codes(body: &str) -> Vec<(&'static str, String)> {
    validate(body)
        .violations
        .iter()
        .filter_map(|v| v.edge_id.clone().map(|e| (v.code, e)))
        .collect()
}

/// FGV-FR-09: one id space for items, and one for edges.
#[test]
fn duplicate_ids() {
    let mut items = skeleton();
    items.push(item("t1", "defect", Some("f1")));
    let body = doc(
        Value::Array(items),
        json!([edge("e1", "t1", "t2", "relates"), edge("e1", "t2", "t3", "relates")]),
    );
    assert_eq!(codes(&body), vec!["duplicate_id", "duplicate_id"]);
}

/// FGV-FR-10.
#[test]
fn dangling_edge_endpoints() {
    let body = plan(json!([
        edge("e1", "t1", "ghost", "blocks"),
        edge("e2", "ghost", "spirit", "relates")
    ]));
    assert_eq!(
        edge_codes(&body),
        vec![
            ("dangling_edge_endpoint", "e1".into()),
            ("dangling_edge_endpoint", "e2".into()),
            ("dangling_edge_endpoint", "e2".into()),
        ]
    );
}

/// FGV-FR-11: a self-edge, and more than one edge between two items whatever
/// the edges' directions and types.
#[test]
fn self_and_duplicate_edges() {
    let body = plan(json!([
        edge("e1", "t1", "t1", "relates"),
        edge("e2", "t1", "t2", "blocks"),
        edge("e3", "t2", "t1", "relates"),
        edge("e4", "t1", "t2", "relates"),
    ]));
    assert_eq!(
        edge_codes(&body),
        vec![
            ("self_edge", "e1".into()),
            ("duplicate_edge", "e3".into()),
            ("duplicate_edge", "e4".into()),
        ]
    );
}

/// FGV-FR-13: a parent naming nothing or a leaf is dangling; a chain of parents
/// that closes on itself is a containment cycle on each item in it.
#[test]
fn dangling_parents_and_containment_cycles() {
    let mut items = skeleton();
    items.push(item("t4", "task", Some("t1")));
    items.push(item("t5", "task", Some("nothing")));
    let body = doc(Value::Array(items), json!([]));
    assert_eq!(codes(&body), vec!["dangling_parent", "dangling_parent"]);

    let body =
        doc(json!([item("e1", "epic", Some("e2")), item("e2", "epic", Some("e1"))]), json!([]));
    assert_eq!(codes(&body), vec!["containment_cycle", "containment_cycle"]);
}

/// FGV-FR-YHFX: every kind in every container, against the ranks. A
/// milestone sits at the top level alone; every other kind sits at the top
/// level or in a container of a higher rank.
#[test]
fn hierarchy_table() {
    let kinds = ["milestone", "epic", "feature", "task", "defect"];
    let table = shared("parents");
    assert_eq!(table.iter().map(|row| row["kind"].as_str().unwrap()).collect::<Vec<_>>(), kinds);
    for row in &table {
        let kind = row["kind"].as_str().unwrap();
        let allowed = row["allowed"].as_array().unwrap();
        for container in ["top"].into_iter().chain(kinds) {
            let mut items = vec![];
            let parent = if container == "top" {
                None
            } else {
                items.push(item("c", container, None));
                Some("c")
            };
            items.push(item("x", kind, parent));
            let report = validate(&doc(Value::Array(items), json!([])));
            let got: Vec<_> =
                report.violations.iter().map(|v| (v.code, v.element_id.as_deref())).collect();
            // FGV-FR-13: a leaf holds nothing, so an item in it has no parent.
            let expected = if allowed.contains(&json!(container)) {
                vec![]
            } else if matches!(container, "task" | "defect") {
                vec![("dangling_parent", Some("x"))]
            } else {
                vec![("invalid_parent_kind", Some("x"))]
            };
            assert_eq!(got, expected, "{kind} in {container}");
        }
    }
}

/// FGV-FR-YHFX: a kind in a container of its own rank is refused, and the
/// message names both kinds.
#[test]
fn same_rank_containers_are_refused() {
    let body = doc(
        json!([
            item("e1", "epic", None),
            item("e2", "epic", Some("e1")),
            item("f1", "feature", None),
            item("f2", "feature", Some("f1"))
        ]),
        json!([]),
    );
    let report = validate(&body);
    let got: Vec<_> =
        report.violations.iter().map(|v| (v.code, v.element_id.clone().unwrap())).collect();
    assert_eq!(
        got,
        vec![("invalid_parent_kind", "e2".to_string()), ("invalid_parent_kind", "f2".to_string())]
    );
    assert!(report.violations[0].message.contains("epic"), "{:?}", report.violations[0]);
}

/// FGV-FR-KBLT: an edge between an item and its ancestor or descendant.
#[test]
fn edges_within_a_lineage() {
    let body = plan(json!([
        edge("e1", "f1", "t1", "blocks"),
        edge("e2", "t2", "m1", "relates"),
        edge("e3", "f1", "t2", "blocks"),
    ]));
    assert_eq!(
        edge_codes(&body),
        vec![("edge_within_lineage", "e1".into()), ("edge_within_lineage", "e2".into())]
    );
}

/// FGV-FR-PMTY, FGV-FR-10, FGV-FR-11, FGV-FR-KBLT: the plans that the editor's
/// own cycle check reads too. A cycle flags each of its `blocks` edges and no
/// other edge, it can run through the hierarchy, and an empty container counts
/// as a leaf. An edge that another rule refuses is not on a cycle.
#[test]
fn the_shared_edge_cases_hold() {
    let base = shared("plan");
    for case in shared("edges") {
        let mut items = base.clone();
        items.extend(case["items"].as_array().unwrap().iter().cloned());
        let body = doc(Value::Array(items), case["edges"].clone());
        let expected: Vec<(&str, String)> = case["errors"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| (e["code"].as_str().unwrap(), e["edgeId"].as_str().unwrap().to_string()))
            .collect();
        assert_eq!(edge_codes(&body), expected, "{}", case["name"]);
        assert_eq!(validate(&body).violations.len(), expected.len(), "{}", case["name"]);
    }
}

/// FGV-FR-CTFX.
#[test]
fn duplicate_draft_links() {
    let mut items = skeleton();
    items[4]["draftId"] = json!("dr1");
    items[5]["draftId"] = json!("dr1");
    items[6]["draftId"] = json!("dr2");
    let report = validate(&doc(Value::Array(items), json!([])));
    let got: Vec<_> =
        report.violations.iter().map(|v| (v.code, v.element_id.clone().unwrap())).collect();
    assert_eq!(got, vec![("duplicate_draft_link", "t2".to_string())]);
    // PVC-FR-CUAT, PVC-FR-ODXM: the code keeps its internal name, and the
    // message that a model reads calls the draft a change.
    let message = &report.violations[0].message;
    assert!(message.contains("links the change `dr1`"), "{message}");
}

/// FGV-FR-01: a valid document reads into the typed model.
#[test]
fn parse_valid_reads_the_typed_model() {
    let doc = parse_valid(CANONICAL).expect("the canonical document is valid");
    assert_eq!(doc.items.len(), 5);
    assert_eq!((doc.items[0].kind, doc.items[0].parent_id.as_deref()), (Kind::Milestone, None));
    assert_eq!(doc.items[0].due.as_deref(), Some("2027-03-31"));
    assert_eq!(doc.items[2].footprint.as_ref().unwrap().len(), 2);
    assert_eq!(doc.edges[0].edge_type, EdgeType::Blocks);
    assert_eq!(doc.items[4].parent_id, None, "a defect at the top level");
    // FGV-FR-ZUMC, FGV-FR-HBTA, FGV-FR-PHDV: the typed fields.
    assert_eq!(doc.items[0].release.as_deref(), Some("R1"));
    assert_eq!(doc.items[1].hld.as_deref(), Some(&["PAY-3".to_string()][..]));
    assert_eq!(doc.items[2].priority, Some(crate::flow_validation::model::Priority::High));
    assert_eq!(doc.items[3].priority, None, "absent means normal, and stays absent");

    // The typed form writes back the plan alone: no canvas field, no tracker
    // section.
    let written = serde_json::to_value(&doc).unwrap();
    assert_eq!(written["version"], json!(3));
    assert!(written.get("sync").is_none());
    for item in written["items"].as_array().unwrap() {
        for field in ["position", "size", "localOnly"] {
            assert!(item.get(field).is_none(), "{field} in {item}");
        }
    }
    assert!(validate(&written.to_string()).valid);
    assert_eq!(written["items"][2]["priority"], json!("high"));
    assert!(written["items"][3].get("priority").is_none(), "an unset field is absent");

    let empty = parse_valid("").unwrap();
    assert!(empty.items.is_empty());
    assert_eq!(empty.version, 3);
    assert!(parse_valid(r#"{"version":1}"#).is_err());
    assert!(parse_valid(r#"{"version":2}"#).is_err());
}

/// FGV-FR-PMTY, FOA-FR-XOAR: the waiting relation the typed model exposes.
#[test]
fn wait_graph_orders_leaves_through_containers() {
    let body = plan(json!([edge("e1", "f1", "f2", "blocks"), edge("e2", "t2", "t3", "blocks")]));
    let doc = parse_valid(&body).unwrap();
    let hierarchy = Hierarchy::new(&doc.items);
    let blocks: Vec<(&str, &str, &str)> = doc
        .edges
        .iter()
        .filter(|e| e.edge_type == EdgeType::Blocks)
        .map(|e| (e.id.as_str(), e.from.as_str(), e.to.as_str()))
        .collect();
    let graph = WaitGraph::new(&hierarchy, &blocks);
    assert!(graph.waits_for("t2", "t1"), "t2 sits in f2, which f1 blocks");
    assert!(graph.waits_for("t3", "t1"), "transitively through t2");
    assert!(!graph.waits_for("t1", "t3"));
    assert!(!graph.waits_for("t1", "t1"));
    assert!(graph.cycle_edges().is_empty());
    assert_eq!(hierarchy.leaves_under("m1"), vec!["t1", "t2", "t3"]);
    assert_eq!(hierarchy.ancestors("t1"), vec!["f1", "m1"]);
}

/// FGV-FR-08 / FGV-FR-01: `deliverable` is no item kind any more, so a
/// document that holds one is `shape`.
#[test]
fn a_deliverable_is_outside_the_kind_enumeration() {
    let body = doc(json!([item("d1", "deliverable", None)]), json!([]));
    let report = validate(&body);
    assert_eq!(codes(&body), vec!["shape"]);
    assert_eq!(report.violations[0].element_id.as_deref(), Some("d1"));
    assert!(report.violations[0].message.contains("deliverable"));
}
