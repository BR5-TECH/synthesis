//! The Factory settings of the open project (`FOR-factory-orchestrator.md`
//! FOR-FR-KQRA): `get_factory_settings()` and `set_factory_settings(settings)`.
//!
//! The record and its validation are `PSS-project-settings-storage.md`'s
//! (PSS-FR-MOQI to PSS-FR-PSOP, in `crate::project_settings::factory_settings`).
//! This module gives the author's surface the part of the record that it
//! edits. `set_factory_settings` stores the HLD files, the components, the role
//! slots, the proof setting, and the wake-up of the Maintainer. The autonomy levels belong to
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

use super::orchestrator::store::lock_for;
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
    /// MNT-FR-RWWD: the Maintainer wakes on events.
    #[serde(default)]
    pub maintainer_acts: bool,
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
            maintainer_acts: record.maintainer_acts,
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

/// PSS-FR-YIKN: read the record of `root`, change it, and store it, under one
/// lock. Two changes at the same time each keep what the other one stored. A
/// change that returns an error writes nothing.
pub fn change_record<T>(
    root: &RootFs,
    change: impl FnOnce(&mut FactorySettingsRecord) -> Result<T, FactoryError>,
) -> Result<T, FactoryError> {
    let lock = lock_for(&format!("settings:{}", root.path().display()));
    let _held = lock.lock().unwrap_or_else(|p| p.into_inner());
    let mut record = read_record(root)?;
    let out = change(&mut record)?;
    save_factory_settings_to(root, &record).map_err(|e| match e {
        FactorySaveError::Invalid(r) => FactoryError::settings_invalid(r.key, r.message),
        FactorySaveError::Store(cause) => FactoryError::store(&cause),
    })?;
    Ok(out)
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
    let stored = change_record(root, |record| {
        let stored = record.clone();
        record.hld_paths = settings.hld_paths.clone();
        record.components = settings.components.clone();
        record.roles = settings.roles.clone();
        record.proof_of_delivery = settings.proof_of_delivery;
        record.maintainer_acts = settings.maintainer_acts;
        Ok(stored)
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

/// CDT-FR-LSHO: put `path` at the end of the HLD files of the open project, where
/// it is not one of them already. The files that stand without a setting stay
/// (HLI-FR-MNWL).
pub fn add_hld_file<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    path: &str,
) -> Result<(), FactoryError> {
    let started = Instant::now();
    let op = "add_hld_file";
    let root = project_root(app).map_err(|e| refuse(app, buffer, op, started, e))?;
    let count = change_record(&root, |record| {
        let mut files = super::hld::index::hld_paths(&root, record);
        if !files.iter().any(|file| file == path) {
            files.push(path.to_string());
            record.hld_paths = Some(files.clone());
        }
        Ok(files.len())
    })
    .map_err(|e| refuse(app, buffer, op, started, e))?;
    log_info(
        app,
        buffer,
        &[Domain::Backend],
        "hld file added",
        crate::log_fields! { "hld_paths" => count },
    );
    let _ = app.emit_project(super::hld::HLD_INDEX_CHANGED, serde_json::json!({}));
    super::orchestrator::recompute::schedule(app);
    Ok(())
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
            "maintainer_acts" => stored.maintainer_acts,
            "ms" => started.elapsed().as_millis() as u64,
        },
    );
    if hld_changed {
        let _ = app.emit_project(super::hld::HLD_INDEX_CHANGED, serde_json::json!({}));
    }
    // MNT-FR-CDWI: a change of the setting takes effect at once.
    super::orchestrator::recompute::schedule(app);
    Ok(stored)
}
