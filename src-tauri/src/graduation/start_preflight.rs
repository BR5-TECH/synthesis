//! The agent preflight of a run start (GSU-FR-GLVQ, GSU-FR-LWDT).

use super::*;
use crate::implementation_agents::{refusal, resolver, AgentRole, ImplementationAgent, StartStep};
use crate::project::OpenProject as _;

/// GSU-FR-GLVQ: the agents that a run binds. The merge turns resolve as these
/// two (AIC-FR-ZTTQ).
const RUN_ROLES: [AgentRole; 2] = [AgentRole::Work, AgentRole::Review];

/// GSU-FR-GLVQ: the machine must be able to execute an agent before a run
/// exists. It probes nothing: configuration and verification state alone.
/// Every agent of the run must pass, first with its settings and then with
/// what it needs of this machine.
pub(crate) fn image_preflight<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> Result<(), String> {
    app.open_project_state()
        .and_then(|state| state.require_root().ok())
        .ok_or_else(|| ERR_NO_PROJECT_OPEN.to_string())?;
    let project_key = queue::project_key(app);
    let mut agents: Vec<(AgentRole, Box<dyn ImplementationAgent>)> = Vec::new();
    for role in RUN_ROLES {
        let agent = resolver::agent_to_check(app, &project_key, role)
            .map_err(|_| refusal::VENDOR_EXECUTION_UNSUPPORTED.to_string())?;
        agent.check_start(role, StartStep::Configuration)?;
        agents.push((role, agent));
    }
    agents.iter().try_for_each(|(role, agent)| agent.check_start(*role, StartStep::Machine))
}
