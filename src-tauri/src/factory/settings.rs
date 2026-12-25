//! The Factory settings of the open project (`FOR-factory-orchestrator.md`
//! FOR-FR-KQRA): `get_factory_settings()` and `set_factory_settings(settings)`.
//!
//! The record and its validation are `PSS-project-settings-storage.md`'s
//! (PSS-FR-MOQI to PSS-FR-PSOP, in `crate::project_settings::factory_settings`).
//! This module gives the author's surface the part of the record that it
//! edits. `set_factory_settings` stores the HLD files, the components, the role
//! slots, and the proof setting. The autonomy levels belong to
//! `set_factory_autonomy` (FOR-FR-MSQP), and the limits to `set_factory_limit`
//! (SPL-FR-OPOU), so a settings save carries them through unchanged.

use std::time::Instant;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Runtime};

use crate::fs::RootFs;
use crate::logging::{log_info, log_warn, Domain, LogBuffer};
use crate::project::OpenProject as _;
use crate::project_scope::events::EmitToProject as _;
use crate::project_settings::factory_settings::{
    load_factory_settings_from, save_factory_settings_to, AutonomyLevel, Component,
    FactorySaveError, FactorySettingsRecord, ItemAutonomy, MergeRule, RoleSlots,
};

use super::FactoryError;

/// FOR contract surface `FactorySettings`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FactorySettings {
    /// HLI-FR-MNWL: `None` is unset, and the HLD is `docs/HLD.md` then.
    #[serde(default)]
    pub hld_paths: Option<Vec<String>>,
    #[serde(default)]
    pub components: Vec<Component>,
    #[serde(default)]
    pub roles: RoleSlots,
    #[serde(default = "default_proof")]
    pub proof_of_delivery: bool,
    /// Read only here: `set_factory_autonomy` writes it (FOR-FR-MSQP).
    #[serde(default)]
    pub autonomy: AutonomyLevel,
    /// Read only here: `set_factory_autonomy` writes it (FOR-FR-MSQP).
    #[serde(default)]
    pub item_autonomy: Vec<ItemAutonomy>,
    /// Read only here: `set_factory_merge_rule` writes it (FMR-FR-FJRP).
    #[serde(default)]
    pub merge_rule: MergeRule,
}

fn default_proof() -> bool {
    true
}

impl From<&FactorySettingsRecord> for FactorySettings {
    fn from(record: &FactorySettingsRecord) -> Self {
        Self {
            hld_paths: record.hld_paths.clone(),
            components: record.components.clone(),
            roles: record.roles.clone(),
            proof_of_delivery: record.proof_of_delivery,
            autonomy: record.autonomy,
            item_autonomy: record.item_autonomy.clone(),
            merge_rule: record.merge_rule,
        }
    }
}

/// FOR-FR-AXZY: the root of the open project, or `no_project_open`.
pub fn project_root<R: Runtime>(app: &AppHandle<R>) -> Result<RootFs, FactoryError> {
    app.open_project_state()
        .and_then(|p| p.require_root().ok())
        .ok_or_else(FactoryError::no_project)
}

/// FOR-FR-KQRA: the stored record of `root`, with defaults applied.
pub fn read_record(root: &RootFs) -> Result<FactorySettingsRecord, FactoryError> {
    load_factory_settings_from(root).map_err(|e| FactoryError::store(&e))
}

/// FOR-FR-KQRA: store the editable part of `settings` in the record of
/// `root`, and return the stored settings and whether the HLD files or the
/// components changed (HLI-FR-LDDU). The autonomy levels and the limits are
/// carried through. A value that is not valid refuses the save whole
/// (PSS-FR-YIKN).
pub fn write_settings(
    root: &RootFs,
    settings: &FactorySettings,
) -> Result<(FactorySettings, bool), FactoryError> {
    let stored = read_record(root)?;
    let record = FactorySettingsRecord {
        hld_paths: settings.hld_paths.clone(),
        components: settings.components.clone(),
        roles: settings.roles.clone(),
        proof_of_delivery: settings.proof_of_delivery,
        ..stored.clone()
    };
    save_factory_settings_to(root, &record).map_err(|e| match e {
        FactorySaveError::Invalid(refusal) => {
            FactoryError::settings_invalid(refusal.key, refusal.message)
        }
        FactorySaveError::Store(cause) => FactoryError::store(&cause),
    })?;
    let written = read_record(root)?;
    let hld_changed =
        written.hld_paths != stored.hld_paths || written.components != stored.components;
    Ok((FactorySettings::from(&written), hld_changed))
}

/// FOR-FR-HWEL: log a refusal and return it.
fn refuse<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    operation: &str,
    started: Instant,
    error: FactoryError,
) -> FactoryError {
    log_warn(
        app,
        buffer,
        &[Domain::Backend],
        "factory operation refused",
        crate::log_fields! {
            "operation" => operation,
            "code" => &error.code,
            "key" => error.key.clone().unwrap_or_default(),
            "ms" => started.elapsed().as_millis() as u64,
        },
    );
    error
}

/// FOR-FR-KQRA: `get_factory_settings()` on the calling thread.
pub fn get_settings_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
) -> Result<FactorySettings, FactoryError> {
    let started = Instant::now();
    let op = "get_factory_settings";
    let root = project_root(app).map_err(|e| refuse(app, buffer, op, started, e))?;
    let record = read_record(&root).map_err(|e| refuse(app, buffer, op, started, e))?;
    Ok(FactorySettings::from(&record))
}

/// FOR-FR-KQRA, HLI-FR-LDDU: `set_factory_settings(settings)` on the calling
/// thread. A change of the HLD files or the components emits
/// `"hld index changed"`.
pub fn set_settings_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    settings: FactorySettings,
) -> Result<FactorySettings, FactoryError> {
    let started = Instant::now();
    let op = "set_factory_settings";
    log_info(app, buffer, &[Domain::Backend], "factory settings write started", Default::default());
    let root = project_root(app).map_err(|e| refuse(app, buffer, op, started, e))?;
    let (stored, hld_changed) =
        write_settings(&root, &settings).map_err(|e| refuse(app, buffer, op, started, e))?;
    log_info(
        app,
        buffer,
        &[Domain::Backend],
        "factory settings saved",
        crate::log_fields! {
            "hld_paths" => stored.hld_paths.as_ref().map(|p| p.len() as i64).unwrap_or(-1),
            "components" => stored.components.len(),
            "hld_changed" => hld_changed,
            "ms" => started.elapsed().as_millis() as u64,
        },
    );
    if hld_changed {
        let _ = app.emit_project(super::hld::HLD_INDEX_CHANGED, serde_json::json!({}));
    }
    Ok(stored)
}
