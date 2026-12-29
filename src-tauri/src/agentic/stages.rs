//! The stage overrides of the open project (AIC-FR-HOCA to AIC-FR-ZTTQ).
//!
//! A project can give each kind of work its own agentic CLI: the `work` and the
//! `review` of a graduation run, the `semantic_rebase` turn of a stream update,
//! the `pr_maintenance` turn that writes pull request text, and the
//! `drift_check` turns that compare the HLD, the specifications, and the code.
//! `work`, `review`, and `drift_check` can also name a protocol agent backend of `crate::agent_protocols`
//! as `protocol:<backend id>`. An unset stage, and a
//! stage whose vendor no longer verifies, follow the project's own integration
//! (AIC-FR-16). A stage whose backend no longer serves it refuses the turn
//! (AIC-FR-ZTTQ). The model and the effort always come from the record of the
//! vendor that runs the turn (AIC-FR-10), so a stage override carries neither.

use super::*;
use crate::agent_protocols::{Protocol, ProtocolBackend, Suitability, Transport};

/// AIC-FR-HOCA: the stages a project can override, in the order the UI shows
/// them.
pub const AGENT_STAGES: [&str; 5] =
    ["work", "review", "semantic_rebase", "pr_maintenance", "drift_check"];

/// AIC-FR-TYCZ: how one stage resolved.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct StageIntegration {
    /// The vendor that runs the stage, or `None` when nothing resolves.
    pub vendor: Option<String>,
    /// `overridden`, `inherited` or `override_unavailable`.
    pub resolution: ProjectResolution,
    /// The stored override, whether or not it still resolves.
    pub override_vendor: Option<String>,
}

/// AIC-FR-TYCZ: one protocol agent backend a stage can name, with whether it
/// serves each stage (PAB-FR-FUAV).
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct StageBackendChoice {
    /// `protocol:<backend id>`.
    #[serde(rename = "ref")]
    pub reference: String,
    pub name: String,
    pub protocol: Protocol,
    pub transport: Transport,
    pub work: Suitability,
    pub review: Suitability,
}

/// AIC-FR-TYCZ: the answer of `get_project_agentic_stage_integrations`.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct ProjectAgenticStageIntegrations {
    pub work: StageIntegration,
    pub review: StageIntegration,
    pub semantic_rebase: StageIntegration,
    pub pr_maintenance: StageIntegration,
    pub drift_check: StageIntegration,
    /// The verified vendors, in catalog order.
    pub choosable: Vec<String>,
    /// Every protocol agent backend, ordered by name.
    pub backends: Vec<StageBackendChoice>,
}

/// AIC-FR-HOCA: the backend id of a stage override that names a backend.
pub fn backend_reference(reference: &str) -> Option<&str> {
    reference.strip_prefix(PROTOCOL_OVERRIDE_PREFIX)
}

/// AIC-FR-ZTTQ: the stage whose override a turn kind reads.
pub fn stage_of_turn(turn_kind: Option<&str>) -> Option<&'static str> {
    match turn_kind? {
        "work" | "merge_work" => Some("work"),
        "review" | "merge_review" => Some("review"),
        "semantic_rebase" => Some("semantic_rebase"),
        "pr_maintenance" => Some("pr_maintenance"),
        "drift_check" => Some("drift_check"),
        _ => None,
    }
}

/// PAB-FR-FUAV, AIC-FR-PQKU: whether `backend` serves `stage`. A drift turn
/// only reads and answers, so a backend that serves `review` serves it too. No
/// backend serves `semantic_rebase` or `pr_maintenance`.
fn serves_stage(backend: &ProtocolBackend, stage: &str) -> bool {
    match stage {
        "work" => backend.suitability.work.serves,
        "review" | "drift_check" => backend.suitability.review.serves,
        _ => false,
    }
}

/// The protocol backends, for a reader of the stage overrides.
fn protocol_backends(
    store: &GlobalSettingsStore,
    ai: &AgenticIntegrations,
) -> Result<Vec<ProtocolBackend>, String> {
    crate::agent_protocols::load_backends(store, &*ai.protocol_secrets)
}

/// AIC-FR-TYCZ: whether a stored override resolves for `stage` now.
fn override_resolves(
    reference: &str,
    stage: &str,
    backends: &[ProtocolBackend],
    is_verified_cli: &dyn Fn(&str) -> bool,
) -> bool {
    match backend_reference(reference) {
        Some(id) => backends.iter().any(|b| b.id == id && serves_stage(b, stage)),
        None => is_verified_cli(reference),
    }
}

/// True when `vendor` is a supported integration that verifies now.
fn verified_cli(
    records: &[AgenticRecord],
    vendor: &str,
    probe: &dyn FileProbe,
    present: &KeyPresence,
) -> bool {
    let Some(descriptor) = vendor_descriptor(vendor) else {
        return false;
    };
    records.iter().any(|r| {
        r.vendor == vendor
            && state_of(r, descriptor, probe, key_presence(present, r, descriptor))
                == IntegrationState::Verified
    })
}

/// AIC-FR-TYCZ: resolve one stage against the project's own resolution. Pure.
/// `resolves` answers whether a stored override, a vendor or a backend
/// reference, resolves now.
pub fn resolve_stage(
    project: &ProjectAgenticIntegration,
    stage_override: Option<&str>,
    resolves: impl Fn(&str) -> bool,
) -> StageIntegration {
    match stage_override {
        Some(vendor) if resolves(vendor) => StageIntegration {
            vendor: Some(vendor.to_string()),
            resolution: ProjectResolution::Overridden,
            override_vendor: Some(vendor.to_string()),
        },
        // The stored override is kept: a re-verified integration gets the
        // author's choice back.
        Some(vendor) => StageIntegration {
            vendor: project.vendor.clone(),
            resolution: ProjectResolution::OverrideUnavailable,
            override_vendor: Some(vendor.to_string()),
        },
        None => StageIntegration {
            vendor: project.vendor.clone(),
            resolution: ProjectResolution::Inherited,
            override_vendor: None,
        },
    }
}

/// The stored overrides of a project. An empty key is "no project open", whose
/// slot belongs to no project, so it reads as no override.
fn stored_overrides(
    store: &GlobalSettingsStore,
    project_key: &str,
) -> Result<std::collections::BTreeMap<String, String>, String> {
    if project_key.is_empty() {
        return Ok(Default::default());
    }
    store.load_agentic_stage_overrides(project_key)
}

/// AIC-FR-TYCZ: how each stage of the open project resolves now.
pub fn get_project_stages_impl(
    store: &GlobalSettingsStore,
    ai: &AgenticIntegrations,
    project_key: &str,
) -> Result<ProjectAgenticStageIntegrations, String> {
    let project = get_project_impl(store, ai, project_key)?;
    let overrides = stored_overrides(store, project_key)?;
    let records = load_registry(store)?.0;
    let present = vendor_presence(&*ai.secrets);
    let backends = protocol_backends(store, ai)?;
    let is_verified = |vendor: &str| verified_cli(&records, vendor, &*ai.probe, &present);
    let stage = |name: &str| {
        resolve_stage(&project, overrides.get(name).map(String::as_str), |reference| {
            override_resolves(reference, name, &backends, &is_verified)
        })
    };
    Ok(ProjectAgenticStageIntegrations {
        work: stage("work"),
        review: stage("review"),
        semantic_rebase: stage("semantic_rebase"),
        pr_maintenance: stage("pr_maintenance"),
        drift_check: stage("drift_check"),
        choosable: VENDORS
            .iter()
            .filter(|v| is_verified(v.vendor))
            .map(|v| v.vendor.to_string())
            .collect(),
        backends: backends
            .iter()
            .map(|b| StageBackendChoice {
                reference: format!("{PROTOCOL_OVERRIDE_PREFIX}{}", b.id),
                name: b.name.clone(),
                protocol: b.protocol,
                transport: b.transport,
                work: b.suitability.work.clone(),
                review: b.suitability.review.clone(),
            })
            .collect(),
    })
}

/// AIC-FR-STRK: record or clear the override of one stage. The other stages and
/// the project override stay as they are.
pub fn set_project_stage_impl(
    store: &GlobalSettingsStore,
    ai: &AgenticIntegrations,
    project_key: &str,
    stage: &str,
    vendor: Option<&str>,
) -> Result<ProjectAgenticStageIntegrations, String> {
    if project_key.is_empty() {
        return Err(ERR_NO_PROJECT.into());
    }
    if !AGENT_STAGES.contains(&stage) {
        return Err(ERR_UNKNOWN_STAGE.into());
    }
    match vendor.map(|v| (v, backend_reference(v))) {
        None => {}
        Some((_, Some(id))) => {
            let backends = protocol_backends(store, ai)?;
            let backend = backends.iter().find(|b| b.id == id).ok_or(ERR_UNKNOWN_BACKEND)?;
            if !serves_stage(backend, stage) {
                return Err(ERR_STAGE_NOT_SERVED.into());
            }
        }
        Some((vendor, None)) => {
            vendor_descriptor(vendor).ok_or(ERR_UNKNOWN_VENDOR)?;
            let records = load_registry(store)?.0;
            let present = vendor_presence(&*ai.secrets);
            if !verified_cli(&records, vendor, &*ai.probe, &present) {
                return Err(ERR_NOT_VERIFIED.into());
            }
        }
    }
    store.save_agentic_stage_override(project_key, stage, vendor)?;
    get_project_stages_impl(store, ai, project_key)
}

/// AIC-FR-ZTTQ: what a stage override selects for a turn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StageSelection {
    /// A verified vendor.
    Vendor(String),
    /// A protocol backend that serves the stage.
    Backend { backend_id: String, protocol: Protocol },
}

/// AIC-FR-ZTTQ: what the stage override of `turn_kind` selects, or `None` when
/// the project's own resolution applies. `work` and `merge_work` read the
/// `work` override, and `review` and `merge_review` the `review` one.
/// `semantic_rebase`, `pr_maintenance`, and `drift_check` read their own. A
/// backend override that does not resolve refuses with
/// `stage_backend_unavailable`.
pub fn stage_selection_for(
    store: &GlobalSettingsStore,
    ai: &AgenticIntegrations,
    project_key: &str,
    turn_kind: Option<&str>,
) -> Result<Option<StageSelection>, String> {
    stage_selection_with(store, ai, project_key, turn_kind, None)
}

/// [`stage_selection_for`], where `item` holds the stage overrides of a
/// Factory item (FOR-FR-KNKB, FOR-FR-TFKN). A stage that `item` names is read
/// from it; every other stage reads the project stage override.
pub fn stage_selection_with(
    store: &GlobalSettingsStore,
    ai: &AgenticIntegrations,
    project_key: &str,
    turn_kind: Option<&str>,
    item: Option<&std::collections::BTreeMap<String, String>>,
) -> Result<Option<StageSelection>, String> {
    let Some(stage) = stage_of_turn(turn_kind) else {
        return Ok(None);
    };
    let overrides = stored_overrides(store, project_key)?;
    let Some(reference) = item.and_then(|item| item.get(stage)).or_else(|| overrides.get(stage))
    else {
        return Ok(None);
    };
    if let Some(id) = backend_reference(reference) {
        let backends = protocol_backends(store, ai)?;
        return match backends.iter().find(|b| b.id == id && serves_stage(b, stage)) {
            Some(backend) => Ok(Some(StageSelection::Backend {
                backend_id: backend.id.clone(),
                protocol: backend.protocol,
            })),
            None => Err(ERR_STAGE_BACKEND_UNAVAILABLE.into()),
        };
    }
    let records = load_registry(store)?.0;
    let present = vendor_presence(&*ai.secrets);
    Ok(verified_cli(&records, reference, &*ai.probe, &present)
        .then(|| StageSelection::Vendor(reference.clone())))
}

/// GSU-FR-GLVQ: the distinct vendors that the `work` and `review` turns of a
/// run resolve to, for the image preflight. Best effort, as
/// [`resolve_project_vendor`]: a store that cannot be read and a stage that
/// resolves nothing add no vendor.
pub fn resolve_project_stage_vendors<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    project_key: &str,
) -> Vec<String> {
    use tauri::Manager;
    let (Some(store), Some(ai)) =
        (app.try_state::<GlobalSettingsStore>(), app.try_state::<AgenticIntegrations>())
    else {
        return Vec::new();
    };
    let Ok(stages) = get_project_stages_impl(&store, &ai, project_key) else {
        return Vec::new();
    };
    let mut vendors = Vec::new();
    // A protocol backend runs in no vendor image.
    let cli_vendors = [stages.work.vendor, stages.review.vendor]
        .into_iter()
        .flatten()
        .filter(|v| backend_reference(v).is_none());
    for vendor in cli_vendors {
        if !vendors.contains(&vendor) {
            vendors.push(vendor);
        }
    }
    vendors
}

/// AIC-FR-GBLX: one record for the outcome of a stage selection. It names the
/// stage, the vendor and the outcome code, and never an error text of the store.
pub(super) fn log_stage_selection_outcome<S: LogSink + Clone + Send + 'static, T>(
    sink: &S,
    buffer: &'static LogBuffer,
    stage: &str,
    vendor: Option<&str>,
    result: &Result<T, String>,
) {
    // The stage comes from the frontend: a name outside the closed set is
    // logged as `unknown`, never as the text it carried.
    let stage = if AGENT_STAGES.contains(&stage) { stage } else { "unknown" };
    match result {
        Ok(_) => logging::log_info(
            sink,
            buffer,
            &[Domain::Ai],
            "agentic integration selected",
            log_fields! { "scope" => "stage", "stage" => stage, "vendor" => vendor, "outcome" => "ok" },
        ),
        Err(error) => logging::log_warn(
            sink,
            buffer,
            &[Domain::Ai],
            "agentic integration selection refused",
            log_fields! {
                "scope" => "stage",
                "stage" => stage,
                "vendor" => vendor,
                "outcome" => outcome_code(error),
            },
        ),
    }
}
