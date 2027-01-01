//! The trace of an HLD part and the gap analysis (`HLI-hld-index.md`
//! HLI-FR-RIGY, HLI-FR-YBBI, HLI-FR-KMWT, HLI-FR-MCKV, HLI-FR-XBRW,
//! HLI-FR-VICT). Pure over the index, the plan with its delivery states, the
//! Factory facts, and the HLD store: it reads nothing and writes nothing, so a
//! gap changes nothing in the plan or in the Factory state.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::Serialize;

use crate::flow_delivery::{ItemDeliveryState, ItemState};
use crate::flow_validation::model::{FlowDocument, Item, Kind};

use super::index::{HldFile, HldPart};
use super::item_links::{ItemLinks, Linker};
use super::parse::PartKind;
use super::store::{link_key, CheckFinding, Decision, FindingKind, HldStore, PartDecision};
use super::{FactoryFacts, HldIndex, TaskText};
use crate::factory::FactoryError;
use crate::project_settings::factory_settings::{ShelfEntry, ShelfTarget};

/// The plan as the trace and the gap analysis read it: the document and the
/// delivery state of each item (FDL-FR-LKBF gives the link).
pub struct PlanView<'a> {
    pub document: &'a FlowDocument,
    pub states: &'a [ItemDeliveryState],
}

impl<'a> PlanView<'a> {
    /// Each item with its state, in plan order.
    fn items(&self) -> Vec<(&'a Item, &'a ItemDeliveryState)> {
        let by_id: HashMap<&str, &ItemDeliveryState> =
            self.states.iter().map(|s| (s.item_id.as_str(), s)).collect();
        self.document
            .items
            .iter()
            .filter_map(|i| by_id.get(i.id.as_str()).map(|s| (i, *s)))
            .collect()
    }
}

/// HLI-FR-RIGY, HLI-FR-EKPW: each item with its link, in plan order.
fn links_of<'a>(
    index: &HldIndex,
    plan: &PlanView<'a>,
) -> Vec<(&'a Item, &'a ItemDeliveryState, ItemLinks)> {
    let linker = Linker::new(index, plan.document, plan.states);
    plan.items().into_iter().map(|(item, state)| (item, state, linker.of(&item.id))).collect()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TraceFeature {
    pub id: String,
    pub title: String,
    pub path: String,
    pub line: usize,
    pub text_hash: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TraceItem {
    pub item_id: String,
    pub kind: Kind,
    pub name: String,
    /// The status of `FOR-factory-orchestrator.md`, or `None` where the
    /// Factory has none for the item.
    pub status: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TraceTask {
    pub item_id: String,
    pub task_text: TaskText,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TraceRun {
    pub item_id: String,
    pub run_id: String,
    pub state: crate::graduation::GraduationRunState,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TraceCommit {
    pub item_id: String,
    pub commit: String,
}

/// HLI contract surface `HldTrace`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HldTrace {
    pub feature: TraceFeature,
    pub items: Vec<TraceItem>,
    pub tasks: Vec<TraceTask>,
    pub runs: Vec<TraceRun>,
    pub commits: Vec<TraceCommit>,
}

/// A part name with the items that it concerns.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FeatureItems {
    pub feature_id: String,
    pub item_ids: Vec<String>,
}

/// Add `item_id` to the entry of `name`.
fn add(list: &mut Vec<FeatureItems>, name: &str, item_id: &str) {
    match list.iter_mut().find(|e| e.feature_id == name) {
        Some(entry) => {
            if !entry.item_ids.iter().any(|i| i == item_id) {
                entry.item_ids.push(item_id.to_string());
            }
        }
        None => list.push(FeatureItems {
            feature_id: name.to_string(),
            item_ids: vec![item_id.to_string()],
        }),
    }
}

/// HLI contract surface `HldGaps`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HldGaps {
    /// HLI-FR-KMWT: the gaps, in the order of the parts. Each reader that
    /// counts gaps counts this list.
    pub unplanned: Vec<String>,
    pub changed_since_planned: Vec<FeatureItems>,
    pub off_hld: Vec<String>,
    pub unknown_citations: Vec<FeatureItems>,
    /// Each part with a link.
    pub linked: Vec<FeatureItems>,
    pub decisions: Vec<Decision>,
    pub missing_decisions: Vec<String>,
    pub findings: Vec<CheckFinding>,
    pub checked_at: Option<String>,
    pub changed_sections: Vec<String>,
}

/// HLI-FR-DNWK: the decision of the author for each part, by the name of the
/// part. A decision can be stored under an earlier name of its part.
pub fn decided<'a>(index: &'a HldIndex, store: &HldStore) -> HashMap<&'a str, PartDecision> {
    let found = store
        .decisions
        .iter()
        .filter_map(|d| index.resolve(&d.part).map(|(_, part)| (part.key.as_str(), d.decision)));
    found.collect()
}

/// The parts that a list of names matches, each with its file.
type Parts<'a> = Vec<(&'a HldFile, &'a HldPart)>;

fn holds(parts: &Parts<'_>, file: &HldFile, part: &HldPart) -> bool {
    parts.iter().any(|(f, p)| f.path == file.path && p.holds(part))
}

/// HLI-FR-QSNE: the parts that need no ticket or are on the shelf, each with
/// the parts inside it.
pub struct Silenced<'a> {
    no_ticket: Parts<'a>,
    shelved: Parts<'a>,
}

impl<'a> Silenced<'a> {
    pub fn of(index: &'a HldIndex, store: &HldStore, shelf: &[ShelfEntry]) -> Self {
        let no_ticket = store
            .decisions
            .iter()
            .filter(|d| d.decision == PartDecision::NoTicket)
            .map(|d| d.part.as_str());
        let shelved = shelf.iter().filter_map(|e| match &e.target {
            ShelfTarget::HldFeature { feature_id } => Some(feature_id.as_str()),
            ShelfTarget::Item { .. } => None,
        });
        Silenced {
            no_ticket: no_ticket.filter_map(|n| index.resolve(n)).collect(),
            shelved: shelved.filter_map(|n| index.resolve(n)).collect(),
        }
    }

    pub fn covers(&self, file: &HldFile, part: &HldPart) -> bool {
        self.on_shelf(file, part) || holds(&self.no_ticket, file, part)
    }

    /// Whether the part, or a part that holds it, is on the shelf.
    pub fn on_shelf(&self, file: &HldFile, part: &HldPart) -> bool {
        holds(&self.shelved, file, part)
    }
}

/// HLI-FR-YBBI: the trace of the part `name`. A name that matches no part is
/// `unknown_feature`.
pub fn trace(
    index: &HldIndex,
    plan: &PlanView<'_>,
    facts: &dyn FactoryFacts,
    name: &str,
) -> Result<HldTrace, FactoryError> {
    let (file, part) = index.resolve(name).ok_or_else(FactoryError::unknown_feature)?;
    let mut out = HldTrace {
        feature: TraceFeature {
            id: part.key.clone(),
            title: part.title.clone(),
            path: file.path.clone(),
            line: part.line,
            text_hash: part.text_hash.clone(),
        },
        items: Vec::new(),
        tasks: Vec::new(),
        runs: Vec::new(),
        commits: Vec::new(),
    };
    // HLI-FR-RIGY: the link of each item, with the one a task or a defect takes
    // from its feature.
    for (item, state, links) in links_of(index, plan) {
        if !links.linked.contains(&part.key) {
            continue;
        }
        out.items.push(TraceItem {
            item_id: item.id.clone(),
            kind: item.kind,
            name: item.name.clone(),
            status: facts.status(&item.id),
        });
        if item.kind.is_container() {
            continue;
        }
        if let Some(task_text) = facts.task_text(state) {
            out.tasks.push(TraceTask { item_id: item.id.clone(), task_text });
        }
        out.runs.extend(facts.runs(state).into_iter().map(|r| TraceRun {
            item_id: item.id.clone(),
            run_id: r.run_id,
            state: r.state,
        }));
        if let Some(commit) = facts.merge_commit(&item.id) {
            out.commits.push(TraceCommit { item_id: item.id.clone(), commit });
        }
    }
    Ok(out)
}

/// HLI-FR-KMWT: intent with no ticket that the last check reported is a gap
/// too. In an HLD with no requirement IDs, the gaps come from it.
fn add_reported(index: &HldIndex, out: &mut HldGaps) {
    let reported = out.findings.iter().filter(|f| f.kind == FindingKind::NoTicket);
    let gaps: HashSet<&str> =
        out.unplanned.iter().chain(reported.map(|f| &f.part)).map(String::as_str).collect();
    let ordered: Vec<String> = index
        .parts()
        .filter(|(_, p)| gaps.contains(p.key.as_str()))
        .map(|(_, p)| p.key.clone())
        .collect();
    out.unplanned = ordered;
}

/// HLI-FR-AOLT: the baselines that the gap analysis saw for the first time.
pub type NewLinks = BTreeMap<String, String>;

/// HLI-FR-KMWT, HLI-FR-MCKV, HLI-FR-XBRW, HLI-FR-RGZJ: the gap analysis.
pub fn gaps(
    index: &HldIndex,
    plan: &PlanView<'_>,
    facts: &dyn FactoryFacts,
    store: &HldStore,
    shelf: &[ShelfEntry],
) -> (HldGaps, NewLinks) {
    let links = links_of(index, plan);
    let silenced = Silenced::of(index, store, shelf);
    let decisions = decided(index, store);
    let mut out = HldGaps { decisions: store.decisions.clone(), ..HldGaps::default() };
    let mut fresh = NewLinks::new();
    let mut active: HashSet<&str> = HashSet::new();
    for (file, part) in index.parts() {
        // HLI-FR-QSNE: the shelf wins over the mark of the author, and the mark
        // wins over `no_ticket` of a part that holds this one.
        let marked = decisions.get(part.key.as_str()) == Some(&PartDecision::Gap)
            && !silenced.on_shelf(file, part);
        let quiet = !marked && silenced.covers(file, part);
        for (item, state, link) in &links {
            if !link.linked.contains(&part.key) {
                continue;
            }
            add(&mut out.linked, &part.key, &item.id);
            if state.state != ItemState::Dropped {
                active.insert(&part.key);
            }
            if quiet {
                continue;
            }
            // HLI-FR-MCKV: the baseline of the link against the text now.
            let key = link_key(&item.id, &part.key);
            let recorded = facts.recorded_hash(&item.id, &part.key);
            match recorded.as_ref().or_else(|| store.links.get(&key)) {
                Some(hash) if !part.same_text(hash) => {
                    add(&mut out.changed_since_planned, &part.key, &item.id)
                }
                Some(_) => {}
                None => {
                    fresh.insert(key, part.text_hash.clone());
                }
            }
        }
        // HLI-FR-KMWT, HLI-FR-QSNE: a requirement, or a part that the author
        // marked, with no link.
        let requirement = part.kind == PartKind::Requirement && part.requirement_id.is_some();
        if !active.contains(part.key.as_str()) && (marked || (requirement && !quiet)) {
            out.unplanned.push(part.key.clone());
        }
    }
    for (item, _, link) in &links {
        // HLI-FR-XBRW: the features, tasks, and defects that link nothing.
        let concerned = matches!(item.kind, Kind::Feature | Kind::Task | Kind::Defect);
        if concerned && !link.has_link {
            out.off_hld.push(item.id.clone());
        }
        for name in &link.unknown {
            add(&mut out.unknown_citations, name, &item.id);
        }
    }
    let shelved = shelf.iter().filter_map(|e| match &e.target {
        ShelfTarget::HldFeature { feature_id } => Some(feature_id),
        ShelfTarget::Item { .. } => None,
    });
    for name in store.decisions.iter().map(|d| &d.part).chain(shelved) {
        if index.resolve(name).is_none() && !out.missing_decisions.contains(name) {
            out.missing_decisions.push(name.clone());
        }
    }
    if let Some(check) = &store.check {
        out.checked_at = Some(check.at.clone());
        // HLI-FR-RGZJ: intent that has a ticket or a decision now is no finding.
        let settled = |finding: &&CheckFinding| {
            finding.kind == FindingKind::NoTicket
                && index.resolve(&finding.part).is_some_and(|(file, part)| {
                    active.contains(part.key.as_str()) || silenced.covers(file, part)
                })
        };
        out.findings = check.findings.iter().filter(|f| !settled(f)).cloned().collect();
        for finding in &mut out.findings {
            if let Some((_, part)) = index.resolve(&finding.part) {
                finding.part = part.key.clone();
            }
        }
        add_reported(index, &mut out);
        let mut current = HashSet::new();
        for (_, part) in index.parts().filter(|(_, p)| p.level.is_some()) {
            current.insert(part.key.as_str());
            match check.sections.get(&part.key) {
                Some(hash) if *hash != part.own_hash => out.changed_sections.push(part.key.clone()),
                None if check.whole => out.changed_sections.push(part.key.clone()),
                _ => {}
            }
        }
        out.changed_sections
            .extend(check.sections.keys().filter(|k| !current.contains(k.as_str())).cloned());
    }
    (out, fresh)
}
