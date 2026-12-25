//! The commands of `CPV-compute-providers.md` ("Contract surface"), and the
//! timer that keeps the held VMs (CPV-FR-HBEA, CPV-FR-DEST, CPV-FR-ORPH).
//! What the surfaces show of a VM is in `views`.

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Runtime, State};

use super::aws::login::{self, Account, Endpoints};
use super::aws::AwsSettings;
use super::host_keys::{look, KeyHost, Refused};
use super::host_tools::{self, HostInstall};
use super::hosts::Hosts;
use super::ledger::{EndReason, Ledger};
use super::login::Asks;
use super::manager::{ComputeManager, SshConnector};
use super::notices::{notices, ComputeNotice};
use super::provider::{ComputeProvider, PriceQuote, ServerType};
use super::registry::{is_cloud_host, not_a_cloud_host};
use super::registry::{
    ProviderInput, ProviderKind, ProviderRecord, ProviderView, Registry, MACHINE_SECRETS,
    PROVIDER_SECRETS,
};
use super::shell::{capture, Input};
use super::size::SizeQuote;
use super::views::{machine_views, MachineView, OrphanView};
use super::{
    ComputeError, ERR_CANCELLED, ERR_LOGIN, ERR_PROVIDER_INVALID, ERR_PROVIDER_IN_USE, ERR_SPEND,
    ERR_STORE,
};
use crate::global_settings::GlobalSettingsStore;
use crate::logging::{self, Domain, BUFFER};
use crate::oauth_redirect::SIGN_IN_LIMIT;
use crate::project::OpenProject as _;
use crate::secret_vault::{self, VaultSecrets};

/// CPV-FR-HBEA: the period of the heartbeat and of the expiry check.
const TICK: Duration = Duration::from_secs(60);
/// CPV-FR-ORPH: the period of the orphan scan.
const SCAN_PERIOD_MS: u64 = 60 * 60_000;

pub const CHANGED_EVENT: &str = "compute-changed";
pub const NOTICES_EVENT: &str = "compute-notices-changed";
/// CPV-FR-CLDC: a connection test waits for the author, or its wait ended.
pub const APPROVAL_EVENT: &str = "compute-approval-changed";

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
    let hosts = crate::fs::app_data_dir()
        .map_err(|error| ComputeError::new(ERR_STORE, error.to_string()))
        .and_then(|dir| Hosts::open(&dir))
        .unwrap_or_else(|error| {
            logging::log_error(
                &logging::Unpublished,
                &BUFFER,
                &[Domain::Backend],
                "the store of the cloud hosts is not durable",
                crate::log_fields! { "error" => error.code },
            );
            Hosts::not_durable()
        });
    let vault = secret_vault::global();
    let mut manager = ComputeManager::new(
        Arc::new(ledger),
        Registry::new(Arc::new(VaultSecrets::new(vault.clone(), PROVIDER_SECRETS))),
        Arc::new(VaultSecrets::new(vault, MACHINE_SECRETS)),
        Arc::new(SshConnector),
    );
    manager.hosts = hosts;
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
    /// The hourly price of a VM of the provider.
    pub price: Option<PriceQuote>,
    /// The architecture of its server type, as Docker names it.
    pub architecture: Option<String>,
    /// MSZ-FR-GRME: the vendor can bill more than the price.
    pub extra_cost: bool,
    /// CPV-FR-NYBS: the host that the key question is of.
    pub key_host: Option<KeyHost>,
    /// CPV-FR-DKZE, CPV-FR-MISM: the author knows another key of that host.
    pub key_differs: bool,
    /// REX-FR-QMXA: how the missing tools can come to the host.
    pub install: Option<HostInstall>,
    /// CPV-FR-NYBS: a jump host refused the sign-in, and not the host.
    pub jump_refused: Option<JumpRefused>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct JumpRefused {
    pub host: KeyHost,
    pub code: &'static str,
    pub message: String,
}

impl ProviderTest {
    /// Runs can use it now.
    pub fn is_ready(&self) -> bool {
        self.missing.is_empty() && (self.confirmed || self.price.is_some())
    }
}

pub async fn test_provider(
    manager: &ComputeManager,
    settings: &GlobalSettingsStore,
    provider: &ProviderRecord,
    known: &str,
    asks: Asks<'_>,
) -> Result<ProviderTest, ComputeError> {
    if provider.kind.provisions() {
        let adapter = manager.registry.adapter(provider)?;
        let quote = vendor_call(move || adapter.quote()).await?;
        return Ok(ProviderTest {
            price: Some(quote.price),
            architecture: quote.architecture,
            extra_cost: quote.extra_cost,
            ..Default::default()
        });
    }
    let shell = match look(manager, settings, &provider.id, known, asks).await {
        Ok(shell) => shell,
        // CPV-FR-HKEY: nothing runs before the author confirms the key.
        Err(Refused { question: Some(question), .. }) => {
            return Ok(ProviderTest {
                fingerprint: Some(question.fingerprint),
                key_host: Some(question.host),
                key_differs: question.differs,
                ..Default::default()
            });
        }
        Err(Refused { error, sign_in_host: Some(host), .. }) if host.id != provider.id => {
            let ComputeError { code, message } = error;
            let jump_refused = Some(JumpRefused { host, code, message });
            return Ok(ProviderTest { jump_refused, ..Default::default() });
        }
        Err(refused) => return Err(refused.error),
    };
    let system = capture(&shell, "uname -sr", Input::None).await?.text().trim().to_string();
    let missing = super::setup::missing_tools(&shell).await?;
    let install = match missing.is_empty() {
        true => None,
        false => Some(host_tools::plan(&shell, &missing).await?),
    };
    Ok(ProviderTest {
        install,
        // The connection can have confirmed the key by itself (CPV-FR-GLRT).
        fingerprint: manager.registry.get(settings, &provider.id)?.host_fingerprint,
        confirmed: true,
        system: Some(system),
        missing,
        ..Default::default()
    })
}

/// A call of an adapter, which blocks.
pub(super) async fn vendor_call<T: Send + 'static>(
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
    confirmed: Option<SizeQuote>,
) -> Result<ProviderRecord, ComputeError> {
    // CPV-FR-BWTE: a price of other settings confirms nothing.
    if let Some(quote) = &confirmed {
        if manager.registry.candidate(settings, &input)?.spend_terms() != quote.terms {
            return Err(ComputeError::new(
                ERR_SPEND,
                "The settings changed after the price was read. Read the price again.",
            ));
        }
    }
    if let Some(id) = &input.id {
        not_a_cloud_host(id)?;
    }
    if let (true, Some(id)) = (input.kind.provisions(), &input.id) {
        let machines = manager.ledger.read().machines;
        let of_runs = machines.into_iter().filter(|m| &m.provider_id == id);
        let of_runs = of_runs.filter_map(|m| Some((m.id, m.vendor_id?, None)));
        // CLH-FR-MCDX: a cloud host can be in another location than the provider.
        let hosts = manager.hosts.of_provider(id).into_iter();
        let hosts = hosts.filter_map(|h| Some((h.name, h.vendor_id?, Some(h.offer.location))));
        for (name, vendor_id, location) in of_runs.chain(hosts).collect::<Vec<_>>() {
            let at = location.as_deref();
            if let Some(adapter) = changed_reach(manager, settings, &input, id, at)? {
                if vendor_call(move || adapter.status(&vendor_id)).await?.is_none() {
                    return Err(ComputeError::new(
                        ERR_PROVIDER_IN_USE,
                        format!("The new credentials or settings do not reach the VM {name}. Use the same vendor project, account, and region, or destroy the VM first."),
                    ));
                }
            }
        }
    }
    let saved = manager.registry.save(settings, input)?;
    let Some(SizeQuote { quote, .. }) = confirmed else { return Ok(saved) };
    manager.registry.update(settings, &saved.id, |record| {
        record.confirmed_price = Some(quote.price);
        record.architecture = quote.architecture;
    })
}

/// CPV-FR-EDIT, AWP-FR-OFAX: the adapter of the new settings, where the input
/// changes what decides which VMs they reach.
fn changed_reach(
    manager: &ComputeManager,
    settings: &GlobalSettingsStore,
    input: &ProviderInput,
    id: &str,
    location: Option<&str>,
) -> Result<Option<Arc<dyn ComputeProvider>>, ComputeError> {
    let registry = &manager.registry;
    let placed = |record: ProviderRecord| match location {
        Some(location) => record.at(location),
        None => record,
    };
    let token = input.secret.as_deref().map(str::trim).filter(|secret| !secret.is_empty());
    match input.kind {
        ProviderKind::Ssh => Ok(None),
        ProviderKind::Hetzner => {
            let record = registry.get(settings, id)?;
            token.map(|token| registry.adapter_with_token(&record, token)).transpose()
        }
        ProviderKind::Aws => {
            let next = placed(registry.candidate(settings, input)?);
            let before = placed(registry.get(settings, id)?);
            let place = |record: &ProviderRecord| {
                let aws = record.aws.clone().unwrap_or_default();
                (record.location.clone(), aws.account_id, aws.role_name)
            };
            match &input.sign_in_id {
                Some(sign_in) => registry.adapter_with_sign_in(&next, sign_in).map(Some),
                None if place(&before) != place(&next) => registry.adapter(&next).map(Some),
                None => Ok(None),
            }
        }
    }
}

/// CPV-FR-DELP, CPV-FR-GLVI.
pub fn remove_provider(
    manager: &ComputeManager,
    settings: &GlobalSettingsStore,
    id: &str,
) -> Result<(), ComputeError> {
    not_a_cloud_host(id)?;
    if !manager.hosts.of_provider(id).is_empty() {
        return Err(ComputeError::new(
            ERR_PROVIDER_IN_USE,
            "A cloud host uses this provider. Delete the cloud host first.",
        ));
    }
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

/// EXP-FR-OVDN: the author corrected the provider, so it is no longer
/// set aside.
pub(crate) fn back_in_use<R: Runtime>(app: &AppHandle<R>, manager: &ComputeManager, id: &str) {
    manager.aside.correct(id, None);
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
pub(super) fn answer<R: Runtime, T>(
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
    let manager = state.manager();
    let listed = providers(&app, &manager).map_err(|error| error.wire())?;
    // CLH-FR-EHCZ.
    let listed = listed.into_iter().filter(|record| !is_cloud_host(&record.id));
    Ok(listed.map(|record| manager.registry.view(record)).collect())
}

#[tauri::command]
pub async fn save_compute_provider<R: Runtime>(
    provider: ProviderInput,
    confirmed: Option<SizeQuote>,
    app: AppHandle<R>,
    state: State<'_, ComputeState>,
) -> Result<ProviderView, String> {
    let manager = state.manager();
    let settings = app.state::<GlobalSettingsStore>();
    let saved = save_provider(&manager, &settings, provider, confirmed).await;
    if let Ok(record) = &saved {
        back_in_use(&app, &manager, &record.id);
        // CLH-FR-ZPXJ: a new sign-in is a correction for its cloud hosts too.
        crate::environment::laptop::cloud::provider_corrected(&app, &manager, &record.id);
        announce(&app);
        // A new sign-in ends the notice that asks for it.
        announce_notices(&app);
    }
    answer(&app, "save_provider", saved.map(|record| manager.registry.view(record)))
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
    let settings = app.state::<GlobalSettingsStore>();
    let provider = manager.registry.get(&settings, &id);
    let tested = match provider {
        Ok(provider) => {
            // CPV-FR-CLDC: the author waits for this test.
            let asks = super::setup_commands::asks_for(&app, &id);
            let known = super::known_hosts::text();
            test_provider(&manager, &settings, &provider, &known, &asks).await
        }
        Err(error) => Err(error),
    };
    if let Ok(ProviderTest { architecture: Some(architecture), .. }) = &tested {
        // REX-FR-SKRK: a run compares its image with it before it makes a VM.
        let _ = manager.registry.update(&app.state::<GlobalSettingsStore>(), &id, |record| {
            record.architecture = Some(architecture.clone())
        });
    }
    if matches!(&tested, Ok(found) if found.is_ready()) {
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
    let manager = state.manager();
    let confirmed =
        super::host_keys::confirm(&manager, &app.state::<GlobalSettingsStore>(), &id, &fingerprint);
    if confirmed.is_ok() {
        back_in_use(&app, &manager, &id);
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
    let manager = state.manager();
    let confirmed = manager.registry.update(&app.state::<GlobalSettingsStore>(), &id, |record| {
        record.confirmed_price = Some(price)
    });
    if confirmed.is_ok() {
        // EXP-FR-OVDN: the runs that waited for this go on.
        back_in_use(&app, &manager, &id);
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

/// CPV-FR-SYAH: `secret`, or `sign_in_id`, is a credential that is not saved
/// yet. `location` and `aws` are what the form holds now.
// Each argument is one field of the call of the frontend.
#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn list_compute_server_types<R: Runtime>(
    kind: ProviderKind,
    id: Option<String>,
    secret: Option<String>,
    location: Option<String>,
    aws: Option<AwsSettings>,
    sign_in_id: Option<String>,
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
    let adapter = record.and_then(|mut record| {
        if let Some(location) = location.filter(|l| !l.trim().is_empty()) {
            record.location = location;
        }
        if record.kind == ProviderKind::Aws {
            record.location = checked_region(&record.location)?;
            record.aws = aws.or(record.aws);
        }
        match (&token, &sign_in_id) {
            (_, Some(sign_in)) => manager.registry.adapter_with_sign_in(&record, sign_in),
            (Some(token), None) => manager.registry.adapter_with_token(&record, token),
            (None, None) => manager.registry.adapter(&record),
        }
    });
    let listed = match adapter {
        Ok(adapter) => vendor_call(move || adapter.server_types()).await,
        Err(error) => Err(error),
    };
    answer(&app, "list_server_types", listed)
}

fn checked_region(region: &str) -> Result<String, ComputeError> {
    let region = region.trim();
    match super::aws::is_region(region) {
        true => Ok(region.to_string()),
        false => Err(ComputeError::new(
            ERR_PROVIDER_INVALID,
            "Enter an AWS region, for example us-east-1.",
        )),
    }
}

/// A completed sign-in that waits for the save of its provider.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SignInView {
    pub sign_in_id: String,
    pub accounts: Vec<Account>,
}

/// AWP-FR-BUQT, AWP-FR-GDXT: one sign-in, bounded by its time and by a cancel.
pub async fn run_sign_in(
    manager: &ComputeManager,
    endpoints: Endpoints,
    start_url: &str,
    region: &str,
    open: impl FnOnce(&str) -> Result<(), ()>,
) -> Result<SignInView, ComputeError> {
    let cancelled = manager.registry.sign_ins.begin();
    let work = async {
        let login = Arc::new(login::sign_in(endpoints, start_url, region, open).await?);
        let reader = login.clone();
        let accounts = vendor_call(move || reader.accounts()).await?;
        Ok((login, accounts))
    };
    let (login, accounts) = tokio::select! {
        done = tokio::time::timeout(SIGN_IN_LIMIT, work) => done.unwrap_or_else(|_| {
            Err(ComputeError::new(
                ERR_LOGIN,
                "The AWS sign-in was not approved in 5 minutes. Try to sign in again.",
            ))
        })?,
        () = cancelled.cancelled() => {
            return Err(ComputeError::new(ERR_CANCELLED, "The sign-in was cancelled."))
        }
    };
    Ok(SignInView { sign_in_id: manager.registry.sign_ins.hold(login), accounts })
}

#[tauri::command]
pub async fn start_compute_sign_in<R: Runtime>(
    start_url: String,
    region: String,
    app: AppHandle<R>,
    state: State<'_, ComputeState>,
) -> Result<SignInView, String> {
    let checked = login::checked(&start_url, &region);
    let (start_url, region) = answer(&app, "check_sign_in", checked)?;
    let opener = app.clone();
    let open = move |url: &str| crate::open_url::open_url(&opener, url).map_err(|_| ());
    let endpoints = Endpoints::of(&region);
    let signed_in = run_sign_in(&state.manager(), endpoints, &start_url, &region, open).await;
    answer(&app, "sign_in", signed_in)
}

#[tauri::command]
pub async fn cancel_compute_sign_in(state: State<'_, ComputeState>) -> Result<(), String> {
    state.manager().registry.sign_ins.cancel();
    Ok(())
}

/// AWP-FR-RIIF.
#[tauri::command]
pub async fn list_compute_roles<R: Runtime>(
    sign_in_id: String,
    account_id: String,
    app: AppHandle<R>,
    state: State<'_, ComputeState>,
) -> Result<Vec<String>, String> {
    let listed = match state.manager().registry.held_sign_in(&sign_in_id) {
        Ok(login) => vendor_call(move || login.roles(&account_id)).await,
        Err(error) => Err(error),
    };
    answer(&app, "list_roles", listed)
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
        let refused = |p: &ProviderRecord| manager.registry.sign_ins.is_refused(&p.id);
        let before: Vec<bool> = providers.iter().map(refused).collect();
        let answered = manager.heartbeat(providers).await;
        let ended = manager.reap(providers).await;
        ended || answered || before != providers.iter().map(refused).collect::<Vec<_>>()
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
            if back || changed || crate::graduation::executors::any_waits(&manager) {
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
