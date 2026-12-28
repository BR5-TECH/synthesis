use super::*;
use serde_json::json;

fn plan(items: Value, edges: Value) -> String {
    json!({ "version": 3, "items": items, "edges": edges }).to_string()
}

fn task(id: &str, name: &str) -> Value {
    json!({ "id": id, "kind": "task", "name": name })
}

fn with(mut item: Value, field: &str, value: Value) -> Value {
    item[field] = value;
    item
}

/// The joined text, where nothing is a question.
fn clean(before: &str, here: &str, there: &str) -> String {
    let joined = join(before, here, there).unwrap();
    assert_eq!(joined.clashes, [], "{}", joined.text);
    joined.text
}

fn items_of(text: &str) -> Vec<Value> {
    let doc: Value = serde_json::from_str(text).unwrap();
    doc["items"].as_array().unwrap().clone()
}

// SBY-FR-HVQI, SBY-FR-VDEJ, CFR-FR-OHBU, CFR-FR-GHSF: what each side did is in the result.
#[test]
fn changes_of_both_sides_join() {
    let (a, b) = (task("t1", "A"), task("t2", "B"));
    let list = |ids: &[&str]| json!(ids);
    for (case, base, ours, theirs, merged) in [
        (
            "each adds one",
            json!([a]),
            json!([a, task("t3", "C")]),
            json!([a, task("t4", "D")]),
            json!([a, task("t4", "D"), task("t3", "C")]),
        ),
        (
            "two items",
            json!([a, b]),
            json!([task("t1", "A2"), b]),
            json!([a, task("t2", "B2")]),
            json!([task("t1", "A2"), task("t2", "B2")]),
        ),
        (
            "two fields of one item",
            json!([a]),
            json!([task("t1", "A2")]),
            json!([with(a.clone(), "priority", json!("high"))]),
            json!([with(task("t1", "A2"), "priority", json!("high"))]),
        ),
        (
            "one removes",
            json!([a, b]),
            json!([b]),
            json!([a, task("t2", "B2")]),
            json!([task("t2", "B2")]),
        ),
        (
            "one takes a field away",
            json!([with(a.clone(), "release", json!("R1"))]),
            json!([with(task("t1", "A2"), "release", json!("R1"))]),
            json!([a]),
            json!([task("t1", "A2")]),
        ),
        (
            "the same change",
            json!([a]),
            json!([task("t1", "X")]),
            json!([task("t1", "X")]),
            json!([task("t1", "X")]),
        ),
        (
            "the order of the remote",
            json!([a, b]),
            json!([task("t1", "A2"), b]),
            json!([b, a]),
            json!([b, task("t1", "A2")]),
        ),
        (
            "the order of both",
            json!([a, b, task("t3", "C")]),
            json!([b, a, task("t3", "C")]),
            json!([task("t3", "C"), a, b]),
            json!([task("t3", "C"), a, b]),
        ),
        (
            "a list",
            json!([with(a.clone(), "footprint", list(&["x", "y"]))]),
            json!([with(a.clone(), "footprint", list(&["x", "y", "o"]))]),
            json!([with(a.clone(), "footprint", list(&["y", "t"]))]),
            json!([with(a.clone(), "footprint", list(&["y", "o", "t"]))]),
        ),
    ] {
        let none = json!([]);
        let text = clean(&plan(base, none.clone()), &plan(ours, none.clone()), &plan(theirs, none));
        assert_eq!(json!(items_of(&text)), merged, "{case}");
    }
    let edge = |id: &str| json!({ "id": id, "from": "t1", "to": "t2", "type": "blocks" });
    let of = |edges| plan(json!([a, b]), edges);
    let text = clean(&of(json!([])), &of(json!([])), &of(json!([edge("e1")])));
    assert!(text.contains(r#""e1""#));
    // Both sides draw one relation.
    let text = clean(&of(json!([])), &of(json!([edge("e1")])), &of(json!([edge("e2")])));
    assert_eq!(text.matches(r#""type": "blocks""#).count(), 1);
    clean("", &plan(json!([a]), json!([])), &plan(json!([b]), json!([])));
    // The fields of the document.
    let named = |name: &str, references: Value| {
        json!({ "version": 3, "name": name, "references": references,
                "items": [], "edges": [] })
        .to_string()
    };
    let (base, none) = (named("P", json!([])), json!([]));
    let text = clean(&base, &named("Mine", none.clone()), &named("P", json!(["a.md"])));
    let doc: Value = serde_json::from_str(&text).unwrap();
    assert_eq!((&doc["name"], &doc["references"]), (&json!("Mine"), &json!(["a.md"])));
}

fn keys(joined: &Joined) -> Vec<(String, PieceKind)> {
    joined.clashes.iter().map(|c| (c.piece.key.join("/"), c.piece.kind)).collect()
}

// CFR-FR-FLBQ, CFR-FR-HESI, SBY-FR-UVHN: the plan keeps the version of the remote, it
// stays valid, and the other version can take its place.
#[test]
fn a_piece_with_two_versions_is_a_conflict() {
    let a = task("t1", "A");
    let feature = |id: &str| json!({ "id": id, "kind": "feature", "name": id });
    let long = |text: &str| with(a.clone(), "description", json!(text));
    use PieceKind::{Place, Presence, Text, Value as OneValue};
    for (case, base, here, there, key, kind) in [
        (
            "one field",
            json!([a]),
            json!([task("t1", "X")]),
            json!([task("t1", "Y")]),
            "items/t1/name",
            OneValue,
        ),
        (
            "removed and changed",
            json!([a]),
            json!([]),
            json!([task("t1", "Y")]),
            "items/t1",
            Presence,
        ),
        (
            "changed and removed",
            json!([a]),
            json!([task("t1", "X")]),
            json!([]),
            "items/t1",
            Presence,
        ),
        (
            "one id for two items",
            json!([]),
            json!([a]),
            json!([task("t1", "Y")]),
            "items/t1",
            Presence,
        ),
        (
            "a text",
            json!([long("A\n\nB")]),
            json!([long("X\n\nB")]),
            json!([long("Y\n\nB")]),
            "items/t1/description",
            Text,
        ),
        (
            "the parent",
            json!([feature("f1"), feature("f2"), a]),
            json!([feature("f1"), feature("f2"), with(a.clone(), "parentId", json!("f1"))]),
            json!([feature("f1"), feature("f2"), with(a.clone(), "parentId", json!("f2"))]),
            "items/t1/parentId",
            Place,
        ),
        // The parent goes here, and gets a child there.
        (
            "removed here, used there",
            json!([feature("f1")]),
            json!([]),
            json!([feature("f1"), with(a.clone(), "parentId", json!("f1"))]),
            "items/f1",
            Presence,
        ),
    ] {
        let of = |items: Value| plan(items, json!([]));
        let (here, there) = (of(here), of(there));
        let joined = join(&of(base), &here, &there).unwrap();
        assert_eq!(keys(&joined), [(key.to_string(), kind)], "{case}");
        let clash = &joined.clashes[0];
        assert_eq!(
            (&clash.here, &clash.there),
            (&get(&here, &clash.piece.key), &get(&there, &clash.piece.key)),
            "{case}"
        );
        assert_eq!(get(&joined.text, &clash.piece.key), clash.there, "{case}");
        if case != "removed here, used there" {
            let put = put(&joined.text, &clash.piece.key, clash.here.clone()).unwrap();
            assert_eq!(get(&put, &clash.piece.key), clash.here, "{case}");
        } else {
            // CFR-FR-HESI: the item goes with the one below it, which the value names.
            assert!(clash.there.as_ref().unwrap()["below"].is_array());
            let put = put(&joined.text, &clash.piece.key, None).unwrap();
            assert_eq!(serde_json::from_str::<Value>(&put).unwrap()["items"], json!([]));
        }
    }
    assert_eq!(join("", "no plan", ""), None);
}

// CFR-FR-REXU: two links that are right alone and make a loop together. What does
// not take part in the loop stays.
#[test]
fn links_that_make_a_loop_are_one_conflict() {
    let edge = |id: &str, from: &str, to: &str| json!({ "id": id, "from": from, "to": to, "type": "blocks" });
    let items = json!([task("t1", "A"), task("t2", "B"), task("t3", "C")]);
    let of = |edges: Value| plan(items.clone(), edges);
    let here = of(json!([edge("e1", "t1", "t2"), edge("e2", "t1", "t3")]));
    let joined = join(&of(json!([])), &here, &of(json!([edge("e9", "t2", "t1")]))).unwrap();
    assert_eq!(keys(&joined), [("edges/e1".to_string(), PieceKind::Links)]);
    let edges = |text: &str| {
        let plan = read(text).unwrap();
        let mut ids: Vec<String> =
            entries(&plan, EDGES).iter().filter_map(id_of).map(str::to_string).collect();
        ids.sort();
        ids
    };
    assert_eq!(edges(&joined.text), ["e2", "e9"]);
    let clash = &joined.clashes[0];
    // The view shows the link that it does not fit.
    assert_eq!(clash.there, Some(edge("e9", "t2", "t1")));
    let put = put_link(&joined.text, &clash.piece.key, clash.here.as_ref().unwrap()).unwrap();
    assert_eq!(edges(&put), ["e1", "e2"]);
}
