//! CFR-FR-RHDC: the join of the HLD store (`HLI-hld-index.md` HLI-FR-UNKB) by
//! its records. Only a decision of the author can be a conflict. A key that no
//! build knows stays. Pure.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value};

use super::pieces::{outcome, Clash, Joined, Outcome, Piece, PieceKind};

/// The first part of the key of the piece of a decision.
const DECISIONS: &str = "decisions";

/// The store as an object. An empty text is an empty store.
fn read(text: &str) -> Option<Map<String, Value>> {
    if text.trim().is_empty() {
        return Some(Map::new());
    }
    match serde_json::from_str(text).ok()? {
        Value::Object(map) => Some(map),
        _ => None,
    }
}

fn written(store: Map<String, Value>) -> Option<String> {
    serde_json::to_string_pretty(&Value::Object(store)).ok().map(|text| format!("{text}\n"))
}

/// The decision of each part.
fn decisions(store: &Map<String, Value>) -> BTreeMap<String, Value> {
    let all = store.get(DECISIONS).and_then(Value::as_array);
    all.into_iter()
        .flatten()
        .filter_map(|d| Some((d.get("part")?.as_str()?.to_string(), d.get("decision")?.clone())))
        .collect()
}

/// Put `all` in the store, in part order.
fn put_decisions(store: &mut Map<String, Value>, all: BTreeMap<String, Value>) {
    let list = all
        .into_iter()
        .map(|(part, decision)| serde_json::json!({ "part": part, "decision": decision }))
        .collect();
    store.insert(DECISIONS.to_string(), Value::Array(list));
}

/// Join two maps by key. A key that both sides changed takes what `both` says.
fn by_key(
    before: &BTreeMap<String, Value>,
    here: &BTreeMap<String, Value>,
    there: &BTreeMap<String, Value>,
    fitted: &mut usize,
    mut both: impl FnMut(&str, Option<&Value>, Option<&Value>, Option<&Value>) -> Option<Value>,
) -> BTreeMap<String, Value> {
    let keys: BTreeSet<&String> = here.keys().chain(there.keys()).collect();
    let mut out = BTreeMap::new();
    for key in keys {
        let (b, h, t) = (before.get(key), here.get(key), there.get(key));
        let value = match outcome(&b, &h, &t) {
            Outcome::Same => h.cloned(),
            Outcome::Here => {
                *fitted += 1;
                h.cloned()
            }
            Outcome::There => {
                *fitted += 1;
                t.cloned()
            }
            Outcome::Clash => both(key, b, h, t),
        };
        if let Some(value) = value {
            out.insert(key.clone(), value);
        }
    }
    out
}

fn entries(store: &Map<String, Value>, key: &str) -> BTreeMap<String, Value> {
    let map = store.get(key).and_then(Value::as_object);
    map.into_iter().flatten().map(|(k, v)| (k.clone(), v.clone())).collect()
}

/// Join two versions of the store. `None` where one of them is no store.
pub fn join(before: &str, here: &str, there: &str) -> Option<Joined> {
    let (before, here, there) = (read(before)?, read(here)?, read(there)?);
    let mut fitted = 0;
    let mut clashes = Vec::new();

    // A value that the records below do not name joins as a whole.
    let top = |s: &Map<String, Value>| s.iter().map(|(k, v)| (k.clone(), v.clone())).collect::<_>();
    let mut out: Map<String, Value> =
        by_key(&top(&before), &top(&here), &top(&there), &mut fitted, |_, _, _, t| t.cloned())
            .into_iter()
            .collect();

    let (b, h, t) = (decisions(&before), decisions(&here), decisions(&there));
    let decided = by_key(&b, &h, &t, &mut fitted, |part, b, h, t| {
        clashes.push(Clash {
            piece: Piece::new(PieceKind::Value, &[DECISIONS, part]),
            before: b.cloned(),
            here: h.cloned(),
            there: t.cloned(),
        });
        t.cloned()
    });
    put_decisions(&mut out, decided);

    // A link hash is a baseline that the application writes, so no person is asked.
    let (b, h, t) = (entries(&before, "links"), entries(&here, "links"), entries(&there, "links"));
    let links = by_key(&b, &h, &t, &mut fitted, |_, _, _, t| t.cloned());
    out.insert("links".to_string(), Value::Object(links.into_iter().collect()));

    // The newest check stays.
    let at = |check: Option<&Value>| check?.get("at")?.as_str().map(str::to_string);
    let (b, h, t) = (before.get("check"), here.get("check"), there.get("check"));
    let check = match outcome(&b, &h, &t) {
        Outcome::Same | Outcome::Here => h,
        Outcome::There => t,
        Outcome::Clash => {
            if at(h) > at(t) {
                h
            } else {
                t
            }
        }
    };
    match check {
        Some(check) => out.insert("check".to_string(), check.clone()),
        None => out.remove("check"),
    };

    // A requirement number is never given again, so the higher one stays.
    let number = |s: &Map<String, Value>| s.get("lastRequirement").and_then(Value::as_u64);
    if let Some(last) = number(&here).max(number(&there)) {
        out.insert("lastRequirement".to_string(), Value::from(last));
    }

    Some(Joined { text: written(out)?, clashes, fitted })
}

/// The value of the piece `key` now.
pub fn get(text: &str, key: &[String]) -> Option<Value> {
    match key {
        [list, part] if list == DECISIONS => decisions(&read(text)?).remove(part),
        _ => None,
    }
}

/// The store with another value of the piece `key`. `None` removes it.
pub fn put(text: &str, key: &[String], to: Option<&Value>) -> Option<String> {
    let [list, part] = key else { return None };
    if list != DECISIONS {
        return None;
    }
    let mut store = read(text)?;
    let mut all = decisions(&store);
    match to {
        Some(value) => all.insert(part.clone(), value.clone()),
        None => all.remove(part),
    };
    put_decisions(&mut store, all);
    written(store)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn store(value: Value) -> String {
        value.to_string()
    }

    fn decided(pairs: &[(&str, &str)]) -> Value {
        pairs.iter().map(|(p, d)| json!({ "part": p, "decision": d })).collect()
    }

    // CFR-FR-RHDC: records that one side changed, and records that both sides
    // changed and that no person decides.
    #[test]
    fn the_records_of_the_hld_store_join() {
        let before = store(json!({ "decisions": decided(&[("A", "gap")]), "lastRequirement": 2,
            "links": { "i|A": "h0" }, "check": { "at": "1" } }));
        let cases = [
            (
                "decisions on two different parts",
                json!({ "decisions": decided(&[("A", "gap"), ("B", "no_ticket")]) }),
                json!({ "decisions": decided(&[("A", "gap"), ("C", "no_ticket")]) }),
                json!({ "decisions": decided(&[("A", "gap"), ("B", "no_ticket"), ("C", "no_ticket")]),
                    "links": {} }),
            ),
            (
                "a decision beside new link hashes",
                json!({ "decisions": decided(&[("A", "no_ticket")]), "lastRequirement": 4,
                    "links": { "i|A": "h0" }, "check": { "at": "3" } }),
                json!({ "decisions": decided(&[("A", "gap")]), "lastRequirement": 3,
                    "links": { "i|A": "h1", "i|B": "h2" }, "check": { "at": "2" }, "new": true }),
                json!({ "decisions": decided(&[("A", "no_ticket")]), "lastRequirement": 4,
                    "links": { "i|A": "h1", "i|B": "h2" }, "check": { "at": "3" }, "new": true }),
            ),
        ];
        for (case, here, there, joined) in cases {
            let out = join(&before, &store(here), &store(there)).unwrap();
            assert_eq!(out.clashes, [], "{case}");
            assert_eq!(serde_json::from_str::<Value>(&out.text).unwrap(), joined, "{case}");
        }
    }

    // CFR-FR-RHDC, CFR-FR-FLBQ: one part, two decisions.
    #[test]
    fn two_decisions_on_one_part_are_a_conflict() {
        let here = store(json!({ "decisions": decided(&[("Export", "gap")]) }));
        let there = store(json!({ "decisions": decided(&[("Export", "no_ticket")]) }));
        let out = join("", &here, &there).unwrap();
        let key = vec![DECISIONS.to_string(), "Export".to_string()];
        assert_eq!(out.clashes.len(), 1);
        assert_eq!(out.clashes[0].piece.key, key);
        assert_eq!(get(&out.text, &key), Some(json!("no_ticket")));
        let mine = put(&out.text, &key, out.clashes[0].here.as_ref()).unwrap();
        assert_eq!(get(&mine, &key), Some(json!("gap")));
        assert_eq!(get(&put(&mine, &key, None).unwrap(), &key), None);
        assert_eq!(join("", "<<<<<<<", &there), None);
    }
}
