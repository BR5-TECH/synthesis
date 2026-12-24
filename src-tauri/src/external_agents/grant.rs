//! The connection grant: what the MCP server serves for the token of one
//! connection (AME-FR-JNOZ, EXA-FR-TXIH, EXA-FR-KDUH, EXA-FR-VFGQ).

use std::sync::{Arc, OnceLock};

use rig::completion::ToolDefinition;
use rig::tool::{ToolErrorKind, ToolExecutionError};
use serde_json::Value;
use tauri::{AppHandle, Manager, Runtime};

use super::connections::{self, ConnectionRecord};
use super::tool_set::{self, Caller};
use crate::agent_conversations::OwnedRoots;
use crate::agent_mcp::skills::{ProjectSkills, SkillSource};
use crate::agent_mcp::{AgentCall, AgentTools};
use crate::global_settings::GlobalSettingsStore;
use crate::logging::LogSink;
use crate::project::OpenProject as _;
use crate::project_scope::context;
use crate::project_scope::events::EmitToProject as _;

/// The tools of one connection.
pub struct ConnectionTools<R: Runtime> {
    app: AppHandle<R>,
    record: ConnectionRecord,
}

/// The grant of the connection that a token key names, with its use noted.
pub fn find<R: Runtime>(app: &AppHandle<R>, key: &[u8; 32]) -> Option<Arc<dyn AgentTools>>
where
    AppHandle<R>: LogSink + Clone + Send + Sync + 'static,
{
    let store = app.state::<GlobalSettingsStore>();
    let record = connections::find(&store, key)?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() as i64);
    if connections::use_is_due(&record, now) {
        // The write goes to a thread of its own: this runs on a thread that
        // carries the calls of every turn.
        let (app, record) = (app.clone(), record.clone());
        std::thread::spawn(move || {
            let store = app.state::<GlobalSettingsStore>();
            if connections::note_used(&store, &record, now) {
                // EXA-FR-WCES: to the window of the project of the connection.
                context::run_in(&record.project_id, || {
                    let _ = app.emit_project(super::commands::CHANGED, ());
                });
            }
        });
    }
    Some(Arc::new(ConnectionTools { app: app.clone(), record }))
}

impl<R: Runtime> ConnectionTools<R>
where
    AppHandle<R>: LogSink + Clone + Send + Sync + 'static,
{
    /// The last segment of the project id (PWN-FR-EKKX).
    fn project_name(&self) -> &str {
        self.record.project_id.rsplit(['/', '\\']).next().unwrap_or(&self.record.project_id)
    }

    fn closed(&self) -> ToolExecutionError {
        ToolExecutionError::new(
            ToolErrorKind::Other,
            format!(
                "Open the project {} in Synthesis, then call this tool again.",
                self.project_name()
            ),
        )
        .with_retryable(true)
        .with_code(connections::ERR_NO_PROJECT_OPEN)
    }

    /// The roots of the project, while it is open.
    fn roots(&self) -> Option<OwnedRoots> {
        let project = self.app.open_project_state()?;
        let synthesis = project.require_synthesis_root().ok()?;
        Some(
            OwnedRoots::new(project.require_root().ok()?, project.require_store().ok()?)
                .with_synthesis(synthesis),
        )
    }
}

/// EXA-FR-VEGB: the file session of one call. It ends with the call.
struct FileSession<R: Runtime> {
    app: AppHandle<R>,
    id: String,
}

impl<R: Runtime> FileSession<R> {
    fn open(app: &AppHandle<R>) -> FileSession<R> {
        let id = format!("external-{}", crate::notes::new_note_id());
        if let Some(state) = crate::fs::project_fs_state(app) {
            // A tool that reads a file refuses where its session is not open.
            let _ = state.open_agent_session(&id);
        }
        FileSession { app: app.clone(), id }
    }
}

impl<R: Runtime> Drop for FileSession<R> {
    fn drop(&mut self) {
        if let Some(state) = crate::fs::project_fs_state(&self.app) {
            state.close_agent_session(&self.id);
        }
    }
}

impl<R: Runtime> AgentTools for ConnectionTools<R>
where
    AppHandle<R>: LogSink + Clone + Send + Sync + 'static,
{
    fn kind(&self) -> &'static str {
        "connection"
    }

    fn project_id(&self) -> &str {
        &self.record.project_id
    }

    /// EXA-FR-TXIH: fixed text, so it is made one time.
    fn definitions(&self) -> Vec<ToolDefinition> {
        static DEFINITIONS: OnceLock<Vec<ToolDefinition>> = OnceLock::new();
        if let Some(made) = DEFINITIONS.get() {
            return made.clone();
        }
        let Some(access) = crate::fs::ide_instance(&self.app) else { return Vec::new() };
        let anywhere = crate::fs::RootFs::new(std::env::temp_dir(), access);
        DEFINITIONS.get_or_init(|| tool_set::definitions(&self.app, &anywhere)).clone()
    }

    fn call(&self, name: &str, arguments: Value) -> Option<AgentCall> {
        if !tool_set::serves(name) {
            return None;
        }
        let tools = ConnectionTools { app: self.app.clone(), record: self.record.clone() };
        let name = name.to_string();
        // The call runs in the context of the project, where the roots are read.
        Some(Box::pin(async move {
            let roots = tools.roots().ok_or_else(|| tools.closed())?;
            let session = FileSession::open(&tools.app);
            let caller = Caller {
                app: &tools.app,
                roots,
                author: super::participant(&tools.record.id, &tools.record.name),
                session: &session.id,
            };
            let found = caller.tool(&name, arguments);
            let (tool, arguments) = found.unwrap_or_else(|| Err(tools.closed()))?;
            tool.execute(arguments).await
        }))
    }

    /// EXA-FR-VFGQ.
    fn instructions(&self) -> Option<String> {
        Some(format!(
            "These tools work on the project {} in Synthesis. You can read the project, propose changes, and pause new runs. The author decides each proposal in Synthesis, and you cannot approve, start, resume, or merge anything. Propose in a discussion: open one with `open_discussion`, and read what the author decided with `read_discussion`. Load the skill `synthesis-factory` before you change the plan, a change, or the Factory, and before you compare the HLD with the specifications.",
            self.project_name()
        ))
    }

    fn skills(&self) -> Option<Arc<dyn SkillSource>> {
        Some(Arc::new(ProjectSkills { app: self.app.clone() }))
    }
}
