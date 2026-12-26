//! `APS-acp-server.md`: a server of the Agent Client Protocol with which a
//! program outside the application talks to the default agent. It exists to test
//! the agent, and only a start option turns it on (APS-FR-AFDS).
//!
//! `listener` takes the connections, `connection` speaks JSON-RPC, `session`
//! turns what the application does into [`SessionEvent`]s, and `encode` writes
//! those for one version of the protocol. [`Desk`] is all that the server needs
//! of the application, and `desk` is its production form.

mod connection;
mod desk;
mod encode;
mod listener;
pub mod options;
mod session;
#[cfg(test)]
pub(crate) mod tests;

use tokio::sync::mpsc::UnboundedReceiver;

use crate::agent_conversations::AgentTurn;
use crate::comments::Discussion;

pub use desk::{AppDesk, OpenProject};
pub use listener::start;

/// APS-FR-AFDS: the options of this process. A wrong option is the sentence that
/// ends the start.
pub fn from_arguments() -> Result<Option<options::Options>, String> {
    let options = options::parse(&std::env::args().skip(1).collect::<Vec<_>>())?;
    if let Some(options) = &options {
        crate::agent_memory::choose_store(options.memory);
    }
    Ok(options)
}

/// Start the server where `options` ask for it. It runs until the application
/// ends.
pub fn launch<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    options: Option<options::Options>,
    open: Option<OpenProject>,
) -> Result<(), String> {
    use tauri::Manager;
    let Some(options) = options else { return Ok(()) };
    let folder = crate::fs::app_data_dir().map_err(|e| e.to_string())?;
    let desk = std::sync::Arc::new(AppDesk::new(app.clone(), open));
    app.manage(start(options.address, desk, Some(&folder))?);
    Ok(())
}

/// APS-FR-ALWO: the application ends, and its address file goes.
pub fn on_exit<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    use tauri::Manager;
    if let Some(running) = app.try_state::<listener::Running>() {
        running.remove_file();
    }
}

/// APS-FR-URSX: where the prompts of a session go.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Place {
    Project,
    Map,
    Floor,
    Planning,
    Reconcile,
    Draft(String),
    Note(String),
}

impl Place {
    pub fn value(&self) -> String {
        match self {
            Place::Project => "project".into(),
            Place::Map => "map".into(),
            Place::Floor => "floor".into(),
            Place::Planning => "planning".into(),
            Place::Reconcile => "reconcile".into(),
            Place::Draft(id) => format!("draft:{id}"),
            Place::Note(id) => format!("note:{id}"),
        }
    }
}

/// What happened in a discussion of the application.
#[derive(Clone, Debug)]
pub enum DeskEvent {
    Turn(Box<AgentTurn>),
    Discussion(Box<Discussion>),
}

/// A prompt that became a comment.
#[derive(Clone, Debug)]
pub struct Posted {
    pub discussion: Discussion,
    pub comment_id: String,
    /// The turns that answer it, or the typed code why there is none.
    pub turns: Result<Vec<String>, String>,
}

/// What the server needs of the application. Each call is short and blocks.
pub trait Desk: Send + Sync + 'static {
    /// APS-FR-LIDD: the id of the project at `path`, opened where the program
    /// can open it.
    fn open_project(&self, path: &str) -> Result<String, String>;
    /// APS-FR-URSX: the places of `project`, each with its name.
    fn places(&self, project: &str) -> Vec<(Place, String)>;
    /// APS-FR-YYHD: append `text` as a comment of the author, and start the
    /// turns that answer it. With no `discussion` yet, open one. On the project
    /// itself it gets the id `session`.
    fn post(
        &self,
        project: &str,
        place: &Place,
        discussion: Option<&str>,
        session: &str,
        text: &str,
    ) -> Result<Posted, String>;
    fn cancel(&self, project: &str, turn_id: &str);
    fn discussion(&self, project: &str, id: &str) -> Option<Discussion>;
    /// APS-FR-GXAI: the discussions about each open project, with its path.
    fn sessions(&self) -> Vec<(String, Discussion)>;
    /// APS-FR-QVWX: what waits for the author in the discussion, as text.
    fn waiting(&self, project: &str, discussion: &Discussion) -> String;
    fn subscribe(&self) -> UnboundedReceiver<DeskEvent>;
    /// Ask for the events that the application still holds back.
    fn nudge(&self);
}

/// APS-FR-WFGW: what both versions of the protocol tell a client.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SessionEvent {
    UserMessage {
        id: String,
        text: String,
    },
    AgentMessage {
        id: String,
        text: String,
    },
    TurnStarted,
    ToolCall {
        id: String,
        name: String,
        input: Option<String>,
        state: ToolState,
        new: bool,
    },
    /// No turn of the session runs any more.
    Idle(Outcome),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolState {
    Running,
    Done,
    Failed,
}

/// APS-FR-JVSG.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    EndTurn,
    Cancelled,
    /// The typed failure code of the turn.
    Failed(String),
}
