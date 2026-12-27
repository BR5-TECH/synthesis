//! What the rows of one call are checked against: the facts of a GitHub plan
//! (PPT-FR-XMZF, PPT-FR-IPBW) or the Flow file of a `file` source, read once
//! from disk (PPT-FR-UYZS), with the Type mapping and the ids of the HLD
//! (PPT-FR-CKTB).

use std::collections::{HashMap, HashSet};

use super::changes::OpenChange;
use crate::delivery::github::plan_reads::PlanFacts;
use crate::delivery::settings::DeliverySettings;
use crate::delivery::source::{load_settings, resolve_local, Resolved};
use crate::delivery::DeliveryError;
use crate::flow_validation::model::FlowDocument;
use crate::fs::RootFs;
use crate::map_plan::{ChangeItem, OrderRef, PlanSource};

/// The plan of the delivery source.
#[derive(Debug)]
pub enum Plan {
    Github(PlanFacts),
    /// PPT-FR-UYZS: the Flow as one read of the file found it.
    Flow(FlowDocument),
}

/// The plan, the Type mapping, and the ids of the HLD features.
#[derive(Debug)]
pub struct Basis {
    pub plan: Plan,
    pub settings: DeliverySettings,
    /// PPT-FR-CKTB: the feature ids of `HLI-hld-index.md`. Read only where a row
    /// names `hld`.
    pub hld_ids: HashSet<String>,
    /// PIR-FR-ERTZ: the Flow items whose delivery state is `done` or
    /// `dropped`. Empty for GitHub.
    pub closed_items: HashSet<String>,
    /// PPT-FR-JCPZ: the features, tasks, and defects of the plan. Read only
    /// where a `new_change` row names one.
    pub change_items: HashMap<String, ChangeTarget>,
    /// PPT-FR-PGIA: the unpublished change requests with no task, by draft id.
    pub open_changes: HashMap<String, OpenChange>,
    /// PPT-FR-WSPA: the keys of the rows of the proposal that `after` can name.
    pub change_keys: HashSet<String>,
    /// PPT-FR-IOEE: the Type of each `create_issue` row of the proposal.
    pub create_types: HashMap<String, Option<String>>,
    /// PPT-FR-XVUJ: the key of the first new change of each parent row.
    pub first_changes: HashMap<String, String>,
    /// MPR-FR-HNNV: the feature of the discussion, where it is about one.
    pub subject: Option<String>,
}

/// PPT-FR-JCPZ: a feature, a task, or a defect, and whether it can take a new
/// change request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangeTarget {
    pub item: ChangeItem,
    pub open: bool,
}

/// The items of the plan and the change requests with no task.
pub type FactoryFacts = (HashMap<String, ChangeTarget>, HashMap<String, OpenChange>);

/// PPT-FR-JCPZ, PPT-FR-PGIA: the items of the plan as the Factory reads them,
/// and the change requests that wait for their task. A feature takes each new
/// change, and a task or a defect only while it has none.
pub fn factory_facts<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> FactoryFacts {
    use crate::factory::orchestrator::store::UnpublishedChangeRequest;
    use crate::factory::orchestrator::{effects::LiveEffects, model::FactoryItemKind, snapshot};
    let Ok(snapshot) = snapshot::Snapshot::take(app, &LiveEffects) else {
        return FactoryFacts::default();
    };
    let items = snapshot.view.items.iter().filter(|i| i.kind != FactoryItemKind::Adhoc);
    let targets: HashMap<String, ChangeTarget> = items
        .filter_map(|i| {
            let name = snapshot.plan.item(&i.item_id)?.name.clone();
            let open = i.kind == FactoryItemKind::Feature || i.change_request.is_none();
            let kind = match i.kind {
                FactoryItemKind::Feature => "feature",
                FactoryItemKind::Defect => "defect",
                _ => "task",
            };
            let item = ChangeItem { id: i.item_id.clone(), name, kind: Some(kind.to_string()) };
            Some((i.item_id.clone(), ChangeTarget { item, open }))
        })
        .collect();
    // MPR-FR-INZT: an accept refuses a rework once the task or its issue exists.
    let open = |u: &UnpublishedChangeRequest| u.item_id.is_none() && u.issue.is_none();
    let waiting: Vec<_> = snapshot.unpublished().into_iter().filter(open).collect();
    let prompts: HashMap<String, crate::drafts::DraftPrompt> = waiting
        .iter()
        .filter_map(|u| {
            let prompt = crate::drafts::read_draft_prompt(&snapshot.root, &u.draft_id).ok()?;
            Some((u.draft_id.clone(), prompt))
        })
        .collect();
    let named = |id: &String| {
        if let Some(prompt) = prompts.get(id) {
            let name = prompt.draft.name.clone();
            return Some(OrderRef::Draft { draft: id.clone(), name });
        }
        let name = targets.get(id)?.item.name.clone();
        Some(OrderRef::Item { item: id.clone(), name })
    };
    let changes = waiting
        .iter()
        .filter_map(|u| {
            let prompt = prompts.get(&u.draft_id)?;
            let open = OpenChange {
                item: targets.get(&u.feature_id)?.item.clone(),
                name: prompt.draft.name.clone(),
                body: prompt.content.clone(),
                after: u.after.iter().filter_map(named).collect(),
            };
            Some((u.draft_id.clone(), open))
        })
        .collect();
    (targets, changes)
}

impl Basis {
    /// A GitHub basis with the default Type mapping and no HLD.
    pub fn github(facts: PlanFacts) -> Self {
        Basis {
            plan: Plan::Github(facts),
            settings: DeliverySettings::default(),
            hld_ids: HashSet::new(),
            closed_items: HashSet::new(),
            change_items: HashMap::new(),
            open_changes: HashMap::new(),
            change_keys: HashSet::new(),
            create_types: HashMap::new(),
            first_changes: HashMap::new(),
            subject: None,
        }
    }

    pub fn source(&self) -> PlanSource {
        match self.plan {
            Plan::Github(_) => PlanSource::Github,
            Plan::Flow(_) => PlanSource::File,
        }
    }
}

/// The delivery source of the turn, as the settings resolve it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SourceAt {
    Github,
    File(String),
}

impl SourceAt {
    pub fn kind(&self) -> PlanSource {
        match self {
            Self::Github => PlanSource::Github,
            Self::File(_) => PlanSource::File,
        }
    }
}

/// The source of the open project, with its Type mapping. A source that
/// resolves to `none` is `not_github_source`, which the tools read as the plan
/// unavailable.
pub fn source_at(root: &RootFs) -> Result<(SourceAt, DeliverySettings), DeliveryError> {
    let (settings, resolved) = resolve_local(root)?;
    let source = match resolved {
        Resolved::Github { .. } => SourceAt::Github,
        Resolved::File { flow_id } => SourceAt::File(flow_id),
        Resolved::None { .. } => {
            return Err(DeliveryError::new(
                crate::delivery::source::ERR_NOT_GITHUB_SOURCE,
                "The project has no delivery source.",
            ));
        }
    };
    Ok((source, settings))
}

/// PPT-FR-UYZS: one read of the Flow file of the source, validated.
pub fn read_flow(root: &RootFs, flow_id: &str) -> Result<FlowDocument, DeliveryError> {
    crate::delivery::source::publish::read_valid_flow(root, flow_id)
}

/// FDL-FR-VGZI: the items of `doc` that are `done` or `dropped`.
pub fn closed_items<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    root: &RootFs,
    doc: &FlowDocument,
) -> HashSet<String> {
    use crate::flow_delivery::{compute_delivery_state, ItemState, TrackerFacts};
    compute_delivery_state(app, root, doc, &TrackerFacts::new())
        .items
        .into_iter()
        .filter(|s| matches!(s.state, ItemState::Done | ItemState::Dropped))
        .map(|s| s.item_id)
        .collect()
}

/// The Type mapping of the project.
pub fn settings_of(root: &RootFs) -> Result<DeliverySettings, DeliveryError> {
    load_settings(root)
}

/// PPT-FR-CKTB: the ids of the features of the HLD files of the project. A
/// project with no HLD file has none.
pub fn hld_ids(root: &RootFs) -> HashSet<String> {
    let record = crate::project_settings::factory_settings::load_factory_settings_from(root)
        .unwrap_or_default();
    let (index, _) = crate::factory::hld::index::read_index(root, &record);
    index.features().map(|f| f.id.clone()).collect()
}
