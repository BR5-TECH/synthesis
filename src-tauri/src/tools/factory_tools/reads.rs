//! FTL-FR-ZVSR to FTL-FR-LIFX: the seven read tools. Each one calls the
//! operation that the desktop calls, so an agent and the author see the same
//! answer. A call changes no file, no plan, no run, and no store
//! (FTL-FR-NCWT).

use std::time::Instant;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Runtime};

use super::refusal::FactoryToolRefusal;
use super::*;
use crate::factory::hld::analysis::{FeatureItems, HldGaps, HldTrace};
use crate::factory::hld::specs::SpecLink;
use crate::factory::inbox::model::InboxItem;
use crate::factory::orchestrator::effects::LiveEffects;
use crate::factory::orchestrator::facts::OrchestratorFacts;
use crate::factory::orchestrator::model::{FactoryItemKind, FactoryState};
use crate::factory::orchestrator::snapshot::Snapshot;
use crate::factory::run_facts::RunFacts;
use crate::factory::spend::model::{scopes_of, Spend, SpendScope};
use crate::factory::FactoryError;
use crate::flow_validation::model::Kind;
use crate::logging::{log_warn, Domain, LogBuffer, LogSink, BUFFER};

/// FTL-FR-CWOF: the open project, or the shared refusal.
fn snapshot<R: Runtime>(app: &AppHandle<R>) -> Result<Snapshot, FactoryToolRefusal> {
    crate::factory::settings::project_root(app).map_err(|_| FactoryToolRefusal::no_project())?;
    Snapshot::take(app, &LiveEffects).map_err(|e| FactoryToolRefusal::failed(&e))
}

fn is_milestone(snapshot: &Snapshot, id: &str) -> bool {
    snapshot.plan.item(id).is_some_and(|i| i.kind == Kind::Milestone)
}

/// The fields that every read tool holds: the handle and the log buffer.
#[derive(Clone)]
pub(super) struct Base<R: Runtime> {
    pub(super) app: AppHandle<R>,
    pub(super) buffer: &'static LogBuffer,
}

macro_rules! read_tool {
    ($tool:ident, $name:expr, $description:expr, $args:ty, $output:ty, $parameters:expr, $run:path) => {
        /// A read tool of `FTL-factory-tools.md` (FTL-FR-NCWT).
        pub struct $tool<R: Runtime>(Base<R>);

        impl<R: Runtime> $tool<R> {
            /// TLC-FR-15: one instance for as long as the application runs.
            pub fn new(app: AppHandle<R>) -> Self {
                $tool(Base { app, buffer: &BUFFER })
            }

            /// The same tool, reporting into `buffer`.
            #[cfg(test)]
            pub fn with_buffer(mut self, buffer: &'static LogBuffer) -> Self {
                self.0.buffer = buffer;
                self
            }

            /// The whole call, with its record (FTL-FR-CWOF).
            pub fn run(&self, args: $args) -> Result<$output, FactoryToolRefusal>
            where
                AppHandle<R>: LogSink + Clone + Send + 'static,
            {
                let started = Instant::now();
                let outcome = $run(&self.0.app, args);
                log_outcome(&self.0.app, self.0.buffer, $name, started, &outcome);
                outcome
            }
        }

        impl<R: Runtime> rig::tool::PortableTool for $tool<R>
        where
            AppHandle<R>: LogSink + Clone + Send + 'static,
        {
            const NAME: &'static str = $name;
            type Args = $args;
            type Output = $output;
            type Error = FactoryToolRefusal;

            fn description(&self) -> String {
                $description.to_string()
            }

            fn parameters(&self) -> serde_json::Value {
                $parameters
            }

            fn map_error(&self, error: Self::Error) -> rig::tool::ToolExecutionError {
                error.to_execution_error()
            }

            fn call(
                &self,
                arguments: Self::Args,
            ) -> impl std::future::Future<Output = Result<Self::Output, Self::Error>> + Send {
                std::future::ready(self.run(arguments))
            }
        }
    };
}

pub(super) use read_tool;

/// FTL contract surface: `read_factory_state` arguments.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ReadFactoryStateArgs {
    #[serde(default)]
    pub milestone: Option<String>,
}

/// FTL-FR-ZVSR: the answer of `get_factory_state`, limited to one milestone
/// where one is named.
fn read_state<R: Runtime>(
    app: &AppHandle<R>,
    args: ReadFactoryStateArgs,
) -> Result<FactoryState, FactoryToolRefusal> {
    let snapshot = snapshot(app)?;
    let mut state = snapshot.state(snapshot.roles(app));
    if let Some(milestone) = args.milestone.as_deref().map(str::trim).filter(|m| !m.is_empty()) {
        if !is_milestone(&snapshot, milestone) {
            return Err(FactoryToolRefusal::unknown_milestone());
        }
        let doc = &snapshot.plan.document;
        let within = |id: &str| scopes_of(doc, id).0.as_deref() == Some(milestone);
        // FTL-FR-ZVSR: the ad-hoc items stay in the answer.
        let adhoc: Vec<String> = state
            .items
            .iter()
            .filter(|i| i.kind == FactoryItemKind::Adhoc)
            .map(|i| i.item_id.clone())
            .collect();
        state.items.retain(|i| i.kind == FactoryItemKind::Adhoc || within(&i.item_id));
        state.order.retain(|id| adhoc.contains(id) || within(id));
    }
    Ok(state)
}

read_tool!(
    ReadFactoryStateTool,
    READ_FACTORY_STATE,
    READ_FACTORY_STATE_DESCRIPTION,
    ReadFactoryStateArgs,
    FactoryState,
    serde_json::json!({
        "type": "object",
        "properties": {
            "milestone": { "type": "string", "description": "The id of a milestone item. Only the items of this milestone are returned." },
        },
    }),
    read_state
);

/// FTL contract surface: `read_factory_inbox` takes no argument.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ReadFactoryInboxArgs {}

/// FTL-FR-XKDU, TLC-FR-08: the inbox items under a named field.
#[derive(Debug, Clone, Serialize)]
pub struct InboxOutput {
    pub items: Vec<InboxItem>,
}

fn read_inbox<R: Runtime>(
    app: &AppHandle<R>,
    _args: ReadFactoryInboxArgs,
) -> Result<InboxOutput, FactoryToolRefusal> {
    crate::factory::settings::project_root(app).map_err(|_| FactoryToolRefusal::no_project())?;
    crate::factory::inbox::ops::list_impl(app, &BUFFER, &LiveEffects)
        // Only the author rejects an item (DIB-FR-GBVX), so the agent reads nothing of it.
        .map(|items| InboxOutput {
            items: items.into_iter().map(|i| InboxItem { reject: None, ..i }).collect(),
        })
        .map_err(|e| FactoryToolRefusal::failed(&e))
}

read_tool!(
    ReadFactoryInboxTool,
    READ_FACTORY_INBOX,
    READ_FACTORY_INBOX_DESCRIPTION,
    ReadFactoryInboxArgs,
    InboxOutput,
    serde_json::json!({ "type": "object", "properties": {} }),
    read_inbox
);

/// FTL contract surface: `read_hld_feature` arguments.
#[derive(Debug, Clone, Deserialize)]
pub struct ReadHldFeatureArgs {
    pub feature_id: String,
}

/// FTL-FR-PXOO: one HLD feature with its trace and its gap state.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HldFeatureOutput {
    pub id: String,
    pub title: String,
    pub capability: Option<String>,
    pub path: String,
    pub text: String,
    pub trace: Option<HldTrace>,
    pub specifications: Vec<String>,
    pub unplanned: Option<bool>,
    pub specified: Option<bool>,
    pub changed_since_planned: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan_note: Option<&'static str>,
}

/// FTL-FR-WZKD: what an answer with no plan tells the model.
pub const NO_PLAN_NOTE: &str = "The delivery plan or the state of the Factory can not be read now, so this answer says nothing about the plan. The HLD and the specifications in it are complete.";

/// The facts of the plan and the gaps of the HLD, or `None` where the plan or
/// the Factory state can not be read (FTL-FR-WZKD). The HLD is a file, so its tools answer without it.
fn plan_side<R: Runtime, T>(
    app: &AppHandle<R>,
    tool: &'static str,
    read: impl FnOnce(&OrchestratorFacts, HldGaps) -> Result<T, FactoryError>,
) -> Option<T> {
    let found = Snapshot::take(app, &LiveEffects).and_then(|snapshot| {
        let facts = OrchestratorFacts::of(&snapshot);
        let gaps = crate::factory::hld::ops::load_gaps_impl(app, &BUFFER, &facts)?;
        read(&facts, gaps)
    });
    found
        .inspect_err(|e| {
            log_warn(
                app,
                &BUFFER,
                &[Domain::Ai, Domain::Backend],
                "hld tool answers without the plan",
                crate::log_fields! { "tool" => tool, "code" => &e.code },
            );
        })
        .ok()
}

fn read_feature<R: Runtime>(
    app: &AppHandle<R>,
    args: ReadHldFeatureArgs,
) -> Result<HldFeatureOutput, FactoryToolRefusal> {
    let root = crate::factory::settings::project_root(app)
        .map_err(|_| FactoryToolRefusal::no_project())?;
    let settings =
        crate::factory::settings::read_record(&root).map_err(|e| FactoryToolRefusal::failed(&e))?;
    let id = args.feature_id.trim();
    let feature = crate::factory::hld_text::feature_of(&root, &settings, id)
        .ok_or_else(FactoryToolRefusal::unknown_feature)?;
    let (trace, gaps) = plan_side(app, READ_HLD_FEATURE, |facts, gaps| {
        let trace = crate::factory::hld::ops::load_trace_impl(app, &BUFFER, facts, id)?;
        Ok((trace, gaps))
    })
    .unzip();
    let gaps = gaps.as_ref();
    let links = crate::factory::hld::specs::list_specification_links(app, &root);
    Ok(HldFeatureOutput {
        specifications: cited_by(&links, id),
        unplanned: gaps.map(|g| g.unplanned.iter().any(|f| f == id)),
        specified: gaps.map(|g| g.specified.iter().any(|f| f == id)),
        changed_since_planned: gaps.map(|g| is_changed(g, id)),
        plan_note: gaps.is_none().then_some(NO_PLAN_NOTE),
        id: feature.id,
        title: feature.title,
        capability: feature.capability,
        path: feature.path,
        text: feature.text,
        trace,
    })
}

read_tool!(
    ReadHldFeatureTool,
    READ_HLD_FEATURE,
    READ_HLD_FEATURE_DESCRIPTION,
    ReadHldFeatureArgs,
    HldFeatureOutput,
    serde_json::json!({
        "type": "object",
        "properties": {
            "feature_id": { "type": "string", "description": "The id of the HLD feature, for example FA-12." },
        },
        "required": ["feature_id"],
    }),
    read_feature
);

/// The specifications that cite the feature `id`, in path order.
fn cited_by(links: &[SpecLink], id: &str) -> Vec<String> {
    let cites = |l: &&SpecLink| l.hld.iter().flatten().any(|cited| cited == id);
    links.iter().filter(cites).map(|l| l.path.clone()).collect()
}

fn is_changed(gaps: &HldGaps, id: &str) -> bool {
    gaps.changed_since_planned.iter().any(|g| g.feature_id == id)
}

/// FTL contract surface: `list_hld_features` takes no argument.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ListHldFeaturesArgs {}

/// FTL-FR-CKYE: one feature of an HLD file with its gap state.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HldFeatureRow {
    pub id: String,
    pub title: String,
    pub capability: Option<String>,
    pub path: String,
    pub line: usize,
    pub specifications: Vec<String>,
    pub unplanned: Option<bool>,
    pub specified: Option<bool>,
    pub changed_since_planned: Option<bool>,
}

/// FTL-FR-JVQH: one HLD file with the count of features that the index finds
/// in it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HldFileRow {
    pub path: String,
    pub feature_count: usize,
    pub missing: bool,
}

/// FTL-FR-CKYE: every feature of the HLD files, the plan items that cite no
/// HLD feature, and the unknown HLD ids that plan items cite.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HldFeatureList {
    pub features: Vec<HldFeatureRow>,
    pub off_hld: Vec<String>,
    pub unknown_citations: Vec<FeatureItems>,
    pub hld_files: Vec<HldFileRow>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan_note: Option<&'static str>,
}

fn list_features<R: Runtime>(
    app: &AppHandle<R>,
    _args: ListHldFeaturesArgs,
) -> Result<HldFeatureList, FactoryToolRefusal> {
    let root = crate::factory::settings::project_root(app)
        .map_err(|_| FactoryToolRefusal::no_project())?;
    let index = crate::factory::hld::ops::load_index_impl(app, &BUFFER)
        .map_err(|e| FactoryToolRefusal::failed(&e))?;
    let gaps = plan_side(app, LIST_HLD_FEATURES, |_, gaps| Ok(gaps));
    let gaps = gaps.as_ref();
    let links = crate::factory::hld::specs::list_specification_links(app, &root);
    let links = &links;
    let features = index
        .files
        .iter()
        .flat_map(|file| {
            file.features.iter().map(move |f| HldFeatureRow {
                id: f.id.clone(),
                title: f.title.clone(),
                capability: f.capability.clone(),
                path: file.path.clone(),
                line: f.line,
                specifications: cited_by(links, &f.id),
                unplanned: gaps.map(|g| g.unplanned.contains(&f.id)),
                specified: gaps.map(|g| g.specified.contains(&f.id)),
                changed_since_planned: gaps.map(|g| is_changed(g, &f.id)),
            })
        })
        .collect();
    let hld_files = index
        .files
        .iter()
        .map(|file| HldFileRow {
            path: file.path.clone(),
            feature_count: file.features.len(),
            missing: file.missing,
        })
        .collect();
    Ok(HldFeatureList {
        features,
        hld_files,
        off_hld: gaps.map(|g| g.off_hld.clone()).unwrap_or_default(),
        unknown_citations: gaps.map(|g| g.unknown_citations.clone()).unwrap_or_default(),
        plan_note: gaps.is_none().then_some(NO_PLAN_NOTE),
    })
}

read_tool!(
    ListHldFeaturesTool,
    LIST_HLD_FEATURES,
    LIST_HLD_FEATURES_DESCRIPTION,
    ListHldFeaturesArgs,
    HldFeatureList,
    serde_json::json!({ "type": "object", "properties": {} }),
    list_features
);

/// FTL contract surface: `list_specifications` arguments.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ListSpecificationsArgs {
    #[serde(default)]
    pub off_hld: Option<bool>,
}

/// FTL-FR-HEZJ: one specification with the HLD features of its HLD line.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpecificationRow {
    pub path: String,
    pub title: String,
    pub hld: Vec<String>,
    pub has_hld_line: bool,
}

/// FTL-FR-HEZJ: under a named field (TLC-FR-08).
#[derive(Debug, Clone, Serialize)]
pub struct SpecificationList {
    pub specifications: Vec<SpecificationRow>,
}

fn list_specifications<R: Runtime>(
    app: &AppHandle<R>,
    args: ListSpecificationsArgs,
) -> Result<SpecificationList, FactoryToolRefusal> {
    let root = crate::factory::settings::project_root(app)
        .map_err(|_| FactoryToolRefusal::no_project())?;
    let off_hld = args.off_hld.unwrap_or(false);
    let specifications = crate::factory::hld::specs::list_specification_links(app, &root)
        .into_iter()
        .filter(|link| !off_hld || link.hld.is_none())
        .map(|link| SpecificationRow {
            path: link.path,
            title: link.title,
            has_hld_line: link.hld.is_some(),
            hld: link.hld.unwrap_or_default(),
        })
        .collect();
    Ok(SpecificationList { specifications })
}

read_tool!(
    ListSpecificationsTool,
    LIST_SPECIFICATIONS,
    LIST_SPECIFICATIONS_DESCRIPTION,
    ListSpecificationsArgs,
    SpecificationList,
    serde_json::json!({
        "type": "object",
        "properties": {
            "off_hld": { "type": "boolean", "description": "True to list only the specifications with no HLD line." },
        },
    }),
    list_specifications
);

/// FTL contract surface: the scope of `read_factory_spend`.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SpendScopeArg {
    Project,
    Milestone {
        #[serde(alias = "itemId")]
        item_id: String,
    },
    Release {
        name: String,
    },
}

/// FTL contract surface: `read_factory_spend` arguments.
#[derive(Debug, Clone, Deserialize)]
pub struct ReadFactorySpendArgs {
    pub scope: SpendScopeArg,
}

fn read_spend<R: Runtime>(
    app: &AppHandle<R>,
    args: ReadFactorySpendArgs,
) -> Result<Spend, FactoryToolRefusal> {
    let scope = match args.scope {
        SpendScopeArg::Project => SpendScope::Project,
        SpendScopeArg::Milestone { item_id } => {
            if !is_milestone(&snapshot(app)?, item_id.trim()) {
                return Err(FactoryToolRefusal::unknown_milestone());
            }
            SpendScope::Milestone { item_id: item_id.trim().to_string() }
        }
        SpendScopeArg::Release { name } => SpendScope::Release { name: name.trim().to_string() },
    };
    crate::factory::settings::project_root(app).map_err(|_| FactoryToolRefusal::no_project())?;
    crate::factory::spend::ops::load_impl(app, &BUFFER, scope)
        .map_err(|e| FactoryToolRefusal::failed(&e))
}

read_tool!(
    ReadFactorySpendTool,
    READ_FACTORY_SPEND,
    READ_FACTORY_SPEND_DESCRIPTION,
    ReadFactorySpendArgs,
    Spend,
    serde_json::json!({
        "type": "object",
        "properties": {
            "scope": {
                "type": "object",
                "description": "The scope: { \"kind\": \"project\" }, { \"kind\": \"milestone\", \"item_id\": \"...\" }, or { \"kind\": \"release\", \"name\": \"...\" }.",
                "properties": {
                    "kind": { "type": "string", "enum": ["project", "milestone", "release"] },
                    "item_id": { "type": "string", "description": "The milestone item id, for the kind milestone." },
                    "name": { "type": "string", "description": "The release name, for the kind release." },
                },
                "required": ["kind"],
            },
        },
        "required": ["scope"],
    }),
    read_spend
);

/// FTL contract surface: `read_run_facts` arguments.
#[derive(Debug, Clone, Deserialize)]
pub struct ReadRunFactsArgs {
    pub run_id: String,
}

fn read_run<R: Runtime>(
    app: &AppHandle<R>,
    args: ReadRunFactsArgs,
) -> Result<RunFacts, FactoryToolRefusal> {
    crate::factory::settings::project_root(app).map_err(|_| FactoryToolRefusal::no_project())?;
    crate::factory::run_facts::read_run_facts(app, args.run_id.trim())
        .ok_or_else(FactoryToolRefusal::unknown_run)
}

read_tool!(
    ReadRunFactsTool,
    READ_RUN_FACTS,
    READ_RUN_FACTS_DESCRIPTION,
    ReadRunFactsArgs,
    RunFacts,
    serde_json::json!({
        "type": "object",
        "properties": {
            "run_id": { "type": "string", "description": "The id of the run." },
        },
        "required": ["run_id"],
    }),
    read_run
);
