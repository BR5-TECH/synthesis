//! SBY-FR-HVQI, SBY-FR-VDEJ, SBY-FR-UVHN: the merge of two versions of a plan by
//! its items and their fields. Two people who change different work so never get
//! a conflict from the text of one shared file. Pure.

use serde_json::{Map, Value};

use crate::flow_validation::model::FlowDocument;

/// The lists of a plan whose entries have an id.
const LISTS: [&str; 2] = ["items", "edges"];

/// Merge `ours` and `theirs`, which both come from `base`. `Err` holds the number
/// of the conflicts, which a person decides.
pub fn merge(base: &str, ours: &str, theirs: &str) -> Result<String, usize> {
    match join(base, ours, theirs) {
        Some((text, 0)) => Ok(text),
        Some((_, conflicts)) => Err(conflicts),
        None => Err(1),
    }
}

/// PST-FR-HQXB: the same merge, where each conflict takes the value of `ours`, with
/// the number of the conflicts. `None` where the result is no valid plan.
pub fn join(base: &str, ours: &str, theirs: &str) -> Option<(String, usize)> {
    let (base, ours, theirs) = (read(base)?, read(ours)?, read(theirs)?);
    let mut conflicts = 0;
    let mut merged = fields(&base, &ours, &theirs, &LISTS, &mut conflicts);
    for list in LISTS {
        let entries = |doc: &Map<String, Value>| {
            doc.get(list).and_then(Value::as_array).cloned().unwrap_or_default()
        };
        let list_of =
            entries_of(&entries(&base), &entries(&ours), &entries(&theirs), &mut conflicts);
        merged.insert(list.into(), Value::Array(list_of));
    }
    if let Some(Value::Array(edges)) = merged.get_mut("edges") {
        drop_repeats(edges);
    }
    // The document gives the fields their order.
    let document: FlowDocument = serde_json::from_value(Value::Object(merged)).ok()?;
    let text = serde_json::to_string_pretty(&document).ok()? + "\n";
    crate::flow_validation::validate(&text).valid.then_some((text, conflicts))
}

/// SBY-FR-HVQI: both sides can draw one relation, each with an id of its own. The
/// first one stays.
fn drop_repeats(edges: &mut Vec<Value>) {
    let mut seen: Vec<[Option<Value>; 3]> = Vec::new();
    edges.retain(|edge| {
        let relation = ["from", "to", "type"].map(|key| edge.get(key).cloned());
        let new = !seen.contains(&relation);
        seen.push(relation);
        new
    });
}

/// A plan as its fields. An empty text is the empty plan (FGV-FR-05).
fn read(text: &str) -> Option<Map<String, Value>> {
    if text.trim().is_empty() {
        return serde_json::from_str(r#"{ "version": 3, "items": [], "edges": [] }"#).ok();
    }
    serde_json::from_str(text).ok()
}

/// The fields of one object, but those of `skipped`. A field that both sides set
/// to different values counts as a conflict and keeps the value of `ours`.
fn fields(
    base: &Map<String, Value>,
    ours: &Map<String, Value>,
    theirs: &Map<String, Value>,
    skipped: &[&str],
    conflicts: &mut usize,
) -> Map<String, Value> {
    let mut keys: Vec<&String> = ours.keys().collect();
    keys.extend(theirs.keys().filter(|k| !ours.contains_key(*k)));
    let mut merged = Map::new();
    for key in keys.into_iter().filter(|k| !skipped.contains(&k.as_str())) {
        let (b, o, t) = (base.get(key), ours.get(key), theirs.get(key));
        let value = if o == t || t == b {
            o.cloned()
        } else if o == b {
            t.cloned()
        } else if [b, o, t].into_iter().flatten().all(Value::is_array) {
            Some(Value::Array(set(b, o, t))).filter(|v| v != &Value::Array(Vec::new()))
        } else {
            *conflicts += 1;
            o.cloned()
        };
        if let Some(value) = value {
            merged.insert(key.clone(), value);
        }
    }
    merged
}

/// A list of ids or paths: what is in both, and what each side added.
fn set(base: Option<&Value>, ours: Option<&Value>, theirs: Option<&Value>) -> Vec<Value> {
    let list = |v: Option<&Value>| v.and_then(Value::as_array).cloned().unwrap_or_default();
    let (base, ours, theirs) = (list(base), list(ours), list(theirs));
    let kept = ours.iter().filter(|v| theirs.contains(v) || !base.contains(v));
    let added = theirs.iter().filter(|v| !ours.contains(v) && !base.contains(v));
    kept.chain(added).cloned().collect()
}

fn id_of(entry: &Value) -> Option<&str> {
    entry.get("id").and_then(Value::as_str)
}

fn find<'a>(entries: &'a [Value], id: &str) -> Option<&'a Value> {
    entries.iter().find(|e| id_of(e) == Some(id))
}

/// The entries of one list, by their ids.
fn entries_of(
    base: &[Value],
    ours: &[Value],
    theirs: &[Value],
    conflicts: &mut usize,
) -> Vec<Value> {
    // The ids of the entries of `list` that `other` has too, in the order of `list`.
    let common = |list: &[Value], other: &[Value]| -> Vec<String> {
        let ids = list.iter().filter_map(id_of).filter(|id| find(other, id).is_some());
        ids.map(str::to_string).collect()
    };
    let moved_here = common(base, ours) != common(ours, base);
    let (first, second) = if moved_here { (ours, theirs) } else { (theirs, ours) };
    let mut ids: Vec<&str> = first.iter().filter_map(id_of).collect();
    ids.extend(second.iter().filter_map(id_of).filter(|id| find(first, id).is_none()));
    let mut merged = Vec::new();
    for id in ids {
        let was = find(base, id);
        let entry = match (find(ours, id), find(theirs, id)) {
            (Some(o), Some(t)) => Some(both(was, o, t, conflicts)),
            // One side has it alone: that side added it, or the other removed it.
            (Some(one), None) | (None, Some(one)) => match was {
                None => Some(one.clone()),
                Some(was) if was == one => None,
                Some(_) => {
                    *conflicts += 1;
                    find(ours, id).cloned()
                }
            },
            (None, None) => None,
        };
        merged.extend(entry);
    }
    merged
}

fn both(was: Option<&Value>, ours: &Value, theirs: &Value, conflicts: &mut usize) -> Value {
    if ours == theirs {
        return ours.clone();
    }
    match (was.and_then(Value::as_object), ours.as_object(), theirs.as_object()) {
        (Some(was), Some(o), Some(t)) => Value::Object(fields(was, o, t, &[], conflicts)),
        // Two different entries got one id.
        _ => {
            *conflicts += 1;
            ours.clone()
        }
    }
}

#[cfg(test)]
mod tests {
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

    fn items_of(text: &str) -> Vec<Value> {
        let doc: Value = serde_json::from_str(text).unwrap();
        doc["items"].as_array().unwrap().clone()
    }

    // SBY-FR-HVQI, SBY-FR-VDEJ: what each side did is in the result.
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
                json!([b, a, task("t3", "C")]),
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
            let text =
                merge(&plan(base, none.clone()), &plan(ours, none.clone()), &plan(theirs, none))
                    .unwrap_or_else(|n| panic!("{case}: {n} conflicts"));
            assert_eq!(json!(items_of(&text)), merged, "{case}");
        }
        let edge = |id: &str| json!({ "id": id, "from": "t1", "to": "t2", "type": "blocks" });
        let of = |edges| plan(json!([a, b]), edges);
        let text = merge(&of(json!([])), &of(json!([])), &of(json!([edge("e1")]))).unwrap();
        assert!(text.contains(r#""e1""#));
        // Both sides draw one relation.
        let text =
            merge(&of(json!([])), &of(json!([edge("e1")])), &of(json!([edge("e2")]))).unwrap();
        assert_eq!(text.matches(r#""type": "blocks""#).count(), 1);
        assert!(merge("", &plan(json!([a]), json!([])), &plan(json!([b]), json!([]))).is_ok());
        // The fields of the document.
        let named = |name: &str, references: Value| {
            json!({ "version": 3, "name": name, "references": references,
                    "items": [], "edges": [] })
            .to_string()
        };
        let (base, none) = (named("P", json!([])), json!([]));
        let text = merge(&base, &named("Mine", none.clone()), &named("P", json!(["a.md"])));
        let doc: Value = serde_json::from_str(&text.unwrap()).unwrap();
        assert_eq!((&doc["name"], &doc["references"]), (&json!("Mine"), &json!(["a.md"])));
        assert_eq!(merge(&base, &named("Mine", none.clone()), &named("Yours", none)), Err(1));
    }

    // SBY-FR-UVHN: a person decides these.
    #[test]
    fn two_answers_to_one_question_are_a_conflict() {
        let a = task("t1", "A");
        let feature = json!({ "id": "f1", "kind": "feature", "name": "F" });
        for (case, base, ours, theirs, conflicts) in [
            ("one field", json!([a]), json!([task("t1", "X")]), json!([task("t1", "Y")]), 1),
            (
                "two questions",
                json!([a, task("t2", "B")]),
                json!([task("t1", "X"), task("t2", "X")]),
                json!([task("t1", "Y"), task("t2", "Y")]),
                2,
            ),
            ("removed and changed", json!([a]), json!([]), json!([task("t1", "Y")]), 1),
            ("changed and removed", json!([a]), json!([task("t1", "X")]), json!([]), 1),
            ("one id for two items", json!([]), json!([a]), json!([task("t1", "Y")]), 1),
            // The parent goes on one side, and gets a child on the other.
            (
                "a plan that is not valid",
                json!([feature]),
                json!([]),
                json!([feature, with(a.clone(), "parentId", json!("f1"))]),
                1,
            ),
        ] {
            let none = json!([]);
            let found =
                merge(&plan(base, none.clone()), &plan(ours, none.clone()), &plan(theirs, none));
            assert_eq!(found, Err(conflicts), "{case}");
        }
        assert_eq!(merge("", "no plan", ""), Err(1));
    }
}
