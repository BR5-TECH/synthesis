//! The commands of `CPV-compute-providers.md` ("Contract surface"), and the
//! timer that keeps the held VMs (CPV-FR-HBEA, CPV-FR-DEST, CPV-FR-ORPH).

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Runtime, State};

use super::ledger::Ledger;
use super::manager::{ComputeManager, SshConnector};
use super::provider::PriceQuote;
use super::registry::{
    ProviderInput, ProviderRecord, ProviderView, Registry, MACHINE_SECRETS, PROVIDER_SECRETS,
};
use super::shell::{capture, Input};
use super::ssh;
use super::{
    ComputeError, ERR_HOST_KEY_UNCONFIRMED, ERR_PROVIDER_INVALID, ERR_PROVIDER_IN_USE, ERR_STORE,
};
use crate::global_settings::GlobalSettingsStore;
use crate::logging::{self, Domain, BUFFER};
use crate::secret_vault::{self, VaultSecrets};

/// CPV-FR-HBEA: the period of the heartbeat and of the expiry check.
const TICK: Duration = Duration::from_secs(60);

pub const CHANGED_EVENT: &str = "compute-changed";
pub const ORPHANS_EVENT: &str = "compute-orphans-found";

/// The compute state of the application: one manager, made on first use.
#[derive(Default)]
pub struct ComputeState {
    manager: OnceLock<Arc<ComputeManager>>,
}

fn production() -> ComputeManager {
    let ledger = crate::fs::app_data_dir()
        .map_err(|error| ComputeError::new(ERR_STORE, error.to_string()))
        .and_then(|dir| Ledger::open(&dir))
        .unwrap_or_else(|error| {
            logging::log_error(
                &logging::Unpublished,
                &BUFFER,
                &[Domain::Backend],
                "compute ledger is not durable",
                crate::log_fields! { "error" => error.code },
            );
            Ledger::in_memory()
        });
    let vault = secret_vault::global();
    ComputeManager::new(
        Arc::new(ledger),
        Registry::new(Arc::new(VaultSecrets::new(vault.clone(), PROVIDER_SECRETS))),
        Arc::new(VaultSecrets::new(vault, MACHINE_SECRETS)),
        Arc::new(SshConnector),
    )
}

impl ComputeState {
    /// A state over a manager that a test made.
    pub fn with(manager: Arc<ComputeManager>) -> Self {
        let state = Self::default();
        let _ = state.manager.set(manager);
        state
    }

    pub fn manager(&self) -> Arc<ComputeManager> {
        self.manager.get_or_init(|| Arc::new(production())).clone()
    }
}

/// The manager of the application.
pub fn manager<R: Runtime, M: Manager<R>>(app: &M) -> Option<Arc<ComputeManager>> {
    app.try_state::<ComputeState>().map(|state| state.manager())
}

pub(crate) fn announce<R: Runtime>(app: &AppHandle<R>) {
    let _ = app.emit(CHANGED_EVENT, ());
}

/// What the connection test found (CPV-FR-TSSH, CPV-FR-THTZ).
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderTest {
    /// The host key of an `ssh` provider.
    pub fingerprint: Option<String>,
    /// The author confirmed this host key already.
    pub confirmed: bool,
    pub system: Option<String>,
    /// The tools the host lacks.
    pub missing: Vec<String>,
    /// The hourly price of a `hetzner` provider.
    pub price: Option<PriceQuote>,
}

pub async fn test_provider(
    manager: &ComputeManager,
    provider: &ProviderRecord,
) -> Result<ProviderTest, ComputeError> {
    if provider.kind.provisions() {
        let adapter = manager.registry.adapter(provider)?;
        let price = tokio::task::spawn_blocking(move || adapter.quote())
            .await
            .map_err(|_| ComputeError::new(ERR_PROVIDER_INVALID, "The vendor did not answer."))??;
        return Ok(ProviderTest { price: Some(price), ..Default::default() });
    }
    let target = manager.host_target(provider)?;
    let shell = match ssh::connect(&target).await {
        Ok(shell) => shell,
        // CPV-FR-HKEY: nothing runs before the author confirms the key.
        Err((error, Some(fingerprint))) if error.code == ERR_HOST_KEY_UNCONFIRMED => {
            return Ok(ProviderTest { fingerprint: Some(fingerprint), ..Default::default() });
        }
        Err((error, _)) => return Err(error),
    };
    let system = capture(&shell, "uname -sr", Input::None).await?.text().trim().to_string();
    let missing = crate::tools::agent_exec::remote::prepare::missing_tools(&shell).await?;
    Ok(ProviderTest {
        fingerprint: provider.host_fingerprint.clone(),
        confirmed: true,
        system: Some(system),
        missing,
        price: None,
    })
}

/// One held VM, as the settings show it.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MachineView {
    pub id: String,
    pub provider_id: String,
    pub provider_label: String,
    /// The project folder name and the stream of the VM.
    pub project_name: String,
    pub stream_name: String,
    pub address: Option<String>,
    pub ready: bool,
    pub hourly: f64,
    pub currency: String,
    pub created_at_ms: u64,
    /// When it ends if no turn starts again.
    pub expires_at_ms: u64,
}

pub fn machine_views(manager: &ComputeManager, providers: &[ProviderRecord]) -> Vec<MachineView> {
    manager
        .ledger
        .read()
        .machines
        .into_iter()
        .map(|machine| MachineView {
            expires_at_ms: manager.ends_at_ms(&machine),
            provider_label: providers
                .iter()
                .find(|p| p.id == machine.provider_id)
                .map(|p| p.label.clone())
                .unwrap_or_default(),
            id: machine.id,
            provider_id: machine.provider_id,
            project_name: std::path::Path::new(&machine.project_key)
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
            stream_name: machine.stream_name,
            address: machine.address,
            ready: machine.ready,
            hourly: machine.hourly,
            currency: machine.currency,
            created_at_ms: machine.created_at_ms,
        })
        .collect()
}

/// A labelled VM with no record (CPV-FR-ORPH).
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OrphanView {
    pub provider_id: String,
    pub provider_label: String,
    pub vendor_id: String,
    pub name: String,
    pub address: Option<String>,
    pub created_at: Option<String>,
}

pub async fn orphan_views(
    manager: &ComputeManager,
    providers: &[ProviderRecord],
) -> Vec<OrphanView> {
    manager
        .orphans(providers)
        .await
        .into_iter()
        .map(|(provider, machine)| OrphanView {
            provider_id: provider.id,
            provider_label: provider.label,
            vendor_id: machine.vendor_id,
            name: machine.name,
            address: machine.address,
            created_at: machine.created_at,
        })
        .collect()
}

/// CPV-FR-DELP: a VM that the application holds needs its provider. A new
/// token can belong to another vendor project, which holds no such VM, so the
/// record of a VM that costs money would be lost.
pub fn save_provider(
    manager: &ComputeManager,
    settings: &GlobalSettingsStore,
    input: ProviderInput,
) -> Result<ProviderRecord, ComputeError> {
    let new_token = input.kind.provisions()
        && input.secret.as_deref().is_some_and(|secret| !secret.trim().is_empty());
    let held = |id: &String| manager.ledger.read().machines.iter().any(|m| &m.provider_id == id);
    if new_token && input.id.as_ref().is_some_and(held) {
        return Err(ComputeError::new(
            ERR_PROVIDER_IN_USE,
            "The application holds a VM of this provider. Destroy the VM before you change the token.",
        ));
    }
    manager.registry.save(settings, input)
}

/// CPV-FR-DELP.
pub fn remove_provider(
    manager: &ComputeManager,
    settings: &GlobalSettingsStore,
    id: &str,
) -> Result<(), ComputeError> {
    let ledger = manager.ledger.read();
    if ledger.machines.iter().any(|m| m.provider_id == id) {
        return Err(ComputeError::new(
            ERR_PROVIDER_IN_USE,
            "The application holds a VM of this provider. Destroy the VM first.",
        ));
    }
    if ledger.sessions.iter().any(|s| s.provider_id == id && !s.lost && s.holds_edits()) {
        return Err(ComputeError::new(
            ERR_PROVIDER_IN_USE,
            "A run has edits on a machine of this provider. Continue or discard the run first.",
        ));
    }
    manager.registry.remove(settings, id)
}

fn providers<R: Runtime>(
    app: &AppHandle<R>,
    manager: &ComputeManager,
) -> Result<Vec<ProviderRecord>, ComputeError> {
    manager.registry.list(&app.state::<GlobalSettingsStore>())
}

fn log_outcome<R: Runtime, T>(app: &AppHandle<R>, action: &str, outcome: &Result<T, ComputeError>) {
    let code = outcome.as_ref().err().map_or("ok", |error| error.code);
    logging::log_info(
        app,
        &BUFFER,
        &[Domain::Backend, Domain::Remote],
        "compute command",
        crate::log_fields! { "action" => action, "outcome" => code },
    );
}

/// The answer of a command: the code and the sentence.
fn answer<R: Runtime, T>(
    app: &AppHandle<R>,
    action: &str,
    outcome: Result<T, ComputeError>,
) -> Result<T, String> {
    log_outcome(app, action, &outcome);
    outcome.map_err(|error| error.wire())
}

#[tauri::command]
pub async fn list_compute_providers<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, ComputeState>,
) -> Result<Vec<ProviderView>, String> {
    let listed = providers(&app, &state.manager()).map_err(|error| error.wire())?;
    Ok(listed.into_iter().map(ProviderView::from).collect())
}

#[tauri::command]
pub async fn save_compute_provider<R: Runtime>(
    provider: ProviderInput,
    app: AppHandle<R>,
    state: State<'_, ComputeState>,
) -> Result<ProviderView, String> {
    let manager = state.manager();
    let saved = save_provider(&manager, &app.state::<GlobalSettingsStore>(), provider);
    if saved.is_ok() {
        announce(&app);
    }
    answer(&app, "save_provider", saved.map(ProviderView::from))
}

#[tauri::command]
pub async fn remove_compute_provider<R: Runtime>(
    id: String,
    app: AppHandle<R>,
    state: State<'_, ComputeState>,
) -> Result<(), String> {
    let removed = remove_provider(&state.manager(), &app.state::<GlobalSettingsStore>(), &id);
    if removed.is_ok() {
        announce(&app);
    }
    answer(&app, "remove_provider", removed)
}

#[tauri::command]
pub async fn test_compute_provider<R: Runtime>(
    id: String,
    app: AppHandle<R>,
    state: State<'_, ComputeState>,
) -> Result<ProviderTest, String> {
    let manager = state.manager();
    let provider = manager.registry.get(&app.state::<GlobalSettingsStore>(), &id);
    let tested = match provider {
        Ok(provider) => test_provider(&manager, &provider).await,
        Err(error) => Err(error),
    };
    answer(&app, "test_provider", tested)
}

#[tauri::command]
pub async fn confirm_compute_host_key<R: Runtime>(
    id: String,
    fingerprint: String,
    app: AppHandle<R>,
    state: State<'_, ComputeState>,
) -> Result<ProviderView, String> {
    let confirmed =
        state.manager().registry.update(&app.state::<GlobalSettingsStore>(), &id, |record| {
            record.host_fingerprint = Some(fingerprint)
        });
    if confirmed.is_ok() {
        announce(&app);
    }
    answer(&app, "confirm_host_key", confirmed.map(ProviderView::from))
}

/// CPV-FR-SPND: the price is the one the surface showed the author.
#[tauri::command]
pub async fn confirm_compute_spend<R: Runtime>(
    id: String,
    price: PriceQuote,
    app: AppHandle<R>,
    state: State<'_, ComputeState>,
) -> Result<ProviderView, String> {
    let confirmed =
        state.manager().registry.update(&app.state::<GlobalSettingsStore>(), &id, |record| {
            record.confirmed_price = Some(price)
        });
    if confirmed.is_ok() {
        announce(&app);
    }
    answer(&app, "confirm_spend", confirmed.map(ProviderView::from))
}

#[tauri::command]
pub async fn list_compute_machines<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, ComputeState>,
) -> Result<Vec<MachineView>, String> {
    let manager = state.manager();
    let providers = providers(&app, &manager).map_err(|error| error.wire())?;
    Ok(machine_views(&manager, &providers))
}

#[tauri::command]
pub async fn destroy_compute_machine<R: Runtime>(
    id: String,
    app: AppHandle<R>,
    state: State<'_, ComputeState>,
) -> Result<(), String> {
    let manager = state.manager();
    let destroyed = match manager.ledger.machine(&id) {
        None => Ok(()),
        Some(machine) => {
            let adapter = manager
                .registry
                .get(&app.state::<GlobalSettingsStore>(), &machine.provider_id)
                .and_then(|provider| manager.registry.adapter(&provider));
            match adapter {
                Ok(adapter) => manager.destroy(&id, adapter).await,
                Err(error) => Err(error),
            }
        }
    };
    announce(&app);
    answer(&app, "destroy_machine", destroyed)
}

#[tauri::command]
pub async fn list_orphan_machines<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, ComputeState>,
) -> Result<Vec<OrphanView>, String> {
    let manager = state.manager();
    let providers = providers(&app, &manager).map_err(|error| error.wire())?;
    Ok(orphan_views(&manager, &providers).await)
}

/// CPV-FR-ORPH: only a VM with no record, on the author's act.
pub async fn destroy_orphan(
    manager: &ComputeManager,
    provider: &ProviderRecord,
    vendor_id: String,
) -> Result<(), ComputeError> {
    let orphan = manager
        .orphans(std::slice::from_ref(provider))
        .await
        .into_iter()
        .any(|(_, machine)| machine.vendor_id == vendor_id);
    if !orphan {
        return Ok(());
    }
    let adapter = manager.registry.adapter(provider)?;
    tokio::task::spawn_blocking(move || adapter.destroy(&vendor_id))
        .await
        .map_err(|_| ComputeError::new(ERR_PROVIDER_INVALID, "The vendor did not answer."))?
}

#[tauri::command]
pub async fn destroy_orphan_machine<R: Runtime>(
    provider_id: String,
    vendor_id: String,
    app: AppHandle<R>,
    state: State<'_, ComputeState>,
) -> Result<(), String> {
    let manager = state.manager();
    let provider = manager.registry.get(&app.state::<GlobalSettingsStore>(), &provider_id);
    let destroyed = match provider {
        Ok(provider) => destroy_orphan(&manager, &provider, vendor_id).await,
        Err(error) => Err(error),
    };
    announce(&app);
    answer(&app, "destroy_orphan", destroyed)
}

/// One pass of the timer: keep the live VMs alive and end the expired ones.
pub async fn tick(manager: &ComputeManager, providers: &[ProviderRecord]) -> bool {
    // REX-FR-KILL: a session that a cancel could not reach.
    // A lost session stays until the author heard of it (REX-FR-UREN).
    let sessions = manager.ledger.read().sessions.into_iter();
    let records = sessions.filter(|s| s.kill_pending && !s.lost).collect();
    crate::tools::agent_exec::remote::retry_ends(manager, providers, records).await;
    // REX-FR-LKAA: a folder of an ended stream that its host still holds.
    manager.remove_ended_folders(providers).await;
    if manager.ledger.read().machines.is_empty() {
        return false;
    }
    manager.heartbeat().await;
    manager.reap(providers).await
}

/// Start the orphan scan of this start of the application, and the timer.
pub fn start<R: Runtime>(app: &AppHandle<R>) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let Some(manager) = manager(&app) else { return };
        if let Ok(providers) = providers(&app, &manager) {
            let found = orphan_views(&manager, &providers).await;
            if !found.is_empty() {
                let _ = app.emit(ORPHANS_EVENT, serde_json::json!({ "count": found.len() }));
            }
        }
        let mut timer = tokio::time::interval(TICK);
        timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            timer.tick().await;
            let Ok(providers) = providers(&app, &manager) else { continue };
            if tick(&manager, &providers).await {
                announce(&app);
            }
        }
    });
}
