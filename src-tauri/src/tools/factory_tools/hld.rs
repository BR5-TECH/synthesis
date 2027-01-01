//! FTL-FR-PXOO, FTL-FR-CKYE, FTL-FR-HEZJ, FTL-FR-RMNT, FTL-FR-GDXL: the HLD
//! tools. They read the HLD and the specifications, and they write only the HLD
//! store.

use std::collections::HashMap;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Runtime};

use super::reads::{read_tool, Base};
use super::refusal::FactoryToolRefusal;
use super::*;
use crate::delivery::source::DeliverySource;
use crate::factory::hld::analysis::{decided, FeatureItems, HldGaps, HldTrace};
use crate::factory::hld::parse::PartKind;
use crate::factory::hld::store::{self, CheckFinding, PartDecision};
use crate::factory::hld::{HldIndex, HldPart};
use crate::factory::orchestrator::effects::LiveEffects;
use crate::factory::orchestrator::facts::OrchestratorFacts;
use crate::factory::orchestrator::snapshot::Snapshot;
use crate::factory::FactoryError;
use crate::fs::RootFs;
#[cfg(test)]
use crate::logging::LogBuffer;
use crate::logging::{log_warn, Domain, LogSink, BUFFER};

/// The most requirement IDs that one call gives.
const MAX_IDS: u64 = 50;

/// FTL-FR-WZKD: what an answer with no plan tells the model.
pub const NO_PLAN_NOTE: &str = "The delivery plan or the state of the Factory can not be read now, so this answer says nothing about the plan. The HLD in it is complete.";
/// FTL-FR-WZKD: what an answer of a project with no delivery plan tells the model.
pub const NO_DELIVERY_PLAN_NOTE: &str = "The project has no delivery plan, so no ticket links the HLD. A link to a ticket needs a delivery plan: tell the author.";

fn project<R: Runtime>(app: &AppHandle<R>) -> Result<RootFs, FactoryToolRefusal> {
    crate::factory::settings::project_root(app).map_err(|_| FactoryToolRefusal::no_project())
}

/// The facts of the plan and the gaps of the HLD, or `None` where the plan or
/// the Factory state can not be read (FTL-FR-WZKD). The HLD is a file, so its
/// tools answer without it.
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

/// What `planNote` says, or `None` where the answer needs none.
fn plan_note<R: Runtime>(app: &AppHandle<R>, read: bool) -> Option<&'static str> {
    if !read {
        return Some(NO_PLAN_NOTE);
    }
    let source = crate::delivery::source::resolve_source(app);
    matches!(source, Ok(DeliverySource::None { .. })).then_some(NO_DELIVERY_PLAN_NOTE)
}

/// What the gaps and the store say about one part.
struct PartState {
    gap: Option<bool>,
    changed_since_planned: Option<bool>,
    decision: Option<PartDecision>,
}

fn state_of(
    name: &str,
    gaps: Option<&HldGaps>,
    decisions: &HashMap<&str, PartDecision>,
) -> PartState {
    PartState {
        gap: gaps.map(|g| g.unplanned.iter().any(|p| p == name)),
        changed_since_planned: gaps
            .map(|g| g.changed_since_planned.iter().any(|c| c.feature_id == name)),
        decision: decisions.get(name).copied(),
    }
}

/// FTL contract surface: `read_hld_part` arguments.
#[derive(Debug, Clone, Deserialize)]
pub struct ReadHldPartArgs {
    pub part: String,
}

/// FTL-FR-PXOO: one HLD part with its trace and its state.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HldPartOutput {
    pub name: String,
    pub kind: PartKind,
    pub title: String,
    pub section: Option<String>,
    pub path: String,
    pub text: String,
    pub trace: Option<HldTrace>,
    pub gap: Option<bool>,
    pub changed_since_planned: Option<bool>,
    pub decision: Option<PartDecision>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan_note: Option<&'static str>,
}

fn read_part<R: Runtime>(
    app: &AppHandle<R>,
    args: ReadHldPartArgs,
) -> Result<HldPartOutput, FactoryToolRefusal> {
    let root = project(app)?;
    let settings =
        crate::factory::settings::read_record(&root).map_err(|e| FactoryToolRefusal::failed(&e))?;
    let found = crate::factory::hld_text::part_of(&root, &settings, args.part.trim())
        .ok_or_else(FactoryToolRefusal::unknown_part)?;
    let (trace, gaps) = plan_side(app, READ_HLD_PART, |facts, gaps| {
        let trace = crate::factory::hld::ops::load_trace_impl(app, &BUFFER, facts, &found.name)?;
        Ok((trace, gaps))
    })
    .unzip();
    let held = store::load(&root.synthesis_root()).map_err(|e| FactoryToolRefusal::failed(&e))?;
    let index = crate::factory::hld::index::read_index(&root, &settings).0;
    let state = state_of(&found.name, gaps.as_ref(), &decided(&index, &held));
    Ok(HldPartOutput {
        plan_note: plan_note(app, gaps.is_some()),
        name: found.name,
        kind: found.kind,
        title: found.title,
        section: found.section,
        path: found.path,
        text: found.text,
        trace,
        gap: state.gap,
        changed_since_planned: state.changed_since_planned,
        decision: state.decision,
    })
}

read_tool!(
    ReadHldPartTool,
    READ_HLD_PART,
    READ_HLD_PART_DESCRIPTION,
    ReadHldPartArgs,
    HldPartOutput,
    serde_json::json!({
        "type": "object",
        "properties": {
            "part": { "type": "string", "description": "The name of the HLD part: a requirement id, or the title of a business feature or a heading." },
        },
        "required": ["part"],
    }),
    read_part
);

/// FTL contract surface: `list_hld_parts` arguments.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ListHldPartsArgs {
    #[serde(default)]
    pub scope: Option<String>,
}

/// FTL-FR-CKYE: one part of an HLD file with its links and its state.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HldPartRow {
    pub name: String,
    pub kind: PartKind,
    pub title: String,
    pub path: String,
    pub line: usize,
    pub items: Vec<String>,
    pub tickets: Vec<String>,
    pub gap: Option<bool>,
    pub changed_since_planned: Option<bool>,
    pub decision: Option<PartDecision>,
}

/// FTL-FR-JVQH: one HLD file with the count of parts that the index finds in
/// it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HldFileRow {
    pub path: String,
    pub part_count: usize,
    pub missing: bool,
}

/// FTL-FR-CKYE: the parts of the HLD files, with the gaps of the plan.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HldPartList {
    pub parts: Vec<HldPartRow>,
    pub off_hld: Vec<String>,
    pub unknown_citations: Vec<FeatureItems>,
    pub findings: Vec<CheckFinding>,
    pub checked_at: Option<String>,
    pub changed_sections: Vec<String>,
    pub hld_files: Vec<HldFileRow>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan_note: Option<&'static str>,
}

/// The names of the parts of `index` that `scope` holds, or every part.
fn scoped<'a>(
    index: &'a HldIndex,
    scope: Option<&str>,
) -> Result<Vec<(&'a str, &'a HldPart)>, FactoryToolRefusal> {
    let held = match scope.map(str::trim).filter(|s| !s.is_empty()) {
        Some(name) => Some(index.resolve(name).ok_or_else(FactoryToolRefusal::unknown_part)?),
        None => None,
    };
    let inside = |path: &str, part: &HldPart| {
        held.is_none_or(|(file, scope)| file.path == path && scope.holds(part))
    };
    Ok(index
        .parts()
        .filter(|(file, part)| inside(&file.path, part))
        .map(|(file, part)| (file.path.as_str(), part))
        .collect())
}

fn list_parts<R: Runtime>(
    app: &AppHandle<R>,
    args: ListHldPartsArgs,
) -> Result<HldPartList, FactoryToolRefusal> {
    let root = project(app)?;
    let index = crate::factory::hld::ops::load_index_impl(app, &BUFFER)
        .map_err(|e| FactoryToolRefusal::failed(&e))?;
    let rows = scoped(&index, args.scope.as_deref())?;
    let gaps = plan_side(app, LIST_HLD_PARTS, |_, gaps| Ok(gaps));
    let held = store::load(&root.synthesis_root()).map_err(|e| FactoryToolRefusal::failed(&e))?;
    let decisions = decided(&index, &held);
    let parts: Vec<HldPartRow> = rows
        .into_iter()
        .map(|(path, part)| {
            let state = state_of(&part.key, gaps.as_ref(), &decisions);
            let linked =
                gaps.as_ref().and_then(|g| g.linked.iter().find(|l| l.feature_id == part.key));
            HldPartRow {
                name: part.key.clone(),
                kind: part.kind,
                title: part.title.clone(),
                path: path.to_string(),
                line: part.line,
                items: linked.map(|l| l.item_ids.clone()).unwrap_or_default(),
                tickets: part.tickets.clone(),
                gap: state.gap,
                changed_since_planned: state.changed_since_planned,
                decision: state.decision,
            }
        })
        .collect();
    // A finding or a section outside the scope is not part of the answer.
    let whole = args.scope.as_deref().is_none_or(|s| s.trim().is_empty());
    let within = |name: &str| {
        whole || index.resolve(name).is_some_and(|(_, p)| parts.iter().any(|r| r.name == p.key))
    };
    let check = held.check.unwrap_or_default();
    let mut findings = gaps.as_ref().map_or(check.findings, |g| g.findings.clone());
    // With no plan, a finding holds the words of the agent that reported it.
    // `within` and the filter of a remote agent (RAC-FR-QMVD) compare names.
    for finding in &mut findings {
        if let Some((_, part)) = index.resolve(&finding.part) {
            finding.part = part.key.clone();
        }
    }
    let changed = gaps.as_ref().map(|g| g.changed_sections.clone()).unwrap_or_default();
    let hld_files = index
        .files
        .iter()
        .map(|file| HldFileRow {
            path: file.path.clone(),
            part_count: file.parts.len(),
            missing: file.missing,
        })
        .collect();
    Ok(HldPartList {
        findings: findings.into_iter().filter(|f| within(&f.part)).collect(),
        checked_at: (!check.at.is_empty()).then_some(check.at),
        changed_sections: changed.into_iter().filter(|s| within(s)).collect(),
        hld_files,
        off_hld: gaps.as_ref().map(|g| g.off_hld.clone()).unwrap_or_default(),
        unknown_citations: gaps.as_ref().map(|g| g.unknown_citations.clone()).unwrap_or_default(),
        plan_note: plan_note(app, gaps.is_some()),
        parts,
    })
}

read_tool!(
    ListHldPartsTool,
    LIST_HLD_PARTS,
    LIST_HLD_PARTS_DESCRIPTION,
    ListHldPartsArgs,
    HldPartList,
    serde_json::json!({
        "type": "object",
        "properties": {
            "scope": { "type": "string", "description": "The name of a part. Only this part and the parts inside it are returned." },
        },
    }),
    list_parts
);

/// FTL contract surface: `list_specifications` takes no argument.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ListSpecificationsArgs {}

/// FTL-FR-HEZJ: one specification.
#[derive(Debug, Clone, Serialize)]
pub struct SpecificationRow {
    pub path: String,
    pub title: String,
}

/// FTL-FR-HEZJ: under a named field (TLC-FR-08).
#[derive(Debug, Clone, Serialize)]
pub struct SpecificationList {
    pub specifications: Vec<SpecificationRow>,
}

fn list_specifications<R: Runtime>(
    app: &AppHandle<R>,
    _args: ListSpecificationsArgs,
) -> Result<SpecificationList, FactoryToolRefusal> {
    let root = project(app)?;
    let specifications = crate::factory::hld::specs::list_specification_links(app, &root)
        .into_iter()
        .map(|link| SpecificationRow { path: link.path, title: link.title })
        .collect();
    Ok(SpecificationList { specifications })
}

read_tool!(
    ListSpecificationsTool,
    LIST_SPECIFICATIONS,
    LIST_SPECIFICATIONS_DESCRIPTION,
    ListSpecificationsArgs,
    SpecificationList,
    serde_json::json!({ "type": "object", "properties": {} }),
    list_specifications
);

/// FTL contract surface: `report_hld_check` arguments.
#[derive(Debug, Clone, Deserialize)]
pub struct ReportHldCheckArgs {
    #[serde(default)]
    pub scope: Option<String>,
    pub findings: Vec<CheckFinding>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CheckRecorded {
    pub recorded: usize,
}

fn report_check<R: Runtime>(
    app: &AppHandle<R>,
    args: ReportHldCheckArgs,
) -> Result<CheckRecorded, FactoryToolRefusal>
where
    AppHandle<R>: LogSink,
{
    project(app)?;
    let blank = |f: &CheckFinding| f.part.trim().is_empty() || f.text.trim().is_empty();
    if args.findings.iter().any(blank) {
        return Err(FactoryToolRefusal::bad_findings());
    }
    let scope = args.scope.as_deref().map(str::trim).filter(|s| !s.is_empty());
    crate::factory::hld::ops::report_check_impl(app, &BUFFER, scope, args.findings)
        .map(|recorded| CheckRecorded { recorded })
        .map_err(|e| match (e.code.as_str(), &e.key) {
            ("unknown_feature", Some(part)) => FactoryToolRefusal::unknown_finding_part(part),
            ("unknown_feature", None) => FactoryToolRefusal::unknown_part(),
            _ => FactoryToolRefusal::failed(&e),
        })
}

read_tool!(
    ReportHldCheckTool,
    REPORT_HLD_CHECK,
    REPORT_HLD_CHECK_DESCRIPTION,
    ReportHldCheckArgs,
    CheckRecorded,
    serde_json::json!({
        "type": "object",
        "properties": {
            "scope": { "type": "string", "description": "The name of the HLD part that you checked. Leave it out where you checked the whole HLD." },
            "findings": {
                "type": "array",
                "description": "What the check found. An empty list says that the check found nothing.",
                "items": {
                    "type": "object",
                    "properties": {
                        "kind": { "type": "string", "enum": ["no_ticket", "partial", "disagrees"] },
                        "part": { "type": "string", "description": "The name of the HLD part." },
                        "ticket": { "type": "string", "description": "The id of the plan item, where one is concerned." },
                        "text": { "type": "string", "description": "One or two sentences that say what you found." },
                    },
                    "required": ["kind", "part", "text"],
                },
            },
        },
        "required": ["findings"],
    }),
    report_check
);

/// FTL contract surface: `new_requirement_ids` arguments.
#[derive(Debug, Clone, Deserialize)]
pub struct NewRequirementIdsArgs {
    pub count: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct RequirementIds {
    pub ids: Vec<String>,
}

fn new_ids<R: Runtime>(
    app: &AppHandle<R>,
    args: NewRequirementIdsArgs,
) -> Result<RequirementIds, FactoryToolRefusal> {
    project(app)?;
    if !(1..=MAX_IDS).contains(&args.count) {
        return Err(FactoryToolRefusal::bad_count());
    }
    crate::factory::hld::ops::next_requirement_ids(app, &BUFFER, args.count)
        .map(|ids| RequirementIds { ids })
        .map_err(|e| FactoryToolRefusal::failed(&e))
}

read_tool!(
    NewRequirementIdsTool,
    NEW_REQUIREMENT_IDS,
    NEW_REQUIREMENT_IDS_DESCRIPTION,
    NewRequirementIdsArgs,
    RequirementIds,
    serde_json::json!({
        "type": "object",
        "properties": {
            "count": { "type": "integer", "minimum": 1, "maximum": 50, "description": "How many IDs you need." },
        },
        "required": ["count"],
    }),
    new_ids
);
