//! The connection grant: what the MCP server serves for the token of one
//! connection (AME-FR-JNOZ, EXA-FR-TXIH, EXA-FR-KDUH, EXA-FR-VFGQ,
//! EXA-FR-UGCT).

use std::sync::Arc;

use rig::completion::ToolDefinition;
use rig::tool::{DynamicTool, ToolErrorKind, ToolExecutionError};
use serde_json::Value;
use tauri::{AppHandle, Manager, Runtime};

use super::connections::{self, ConnectionRecord};
use crate::agent_mcp::skills::{IntakeSkill, SkillSource};
use crate::agent_mcp::{AgentCall, AgentTools};
use crate::factory::intake::model::RequestSource;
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

    /// EXA-FR-KDUH: whether the project of the connection is open. A call runs in
    /// its context.
    fn is_open(&self) -> bool {
        self.app.open_project_state().is_some_and(|p| p.require_synthesis_root().is_ok())
    }

    /// EXA-FR-TXIH: each tool of the contract surface, in its order. No other
    /// tool of the application comes into this list.
    fn tools(&self) -> Vec<DynamicTool> {
        let source = RequestSource::ExternalAgent {
            connection_id: self.record.id.clone(),
            name: self.record.name.clone(),
        };
        let mut tools = crate::tools::intake::tools(&self.app, &source);
        let brief = crate::tools::factory_tools::ReadFactoryBriefTool::new(self.app.clone());
        tools.push(crate::agent_conversations::tool_wiring::erase_tool(brief));
        tools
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

    fn definitions(&self) -> Vec<ToolDefinition> {
        self.tools().iter().map(DynamicTool::definition).collect()
    }

    fn call(&self, name: &str, arguments: Value) -> Option<AgentCall> {
        let tool = self.tools().into_iter().find(|tool| tool.name().as_str() == name)?;
        let tools = ConnectionTools { app: self.app.clone(), record: self.record.clone() };
        // The call runs in the context of the project, where the project is read.
        Some(Box::pin(async move {
            if !tools.is_open() {
                return Err(tools.closed());
            }
            tool.execute(arguments).await
        }))
    }

    /// EXA-FR-VFGQ.
    fn instructions(&self) -> Option<String> {
        Some(format!(
            "These tools bring work into the Factory of the project {} in Synthesis. When your user wants a feature, a fix, or another change to go through the Factory, send it with `submit_request` and do not build it yourself. Then read it with `read_requests`. Ask your user each question that the planning agent asks, and send the answers with `reply_to_request`: do not answer for your user. When the request waits for the Go, stop. The author gives the Go in Synthesis, and you cannot approve, start, or merge anything. The skill `synthesis-intake` says more.",
            self.project_name()
        ))
    }

    fn skills(&self) -> Option<Arc<dyn SkillSource>> {
        Some(Arc::new(IntakeSkill))
    }
}
