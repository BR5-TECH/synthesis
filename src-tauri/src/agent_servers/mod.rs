//! The servers with which a program outside the application talks to its agents,
//! to test them: the Agent Client Protocol (`APS-acp-server.md`) in `acp`, and
//! AG-UI (`AGS-agui-server.md`) in `agui`. Only a start option turns one on.
//!
//! [`Desk`] is all that a server needs of the application, and `desk` is its
//! production form. `session` turns what the application does into
//! [`SessionEvent`]s, which each protocol writes in its own way. `access` holds
//! the token, the checks of a request, and the address file.

mod access;
pub(crate) mod acp;
pub(crate) mod agui;
mod desk;
#[cfg(test)]
pub(crate) mod fake_desk;
pub mod options;
#[cfg(test)]
mod options_tests;
mod session;

use std::sync::Arc;

use tokio::sync::mpsc::UnboundedReceiver;

use crate::agent_conversations::{AgentTurn, DreamObserver};
use crate::agent_memory::model::Dream;
use crate::agent_surfaces::AgentSurface;
use crate::agui_events::LiveBatch;
use crate::comments::{AnswerUsage, Discussion};

pub use access::Running;
pub use desk::{AppDesk, OpenProject};

/// The servers that run, until the application ends.
struct Servers(Vec<Running>);

/// APS-FR-AFDS, AGS-FR-AQXY: the options of this process. A wrong option is the
/// sentence that ends the start.
pub fn from_arguments() -> Result<Option<options::Options>, String> {
    let options = options::parse(&std::env::args().skip(1).collect::<Vec<_>>())?;
    if let Some(options) = &options {
        crate::agent_memory::choose_store(options.memory);
    }
    Ok(options)
}

/// APS-FR-DSDP: end a start that has a wrong option.
#[cfg(feature = "desktop")]
pub(crate) fn refuse_start(reason: &str) -> ! {
    let _ = std::io::Write::write_all(&mut std::io::stderr(), format!("{reason}\n").as_bytes());
    std::process::exit(64);
}

/// Start the servers that `options` ask for. They run until the application ends.
pub fn launch<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    options: Option<options::Options>,
    open: Option<OpenProject>,
) -> Result<(), String> {
    use tauri::Manager;
    let Some(options) = options else { return Ok(()) };
    let folder = crate::fs::app_data_dir().map_err(|e| e.to_string())?;
    let desk = Arc::new(AppDesk::new(app.clone(), open));
    let mut servers = Vec::new();
    if let Some(address) = options.acp {
        servers.push(acp::start(address, desk.clone(), Some(&folder))?);
    }
    if let Some(address) = options.agui {
        servers.push(agui::start(address, desk, Some(&folder))?);
    }
    app.manage(Servers(servers));
    Ok(())
}

/// APS-FR-ALWO, AGS-FR-NLTB: the application ends, and the address files go.
pub fn on_exit<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    use tauri::Manager;
    if let Some(servers) = app.try_state::<Servers>() {
        servers.0.iter().for_each(Running::remove_file);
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
    Task(String),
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
            Place::Task(id) => format!("task:{id}"),
            Place::Note(id) => format!("note:{id}"),
        }
    }
}

/// What happened in a discussion of the application.
#[derive(Clone, Debug)]
pub enum DeskEvent {
    Turn(Box<AgentTurn>),
    Discussion(Box<Discussion>),
    /// AGS-FR-WKKJ: a part of the preview of a turn.
    Live(Box<LiveBatch>),
}

/// AGS-FR-NDVT: what a test event started.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Woken {
    /// The agent has nothing to do.
    Nobody,
    /// The id of the turn.
    Turn(String),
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
    /// AGS-FR-NFDQ: the id of the one project that is open.
    fn only_project(&self) -> Result<String, String>;
    /// AGS-FR-AUJY: the Dashboard conversation of `project`.
    fn dashboard(&self, project: &str) -> Result<Discussion, String>;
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
    /// AGS-FR-VINC: the record of an agent surface.
    fn surface(&self, project: &str, id: &str) -> Option<AgentSurface>;
    /// APS-FR-QVWX: what waits for the author in the discussion, as text.
    fn waiting(&self, project: &str, discussion: &Discussion) -> String;
    fn subscribe(&self) -> UnboundedReceiver<DeskEvent>;
    /// Ask for the events that the application still holds back.
    fn nudge(&self);
    /// MNT-FR-XHNT. The error is a code. It returns when the triage ended, which
    /// can take a minute.
    fn send_event(&self, project: &str, text: &str) -> Result<Woken, String>;
    /// DRM-FR-SUQD. The error is a code. It returns when the dream ended.
    fn dream(&self, project: &str, observer: DreamObserver) -> Result<Dream, String>;
    fn stop_dream(&self, project: &str);
}

/// APS-FR-WFGW: what each protocol tells a client.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SessionEvent {
    UserMessage {
        id: String,
        text: String,
    },
    AgentMessage {
        id: String,
        /// The name of the agent.
        agent: String,
        model: Option<String>,
        text: String,
        usage: Option<AnswerUsage>,
    },
    /// AGS-FR-VINC: the last message carries this agent surface.
    Panel {
        surface_id: String,
    },
    /// APS-FR-QVWX: what a turn left for the author to answer.
    Waiting {
        id: String,
        text: String,
        /// The text is that of the last comment, which the client has.
        told: bool,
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
