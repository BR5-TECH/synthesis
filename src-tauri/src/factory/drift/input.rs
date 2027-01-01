//! GRL-FR-NJRS: what a turn of a drift run is told. The names are snake_case, as
//! in the rest of the task input. Each path is a path from the root of the
//! checkout, where the agent stands.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Runtime};

use super::answers::AgentDifference;
use super::model::{DifferenceState, DriftFile, Level, Part, Side};
use super::plan_items::PlanItems;
use super::sources::Sources;
use crate::factory::hld::index::{index_of, read_index};
use crate::factory::hld::item_links::Linker;
use crate::factory::orchestrator::effects::LiveEffects;
use crate::factory::orchestrator::snapshot::Snapshot;
use crate::factory::settings::project_root;
use crate::logging::{log_warn, Domain, BUFFER};

/// How many plan items and how many earlier differences one task names, so a
/// large project stays below the input limit of EAC-FR-08.
const MAX_LISTED: usize = 1000;

/// One HLD part. `id` is its name (HLI-FR-QYDF).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeatureEntry {
    pub id: String,
    pub title: String,
    pub path: String,
    pub line: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpecificationEntry {
    pub path: String,
    pub title: String,
}

/// DRF-FR-WIDF: one open item of the plan.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanEntry {
    pub id: String,
    pub name: String,
    pub status: String,
    pub feature_ids: Vec<String>,
}

/// DRF-FR-WIDF: one earlier difference that is not settled.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EarlierEntry {
    pub id: String,
    pub question: String,
    pub state: DifferenceState,
    /// DRF-FR-OBXQ: the behaviors of a missing test, so that they are not named again.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub behaviors: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartEntry {
    /// The position of the part, counted from one.
    pub number: usize,
    pub of: usize,
    pub title: String,
    pub feature_ids: Vec<String>,
    pub specifications: Vec<String>,
    pub code_paths: Vec<String>,
}

/// GRL-FR-NJRS: the `drift` object of the task input.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DriftTaskContext {
    pub request: String,
    pub features: Vec<FeatureEntry>,
    pub specifications: Vec<SpecificationEntry>,
    pub open_plan_items: Vec<PlanEntry>,
    pub earlier_differences: Vec<EarlierEntry>,
    /// On each turn but the one of the scope.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<PartEntry>,
    /// DRF-FR-QDRM: how many differences the check can still take.
    pub differences_left: usize,
    /// DRF-FR-YGBV: the differences that a confirm turn tests.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub differences: Vec<AgentDifference>,
    /// GRL-FR-ZWOV: each problem of the refused answer, on the turn that
    /// answers again.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub problems: Vec<String>,
}

/// What stays the same for each turn of one dispatch of the run.
pub struct CheckInput {
    request: String,
    features: Vec<FeatureEntry>,
    specifications: Vec<SpecificationEntry>,
    open_plan_items: Vec<PlanEntry>,
    /// DRF-FR-WIDF: whether a plan proposal waits for the author.
    proposal_waits: bool,
    /// The names of the HLD parts, for the check of an answer.
    pub feature_ids: BTreeSet<String>,
    /// The project paths of the specifications, for the same.
    pub specification_paths: BTreeSet<String>,
}

/// The parts of the HLD files, as the index names them.
pub(super) fn features(sources: &Sources) -> Vec<FeatureEntry> {
    let files = sources.hld_files().map(|(path, text)| (path.clone(), Some(text.clone())));
    let index = index_of(files.collect(), &[]);
    index
        .parts()
        .map(|(file, part)| FeatureEntry {
            id: part.key.clone(),
            title: part.title.clone(),
            path: sources.agent_path(&file.path),
            line: part.line,
        })
        .collect()
}

/// What a check reads of the plan.
pub(super) struct PlanNow {
    pub open_items: Vec<PlanEntry>,
    /// Whether a proposal for the plan waits for the author.
    pub proposal_waits: bool,
    /// DRF-FR-JSID. `None` where the plan cannot be read.
    pub items: Option<PlanItems>,
}

/// DRF-FR-WIDF: the plan as a check reads it. A plan that cannot be read gives no item,
/// and the check goes on: it is advice. A proposal can then wait, so work that was
/// proposed is not found again.
pub(super) fn read_plan<R: Runtime>(app: &AppHandle<R>) -> PlanNow {
    let snapshot = match Snapshot::take(app, &LiveEffects) {
        Ok(snapshot) => snapshot,
        Err(e) => {
            log_warn(
                app,
                &BUFFER,
                &[Domain::Backend],
                "drift check runs without the plan",
                crate::log_fields! { "code" => &e.code },
            );
            return PlanNow { open_items: Vec::new(), proposal_waits: true, items: None };
        }
    };
    let proposal_waits = crate::factory::inbox::reads::plan_proposals(app, &snapshot)
        .map_or(true, |found| !found.is_empty());
    let index = read_index(&snapshot.root, &snapshot.settings).0;
    let linker = Linker::new(&index, &snapshot.plan.document, &snapshot.plan.states);
    let open = snapshot.view.items.iter().filter(|i| !i.status.is_finished());
    let open_items = open
        .take(MAX_LISTED)
        .map(|item| PlanEntry {
            id: item.item_id.clone(),
            name: snapshot
                .plan
                .item(&item.item_id)
                .map(|i| i.name.clone())
                .or_else(|| item.name.clone())
                .unwrap_or_default(),
            status: item.status.as_str().to_string(),
            feature_ids: linker.of(&item.item_id).linked,
        })
        .collect();
    PlanNow { open_items, proposal_waits, items: PlanItems::of(&snapshot) }
}

impl CheckInput {
    /// Read what the turns of one dispatch are told.
    pub fn read<R: Runtime>(app: &AppHandle<R>, request: &str, sources: &Sources) -> Self {
        let links = project_root(app)
            .map(|root| crate::factory::hld::specs::list_specification_links(app, &root))
            .unwrap_or_default();
        // The checkout stands at a commit, so a new file of the worktree is not in it.
        let links: Vec<_> = links.into_iter().filter(|link| sources.exists(&link.path)).collect();
        let specification_paths = links.iter().map(|link| link.path.clone()).collect();
        let specifications = links
            .into_iter()
            .map(|link| SpecificationEntry {
                path: sources.agent_path(&link.path),
                title: link.title,
            })
            .collect();
        let features = features(sources);
        let PlanNow { open_items: open_plan_items, proposal_waits, .. } = read_plan(app);
        Self {
            request: request.to_string(),
            feature_ids: features.iter().map(|f| f.id.clone()).collect(),
            specification_paths,
            features,
            specifications,
            open_plan_items,
            proposal_waits,
        }
    }

    /// The `drift` object of one turn. `part` is the part of a compare turn or a
    /// confirm turn, by its position.
    pub fn context(
        &self,
        file: &DriftFile,
        check_id: &str,
        part: Option<usize>,
        sources: &Sources,
    ) -> DriftTaskContext {
        let check = file.check(check_id);
        DriftTaskContext {
            request: self.request.clone(),
            features: self.features.clone(),
            specifications: self.specifications.clone(),
            open_plan_items: self.open_plan_items.clone(),
            earlier_differences: earlier(file, sources, None, self.proposal_waits),
            part: part.and_then(|at| {
                let parts = &check?.parts;
                Some(part_entry(parts.get(at)?, at, parts.len(), sources))
            }),
            differences_left: check.map(|c| c.room()).unwrap_or_default(),
            differences: Vec::new(),
            problems: Vec::new(),
        }
    }
}

fn part_entry(part: &Part, at: usize, of: usize, sources: &Sources) -> PartEntry {
    let agent = |paths: &[String]| paths.iter().map(|p| sources.agent_path(p)).collect();
    PartEntry {
        number: at + 1,
        of,
        title: part.title.clone(),
        feature_ids: part.feature_ids.clone(),
        specifications: agent(&part.specifications),
        code_paths: agent(&part.code_paths),
    }
}

/// DRF-FR-WIDF, DRF-FR-JFGW: the earlier differences of all checks that are not
/// settled, the newest first. A kept one whose quote no longer stands in its
/// file is left out, so the agent gives it again.
pub(super) fn earlier(
    file: &DriftFile,
    sources: &Sources,
    plan: Option<&PlanItems>,
    proposal_waits: bool,
) -> Vec<EarlierEntry> {
    use DifferenceState as S;
    let stands = |found: &super::model::Difference| {
        let behaviors = found.behaviors.iter();
        let quoted = behaviors.filter_map(|b| Some((b.path.as_deref()?, b.quote.as_deref()?)));
        let mut quoted = quoted.chain(found.sides.iter().filter_map(|side| side.quoted()));
        // A plan that cannot be read says nothing, so its quotes count as standing.
        let item_stands = |side: &Side| match (plan, &side.reference, &side.quote) {
            (Some(plan), Some(id), Some(quote)) if side.level == Level::Feature => {
                plan.find(id).is_some_and(|(_, item)| item.holds(quote))
            }
            _ => true,
        };
        quoted.all(|(path, quote)| sources.line_of(path, quote).is_some())
            && found.sides.iter().all(item_stands)
    };
    file.checks
        .iter()
        .rev()
        .flat_map(|check| &check.differences)
        .filter(|found| match found.state {
            S::Open | S::ToPlan => true,
            S::Kept => stands(found),
            // The plan does not hold proposed work until the author accepts it.
            S::Planned => proposal_waits,
            S::Decided => false,
        })
        .take(MAX_LISTED)
        .map(|found| EarlierEntry {
            id: found.id.clone(),
            question: found.question.clone(),
            state: found.state,
            behaviors: found.behaviors.iter().map(|b| b.text.clone()).collect(),
        })
        .collect()
}

/// DRF-FR-YGBV: the differences of a compare turn as its confirm turn gets
/// them, each one with an id.
pub fn to_test(found: &[AgentDifference], sources: &Sources) -> Vec<AgentDifference> {
    let mut out = found.to_vec();
    for (at, difference) in out.iter_mut().enumerate() {
        difference.id = Some(format!("{}", at + 1));
        for side in &mut difference.sides {
            side.path = side.path.take().map(|path| sources.agent_path(&path));
        }
        for behavior in &mut difference.behaviors {
            behavior.path = behavior.path.take().map(|path| sources.agent_path(&path));
        }
        for answer in [&mut difference.answers.design, &mut difference.answers.built] {
            for edit in &mut answer.edits {
                edit.path = sources.agent_path(&edit.path);
            }
        }
    }
    out
}
