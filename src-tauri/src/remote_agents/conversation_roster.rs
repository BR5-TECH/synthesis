//! The remote agents as agents of the roster (RAC-FR-LPIS): for the list of the
//! surfaces, and for a call by name.

use tauri::Runtime;

use super::commands::{code_of, context};
use super::conversation::{Callee, Unavailable};
use crate::agents::{Agent, AgentAvailability, AgentScope, ProjectAgent, RemoteMark};
use crate::log_fields;
use crate::logging::{log_warn, Domain, BUFFER};

/// The agent record of a remote agent. It has no model and no instructions.
pub fn agent_of(callee: &Callee) -> Agent {
    Agent {
        id: callee.agent_id.clone(),
        nickname: callee.nickname.clone(),
        title: callee.title.clone(),
        remote: Some(RemoteMark { level: callee.effective, reason: callee.reason }),
        ..Agent::default()
    }
}

/// The entry of one remote agent. A Project agent of the same nickname wins
/// (RAC-FR-PPFL).
fn entry_of(callee: &Callee, local: &[ProjectAgent]) -> ProjectAgent {
    let taken = local.iter().any(|p| {
        p.scope == AgentScope::Project && p.agent.nickname.eq_ignore_ascii_case(&callee.nickname)
    });
    let mut agent = agent_of(callee);
    if taken {
        agent.remote =
            Some(RemoteMark { level: callee.effective, reason: Some(Unavailable::NicknameTaken) });
    }
    let availability = match agent.remote.and_then(|r| r.reason) {
        Some(_) => AgentAvailability::RemoteUnavailable,
        None => AgentAvailability::Ready,
    };
    ProjectAgent { agent, scope: AgentScope::Remote, availability }
}

/// The remote agents of the open project, after the local agents `local`. A
/// project whose addresses do not read has none.
pub fn entries<R: Runtime>(app: &tauri::AppHandle<R>, local: &[ProjectAgent]) -> Vec<ProjectAgent> {
    let Ok(context) = context(app) else { return Vec::new() };
    match context.callees() {
        Ok(callees) => callees.iter().map(|callee| entry_of(callee, local)).collect(),
        Err(error) => {
            log_warn(
                app,
                &BUFFER,
                &[Domain::Backend],
                "remote agents not listed",
                log_fields! { "error" => code_of(&error) },
            );
            Vec::new()
        }
    }
}

/// The remote agent that `nickname` calls, where no local agent has the name.
pub fn called<R: Runtime>(app: &tauri::AppHandle<R>, nickname: &str) -> Option<Callee> {
    let context = context(app).ok()?;
    let callees = context.callees().ok()?;
    callees.into_iter().find(|c| c.nickname.eq_ignore_ascii_case(nickname))
}
