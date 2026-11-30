//! The graduation stage overrides of the open project (AIC-FR-HOCA to
//! AIC-FR-ZTTQ).
//!
//! A project can let one agentic CLI do the `work` stage of a graduation run
//! and another one do the `review` stage. Each stage override names a vendor
//! or is unset. An unset stage, and a stage whose vendor no longer verifies,
//! follow the project's own integration (AIC-FR-16). The model and the effort
//! always come from the record of the vendor that runs the turn (AIC-FR-10),
//! so a stage override carries neither.

use super::*;

/// AIC-FR-HOCA: the two stages a project can override, in the order the UI
/// shows them.
pub const GRADUATION_STAGES: [&str; 2] = ["work", "review"];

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

/// AIC-FR-TYCZ: the answer of `get_project_agentic_stage_integrations`.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct ProjectAgenticStageIntegrations {
    pub work: StageIntegration,
    pub review: StageIntegration,
    /// The verified CLI-kind vendors, in catalog order.
    pub choosable: Vec<String>,
}

/// True when `vendor` is a CLI-kind integration that verifies now.
fn verified_cli(
    records: &[AgenticRecord],
    vendor: &str,
    probe: &dyn FileProbe,
    present: &KeyPresence,
) -> bool {
    let Some(descriptor) = vendor_descriptor(vendor) else {
        return false;
    };
    descriptor.kind == VendorKind::Cli
        && records.iter().any(|r| {
            r.vendor == vendor
                && state_of(r, descriptor, probe, key_presence(present, r, descriptor))
                    == IntegrationState::Verified
        })
}

/// AIC-FR-TYCZ: resolve one stage against the project's own resolution. Pure.
pub fn resolve_stage(
    project: &ProjectAgenticIntegration,
    stage_override: Option<&str>,
    is_verified_cli: impl Fn(&str) -> bool,
) -> StageIntegration {
    match stage_override {
        Some(vendor) if is_verified_cli(vendor) => StageIntegration {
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
    let (records, _) = store.load_agentic_registry()?;
    let present = vendor_presence(&*ai.secrets);
    let is_verified = |vendor: &str| verified_cli(&records, vendor, &*ai.probe, &present);
    let stage =
        |name: &str| resolve_stage(&project, overrides.get(name).map(String::as_str), is_verified);
    Ok(ProjectAgenticStageIntegrations {
        work: stage("work"),
        review: stage("review"),
        choosable: VENDORS
            .iter()
            .filter(|v| is_verified(v.vendor))
            .map(|v| v.vendor.to_string())
            .collect(),
    })
}

/// AIC-FR-STRK: record or clear the override of one stage. The other stage and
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
    if !GRADUATION_STAGES.contains(&stage) {
        return Err(ERR_UNKNOWN_STAGE.into());
    }
    if let Some(vendor) = vendor {
        vendor_descriptor(vendor).ok_or(ERR_UNKNOWN_VENDOR)?;
        let (records, _) = store.load_agentic_registry()?;
        let present = vendor_presence(&*ai.secrets);
        if !verified_cli(&records, vendor, &*ai.probe, &present) {
            return Err(ERR_NOT_VERIFIED.into());
        }
    }
    store.save_agentic_stage_override(project_key, stage, vendor)?;
    get_project_stages_impl(store, ai, project_key)
}

/// AIC-FR-ZTTQ: the vendor a stage override selects for `turn_kind`, or `None`
/// when the project's own resolution applies. Only `work` and `review` read a
/// stage override; every other kind and a null kind answer `None`.
pub fn stage_vendor_for(
    store: &GlobalSettingsStore,
    ai: &AgenticIntegrations,
    project_key: &str,
    turn_kind: Option<&str>,
) -> Result<Option<String>, String> {
    let Some(stage) = turn_kind.filter(|kind| GRADUATION_STAGES.contains(kind)) else {
        return Ok(None);
    };
    let overrides = stored_overrides(store, project_key)?;
    let Some(vendor) = overrides.get(stage) else {
        return Ok(None);
    };
    let (records, _) = store.load_agentic_registry()?;
    let present = vendor_presence(&*ai.secrets);
    Ok(verified_cli(&records, vendor, &*ai.probe, &present).then(|| vendor.clone()))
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
    for vendor in [stages.work.vendor, stages.review.vendor].into_iter().flatten() {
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
    let stage = if GRADUATION_STAGES.contains(&stage) { stage } else { "unknown" };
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
