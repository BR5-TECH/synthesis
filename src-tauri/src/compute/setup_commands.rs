//! The commands that set up a machine with few acts of the author (CPV-FR-BWTE,
//! RNC-FR-ZQTB, REX-FR-QMXA).

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Runtime, State};

use super::commands::{announce, answer, back_in_use, test_provider, vendor_call};
use super::commands::{ComputeState, ProviderTest, APPROVAL_EVENT};
use super::config_hosts::save_config_host;
use super::manager::ComputeManager;
use super::registry::{ProviderInput, ProviderView};
use super::size::SizeQuote;
use super::ssh_config::{self, ConfigHost};
use super::{host_keys, host_tools, known_hosts, ComputeError, ERR_PROVIDER_INVALID};
use crate::agentic::SecretString;
use crate::global_settings::GlobalSettingsStore;

/// CPV-FR-BWTE: the price of settings that are not saved.
pub async fn quote_input(
    manager: &ComputeManager,
    settings: &GlobalSettingsStore,
    input: &ProviderInput,
) -> Result<SizeQuote, ComputeError> {
    if !input.kind.provisions() {
        return Err(ComputeError::new(ERR_PROVIDER_INVALID, "An SSH host has no price."));
    }
    let record = manager.registry.candidate(settings, input)?;
    let token = input.secret.as_deref().map(str::trim).filter(|token| !token.is_empty());
    let adapter = match (&input.sign_in_id, token) {
        (Some(sign_in), _) => manager.registry.adapter_with_sign_in(&record, sign_in),
        (None, Some(token)) => manager.registry.adapter_with_token(&record, token),
        (None, None) => manager.registry.adapter(&record),
    }?;
    let quote = vendor_call(move || adapter.quote()).await?;
    Ok(SizeQuote { quote, terms: record.spend_terms() })
}

#[tauri::command]
pub async fn quote_compute_provider<R: Runtime>(
    provider: ProviderInput,
    app: AppHandle<R>,
    state: State<'_, ComputeState>,
) -> Result<SizeQuote, String> {
    let quoted =
        quote_input(&state.manager(), &app.state::<GlobalSettingsStore>(), &provider).await;
    answer(&app, "quote_provider", quoted)
}

/// Where the hosts of an author are, besides the saved ones.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HostSources {
    config: Vec<ConfigHost>,
    tailscale: crate::tailscale::Listed,
}

#[tauri::command]
pub async fn list_host_sources<R: Runtime>(app: AppHandle<R>) -> Result<HostSources, String> {
    let tailscale = crate::tailscale::list_tailscale_computers(app).await?;
    Ok(HostSources { config: ssh_config::read(), tailscale })
}

#[tauri::command]
pub async fn save_ssh_config_host<R: Runtime>(
    alias: String,
    app: AppHandle<R>,
    state: State<'_, ComputeState>,
) -> Result<ProviderView, String> {
    let settings = app.state::<GlobalSettingsStore>();
    let saved = save_config_host(&state.manager(), &settings, &ssh_config::read(), &alias).await;
    if saved.is_ok() {
        announce(&app);
    }
    answer(&app, "save_config_host", saved.map(ProviderView::from))
}

/// The address where the author approves a connection goes to the surface.
pub(super) fn asks_for<R: Runtime>(
    app: &AppHandle<R>,
    id: &str,
) -> impl Fn(Option<&str>) + Send + Sync {
    let (app, id) = (app.clone(), id.to_string());
    move |address: Option<&str>| {
        let payload = serde_json::json!({ "providerId": id, "address": address });
        let _ = app.emit(APPROVAL_EVENT, payload);
    }
}

/// REX-FR-HWBP: a password that the author entered for one installation.
pub(crate) fn entered(password: Option<String>) -> Option<SecretString> {
    password.filter(|password| !password.is_empty()).map(SecretString::new)
}

#[tauri::command]
pub async fn install_host_tools<R: Runtime>(
    id: String,
    password: Option<String>,
    app: AppHandle<R>,
    state: State<'_, ComputeState>,
) -> Result<ProviderTest, String> {
    let password = entered(password);
    let manager = state.manager();
    let settings = app.state::<GlobalSettingsStore>();
    let asks = asks_for(&app, &id);
    let known = known_hosts::text();
    let installed = async {
        let shell = host_keys::look(&manager, &settings, &id, &known, &asks)
            .await
            .map_err(|refused| refused.error)?;
        host_tools::install(&shell, password.as_ref()).await?;
        // REX-FR-TWCI: a session keeps its old groups, so the test connects again.
        drop(shell);
        let provider = manager.registry.get(&settings, &id)?;
        test_provider(&manager, &settings, &provider, &known, &asks).await
    }
    .await;
    if matches!(&installed, Ok(found) if found.is_ready()) {
        back_in_use(&app, &manager, &id);
        announce(&app);
    }
    answer(&app, "install_host_tools", installed)
}
