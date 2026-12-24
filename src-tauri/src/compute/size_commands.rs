//! The commands of `MSZ-machine-size.md` that need no project.

use tauri::{AppHandle, Manager, Runtime, State};

use super::commands::{answer, vendor_call, ComputeState};
use super::manager::ComputeManager;
use super::registry::{ProviderKind, ProviderRecord};
use super::size::{checked, KindFacts, MachineSize, SizeQuote};
use super::ComputeError;
use crate::global_settings::GlobalSettingsStore;

/// MSZ-FR-PPCK.
#[tauri::command]
pub async fn list_compute_kinds() -> Vec<KindFacts> {
    ProviderKind::all_facts()
}

/// MSZ-FR-JMUR: the checks and the price of a machine of `size`.
pub async fn quote_size(
    manager: &ComputeManager,
    provider: ProviderRecord,
    size: &MachineSize,
) -> Result<SizeQuote, ComputeError> {
    let size = checked(provider.kind, size)?;
    let sized = provider.with_size(size);
    let adapter = manager.registry.adapter(&sized)?;
    let quote = vendor_call(move || adapter.quote()).await?;
    Ok(SizeQuote { quote, terms: sized.spend_terms() })
}

#[tauri::command]
pub async fn quote_machine_size<R: Runtime>(
    provider_id: String,
    size: MachineSize,
    app: AppHandle<R>,
    state: State<'_, ComputeState>,
) -> Result<SizeQuote, String> {
    let manager = state.manager();
    let quoted = match manager.registry.get(&app.state::<GlobalSettingsStore>(), &provider_id) {
        Ok(provider) => quote_size(&manager, provider, &size).await,
        Err(error) => Err(error),
    };
    answer(&app, "quote_machine_size", quoted)
}
