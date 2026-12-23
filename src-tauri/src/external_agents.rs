//! External agent connections (`EXA-external-agent-connections.md`).
//!
//! An agent outside the application, such as Claude Code in a terminal of the
//! author, reaches the tools and the skills of one project through the MCP
//! server of the application. The author creates the connection and can remove
//! it. The agent has the limits of each agent of the application: it reads, it
//! proposes, and it can pause new runs.

use tauri::{AppHandle, Manager, Runtime};

use crate::comments::Participant;
use crate::global_settings::GlobalSettingsStore;
use crate::logging::{self, Domain, LogSink, BUFFER};

pub mod commands;
pub mod connections;
pub mod grant;
pub mod proposal_states;
pub mod tool_set;

#[cfg(test)]
mod tests;

/// CMS-FR-TGAL: the start of the agent id of an external agent. An id of the
/// agent registry has no colon.
const AGENT_ID_PREFIX: &str = "external:";
/// CMS-FR-TGAL: the title of each external agent.
const AGENT_TITLE: &str = "External agent";

/// EXA-FR-FQKG, CMS-FR-TGAL: the author of what a connection writes.
pub fn participant(connection_id: &str, name: &str) -> Participant {
    Participant::Agent {
        agent_id: format!("{AGENT_ID_PREFIX}{connection_id}"),
        handle: name.to_string(),
        model: None,
        title: Some(AGENT_TITLE.to_string()),
    }
}

/// AGC-FR-HIOA: whether a participant is an external agent, for which no
/// operation starts a turn.
pub fn is_external(participant: &Participant) -> bool {
    matches!(participant, Participant::Agent { agent_id, .. } if agent_id.starts_with(AGENT_ID_PREFIX))
}

/// FDS-FR-FZIK: the names of the external agents of the open project.
pub fn connection_names<R: Runtime>(app: &AppHandle<R>) -> Vec<String> {
    use crate::project::OpenProject as _;
    let (Some(project), Some(store)) =
        (app.open_project_state(), app.try_state::<GlobalSettingsStore>())
    else {
        return Vec::new();
    };
    let id = project.slot_key();
    let saved = store.load_external_connections().unwrap_or_default();
    saved.connections.iter().filter(|c| c.project_id == id).map(|c| c.name.clone()).collect()
}

/// EXA-FR-GSGW, EXA-FR-DRNT: tell the MCP server which port to use and how to
/// find a connection, and start it where a connection exists. Called once at the
/// start of the application.
pub fn install<R: Runtime>(app: &AppHandle<R>)
where
    AppHandle<R>: LogSink + Clone + Send + Sync + 'static,
{
    let store = app.state::<GlobalSettingsStore>();
    let saved = store.load_external_connections().unwrap_or_else(|error| {
        logging::log_error(
            app,
            &BUFFER,
            &[Domain::Ai, Domain::Backend],
            "the external connections could not be read",
            crate::log_fields! { "error" => error },
        );
        Default::default()
    });
    crate::agent_mcp::prefer_port(saved.port);
    let lookup = app.clone();
    crate::agent_mcp::install_connections(Box::new(move |key| grant::find(&lookup, key)));
    if !saved.connections.is_empty() {
        // The start reads the trust store of nothing and binds one port, but it
        // is not work for the thread that draws the first window.
        std::thread::spawn(|| {
            let _ = crate::agent_mcp::agent_mcp_endpoint();
        });
    }
}
