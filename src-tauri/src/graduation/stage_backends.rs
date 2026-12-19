//! The run start checks of a stage that names a protocol agent backend
//! (GSU-FR-LWDT, GSU-FR-DWFQ, GSU-FR-BOZQ).
//!
//! Each refusal is `<code>:<stage>:<backend id>`, so the start dialog renders
//! it under the line of the stage it names (GSD-FR-RMIL).

use tauri::Manager;

use crate::agent_protocols::{BackendState, CodeExchange, ProtocolBackends, Transport};
use crate::global_settings::GlobalSettingsStore;

/// GSU-FR-LWDT: the backend is not `verified`, or the registry does not hold it.
pub const ERR_BACKEND_NOT_VERIFIED: &str = "backend_not_verified";
/// GSU-FR-LWDT: the backend does not serve the stage.
pub const ERR_STAGE_NOT_SERVED: &str = "stage_not_served";
/// GSU-FR-DWFQ: the project has no GitHub `origin` remote.
pub const ERR_EXCHANGE_NO_REMOTE: &str = "exchange_no_remote";
/// GSU-FR-DWFQ: no GitHub token resolves for the host of the remote.
pub const ERR_EXCHANGE_NO_TOKEN: &str = "exchange_no_token";
/// GSU-FR-BOZQ: an `acp_stdio` backend with no image.
pub const ERR_IMAGE_EMPTY: &str = "image_empty";

/// AIC-FR-HOCA: the backend id the stored override of `stage` names, if it
/// names one. A store that cannot be read names none.
pub fn stage_backend_of(
    store: &GlobalSettingsStore,
    project_key: &str,
    stage: &str,
) -> Option<String> {
    if project_key.is_empty() {
        return None;
    }
    let overrides = store.load_agentic_stage_overrides(project_key).ok()?;
    let reference = overrides.get(stage)?;
    crate::agentic::backend_reference(reference).map(str::to_string)
}

/// GSU-FR-DWFQ / GBX-FR-QOAP: the host of the project's `origin` remote, where
/// its URL is a GitHub repository.
fn github_origin_host(root: &crate::fs::RootFs, store: &GlobalSettingsStore) -> Option<String> {
    let remotes = crate::github_publication::configured_remotes(root);
    let origin = remotes.iter().find(|remote| remote.name == "origin")?;
    let repository = crate::github_publication::remotes::parse_remote_repository(&origin.url)?;
    let known = crate::github_tokens::known_github_hosts(store);
    crate::github_tokens::is_github_host(&repository.host, &known).then_some(repository.host)
}

/// GSU-FR-LWDT / GSU-FR-DWFQ / GSU-FR-BOZQ: refuse a stage whose backend
/// cannot run it. It contacts no agent and reads no credential value.
pub(crate) fn check_stage_backend<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    store: &GlobalSettingsStore,
    root: &crate::fs::RootFs,
    stage: &str,
    backend_id: &str,
) -> Result<(), String> {
    let project_key = super::queue::project_key(app);
    let refusal = refusal_of(app, store, root, &project_key, stage, backend_id);
    match refusal {
        None => Ok(()),
        Some(code) => {
            crate::logging::log_warn(
                app,
                &crate::logging::BUFFER,
                &[crate::logging::Domain::Backend],
                "graduation start refused: a stage backend cannot run",
                crate::log_fields! { "stage" => stage, "backendId" => backend_id, "outcome" => code },
            );
            Err(format!("{code}:{stage}:{backend_id}"))
        }
    }
}

fn refusal_of<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    store: &GlobalSettingsStore,
    root: &crate::fs::RootFs,
    project_key: &str,
    stage: &str,
    backend_id: &str,
) -> Option<&'static str> {
    let Some(backends) = app.try_state::<ProtocolBackends>() else {
        return Some(ERR_BACKEND_NOT_VERIFIED);
    };
    let Ok(listed) = crate::agent_protocols::load_backends(store, &*backends.secrets()) else {
        return Some(ERR_BACKEND_NOT_VERIFIED);
    };
    let Some(backend) = listed.iter().find(|b| b.id == backend_id) else {
        return Some(ERR_BACKEND_NOT_VERIFIED);
    };
    if backend.state != BackendState::Verified {
        return Some(ERR_BACKEND_NOT_VERIFIED);
    }
    let serves = match stage {
        "work" => backend.suitability.work.serves,
        _ => backend.suitability.review.serves,
    };
    if !serves {
        return Some(ERR_STAGE_NOT_SERVED);
    }
    if backend.transport == Transport::AcpStdio
        && backend.image.as_deref().is_none_or(|image| image.trim().is_empty())
    {
        return Some(ERR_IMAGE_EMPTY);
    }
    if backend.code_exchange == CodeExchange::GitBranch {
        let Some(host) = github_origin_host(root, store) else {
            return Some(ERR_EXCHANGE_NO_REMOTE);
        };
        let present = app.try_state::<crate::github_tokens::GithubTokens>().is_some_and(|tokens| {
            crate::github_tokens::project_token_present(store, &tokens, project_key, &host)
        });
        if !present {
            return Some(ERR_EXCHANGE_NO_TOKEN);
        }
    }
    None
}
