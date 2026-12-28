//! CFR-FR-OHBU, CFR-FR-REXU: the join of a plan by its items, its edges, and
//! their fields. Two people who change different work so never get a question
//! from the text of one shared file. Pure.

use serde_json::{Map, Value};

use super::pieces::{long_text, outcome, set, Clash, Joined, Outcome, Piece, PieceKind};
use crate::flow_validation::model::FlowDocument;

const ITEMS: &str = "items";
const EDGES: &str = "edges";
/// The first part of the key of a field of the document.
const DOCUMENT: &str = "document";
const PARENT: &str = "parentId";

type Entry = Map<String, Value>;

/// Join two versions of a plan. `None` where one of them is no plan, or where no
/// result is valid: then the file is one piece (CFR-FR-LTQC).
pub fn join(before: &str, here: &str, there: &str) -> Option<Joined> {
    let (before, here, there) = (read(before)?, read(here)?, read(there)?);
    let mut found = Found::default();
    let mut plan = found.fields(&[DOCUMENT], &before, &here, &there);
    for list in [ITEMS, EDGES] {
        let joined = found.entries(
            list,
            &entries(&before, list),
            &entries(&here, list),
            &entries(&there, list),
        );
        plan.insert(list.into(), Value::Array(joined.into_iter().map(Value::Object).collect()));
    }
    drop_repeats(&mut plan);
    if !is_valid(&plan) {
        plan = take_back(plan, &before, &here, &there, &mut found)?;
    }
    Some(Joined { text: write(&plan)?, clashes: found.clashes, fitted: found.fitted })
}

#[derive(Default)]
struct Found {
    clashes: Vec<Clash>,
    fitted: usize,
}

impl Found {
    /// The fields of one object, but the lists of entries.
    fn fields(&mut self, at: &[&str], before: &Entry, here: &Entry, there: &Entry) -> Entry {
        let mut keys: Vec<&String> = here.keys().collect();
        keys.extend(there.keys().filter(|key| !here.contains_key(*key)));
        let mut joined = Map::new();
        for key in keys.into_iter().filter(|key| ![ITEMS, EDGES].contains(&key.as_str())) {
            let (b, h, t) = (before.get(key), here.get(key), there.get(key));
            let value = match outcome(&b, &h, &t) {
                Outcome::Same => h.cloned(),
                Outcome::Here => {
                    self.fitted += 1;
                    h.cloned()
                }
                Outcome::There => {
                    self.fitted += 1;
                    t.cloned()
                }
                Outcome::Clash => match self.fits(b, h, t) {
                    Some(value) => value,
                    None => {
                        let kind = match key.as_str() {
                            PARENT => PieceKind::Place,
                            "description" => PieceKind::Text,
                            _ => PieceKind::Value,
                        };
                        self.clash(
                            kind,
                            &[at, &[key.as_str()]].concat(),
                            b.cloned(),
                            h.cloned(),
                            t.cloned(),
                        );
                        t.cloned()
                    }
                },
            };
            if let Some(value) = value {
                joined.insert(key.clone(), value);
            }
        }
        joined
    }

    /// A value that has what both sides did: a list, or a long text.
    fn fits(
        &mut self,
        b: Option<&Value>,
        h: Option<&Value>,
        t: Option<&Value>,
    ) -> Option<Option<Value>> {
        let value = if [b, h, t].into_iter().flatten().all(Value::is_array) {
            let list = |v: Option<&Value>| v.and_then(Value::as_array).cloned().unwrap_or_default();
            let merged = set(&list(b), &list(h), &list(t));
            (!merged.is_empty()).then_some(Value::Array(merged))
        } else {
            let text = |v: Option<&Value>| v.and_then(Value::as_str).map(str::to_string);
            Some(Value::from(long_text(text(b).as_deref(), &text(h)?, &text(t)?)?))
        };
        self.fitted += 1;
        Some(value)
    }

    fn clash(
        &mut self,
        kind: PieceKind,
        key: &[&str],
        before: Option<Value>,
        here: Option<Value>,
        there: Option<Value>,
    ) {
        self.clashes.push(Clash { piece: Piece::new(kind, key), before, here, there });
    }

    /// The entries of one list, by their ids. The order is that of the side that
    /// changed it, and that of the remote where both did.
    fn entries(
        &mut self,
        list: &str,
        before: &[Entry],
        here: &[Entry],
        there: &[Entry],
    ) -> Vec<Entry> {
        let common = |of: &[Entry], other: &[Entry]| -> Vec<String> {
            let ids = of.iter().filter_map(id_of).filter(|id| find(other, id).is_some());
            ids.map(str::to_string).collect()
        };
        let moved_here = common(before, here) != common(here, before);
        let moved_there = common(before, there) != common(there, before);
        let (first, second) =
            if moved_here && !moved_there { (here, there) } else { (there, here) };
        let mut ids: Vec<&str> = first.iter().filter_map(id_of).collect();
        ids.extend(second.iter().filter_map(id_of).filter(|id| find(first, id).is_none()));
        let mut joined = Vec::new();
        for id in ids {
            let (b, h, t) = (find(before, id), find(here, id), find(there, id));
            let entry = match outcome(&b, &h, &t) {
                Outcome::Same => h.cloned(),
                Outcome::Here => {
                    self.fitted += 1;
                    h.cloned()
                }
                Outcome::There => {
                    self.fitted += 1;
                    t.cloned()
                }
                Outcome::Clash => match (b, h, t) {
                    (Some(b), Some(h), Some(t)) if list == ITEMS => {
                        Some(self.fields(&[ITEMS, id], b, h, t))
                    }
                    // Removed and changed, or one id for two entries.
                    _ => {
                        let value = |entry: Option<&Entry>| entry.cloned().map(Value::Object);
                        let kind =
                            if list == EDGES { PieceKind::Links } else { PieceKind::Presence };
                        self.clash(kind, &[list, id], value(b), value(h), value(t));
                        t.cloned()
                    }
                },
            };
            joined.extend(entry);
        }
        joined
    }
}

/// CFR-FR-REXU: take back changes of this computer until the plan is valid:
/// first edges, then parents, then items. Each one that stays back is a conflict.
fn take_back(
    plan: Entry,
    before: &Entry,
    here: &Entry,
    there: &Entry,
    found: &mut Found,
) -> Option<Entry> {
    let mut steps: Vec<Vec<String>> = Vec::new();
    let key = |parts: &[&str]| parts.iter().map(|part| part.to_string()).collect::<Vec<_>>();
    let of = |list: &str| (entries(before, list), entries(here, list));
    let (edges_before, edges_here) = of(EDGES);
    for edge in edges_here.iter().filter(|edge| !edges_before.contains(edge)) {
        steps.push(key(&[EDGES, id_of(edge)?]));
    }
    let (items_before, items_here) = of(ITEMS);
    for item in &items_here {
        let was = find(&items_before, id_of(item)?);
        if was.is_some_and(|was| was.get(PARENT) != item.get(PARENT)) {
            steps.push(key(&[ITEMS, id_of(item)?, PARENT]));
        }
    }
    let ids = items_here.iter().chain(&items_before).filter_map(id_of);
    for id in ids.filter(|id| find(&items_before, id).is_none() != find(&items_here, id).is_none())
    {
        steps.push(key(&[ITEMS, id]));
    }
    let undo = |plan: &Entry, step: &[String]| {
        let next = with(plan, step, value_at(there, step));
        if step.len() == 2 {
            in_order_of(next, there, step)
        } else {
            next
        }
    };
    let mut result = plan.clone();
    let mut taken = Vec::new();
    for step in &steps {
        if is_valid(&result) {
            break;
        }
        result = undo(&result, step);
        taken.push(step);
    }
    if !is_valid(&result) {
        return None;
    }
    for step in taken {
        // A change that is right without the others goes in again.
        let again = with(&result, step, value_at(&plan, step));
        if is_valid(&again) {
            result = again;
            continue;
        }
        let kind = match (step[0].as_str(), step.len()) {
            (EDGES, _) => PieceKind::Links,
            (_, 3) => PieceKind::Place,
            _ => PieceKind::Presence,
        };
        let parts: Vec<&str> = step.iter().map(String::as_str).collect();
        // For a link, the one in the other direction, when there is one.
        let now = match value_at(here, step) {
            Some(link) if kind == PieceKind::Links => entries(&result, EDGES)
                .into_iter()
                .find(|edge| {
                    edge.get("from") == link.get("to") && edge.get("to") == link.get("from")
                })
                .map(Value::Object),
            _ => value_at(&result, step),
        };
        found.clash(kind, &parts, value_at(before, step), value_at(here, step), now);
    }
    Some(result)
}

/// Put an entry behind the one that it follows in `like`.
fn in_order_of(mut plan: Entry, like: &Entry, key: &[String]) -> Entry {
    let (list, id) = (&key[0], &key[1]);
    let order = entries(like, list);
    let mut all = entries(&plan, list);
    let at = |all: &[Entry], id: &str| all.iter().position(|entry| id_of(entry) == Some(id));
    let (Some(from), Some(place)) = (at(&all, id), at(&order, id)) else { return plan };
    let entry = all.remove(from);
    let above = order[..place].iter().rev().filter_map(id_of).find_map(|id| at(&all, id));
    all.insert(above.map_or(0, |above| above + 1), entry);
    plan.insert(list.clone(), Value::Array(all.into_iter().map(Value::Object).collect()));
    plan
}

/// CFR-FR-GHSF: both sides can draw one relation, each with an id of its own. The
/// first one stays.
fn drop_repeats(plan: &mut Entry) {
    let Some(Value::Array(edges)) = plan.get_mut(EDGES) else { return };
    let mut seen: Vec<[Option<Value>; 3]> = Vec::new();
    edges.retain(|edge| {
        let relation = ["from", "to", "type"].map(|key| edge.get(key).cloned());
        let new = !seen.contains(&relation);
        seen.push(relation);
        new
    });
}

/// A plan as its fields. An empty text is the empty plan (FGV-FR-05).
fn read(text: &str) -> Option<Entry> {
    if text.trim().is_empty() {
        return serde_json::from_str(r#"{ "version": 3, "items": [], "edges": [] }"#).ok();
    }
    serde_json::from_str(text).ok()
}

/// The text of a plan. The document gives the fields their order.
fn write(plan: &Entry) -> Option<String> {
    let document: FlowDocument = serde_json::from_value(Value::Object(plan.clone())).ok()?;
    let text = serde_json::to_string_pretty(&document).ok()? + "\n";
    crate::flow_validation::validate(&text).valid.then_some(text)
}

fn is_valid(plan: &Entry) -> bool {
    write(plan).is_some()
}

fn entries(plan: &Entry, list: &str) -> Vec<Entry> {
    let all = plan.get(list).and_then(Value::as_array).cloned().unwrap_or_default();
    all.into_iter().filter_map(|entry| entry.as_object().cloned()).collect()
}

fn id_of(entry: &Entry) -> Option<&str> {
    entry.get("id").and_then(Value::as_str)
}

fn find<'a>(entries: &'a [Entry], id: &str) -> Option<&'a Entry> {
    entries.iter().find(|entry| id_of(entry) == Some(id))
}

/// The value of a key: a field of the document, an entry, or a field of an item.
fn value_at(plan: &Entry, key: &[String]) -> Option<Value> {
    match key {
        [first, field] if first == DOCUMENT => plan.get(field).cloned(),
        [list, id] => find(&entries(plan, list), id).cloned().map(Value::Object),
        [list, id, field] => find(&entries(plan, list), id)?.get(field).cloned(),
        _ => None,
    }
}

/// The plan with another value of a key. `None` removes it.
fn with(plan: &Entry, key: &[String], value: Option<Value>) -> Entry {
    let mut plan = plan.clone();
    let set = |entry: &mut Entry, field: &String, value: Option<Value>| match value {
        Some(value) => {
            entry.insert(field.clone(), value);
        }
        None => {
            entry.remove(field);
        }
    };
    match key {
        [first, field] if first == DOCUMENT => set(&mut plan, field, value),
        [list, id, rest @ ..] => {
            let mut all = entries(&plan, list);
            let at = all.iter().position(|entry| id_of(entry) == Some(id));
            match (rest, at, value) {
                ([field], Some(at), value) => set(&mut all[at], field, value),
                ([], Some(at), Some(Value::Object(entry))) => all[at] = entry,
                ([], None, Some(Value::Object(entry))) => all.push(entry),
                ([], Some(at), None) => {
                    all.remove(at);
                }
                _ => {}
            }
            plan.insert(list.clone(), Value::Array(all.into_iter().map(Value::Object).collect()));
        }
        _ => {}
    }
    plan
}

/// The value of a piece now.
pub fn get(text: &str, key: &[String]) -> Option<Value> {
    value_at(&read(text)?, key)
}

/// CFR-FR-QECI: the plan with another value of a piece. An item that goes takes
/// its edges with it. `None` where the result is no valid plan (CFR-FR-UMFR).
pub fn put(text: &str, key: &[String], value: Option<Value>) -> Option<String> {
    let removed = value.is_none() && key.len() == 2 && key[0] == ITEMS;
    let mut plan = with(&read(text)?, key, value);
    if removed {
        if let Some(Value::Array(edges)) = plan.get_mut(EDGES) {
            let is =
                |edge: &Value, end: &str| edge.get(end).and_then(Value::as_str) == Some(&key[1]);
            edges.retain(|edge| !is(edge, "from") && !is(edge, "to"));
        }
    }
    write(&plan)
}

/// CFR-FR-REXU, CFP-FR-UDKF: put a link of this computer in place of the links that
/// do not fit it: those between the same two items in the other direction.
pub fn put_link(text: &str, key: &[String], link: &Value) -> Option<String> {
    if let Some(text) = put(text, key, Some(link.clone())) {
        return Some(text);
    }
    let mut plan = read(text)?;
    if let Some(Value::Array(edges)) = plan.get_mut(EDGES) {
        edges.retain(|edge| {
            edge.get("from") != link.get("to") || edge.get("to") != link.get("from")
        });
    }
    write(&with(&plan, key, Some(link.clone())))
}

#[cfg(test)]
mod tests;
