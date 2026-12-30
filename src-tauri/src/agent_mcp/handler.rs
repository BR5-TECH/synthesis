//! The MCP side of the endpoint: one `rmcp` server handler for the request of
//! one grant (AME-FR-ERCC, AME-FR-RQPI, AME-FR-VCVJ, AME-FR-ZJRC, AME-FR-PTSI).
//!
//! The protocol keeps no session, so the listener makes one handler for each
//! request and gives it the grant that the token of the request selected.

use std::sync::Arc;

use rig::tool::{ToolExecutionError, ToolOutput};
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, ErrorData,
    GetSkillRequestParams, GetSkillResult, Implementation, ListResourcesResult, ListSkillsResult,
    ListToolsResult, MetaObject, PaginatedRequestParams, ReadResourceRequestParams,
    ReadResourceResponse, ReadResourceResult, ResourceContents, ServerCapabilities, ServerConfig,
    Skill, Tool, ToolAnnotations,
};
use rmcp::service::RequestContext;
use rmcp::{RoleServer, ServerHandler};
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use super::skills::{mime_type, resource_of, SkillSource};
use super::{AgentTools, Grant, Granted, ToolAnswer, ToolCall, SERVER_NAME, TURN_ENDED};
use crate::log_fields;
use crate::logging::{self, Domain, Unpublished, BUFFER};

/// AME-FR-ZJRC: the keys of the `_meta` of a result.
pub const META_ENDS_TURN: &str = "synthesis/endsTurn";
pub const META_KIND: &str = "synthesis/kind";
pub const META_RETRYABLE: &str = "synthesis/retryable";
pub const META_CODE: &str = "synthesis/code";

/// The text of a tool that stopped with no answer, such as one that panicked.
pub const TOOL_FAILED: &str =
    "That tool could not be run. Answer with what you already have, or continue without it.";
/// The code of [`TOOL_FAILED`].
pub const TOOL_FAILED_CODE: &str = "tool_failed";

/// The handler of one request.
#[derive(Clone)]
pub(super) struct GrantHandler {
    pub(super) grant: Arc<Grant>,
}

/// AME-FR-ZOQN: one `tools/list` entry with its annotations.
pub(super) fn annotated(mut tool: Tool) -> Tool {
    let name = tool.name.as_ref();
    let read_only = crate::agent_conversations::is_read_only_tool(name)
        || name == crate::tools::read_discussion::READ_DISCUSSION
        || [
            crate::tools::intake::READ_REQUESTS,
            crate::tools::milestone_tool::READ_TOOL,
            crate::tools::author_tools::READ_DECISIONS_TOOL,
            crate::tools::pull_request_tools::GET_TOOL,
            // RTK-FR-PZOX, LUI-FR-KVQD.
            crate::tools::read_ticket::NAME,
            crate::tools::list_unplanned_issues::NAME,
        ]
        .contains(&name);
    tool.annotations = Some(ToolAnnotations::new().read_only(read_only).destructive(false));
    tool
}

fn tool_of(definition: rig::completion::ToolDefinition) -> Option<Tool> {
    let Value::Object(schema) = definition.parameters else { return None };
    Some(Tool::new(definition.name.to_string(), definition.description, Arc::new(schema)))
}

impl GrantHandler {
    fn tools(&self) -> Vec<Tool> {
        let tools: Vec<Tool> = match &self.grant.tools {
            Granted::Launch(served) => served
                .definitions()
                .into_iter()
                .filter_map(|definition| serde_json::from_value(definition).ok())
                .collect(),
            Granted::Agent(agent) => agent.definitions().into_iter().filter_map(tool_of).collect(),
        };
        tools.into_iter().map(annotated).collect()
    }

    /// AME-FR-XLJK, AME-FR-CEML: the calls of a launch grant run one at a time,
    /// and a waiting call leaves the order before it waits.
    async fn call_launch(
        &self,
        served: &Arc<dyn super::ServedTools>,
        name: &str,
        arguments: Value,
        gone: &CancellationToken,
    ) -> Option<CallToolResult> {
        let call = {
            let _one_at_a_time = self.grant.order.lock().await;
            let served = Arc::clone(served);
            let tool = name.to_string();
            tokio::task::spawn_blocking(move || served.call(&tool, arguments))
                .await
                .unwrap_or_else(|_| {
                    Some(ToolCall::Ready(ToolAnswer::Refused(TOOL_FAILED.to_string())))
                })?
        };
        let answer = match call {
            ToolCall::Ready(answer) => answer,
            ToolCall::Waiting(answer) => self.settle(name, answer, gone).await,
        };
        log_call("launch", name, matches!(answer, ToolAnswer::Data(_)));
        Some(match answer {
            ToolAnswer::Data(data) => data_result(data),
            ToolAnswer::Refused(message) => {
                CallToolResult::error(vec![ContentBlock::text(message)])
            }
        })
    }

    /// AME-FR-WAOV, AME-FR-BCTT, AME-FR-GMVJ: wait for the answer with no time
    /// limit. The end of the grant and the end of the connection stop the wait.
    async fn settle(
        &self,
        tool: &str,
        answer: super::WaitingAnswer,
        gone: &CancellationToken,
    ) -> ToolAnswer {
        logging::log_debug(
            &Unpublished,
            &BUFFER,
            &[Domain::Ai, Domain::Backend],
            "agent MCP tool call waits",
            log_fields! { "tool" => tool },
        );
        let mut watch = WaitWatch {
            tool: tool.to_string(),
            started: std::time::Instant::now(),
            ended: "connection_closed",
        };
        let answer = tokio::select! {
            answer = answer => answer,
            _ = self.grant.ended.wait() => ToolAnswer::Refused(TURN_ENDED.to_string()),
            _ = gone.cancelled() => return ToolAnswer::Refused(TURN_ENDED.to_string()),
        };
        watch.ended = match &answer {
            ToolAnswer::Refused(message) if message == TURN_ENDED => "grant_ended",
            _ => "answered",
        };
        answer
    }

    /// AME-FR-TLTT, AME-FR-GPRQ: one call of a turn grant or a connection
    /// grant, on a thread of its own and in the context of its project.
    async fn call_agent(
        &self,
        agent: &Arc<dyn AgentTools>,
        name: &str,
        arguments: Value,
        gone: &CancellationToken,
    ) -> Option<CallToolResult> {
        let call = agent.call(name, arguments)?;
        let outcome = run_on_thread(name, agent.project_id().to_string(), call, gone).await;
        log_call(agent.kind(), name, outcome.is_ok());
        let mut result = match &outcome {
            Ok(output) => output_result(output),
            Err(error) => CallToolResult::error(vec![ContentBlock::text(error.message())]),
        };
        let mut meta = MetaObject::default();
        meta.insert(META_ENDS_TURN.into(), Value::Bool(outcome.is_ok() && agent.ended()));
        if let Err(error) = &outcome {
            meta.insert(META_KIND.into(), error.kind().as_str().into());
            if let Some(retryable) = error.retryable() {
                meta.insert(META_RETRYABLE.into(), retryable.into());
            }
            if let Some(code) = error.code() {
                meta.insert(META_CODE.into(), code.into());
            }
        }
        result.meta = Some(meta);
        Some(result)
    }
}

impl GrantHandler {
    /// AME-FR-OLKK, AME-FR-GPRQ: read the skills of the grant in the context of
    /// its project, on a thread that can block. Another grant has none.
    async fn skills<T: Send + 'static>(
        &self,
        work: impl FnOnce(&dyn SkillSource) -> T + Send + 'static,
    ) -> Result<T, ErrorData> {
        let (Granted::Agent(agent), Some(source)) = (&self.grant.tools, self.grant.tools.skills())
        else {
            return Err(ErrorData::new(
                rmcp::model::ErrorCode::METHOD_NOT_FOUND,
                "Method not found",
                None,
            ));
        };
        let project = agent.project_id().to_string();
        tokio::task::spawn_blocking(move || {
            crate::project_scope::context::run_in_project(&project, || work(source.as_ref()))
        })
        .await
        .map_err(|_| ErrorData::internal_error("The skills could not be read", None))
    }
}

/// Run `call` on a new thread with a runtime of its own. The end of the
/// connection drops the call. A tool can block its thread, so no thread of the
/// endpoint runs it.
async fn run_on_thread(
    tool: &str,
    project_id: String,
    call: super::AgentCall,
    gone: &CancellationToken,
) -> Result<ToolOutput, ToolExecutionError> {
    // A tool that panicked, or a thread or a runtime that did not start: a
    // defect, and not a refusal of the tool.
    let failed = |cause: &str| {
        logging::log_error(
            &Unpublished,
            &BUFFER,
            &[Domain::Ai, Domain::Backend],
            "agent MCP tool call failed",
            log_fields! { "tool" => tool, "cause" => cause },
        );
        ToolExecutionError::other(TOOL_FAILED).with_retryable(false).with_code(TOOL_FAILED_CODE)
    };
    let (sender, receiver) = tokio::sync::oneshot::channel();
    let ended = gone.clone();
    let work = move || {
        let Ok(runtime) = tokio::runtime::Builder::new_current_thread().enable_all().build() else {
            return;
        };
        let outcome = runtime.block_on(async move {
            tokio::select! {
                outcome = call => Some(outcome),
                _ = ended.cancelled() => None,
            }
        });
        if let Some(outcome) = outcome {
            let _ = sender.send(outcome);
        }
        runtime.shutdown_background();
    };
    let started = std::thread::Builder::new()
        .name("agent-mcp-call".into())
        .spawn(move || crate::project_scope::context::run_in_project(&project_id, work));
    match started {
        Err(_) => Err(failed("no_thread")),
        Ok(_) => receiver.await.unwrap_or_else(|_| match gone.is_cancelled() {
            // Nobody reads the answer of a call whose connection closed.
            true => Err(ToolExecutionError::cancelled(TURN_ENDED)),
            false => Err(failed("no_answer")),
        }),
    }
}

/// AME-FR-PTSI: data is JSON text and the same value in `structuredContent`.
fn data_result(data: Value) -> CallToolResult {
    let mut result = CallToolResult::success(vec![ContentBlock::text(data.to_string())]);
    result.structured_content = Some(data);
    result
}

/// AME-FR-PTSI: a document is one text block as it is.
fn output_result(output: &ToolOutput) -> CallToolResult {
    match output.as_json() {
        Some(data) if data.is_object() => data_result(data.clone()),
        _ => CallToolResult::success(vec![ContentBlock::text(output.render())]),
    }
}

/// AME-FR-NWWL: the grant, the tool, and the outcome, never the arguments.
fn log_call(grant: &str, tool: &str, accepted: bool) {
    logging::log_debug(
        &Unpublished,
        &BUFFER,
        &[Domain::Ai, Domain::Backend],
        "agent MCP tool call",
        log_fields! { "grant" => grant, "tool" => tool, "accepted" => accepted },
    );
}

/// AME-FR-BCTT: logs the end of one waiting call, with the waited time. A
/// call dropped before it ended is one whose connection closed.
struct WaitWatch {
    tool: String,
    started: std::time::Instant,
    ended: &'static str,
}

impl Drop for WaitWatch {
    fn drop(&mut self) {
        logging::log_info(
            &Unpublished,
            &BUFFER,
            &[Domain::Ai, Domain::Backend],
            "agent MCP waiting call ended",
            log_fields! {
                "tool" => self.tool.as_str(),
                "ended" => self.ended,
                "waited_s" => self.started.elapsed().as_secs() as i64,
            },
        );
    }
}

impl ServerHandler for GrantHandler {
    fn get_info(&self) -> ServerConfig {
        let tools = ServerCapabilities::builder().enable_tools();
        // AME-FR-OLKK: a connection grant alone has skills.
        let mut info = ServerConfig::new(match self.grant.tools.skills() {
            Some(_) => tools.enable_resources().enable_skills().build(),
            None => tools.build(),
        });
        info.server_info = Implementation::new(SERVER_NAME, env!("CARGO_PKG_VERSION"));
        if let Granted::Agent(agent) = &self.grant.tools {
            info.instructions = agent.instructions();
        }
        info
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult::with_all_items(self.tools()))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let arguments = Value::Object(request.arguments.unwrap_or_default());
        let gone = context.ct.clone();
        let result = match &self.grant.tools {
            Granted::Launch(served) => {
                self.call_launch(served, &request.name, arguments, &gone).await
            }
            Granted::Agent(agent) => self.call_agent(agent, &request.name, arguments, &gone).await,
        };
        match result {
            Some(result) => Ok(CallToolResponse::Complete(result)),
            None => {
                super::refused("unknown_tool");
                Err(ErrorData::invalid_params("Unknown tool", None))
            }
        }
    }

    async fn list_skills(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListSkillsResult, ErrorData> {
        Ok(ListSkillsResult::with_all_items(self.skills(|source| source.list()).await?))
    }

    async fn get_skill(
        &self,
        request: GetSkillRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<GetSkillResult, ErrorData> {
        let uri = request.uri;
        let found: Option<Skill> = self.skills(move |source| source.get(&uri)).await?;
        found
            .map(GetSkillResult::new)
            .ok_or_else(|| ErrorData::invalid_params("Unknown skill", None))
    }

    async fn list_resources(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, ErrorData> {
        let skills = self.skills(|source| source.list()).await?;
        Ok(ListResourcesResult::with_all_items(skills.iter().map(resource_of).collect()))
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<ReadResourceResponse, ErrorData> {
        let uri = request.uri.clone();
        let found = self.skills(move |source| source.read(&uri)).await?;
        let bytes = found.ok_or_else(|| ErrorData::invalid_params("Unknown resource", None))?;
        let contents = match String::from_utf8(bytes) {
            Ok(text) => {
                ResourceContents::text(text, &request.uri).with_mime_type(mime_type(&request.uri))
            }
            Err(binary) => {
                use base64::Engine as _;
                let text = base64::engine::general_purpose::STANDARD.encode(binary.as_bytes());
                ResourceContents::blob(text, &request.uri)
            }
        };
        Ok(ReadResourceResult::new(vec![contents]).into())
    }
}
