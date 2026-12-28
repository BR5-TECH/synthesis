use std::collections::BTreeSet;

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

/// A plan of features and tasks after some random edits. The numbers come from a fixed
/// start, so each run has the same plans.
fn edited(plan: &str, next: &mut impl FnMut(usize) -> usize, edits: usize, tag: &str) -> String {
    let mut plan = plan.to_string();
    for step in 0..edits {
        let read: Value = serde_json::from_str(&plan).unwrap();
        let items = read["items"].as_array().unwrap().clone();
        let ids: Vec<&str> = items.iter().map(|item| item["id"].as_str().unwrap()).collect();
        let features: Vec<&str> = ids.iter().copied().filter(|id| id.starts_with('f')).collect();
        if ids.is_empty() {
            return plan;
        }
        let id = ids[next(ids.len())];
        let key = |parts: &[&str]| parts.iter().map(|part| part.to_string()).collect::<Vec<_>>();
        let new = format!("t{tag}{step}");
        let changed = match next(6) {
            0 => put(&plan, &key(&["items", id]), None),
            1 => put(&plan, &key(&["items", id, "name"]), Some(json!(format!("{tag}{step}")))),
            2 if !features.is_empty() && id.starts_with('t') => {
                let parent = features[next(features.len())];
                put(&plan, &key(&["items", id, "parentId"]), Some(json!(parent)))
            }
            3 if !features.is_empty() => {
                let parent = features[next(features.len())];
                let item = json!({ "id": new, "kind": "task", "name": new, "parentId": parent });
                put(&plan, &key(&["items", &new]), Some(item))
            }
            4 => {
                let to = ids[next(ids.len())];
                let link =
                    json!({ "id": format!("e{new}"), "from": id, "to": to, "type": "blocks" });
                put(&plan, &key(&["edges", &format!("e{new}")]), Some(link))
            }
            _ => None,
        };
        plan = changed.unwrap_or(plan);
    }
    plan
}

// CFR-FR-HESI, CFR-FR-REXU, CFR-FR-QECI, CFR-FR-YCUT, SBY-FR-UVHN: for random edits of both
// sides, the joined plan is valid, what the remote has below a disputed item stays, and each
// waiting version can be taken and taken back.
#[test]
fn random_edits_of_two_people_join_and_can_be_decided() {
    let mut state = 7u64;
    let mut next = |below: usize| {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (state >> 33) as usize % below
    };
    let feature = |id: &str| json!({ "id": id, "kind": "feature", "name": id });
    let child =
        |id: &str, of: &str| json!({ "id": id, "kind": "task", "name": id, "parentId": of });
    let link = |id: &str, from: &str, to: &str| json!({ "id": id, "from": from, "to": to, "type": "blocks" });
    let base = plan(
        json!([
            feature("f1"),
            feature("f2"),
            child("t1", "f1"),
            child("t2", "f1"),
            child("t3", "f2"),
            child("t4", "f2")
        ]),
        json!([link("e1", "t1", "t2"), link("e2", "t2", "t3"), link("e3", "f1", "f2")]),
    );
    let parts = |text: &str| -> BTreeSet<String> {
        let plan: Value = serde_json::from_str(text).unwrap();
        let of = |list: &str| plan[list].as_array().unwrap().clone();
        of("items").iter().chain(&of("edges")).map(Value::to_string).collect()
    };
    let (mut disputed, mut taken) = (0, 0);
    for case in 0..600 {
        let (a, b) = (1 + next(4), 1 + next(4));
        let here = edited(&base, &mut next, a, "h");
        let there = edited(&base, &mut next, b, "r");
        let told = || format!("case {case}\nhere {here}\nthere {there}");
        let joined = join(&base, &here, &there).unwrap_or_else(|| panic!("no plan: {}", told()));
        assert!(crate::flow_validation::validate(&joined.text).valid, "{}", told());
        for clash in &joined.clashes {
            disputed += 1;
            let key = &clash.piece.key;
            let is_presence = clash.piece.kind == PieceKind::Presence;
            assert_eq!(
                &clash.here,
                &if is_presence { clash.here.clone() } else { get(&here, key) }
            );
            if is_presence && clash.here.is_none() {
                let below = |text: &str| -> BTreeSet<String> {
                    let whole = get(text, key).unwrap();
                    let list = whole["below"].as_array().cloned().unwrap_or_default();
                    list.iter().map(|item| item["id"].to_string()).collect()
                };
                let (kept, all) = (parts(&joined.text), below(&there));
                let is_kept =
                    |id: &String| kept.iter().any(|part| part.contains(&format!("\"id\":{id}")));
                assert!(all.iter().all(is_kept), "{key:?} lost something: {}", told());
            }
            let put_it = |text: &str, value: Option<&Value>| match (clash.piece.kind, value) {
                (PieceKind::Links, Some(link)) => put_link(text, key, link),
                (PieceKind::Presence, None) => take_out(text, key, clash.here.as_ref()),
                _ => put(text, key, value.cloned()),
            };
            // A link that makes a loop with others, or a parent that is gone, is refused.
            let Some(with_mine) = put_it(&joined.text, clash.here.as_ref()) else {
                assert!(!is_presence, "{key:?} cannot be taken: {}", told());
                continue;
            };
            taken += 1;
            if clash.piece.kind != PieceKind::Links {
                let back = put_it(&with_mine, clash.there.as_ref()).unwrap();
                assert_eq!(parts(&back), parts(&joined.text), "{key:?} undo: {}", told());
            }
        }
    }
    assert!(disputed > 100 && taken * 10 > disputed * 8, "{taken} of {disputed}");
}
