//! The trace of an HLD feature and the gap analysis (`HLI-hld-index.md`
//! HLI-FR-RIGY, HLI-FR-YBBI, HLI-FR-KMWT, HLI-FR-XBRW, HLI-FR-VICT). Pure over
//! the index, the plan with its delivery states, and the Factory facts: it
//! reads nothing and writes nothing, so a gap changes nothing in the plan or
//! in the Factory state.

use std::collections::HashMap;

use serde::Serialize;

use crate::flow_delivery::{ItemDeliveryState, ItemState};
use crate::flow_validation::model::{FlowDocument, Item, Kind};

use super::specs::SpecLink;
use super::{ChangeRequestRef, FactoryFacts, HldIndex};
use crate::factory::FactoryError;
use crate::project_settings::factory_settings::{ShelfEntry, ShelfTarget};

/// The plan as the trace and the gap analysis read it: the document and the
/// delivery state of each item (FDL-FR-LKBF gives the citation).
pub struct PlanView<'a> {
    pub document: &'a FlowDocument,
    pub states: &'a [ItemDeliveryState],
}

impl PlanView<'_> {
    /// Each item with its state, in plan order.
    fn items(&self) -> Vec<(&Item, &ItemDeliveryState)> {
        let by_id: HashMap<&str, &ItemDeliveryState> =
            self.states.iter().map(|s| (s.item_id.as_str(), s)).collect();
        self.document
            .items
            .iter()
            .filter_map(|i| by_id.get(i.id.as_str()).map(|s| (i, *s)))
            .collect()
    }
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
pub struct TraceChangeRequest {
    pub item_id: String,
    pub change_request: ChangeRequestRef,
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
    pub change_requests: Vec<TraceChangeRequest>,
    pub runs: Vec<TraceRun>,
    pub commits: Vec<TraceCommit>,
}

/// A feature ID with the items that it concerns.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FeatureItems {
    pub feature_id: String,
    pub item_ids: Vec<String>,
}

/// HLI-FR-SQWE: a feature ID with the specifications that cite it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FeaturePaths {
    pub feature_id: String,
    pub paths: Vec<String>,
}

/// HLI contract surface `HldGaps`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HldGaps {
    /// HLI-FR-KMWT: no plan item and no specification.
    pub unplanned: Vec<String>,
    /// HLI-FR-KMWT: no plan item, and a specification cites it.
    pub specified: Vec<String>,
    pub changed_since_planned: Vec<FeatureItems>,
    pub off_hld: Vec<String>,
    pub unknown_citations: Vec<FeatureItems>,
    pub specifications: Vec<FeaturePaths>,
    pub off_hld_specifications: Vec<String>,
    pub unknown_specification_citations: Vec<FeaturePaths>,
}

impl HldGaps {
    /// HLI-FR-AZCB: the gaps less the HLD features that are on the shelf.
    pub fn without_shelf(mut self, shelf: &[ShelfEntry]) -> Self {
        let on = |id: &str| {
            shelf.iter().any(
                |e| matches!(&e.target, ShelfTarget::HldFeature { feature_id } if feature_id == id),
            )
        };
        self.unplanned.retain(|id| !on(id));
        self.changed_since_planned.retain(|f| !on(&f.feature_id));
        self
    }
}

/// HLI-FR-YBBI: the trace of `feature_id`. An ID that is in no HLD file is
/// `unknown_feature`.
pub fn trace(
    index: &HldIndex,
    plan: &PlanView<'_>,
    facts: &dyn FactoryFacts,
    feature_id: &str,
) -> Result<HldTrace, FactoryError> {
    let (file, feature) = index.feature(feature_id).ok_or_else(FactoryError::unknown_feature)?;
    let mut out = HldTrace {
        feature: TraceFeature {
            id: feature.id.clone(),
            title: feature.title.clone(),
            path: file.path.clone(),
            line: feature.line,
            text_hash: feature.text_hash.clone(),
        },
        items: Vec::new(),
        change_requests: Vec::new(),
        runs: Vec::new(),
        commits: Vec::new(),
    };
    // HLI-FR-RIGY: the citation of each item, with the one a task or a
    // defect takes from its feature (FDL-FR-LKBF).
    for (item, state) in plan.items() {
        if !state.hld.iter().any(|h| h == feature_id) {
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
        if let Some(change_request) = facts.change_request(state) {
            out.change_requests
                .push(TraceChangeRequest { item_id: item.id.clone(), change_request });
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

/// The specifications that cite the feature `id`.
fn paths_of(links: &[SpecLink], id: &str) -> Vec<String> {
    let cites = |l: &&SpecLink| l.hld.as_ref().is_some_and(|ids| ids.iter().any(|i| i == id));
    links.iter().filter(cites).map(|l| l.path.clone()).collect()
}

/// HLI-FR-KMWT, HLI-FR-XBRW, HLI-FR-SQWE: the gap analysis.
pub fn gaps(
    index: &HldIndex,
    plan: &PlanView<'_>,
    facts: &dyn FactoryFacts,
    links: &[SpecLink],
) -> HldGaps {
    let items = plan.items();
    let mut out = HldGaps::default();
    for feature in index.features() {
        let citing: Vec<&(&Item, &ItemDeliveryState)> =
            items.iter().filter(|(_, s)| s.hld.contains(&feature.id)).collect();
        let specs = paths_of(links, &feature.id);
        // HLI-FR-KMWT: no item cites it, or each item that cites it is dropped.
        if citing.iter().all(|(_, s)| s.state == ItemState::Dropped) {
            let list = if specs.is_empty() { &mut out.unplanned } else { &mut out.specified };
            list.push(feature.id.clone());
        }
        if !specs.is_empty() {
            out.specifications.push(FeaturePaths { feature_id: feature.id.clone(), paths: specs });
        }
        let changed: Vec<String> = citing
            .iter()
            .filter(|(i, _)| {
                facts.recorded_hash(&i.id, &feature.id).is_some_and(|h| h != feature.text_hash)
            })
            .map(|(i, _)| i.id.clone())
            .collect();
        if !changed.is_empty() {
            out.changed_since_planned
                .push(FeatureItems { feature_id: feature.id.clone(), item_ids: changed });
        }
    }
    for (item, state) in &items {
        // HLI-FR-XBRW: the features, tasks, and defects that cite nothing.
        let concerned = matches!(item.kind, Kind::Feature | Kind::Task | Kind::Defect);
        if concerned && state.hld.is_empty() {
            out.off_hld.push(item.id.clone());
        }
        for cited in state.hld.iter().filter(|h| index.feature(h).is_none()) {
            match out.unknown_citations.iter_mut().find(|u| u.feature_id == *cited) {
                Some(entry) if !entry.item_ids.contains(&item.id) => {
                    entry.item_ids.push(item.id.clone())
                }
                Some(_) => {}
                None => out.unknown_citations.push(FeatureItems {
                    feature_id: cited.clone(),
                    item_ids: vec![item.id.clone()],
                }),
            }
        }
    }
    for link in links {
        let Some(ids) = &link.hld else {
            out.off_hld_specifications.push(link.path.clone());
            continue;
        };
        for id in ids.iter().filter(|id| index.feature(id).is_none()) {
            let unknown = &mut out.unknown_specification_citations;
            if !unknown.iter().any(|u| u.feature_id == *id) {
                unknown.push(FeaturePaths { feature_id: id.clone(), paths: paths_of(links, id) });
            }
        }
    }
    // HLI-FR-OQWN: a project that does not use the HLD line has no such gap.
    if out.specifications.is_empty() {
        out.off_hld_specifications.clear();
    }
    out
}
