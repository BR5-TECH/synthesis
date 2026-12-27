//! The command implementations. Each takes its collaborators explicitly, so
//! every rule is testable without a CLI installed or a network.

use super::*;

// ---------------------------------------------------------------------------
// Command implementations
// ---------------------------------------------------------------------------
//
// Each takes its collaborators explicitly rather than reaching for managed
// state, so every one is exercisable without a Tauri runtime. The
// `#[tauri::command]` wrappers below are the only Tauri-aware code here.

/// AIC-FR-02: the registry as the UI sees it. Reads the store, stats each stored
/// path, and probes the keychain for each API record's presence; runs no binary
/// and makes no network request.
pub fn list_integrations_impl(
    store: &GlobalSettingsStore,
    ai: &AgenticIntegrations,
) -> Result<Vec<AgenticIntegration>, String> {
    let (records, active) = load_registry(store)?;
    Ok(integrations_from(&records, active.as_deref(), &*ai.probe, &vendor_presence(&*ai.secrets)))
}

/// AIC-FR-03: locate a candidate binary. Persists nothing, executes nothing, and
/// refuses a vendor that has no binary to find.
pub fn detect_binary_impl(
    ai: &AgenticIntegrations,
    vendor: &str,
) -> Result<DetectedBinary, String> {
    // AIC-FR-03: an id that is not a supported vendor has no binary to find.
    let descriptor = vendor_descriptor(vendor).ok_or(ERR_NOT_A_CLI_INTEGRATION)?;
    let path_var = std::env::var("PATH").ok();
    let home = dirs::home_dir();
    let dirs = detection_directories(path_var.as_deref(), home.as_deref());
    Ok(DetectedBinary { path: detect_in(&dirs, descriptor.executable_names, &*ai.probe) })
}

/// AIC-FR-08: why a model probe gave no models, or `None` where it gave some.
pub(super) fn probe_failure(
    ran: &Result<CliOutput, RunError>,
    no_models: bool,
) -> Option<&'static str> {
    match ran {
        Err(RunError::TimedOut) => Some("timeout"),
        Err(_) => Some("launch_failed"),
        Ok(out) if !out.success => Some("non_zero_exit"),
        Ok(_) if no_models => Some("unreadable_output"),
        Ok(_) => None,
    }
}

/// What a successful verification produced, before it is written.
pub(super) struct VerifiedConfig {
    binary_path: Option<String>,
    path_origin: PathOrigin,
    version: Option<String>,
    models: Vec<ModelOption>,
    models_origin: ModelsOrigin,
}

/// AIC-FR-04 / FR-05 / FR-08: run the binary, confirm it is the vendor it claims
/// to be, and learn its models.
pub(super) fn verify_cli(
    ai: &AgenticIntegrations,
    descriptor: &AgenticVendor,
    path: &str,
) -> Result<VerifiedConfig, String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err(ERR_PATH_EMPTY.into());
    }
    let binary = PathBuf::from(trimmed);

    // Distinguishing a wrong path from a permissions problem is the whole point
    // of AIC-FR-05, and neither is worth spawning a process to discover.
    if !ai.probe.exists(&binary) {
        return Err(ERR_NOT_FOUND.into());
    }
    if !ai.probe.is_executable(&binary) {
        return Err(ERR_NOT_EXECUTABLE.into());
    }

    let output =
        ai.runner.run(&binary, descriptor.version_args, VERIFY_TIMEOUT).map_err(|e| match e {
            RunError::NotFound => ERR_NOT_FOUND.to_string(),
            RunError::NotExecutable => ERR_NOT_EXECUTABLE.to_string(),
            RunError::TimedOut => ERR_TIMED_OUT.to_string(),
            RunError::Failed(_) => ERR_EXECUTION_FAILED.to_string(),
        })?;

    if !identifies_vendor(descriptor, &binary, &output) {
        return Err(ERR_NOT_THE_EXPECTED_CLI.into());
    }

    // AIC-FR-08: the probe is enrichment. It runs after identity is settled and
    // its failure never fails a verification that otherwise succeeded — the
    // model list degrades to the bundled catalog, the verification does not.
    //
    // AIC-FR-TBTH: the probe runs with no credential in its arguments or its
    // environment — the runner passes none.
    let probed = descriptor.model_probe.and_then(|probe| {
        let args = match probe {
            ModelProbe::Lines(args) | ModelProbe::CodexCatalog(args) => args,
        };
        let ran = ai.runner.run(&binary, args, VERIFY_TIMEOUT);
        let models = match &ran {
            Ok(out) if out.success => match probe {
                ModelProbe::Lines(_) => parse_probed_models(out),
                ModelProbe::CodexCatalog(_) => parse_codex_models(out),
            },
            _ => Vec::new(),
        };
        if let Some(cause) = probe_failure(&ran, models.is_empty()) {
            // AIC-FR-08: the kind of failure alone. The probe's output is the
            // CLI's own text and stays out of the log.
            crate::logging::log_warn(
                &crate::logging::Unpublished,
                &crate::logging::BUFFER,
                &[crate::logging::Domain::Ai, crate::logging::Domain::Backend],
                "agentic model probe failed; the bundled catalog is used",
                crate::log_fields! { "vendor" => descriptor.vendor, "cause" => cause },
            );
        }
        Some(models).filter(|models| !models.is_empty())
    });
    let (models, models_origin) = match probed {
        Some(models) => (models, ModelsOrigin::Probed),
        None => (catalog_models(descriptor), ModelsOrigin::Catalog),
    };

    // AIC-FR-07: nothing tells us where the path came from, so we ask the same
    // question detection would. A path the author typed that happens to be the
    // one detection finds *is* the detected path; the distinction only matters
    // for whether a later detection may replace it, and it may not replace one
    // it would have produced anyway.
    let detected = detect_binary_impl(ai, descriptor.vendor)?.path;
    let path_origin = if detected.as_deref() == Some(trimmed) {
        PathOrigin::Detected
    } else {
        PathOrigin::UserSupplied
    };

    Ok(VerifiedConfig {
        binary_path: Some(trimmed.to_string()),
        path_origin,
        version: extract_version(&output),
        models,
        models_origin,
    })
}

/// AIC-FR-06: a successful verification is what commits a configuration. A
/// failure persists nothing.
pub fn verify_integration_impl(
    store: &GlobalSettingsStore,
    ai: &AgenticIntegrations,
    vendor: &str,
    config: &VerifyConfig,
) -> Result<AgenticIntegration, String> {
    let descriptor = vendor_descriptor(vendor).ok_or(ERR_UNKNOWN_VENDOR)?;

    // AIC-FR-25 / AIC-FR-26 / AIC-FR-ISWS: the configuration must be the shape
    // this vendor accepts. Refusing the wrong shape rather than ignoring the
    // surplus field is what keeps a UI bug from silently verifying against a
    // stale value — and what stops a credential meant for one vendor from being
    // handed to another.
    let auth = plan_cli_auth(ai, descriptor, config)?;
    let verified = if auth.gateway.is_some() {
        // AIC-FR-QHLN: every turn runs Claude Code inside Docker, so a
        // gateway verification runs no host binary and asks nothing of the
        // gateway. The stored path is kept as it is.
        VerifiedConfig {
            binary_path: None,
            path_origin: PathOrigin::Unset,
            version: None,
            models: catalog_models(descriptor),
            models_origin: ModelsOrigin::Catalog,
        }
    } else {
        // Everything about the token is settled above, before the binary
        // runs, so a value that is not a token costs neither a process spawn
        // nor a vault round trip (AIC-FR-27, AIC-FR-BXFL).
        verify_cli(ai, descriptor, config.path.as_deref().unwrap_or(""))?
    };
    let plan = Some(auth);
    let supplied_token = plan.as_ref().and_then(|p| p.supplied_token.clone());
    let gateway = plan.as_ref().and_then(|p| p.gateway.as_ref());

    let _guard = ai.write_lock.lock().map_err(|e| format!("agentic registry poisoned: {e}"))?;

    // AIC-FR-06 / AIC-FR-20: the credential reaches the keychain before the
    // registry is touched, so a keychain that refuses cannot leave behind a
    // record describing a credential that was never stored.
    //
    // OpenCode, and Codex in `login_folder` mode, do not touch the credential
    // store even to clear it — doing so would make a locked vault fail a
    // verification that never needed one (AIC-FR-OFEO). A vendor keeping its
    // stored token writes nothing, which is what makes a re-verification leave
    // the token exactly as it was.
    //
    // AIC-FR-28: this is also the atomic replacement. `set` overwrites the
    // vendor's one entry in a single step, so the token that was working is
    // still there until the new one lands and there is no observable moment
    // holding both or neither.
    if let Some(token) = supplied_token.as_deref() {
        ai.secrets.set(vendor, token).map_err(|_| ERR_KEYCHAIN_UNAVAILABLE.to_string())?;
    }
    // AIC-FR-YXAB: the gateway token has a vault entry of its own, and a
    // subscription verification never reaches it.
    if let Some(token) = gateway.and_then(|g| g.supplied_token.as_deref()) {
        ai.secrets
            .set(GATEWAY_SECRET_ID, token)
            .map_err(|_| ERR_KEYCHAIN_UNAVAILABLE.to_string())?;
    }

    let (mut records, active) = load_registry(store)?;
    let index = match records.iter().position(|r| r.vendor == vendor) {
        Some(i) => i,
        None => {
            records.push(AgenticRecord::empty(vendor));
            records.len() - 1
        }
    };
    {
        let record = &mut records[index];
        // AIC-FR-QHLN: a gateway verification keeps the stored path.
        if gateway.is_none() {
            record.binary_path = verified.binary_path;
            record.path_origin = verified.path_origin;
        }
        // A new token brings a new hint; a verification that kept the stored
        // token keeps the hint describing it, because the hint describes what is
        // in the keychain rather than what this call carried.
        match supplied_token.as_deref() {
            // AIC-FR-OFEO / AIC-FR-NGOD: a Codex access token and an API key
            // keep a hint only with eight or more characters, the rule a
            // gateway token follows.
            Some(token) if descriptor.holds_access_token() || descriptor.holds_api_key() => {
                record.masked_hint = gateway_hint(token)
            }
            Some(token) => record.masked_hint = Some(mask_hint(token)),
            None => {}
        }
        if descriptor.holds_access_token() {
            // AIC-FR-UFYH: a successful verification commits the mode.
            record.codex_auth_mode =
                plan.as_ref().map_or(CodexAuthMode::LoginFolder, |p| p.codex_mode);
        }
        if descriptor.requires_oauth_token() {
            // AIC-FR-WNQR / AIC-FR-YXAB / AIC-FR-SXVA.
            record.auth_mode = plan.as_ref().map_or(AuthMode::Subscription, |p| p.claude_mode);
            if let Some(plan) = gateway {
                record.gateway_base_url = Some(plan.base_url.clone());
                record.gateway_token_var = Some(plan.token_var.clone());
                if let Some(token) = plan.supplied_token.as_deref() {
                    record.gateway_masked_hint = gateway_hint(token);
                }
            }
            if let Some(entries) = config.env_vars.as_ref() {
                record.env_vars = entries.clone();
            }
        }
        record.version = verified.version;
        record.verified_at = Some(now_iso8601());
        // AIC-FR-11: a selection the refreshed list no longer offers falls back
        // rather than requesting a model this installation does not have, and
        // the clearing reaches every model selection the record holds — the
        // default and each turn kind's override alike. A selection the refreshed
        // list still offers is kept exactly as it was. The effort selections are
        // untouched: AIC-FR-TPKB decides on read which of them the refreshed
        // models still offer.
        let offered = |id: &str| verified.models.iter().any(|m| m.id == id);
        if let Some(selected) = record.selected_model.clone() {
            if !offered(&selected) {
                record.selected_model = None;
            }
        }
        // Removing rather than nulling: a kind that follows the default is
        // absent from the map, so a dropped override returns that kind to
        // whatever the default now resolves to.
        record.model_overrides.retain(|_, model| offered(model));
        record.models = verified.models;
        record.models_origin = verified.models_origin;
    }

    save_registry(store, ai, records.clone(), active.clone())?;
    integrations_from(&records, active.as_deref(), &*ai.probe, &vendor_presence(&*ai.secrets))
        .into_iter()
        .find(|i| i.vendor == vendor)
        .ok_or_else(|| ERR_UNKNOWN_VENDOR.to_string())
}

/// Shared read-modify-write for the two selection setters.
pub(super) fn update_record<F>(
    store: &GlobalSettingsStore,
    ai: &AgenticIntegrations,
    vendor: &str,
    apply: F,
) -> Result<AgenticIntegration, String>
where
    F: FnOnce(&mut AgenticRecord) -> Result<(), String>,
{
    vendor_descriptor(vendor).ok_or(ERR_UNKNOWN_VENDOR)?;
    let _guard = ai.write_lock.lock().map_err(|e| format!("agentic registry poisoned: {e}"))?;
    let (mut records, active) = load_registry(store)?;
    let index = match records.iter().position(|r| r.vendor == vendor) {
        Some(i) => i,
        None => {
            records.push(AgenticRecord::empty(vendor));
            records.len() - 1
        }
    };
    apply(&mut records[index])?;
    save_registry(store, ai, records.clone(), active.clone())?;
    integrations_from(&records, active.as_deref(), &*ai.probe, &vendor_presence(&*ai.secrets))
        .into_iter()
        .find(|i| i.vendor == vendor)
        .ok_or_else(|| ERR_UNKNOWN_VENDOR.to_string())
}

/// AIC-FR-10: persist the chosen model, for one turn kind or for the record's
/// default.
///
/// A `None` `turn_kind` sets `selected_model`, which every kind falls back to; a
/// named one sets that kind's entry in `model_overrides`. A `None` `model_id`
/// **clears** rather than stores a null: against the default it selects the
/// backend's own, and against a kind it returns that kind to the default. An id
/// absent from the record's current list, and a kind outside the closed set, are
/// each refused, and neither rejection changes anything the record holds.
pub fn set_model_impl(
    store: &GlobalSettingsStore,
    ai: &AgenticIntegrations,
    vendor: &str,
    turn_kind: Option<&str>,
    model_id: Option<&str>,
) -> Result<AgenticIntegration, String> {
    let descriptor = vendor_descriptor(vendor).ok_or(ERR_UNKNOWN_VENDOR)?;
    if let Some(kind) = turn_kind {
        if !TURN_KINDS.contains(&kind) {
            return Err(ERR_UNKNOWN_TURN_KIND.to_string());
        }
    }
    update_record(store, ai, vendor, |record| {
        if let Some(id) = model_id {
            // The record's *current* list, which is the probed one after a
            // verification and the bundled catalog before it — matching what
            // the selector was populated from.
            let available = if record.models.is_empty() {
                catalog_models(descriptor)
            } else {
                record.models.clone()
            };
            if !available.iter().any(|m| m.id == id) {
                return Err(ERR_UNKNOWN_MODEL.to_string());
            }
        }
        match (turn_kind, model_id) {
            (None, id) => record.selected_model = id.map(str::to_string),
            (Some(kind), None) => {
                record.model_overrides.remove(kind);
            }
            (Some(kind), Some(id)) => {
                record.model_overrides.insert(kind.to_string(), id.to_string());
            }
        }
        Ok(())
    })
}

/// AIC-FR-10 / AIC-FR-19: the model a record resolves for one turn kind.
///
/// The kind's own override where it holds one, and `selected_model` otherwise —
/// the same shape `effort_for` reads, and read from a map of its own so that
/// neither selection can move the other.
pub(super) fn model_for(record: &AgenticRecord, turn_kind: Option<&str>) -> Option<String> {
    turn_kind
        .and_then(|kind| record.model_overrides.get(kind).cloned())
        .or_else(|| record.selected_model.clone())
}

/// AIC-FR-10: persist the chosen reasoning effort, for one turn kind or for the
/// record's default.
///
/// A `None` `turn_kind` sets `selected_effort`, which every kind falls back to;
/// a named one sets that kind's override. A `None` `effort_id` **clears** rather
/// than stores a null: against the default it selects the backend's own, and
/// against a kind it returns that kind to the default. An id that AIC-FR-SFMS
/// does not offer for the selection's effective model, and a kind outside the
/// closed set, are each refused.
pub fn set_effort_impl(
    store: &GlobalSettingsStore,
    ai: &AgenticIntegrations,
    vendor: &str,
    turn_kind: Option<&str>,
    effort_id: Option<&str>,
) -> Result<AgenticIntegration, String> {
    let descriptor = vendor_descriptor(vendor).ok_or(ERR_UNKNOWN_VENDOR)?;
    if let Some(kind) = turn_kind {
        if !TURN_KINDS.contains(&kind) {
            return Err(ERR_UNKNOWN_TURN_KIND.to_string());
        }
    }
    update_record(store, ai, vendor, |record| {
        if let Some(id) = effort_id {
            if !effort_offered(descriptor, record, turn_kind, id) {
                return Err(ERR_UNKNOWN_EFFORT.to_string());
            }
        }
        match (turn_kind, effort_id) {
            (None, id) => record.selected_effort = id.map(str::to_string),
            (Some(kind), None) => {
                record.effort_overrides.remove(kind);
            }
            (Some(kind), Some(id)) => {
                record.effort_overrides.insert(kind.to_string(), id.to_string());
            }
        }
        Ok(())
    })
}

/// AIC-FR-12: record the user-global active integration. At most one is ever
/// recorded — activating one clears any other.
pub fn set_active_impl(
    store: &GlobalSettingsStore,
    ai: &AgenticIntegrations,
    vendor: &str,
) -> Result<Vec<AgenticIntegration>, String> {
    let descriptor = vendor_descriptor(vendor).ok_or(ERR_UNKNOWN_VENDOR)?;
    let _guard = ai.write_lock.lock().map_err(|e| format!("agentic registry poisoned: {e}"))?;
    let (records, _) = load_registry(store)?;
    let present = vendor_presence(&*ai.secrets);
    let verified = records.iter().any(|r| {
        r.vendor == vendor
            && state_of(r, descriptor, &*ai.probe, key_presence(&present, r, descriptor))
                == IntegrationState::Verified
    });
    if !verified {
        return Err(ERR_NOT_VERIFIED.into());
    }
    save_registry(store, ai, records.clone(), Some(vendor.to_string()))?;
    Ok(integrations_from(&records, Some(vendor), &*ai.probe, &present))
}

/// AIC-FR-14: return a vendor to `unconfigured`, deleting the vault entry of
/// every credential the vendor holds — both of Claude Code's tokens, Codex's
/// access token, or Mistral Vibe's API key — as part of the same operation. The
/// record goes with it, so Codex returns to `login_folder`. Idempotent. A cleared vendor that was
/// active leaves nothing active; a project override naming it is left recorded
/// and stops resolving.
pub fn clear_integration_impl(
    store: &GlobalSettingsStore,
    ai: &AgenticIntegrations,
    vendor: &str,
) -> Result<Vec<AgenticIntegration>, String> {
    let descriptor = vendor_descriptor(vendor).ok_or(ERR_UNKNOWN_VENDOR)?;
    let _guard = ai.write_lock.lock().map_err(|e| format!("agentic registry poisoned: {e}"))?;
    // The delete comes first, for the same reason the write does in
    // verification: a keychain that refuses must leave the registry untouched
    // rather than dropping the record and stranding the credential (AIC-FR-24).
    // `delete` succeeds on an entry that is not there, which is what makes
    // clearing idempotent.
    if descriptor.holds_credential() {
        ai.secrets.delete(vendor).map_err(|_| ERR_KEYCHAIN_UNAVAILABLE.to_string())?;
    }
    // AIC-FR-14: Claude Code's gateway token goes with its OAuth token.
    if descriptor.requires_oauth_token() {
        ai.secrets.delete(GATEWAY_SECRET_ID).map_err(|_| ERR_KEYCHAIN_UNAVAILABLE.to_string())?;
    }
    let (mut records, active) = load_registry(store)?;
    records.retain(|r| r.vendor != vendor);
    let active = match active {
        Some(a) if a == vendor => None,
        other => other,
    };
    save_registry(store, ai, records.clone(), active.clone())?;
    Ok(integrations_from(&records, active.as_deref(), &*ai.probe, &vendor_presence(&*ai.secrets)))
}

/// AIC-FR-32: one migration candidate per vendor whose credential an earlier
/// keyring layout stored.
///
/// No candidate is supplied for Codex, Mistral Vibe, or OpenCode: no earlier
/// layout stored the Codex access token or the API key, and OpenCode holds no credential here
/// (`ASV-application-secret-vault.md` ASV-FR-20). For every other vendor that
/// holds one a candidate is supplied whether
/// or not the vault already holds that credential, because which credentials
/// are adopted and which legacy entries are deleted is the vault's decision
/// (ASV-FR-21, ASV-FR-25).
pub fn migration_candidates(records: &[AgenticRecord]) -> Vec<crate::secret_vault::Candidate> {
    records
        .iter()
        .filter(|record| {
            vendor_descriptor(&record.vendor).is_some_and(|d| d.had_legacy_credential())
        })
        .map(|record| crate::secret_vault::Candidate {
            legacy_service: LEGACY_KEYCHAIN_SERVICE.to_string(),
            legacy_account: record.vendor.clone(),
            path: crate::secret_vault::path(&["agentic", "vendors", &record.vendor]),
        })
        .collect()
}

/// AIC-FR-16: how the open project resolves an integration right now.
pub fn get_project_impl(
    store: &GlobalSettingsStore,
    ai: &AgenticIntegrations,
    project_key: &str,
) -> Result<ProjectAgenticIntegration, String> {
    let (records, active) = load_registry(store)?;
    // An empty key is "no project open" (`ProjectState::slot_key`), whose slot is
    // the shared default one — an override read from there would belong to no
    // project in particular.
    let override_vendor =
        if project_key.is_empty() { None } else { store.load_agentic_override(project_key)? };
    Ok(resolve_project(
        &records,
        active.as_deref(),
        override_vendor.as_deref(),
        &*ai.probe,
        &vendor_presence(&*ai.secrets),
    ))
}

/// AIC-FR-17 / FR-18: record (or clear) the open project's override. A vendor
/// that is not currently verified is refused, so an override can only ever name
/// an integration the author has already made work.
pub fn set_project_impl(
    store: &GlobalSettingsStore,
    ai: &AgenticIntegrations,
    project_key: &str,
    vendor: Option<&str>,
) -> Result<ProjectAgenticIntegration, String> {
    if project_key.is_empty() {
        return Err(ERR_NO_PROJECT.into());
    }
    match vendor {
        None => store.clear_agentic_override(project_key)?,
        Some(vendor) => {
            let descriptor = vendor_descriptor(vendor).ok_or(ERR_UNKNOWN_VENDOR)?;
            let (records, _) = load_registry(store)?;
            let present = vendor_presence(&*ai.secrets);
            let verified = records.iter().any(|r| {
                r.vendor == vendor
                    && state_of(r, descriptor, &*ai.probe, key_presence(&present, r, descriptor))
                        == IntegrationState::Verified
            });
            if !verified {
                return Err(ERR_NOT_VERIFIED.into());
            }
            store.save_agentic_override(project_key, vendor)?;
        }
    }
    get_project_impl(store, ai, project_key)
}

/// AIC-FR-19: the single read path for an actual invocation.
///
/// Deliberately **not** a `#[tauri::command]`: it is not registered in
/// `generate_handler!`, so no frontend `invoke` can reach it. The features that
/// drive an agent call this; nothing calls it today.
///
/// It refuses with the same typed distinction `get_project_agentic_integration`
/// reports rather than returning an invocation when the project resolves no
/// integration — so a caller can route "nothing configured" to Global settings
/// and "nothing chosen" to the choice itself.
#[allow(dead_code)]
pub fn resolve_agentic_invocation(
    store: &GlobalSettingsStore,
    ai: &AgenticIntegrations,
    project_key: &str,
    turn_kind: Option<&str>,
) -> Result<AgenticInvocation, String> {
    resolve_agentic_invocation_with(store, ai, project_key, turn_kind, None)
}

/// [`resolve_agentic_invocation`], where `overrides` are the stage overrides
/// of a Factory item (FOR-FR-KNKB, FOR-FR-TFKN). A stage they name is read
/// from them in place of the project stage override.
pub fn resolve_agentic_invocation_with(
    store: &GlobalSettingsStore,
    ai: &AgenticIntegrations,
    project_key: &str,
    turn_kind: Option<&str>,
    overrides: Option<&std::collections::BTreeMap<String, String>>,
) -> Result<AgenticInvocation, String> {
    // AIC-FR-ZTTQ: a `work` or `review` turn asks its stage override first. A
    // stage that resolves no verified vendor falls to the project's own
    // resolution.
    let stage_vendor = match stage_selection_with(store, ai, project_key, turn_kind, overrides)? {
        Some(StageSelection::Backend { backend_id, protocol }) => {
            // AIC-FR-19: a backend resolves to its id and its protocol, with no
            // model and no effort.
            return Ok(AgenticInvocation::Protocol { backend_id, protocol });
        }
        Some(StageSelection::Vendor(vendor)) => Some(vendor),
        None => None,
    };
    resolve_invocation(store, ai, project_key, turn_kind, stage_vendor)
}

/// AIC-FR-16, AIC-FR-10: the invocation of the project's own integration, with
/// the selections it holds for `turn_kind`, and no graduation stage override.
/// For a caller that is not a graduation turn but reads the `work` selections,
/// such as the interactive terminal.
pub fn resolve_project_agentic_invocation(
    store: &GlobalSettingsStore,
    ai: &AgenticIntegrations,
    project_key: &str,
    turn_kind: Option<&str>,
) -> Result<AgenticInvocation, String> {
    resolve_invocation(store, ai, project_key, turn_kind, None)
}

fn resolve_invocation(
    store: &GlobalSettingsStore,
    ai: &AgenticIntegrations,
    project_key: &str,
    turn_kind: Option<&str>,
    stage_vendor: Option<String>,
) -> Result<AgenticInvocation, String> {
    let vendor = match stage_vendor {
        Some(vendor) => vendor,
        None => {
            let resolved = get_project_impl(store, ai, project_key)?;
            match (resolved.resolution, resolved.vendor) {
                (ProjectResolution::NoneConfigured, _) => return Err(ERR_NONE_CONFIGURED.into()),
                (ProjectResolution::NoneSelected, _) => return Err(ERR_NONE_SELECTED.into()),
                (_, Some(vendor)) => vendor,
                // `override_unavailable` with nothing active: the project names an
                // integration that no longer works and there is no fallback.
                (_, None) => return Err(ERR_NONE_SELECTED.into()),
            }
        }
    };
    let descriptor = vendor_descriptor(&vendor).ok_or(ERR_NONE_SELECTED)?;
    let (records, _) = load_registry(store)?;
    let record = records.iter().find(|r| r.vendor == vendor).ok_or(ERR_NONE_SELECTED)?;

    // AIC-FR-30 / AIC-FR-QHLN: the executor never runs the stored path, so
    // Claude Code in gateway mode resolves with none.
    let gateway_mode =
        descriptor.requires_oauth_token() && record.auth_mode == AuthMode::CustomGateway;
    let binary_path = if gateway_mode {
        String::new()
    } else {
        record.binary_path.clone().filter(|p| !p.is_empty()).ok_or(ERR_NONE_SELECTED)?
    };
    // AIC-FR-29: a CLI invocation is a path, a model, and an effort. No token
    // is read here and none is carried out.
    Ok(AgenticInvocation::Cli {
        vendor,
        binary_path,
        model_id: model_for(record, turn_kind),
        // AIC-FR-TPKB: a stored effort the model does not offer is read as
        // absent, so the run takes the backend default.
        effort_id: effort_for(descriptor, record, turn_kind),
    })
}
