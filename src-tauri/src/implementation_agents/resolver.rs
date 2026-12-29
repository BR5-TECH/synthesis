//! Which adapter a role of a project is bound to (`IMA-implementation-agents.md`
//! IMA-FR-HTJC, IMA-FR-XOPN, IMA-FR-YBGL).
//!
//! This is the one place that knows every adapter. A new kind of agent adds
//! its adapter here, and the run does not change.

use std::collections::BTreeMap;

use tauri::{AppHandle, Manager, Runtime};

use super::a2a::A2aAgent;
use super::acp::AcpAgent;
use super::{AgentIdentity, AgentRole, ImplementationAgent, TurnFailure};
use crate::agent_protocols::{Protocol, ProtocolBackendRecord};
use crate::agentic::AgenticIntegrations;
use crate::global_settings::GlobalSettingsStore;
use crate::tools::agent_exec::adapter::{CliAdapter, CliSelection, Executors, ProjectPlaces};

/// The project resolves no agent for a role. `code` is the typed distinction
/// of AIC-FR-19.
pub fn unresolved(code: &str) -> TurnFailure {
    TurnFailure::not_started(
        "integration_unresolved",
        "The project has no agentic integration to run the turn with. Choose one in Settings → Project basics → Project.",
        &format_args!("IntegrationUnresolved({code:?})"),
    )
}

/// IMA-FR-HTJC: the agent of `role`, resolved now. `overrides` are the stage
/// overrides of a Factory item (FOR-FR-KNKB, FOR-FR-TFKN).
pub fn agent_for<R: Runtime>(
    app: &AppHandle<R>,
    project_key: &str,
    role: AgentRole,
    overrides: Option<&BTreeMap<String, String>>,
) -> Result<Box<dyn ImplementationAgent>, TurnFailure> {
    let (store, integrations) = settings(app)?;
    let invocation = crate::agentic::resolve_agentic_invocation_with(
        &store,
        &integrations,
        project_key,
        Some(role.as_str()),
        overrides,
    )
    .map_err(|code| unresolved(&code))?;
    Ok(match CliSelection::of(invocation) {
        Ok(selection) => Box::new(CliAdapter {
            app: app.clone(),
            project_key: project_key.to_string(),
            selection,
            executors: Executors {
                launch: crate::graduation::remote_run::launch_of,
                note: crate::graduation::executors::note_outcome,
            },
        }),
        Err((backend_id, protocol)) => {
            let record = record_of(&store, &backend_id);
            connected_agent(app, project_key, &backend_id, protocol, record)
        }
    })
}

/// IMA-FR-WQCP: the agent of `role` for a start check. A stage override that
/// names a backend gives that backend's adapter, also where the backend does
/// not serve the stage now, so that the check can name the cause.
pub fn agent_to_check<R: Runtime>(
    app: &AppHandle<R>,
    project_key: &str,
    role: AgentRole,
) -> Result<Box<dyn ImplementationAgent>, TurnFailure> {
    let (store, _) = settings(app)?;
    let overrides = match project_key.is_empty() {
        true => BTreeMap::new(),
        false => store.load_agentic_stage_overrides(project_key).unwrap_or_default(),
    };
    let backend_id =
        overrides.get(role.as_str()).and_then(|stored| crate::agentic::backend_reference(stored));
    match backend_id {
        Some(backend_id) => {
            let record = record_of(&store, backend_id);
            let protocol = record.as_ref().map(|r| r.protocol).unwrap_or_default();
            Ok(connected_agent(app, project_key, backend_id, protocol, record))
        }
        None => agent_for(app, project_key, role, None),
    }
}

/// Who does the turns of a role, by the names that the author knows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    /// The CLI, or the connected agent.
    pub agent: String,
    /// `None` for the default of the agent, and for a connected agent, which holds
    /// its own model (AIC-FR-19).
    pub model: Option<String>,
    pub effort: Option<String>,
}

/// DRT-FR-QCTB: the agent, the model, and the effort of `role` in the open project. An
/// agent that does not resolve has an empty name.
pub fn selection_of<R: Runtime>(app: &AppHandle<R>, role: AgentRole) -> Selection {
    use crate::agentic::AgenticInvocation;
    use crate::project::OpenProject as _;
    let key = app.open_project_state().map(|project| project.slot_key()).unwrap_or_default();
    let Ok((store, integrations)) = settings(app) else { return Selection::default() };
    let stage = Some(role.as_str());
    match crate::agentic::resolve_agentic_invocation_with(&store, &integrations, &key, stage, None)
    {
        Ok(AgenticInvocation::Cli { vendor, model_id, effort_id, .. }) => Selection {
            agent: crate::agentic::vendor_descriptor(&vendor)
                .map_or(vendor.clone(), |known| known.display_name.to_string()),
            model: model_id,
            effort: effort_id,
        },
        Ok(AgenticInvocation::Protocol { backend_id, .. }) => Selection {
            agent: record_of(&store, &backend_id).map_or(backend_id, |record| record.name),
            ..Selection::default()
        },
        Err(_) => Selection::default(),
    }
}

type Settings<'a> = (tauri::State<'a, GlobalSettingsStore>, tauri::State<'a, AgenticIntegrations>);

fn settings<R: Runtime>(app: &AppHandle<R>) -> Result<Settings<'_>, TurnFailure> {
    let store =
        app.try_state::<GlobalSettingsStore>().ok_or_else(|| unresolved("no_settings_store"))?;
    let integrations =
        app.try_state::<AgenticIntegrations>().ok_or_else(|| unresolved("no_integrations"))?;
    Ok((store, integrations))
}

fn record_of(store: &GlobalSettingsStore, backend_id: &str) -> Option<ProtocolBackendRecord> {
    store.load_protocol_registry().ok()?.into_iter().find(|record| record.id == backend_id)
}

fn connected_agent<R: Runtime>(
    app: &AppHandle<R>,
    project_key: &str,
    backend_id: &str,
    protocol: Protocol,
    record: Option<ProtocolBackendRecord>,
) -> Box<dyn ImplementationAgent> {
    let record = record.unwrap_or_default();
    let identity = AgentIdentity::Protocol {
        backend_id: backend_id.to_string(),
        name: record.name,
        protocol: protocol.as_str().to_string(),
        transport: record.transport.as_str().to_string(),
    };
    let (app, project_key, backend_id) =
        (app.clone(), project_key.to_string(), backend_id.to_string());
    match protocol {
        Protocol::A2a => Box::new(A2aAgent { app, project_key, backend_id, identity }),
        Protocol::Acp => {
            let places =
                Box::new(ProjectPlaces { app: app.clone(), project_key: project_key.clone() });
            Box::new(AcpAgent { app, project_key, backend_id, identity, places })
        }
    }
}
