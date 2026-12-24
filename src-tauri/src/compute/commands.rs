//! The commands of `CPV-compute-providers.md` ("Contract surface"), and the
//! timer that keeps the held VMs (CPV-FR-HBEA, CPV-FR-DEST, CPV-FR-ORPH).
//! What the surfaces show of a VM is in `views`.

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Runtime, State};

use super::ledger::{EndReason, Ledger};
use super::manager::{ComputeManager, SshConnector};
use super::notices::{notices, ComputeNotice};
use super::provider::{PriceQuote, ServerType};
use super::registry::{
    ProviderInput, ProviderKind, ProviderRecord, ProviderView, Registry, MACHINE_SECRETS,
    PROVIDER_SECRETS,
};
use super::shell::{capture, Input};
use super::ssh;
use super::views::{machine_views, MachineView, OrphanView};
use super::{
    ComputeError, ERR_HOST_KEY_UNCONFIRMED, ERR_PROVIDER_INVALID, ERR_PROVIDER_IN_USE, ERR_STORE,
};
use crate::global_settings::GlobalSettingsStore;
use crate::logging::{self, Domain, BUFFER};
use crate::project::OpenProject as _;
use crate::secret_vault::{self, VaultSecrets};

/// CPV-FR-HBEA: the period of the heartbeat and of the expiry check.
const TICK: Duration = Duration::from_secs(60);
/// CPV-FR-ORPH: the period of the orphan scan.
const SCAN_PERIOD_MS: u64 = 60 * 60_000;

pub const CHANGED_EVENT: &str = "compute-changed";
pub const NOTICES_EVENT: &str = "compute-notices-changed";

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
            Ledger::not_durable()
        });
    let vault = secret_vault::global();
    let manager = ComputeManager::new(
        Arc::new(ledger),
        Registry::new(Arc::new(VaultSecrets::new(vault.clone(), PROVIDER_SECRETS))),
        Arc::new(VaultSecrets::new(vault, MACHINE_SECRETS)),
        Arc::new(SshConnector),
    );
    // Before a turn or the timer reads the ledger.
    manager.settle_after_start();
    manager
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

fn announce_notices<R: Runtime>(app: &AppHandle<R>) {
    let _ = app.emit(NOTICES_EVENT, ());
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
    /// The architecture of its server type, as Docker names it.
    pub architecture: Option<String>,
}

pub async fn test_provider(
    manager: &ComputeManager,
    provider: &ProviderRecord,
) -> Result<ProviderTest, ComputeError> {
    if provider.kind.provisions() {
        let adapter = manager.registry.adapter(provider)?;
        let quote = vendor_call(move || adapter.quote()).await?;
        return Ok(ProviderTest {
            price: Some(quote.price),
            architecture: quote.architecture,
            ..Default::default()
        });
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
    let missing = super::setup::missing_tools(&shell).await?;
    Ok(ProviderTest {
        fingerprint: provider.host_fingerprint.clone(),
        confirmed: true,
        system: Some(system),
        missing,
        ..Default::default()
    })
}

/// A call of an adapter, which blocks.
async fn vendor_call<T: Send + 'static>(
    call: impl FnOnce() -> Result<T, ComputeError> + Send + 'static,
) -> Result<T, ComputeError> {
    tokio::task::spawn_blocking(call)
        .await
        .map_err(|_| ComputeError::new(ERR_PROVIDER_INVALID, "The vendor did not answer."))?
}

/// CPV-FR-EDIT: a new token can belong to another vendor project, which holds
/// no such VM, so nothing could end a VM that costs money. A token that reaches
/// each held VM is good, and it can replace one that the vendor rejects.
pub async fn save_provider(
    manager: &ComputeManager,
    settings: &GlobalSettingsStore,
    input: ProviderInput,
) -> Result<ProviderRecord, ComputeError> {
    let token = input.secret.as_deref().map(str::trim).filter(|secret| !secret.is_empty());
    if let (true, Some(token), Some(id)) = (input.kind.provisions(), token, &input.id) {
        let machines = manager.ledger.read().machines;
        let held = machines.into_iter().filter(|m| &m.provider_id == id);
        let held: Vec<_> = held.filter_map(|m| Some((m.id, m.vendor_id?))).collect();
        if !held.is_empty() {
            let record = manager.registry.get(settings, id)?;
            let adapter = manager.registry.adapter_with_token(&record, token)?;
            for (name, vendor_id) in held {
                let adapter = adapter.clone();
                if vendor_call(move || adapter.status(&vendor_id)).await?.is_none() {
                    return Err(ComputeError::new(
                        ERR_PROVIDER_IN_USE,
                        format!("This token does not reach the VM {name}. Enter a token of the same vendor project, or destroy the VM first."),
                    ));
                }
            }
        }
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

/// EXP-FR-REFS: the author changed or tested the provider, so it is no longer
/// set aside.
fn back_in_use<R: Runtime>(app: &AppHandle<R>, manager: &ComputeManager, id: &str) {
    manager.aside.forget_provider(id);
    crate::graduation::executors::offer_all(app);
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
    let saved = save_provider(&manager, &app.state::<GlobalSettingsStore>(), provider).await;
    if let Ok(record) = &saved {
        back_in_use(&app, &manager, &record.id);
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
    if let Ok(ProviderTest { architecture: Some(architecture), .. }) = &tested {
        // REX-FR-SKRK: a run compares its image with it before it makes a VM.
        let _ = manager.registry.update(&app.state::<GlobalSettingsStore>(), &id, |record| {
            record.architecture = Some(architecture.clone())
        });
    }
    if matches!(&tested, Ok(found) if found.missing.is_empty() && (found.confirmed || found.price.is_some()))
    {
        back_in_use(&app, &manager, &id);
        announce(&app);
    }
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
                Ok(adapter) => manager.end(&id, EndReason::Author, adapter).await,
                Err(error) => Err(error),
            }
        }
    };
    announce(&app);
    announce_notices(&app);
    answer(&app, "destroy_machine", destroyed)
}

/// CPV-FR-SDMQ.
#[tauri::command]
pub async fn forget_compute_machine<R: Runtime>(
    id: String,
    app: AppHandle<R>,
    state: State<'_, ComputeState>,
) -> Result<(), String> {
    let forgotten = state.manager().forget_unreachable(&id);
    announce(&app);
    announce_notices(&app);
    answer(&app, "forget_machine", forgotten)
}

/// CPV-FR-VSVE: the check that the author starts.
#[tauri::command]
pub async fn check_compute_machines<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, ComputeState>,
) -> Result<Vec<MachineView>, String> {
    let manager = state.manager();
    let providers = providers(&app, &manager).map_err(|error| error.wire())?;
    manager.survey(&providers).await;
    announce(&app);
    announce_notices(&app);
    answer(&app, "check_machines", Ok(machine_views(&manager, &providers)))
}

/// CPV-FR-SYAH: `secret` is a token that is not saved yet.
#[tauri::command]
pub async fn list_compute_server_types<R: Runtime>(
    kind: ProviderKind,
    id: Option<String>,
    secret: Option<String>,
    app: AppHandle<R>,
    state: State<'_, ComputeState>,
) -> Result<Vec<ServerType>, String> {
    let manager = state.manager();
    let store = app.state::<GlobalSettingsStore>();
    let record = match &id {
        Some(id) => manager.registry.get(&store, id),
        None => Ok(ProviderRecord { kind, ..Default::default() }),
    };
    let token = secret.filter(|secret| !secret.trim().is_empty());
    let adapter = record.and_then(|record| match &token {
        Some(token) => manager.registry.adapter_with_token(&record, token),
        None => manager.registry.adapter(&record),
    });
    let listed = match adapter {
        Ok(adapter) => vendor_call(move || adapter.server_types()).await,
        Err(error) => Err(error),
    };
    answer(&app, "list_server_types", listed)
}

/// CPV-FR-AGSD.
#[tauri::command]
pub async fn list_compute_notices<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, ComputeState>,
) -> Result<Vec<ComputeNotice>, String> {
    let mut open = Vec::new();
    crate::project_scope::for_each_project(&app, || {
        if let Some(project) = app.open_project_state().filter(|p| p.root().is_some()) {
            open.push(project.slot_key());
        }
    });
    Ok(notices(&state.manager(), &open))
}

#[tauri::command]
pub async fn list_orphan_machines<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, ComputeState>,
) -> Result<Vec<OrphanView>, String> {
    let manager = state.manager();
    let providers = providers(&app, &manager).map_err(|error| error.wire())?;
    Ok(manager.orphans(&providers).await.into_iter().map(OrphanView::from).collect())
}

/// CPV-FR-ORPH: only a VM with no record, on the author's act.
pub async fn destroy_orphan(
    manager: &ComputeManager,
    provider: &ProviderRecord,
    vendor_id: String,
) -> Result<(), ComputeError> {
    let orphans = manager.orphans(std::slice::from_ref(provider)).await;
    match orphans.iter().find(|orphan| orphan.machine.vendor_id == vendor_id) {
        Some(orphan) => manager.destroy_orphan(orphan).await,
        None => Ok(()),
    }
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
    announce_notices(&app);
    answer(&app, "destroy_orphan", destroyed)
}

/// One pass of the timer: keep the live VMs alive and end the expired ones. A
/// host that does not answer holds up no VM. Gives whether something changed.
pub async fn tick(manager: &ComputeManager, providers: &[ProviderRecord]) -> bool {
    let left_over = async {
        // REX-FR-KILL: a session that a cancel could not reach.
        // A lost session stays until the author heard of it (REX-FR-UREN).
        let sessions = manager.ledger.read().sessions.into_iter();
        let records = sessions.filter(|s| s.kill_pending && !s.lost).collect();
        crate::tools::agent_exec::remote::retry_ends(manager, providers, records).await;
        // REX-FR-LKAA: a folder of an ended stream that its host still holds.
        manager.remove_ended_folders(providers).await;
    };
    let machines = async {
        if manager.ledger.read().machines.is_empty() {
            return false;
        }
        let answered = manager.heartbeat().await;
        manager.reap(providers).await || answered
    };
    tokio::join!(left_over, machines).1
}

/// Start the check of this start of the application, and the timer.
pub fn start<R: Runtime>(app: &AppHandle<R>) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let Some(manager) = manager(&app) else { return };
        // CPV-FR-VSVE: the state of each VM comes first.
        if let Ok(providers) = providers(&app, &manager) {
            if !manager.ledger.read().machines.is_empty() {
                manager.survey(&providers).await;
                announce(&app);
                announce_notices(&app);
            }
        }
        // The clock of the computer, so that a sleep counts.
        let mut scanned_at_ms = None;
        let mut timer = tokio::time::interval(TICK);
        timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            timer.tick().await;
            let providers = match providers(&app, &manager) {
                Ok(providers) => providers,
                Err(error) => {
                    log_outcome::<_, ()>(&app, "timer", &Err(error));
                    continue;
                }
            };
            // EXP-FR-DOWN, EXP-FR-BACK, EXP-FR-FREE.
            let back = manager.retry_set_aside(&providers).await;
            let changed = tick(&manager, &providers).await;
            let waits = manager.ledger.read().placements.iter().any(|p| p.stopped.is_some());
            if back || changed || waits {
                crate::graduation::executors::offer_all(&app);
            }
            if back || changed {
                announce(&app);
                announce_notices(&app);
            }
            let now = (manager.now_ms)();
            if scanned_at_ms.is_none_or(|at: u64| now.saturating_sub(at) >= SCAN_PERIOD_MS) {
                scanned_at_ms = Some(now);
                manager.sweep(&providers).await;
                announce_notices(&app);
            }
        }
    });
}
