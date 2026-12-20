//! FOR-FR-LNWX, FOR-FR-TXHL: what each item waits on, and the queue order.
//! Pure over the plan: it reads no file and contacts no network.

use std::collections::{HashMap, HashSet};

use crate::flow_validation::model::{EdgeType, FlowDocument, Hierarchy, Kind, Priority};

/// FOR-FR-LNWX: the items an item waits on, by the waiting rule of
/// `FGV-flow-graph-validation.md` FGV-FR-PMTY. A `blocks` edge `F → T` makes
/// `T` and every item under `T` wait for `F`. The list is in edge document
/// order, with no repeat. An item with no edge waits on nothing.
pub fn waits_on(doc: &FlowDocument, hierarchy: &Hierarchy<'_>, item_id: &str) -> Vec<String> {
    let mut targets = hierarchy.ancestors(item_id);
    targets.push(item_id);
    let mut out: Vec<String> = Vec::new();
    for edge in doc.edges.iter().filter(|e| e.edge_type == EdgeType::Blocks) {
        if edge.from == item_id || !targets.contains(&edge.to.as_str()) {
            continue;
        }
        if !out.contains(&edge.from) {
            out.push(edge.from.clone());
        }
    }
    out
}

/// The tasks and defects at or under `id`, in document order.
fn leaves_of(doc: &FlowDocument, hierarchy: &Hierarchy<'_>, id: &str) -> Vec<String> {
    match hierarchy.kind(id) {
        Some(Kind::Task | Kind::Defect) => vec![id.to_string()],
        Some(_) => hierarchy
            .leaves_under(id)
            .into_iter()
            .filter(|l| doc.items.iter().any(|i| i.id == *l))
            .map(str::to_string)
            .collect(),
        None => Vec::new(),
    }
}

fn priority_rank(priority: Priority) -> u8 {
    match priority {
        Priority::High => 0,
        Priority::Normal => 1,
        Priority::Low => 2,
    }
}

/// FOR-FR-TXHL: the queue order of all tasks and defects. An item comes after
/// each item it waits on, then a higher priority comes first (`high`,
/// `normal`, `low`), then the plan's document order. A plan that the
/// validator accepts has no cycle; where one stands all the same, the items
/// on it follow the others in priority and document order.
pub fn queue_order(doc: &FlowDocument) -> Vec<String> {
    let hierarchy = Hierarchy::new(&doc.items);
    let leaves: Vec<&crate::flow_validation::model::Item> =
        doc.items.iter().filter(|i| matches!(i.kind, Kind::Task | Kind::Defect)).collect();
    let rank: HashMap<&str, (u8, usize)> = leaves
        .iter()
        .enumerate()
        .map(|(at, i)| (i.id.as_str(), (priority_rank(i.priority.unwrap_or_default()), at)))
        .collect();
    // The leaves that each leaf must come after.
    let mut before: HashMap<&str, HashSet<String>> = HashMap::new();
    for leaf in &leaves {
        let mut set = HashSet::new();
        for waited in waits_on(doc, &hierarchy, &leaf.id) {
            for l in leaves_of(doc, &hierarchy, &waited) {
                if l != leaf.id {
                    set.insert(l);
                }
            }
        }
        before.insert(leaf.id.as_str(), set);
    }
    let mut placed: HashSet<String> = HashSet::new();
    let mut out: Vec<String> = Vec::with_capacity(leaves.len());
    while out.len() < leaves.len() {
        let next = leaves
            .iter()
            .filter(|l| !placed.contains(&l.id))
            .filter(|l| before[l.id.as_str()].iter().all(|b| placed.contains(b)))
            .min_by_key(|l| rank[l.id.as_str()])
            // A cycle: the rest come in priority and document order.
            .or_else(|| {
                leaves
                    .iter()
                    .filter(|l| !placed.contains(&l.id))
                    .min_by_key(|l| rank[l.id.as_str()])
            })
            .expect("an item is left to place");
        placed.insert(next.id.clone());
        out.push(next.id.clone());
    }
    out
}
