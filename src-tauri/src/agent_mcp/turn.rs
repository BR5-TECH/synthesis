//! The turn grant and its client: how the conversation loop calls the tools of
//! the application (AME-FR-JNOZ, `CVL-conversation-loop.md` CVL-FR-IULT,
//! CVL-FR-RWWP, CVL-FR-KQJD, CVL-FR-IDBZ).
//!
//! The loop keeps its own shape: it dispatches a `DynamicTool` by name. Each
//! tool that it holds is a proxy. The proxy sends an MCP `tools/call` with the
//! token of the turn, and the server runs the tool itself.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rig::completion::ToolDefinition;
use rig::tool::{DynamicTool, ToolErrorKind, ToolExecutionError, ToolOutput};
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ClientConfig, ProtocolVersion,
};
use rmcp::service::RunningService;
use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;
use rmcp::transport::StreamableHttpClientTransport;
use rmcp::{ClientLifecycleMode, ClientServiceExt, RoleClient};
use serde_json::Value;

use super::handler::{
    META_CODE, META_ENDS_TURN, META_KIND, META_RETRYABLE, TOOL_FAILED, TOOL_FAILED_CODE,
};
use super::{agent_mcp_endpoint, lock, AgentCall, AgentTools, EndpointUnavailable, LaunchGrant};

/// The largest answer that the loop reads from its own server. A file of
/// 16 MiB is in the answer two times, with its escapes.
const MAX_ANSWER: usize = 128 * 1024 * 1024;

type Client = RunningService<RoleClient, ClientConfig>;

/// The server side of a turn grant: the tools that the turn was given, and the
/// flags that its tools set when a call ends the turn.
struct TurnTools {
    project_id: String,
    tools: Vec<DynamicTool>,
    ends: Vec<Arc<AtomicBool>>,
}

impl AgentTools for TurnTools {
    fn kind(&self) -> &'static str {
        "turn"
    }

    fn project_id(&self) -> &str {
        &self.project_id
    }

    fn definitions(&self) -> Vec<ToolDefinition> {
        self.tools.iter().map(DynamicTool::definition).collect()
    }

    fn call(&self, name: &str, arguments: Value) -> Option<AgentCall> {
        let tool = self.tools.iter().find(|tool| tool.name().as_str() == name)?.clone();
        Some(Box::pin(async move { tool.execute(arguments).await }))
    }

    fn ended(&self) -> bool {
        self.ends.iter().any(|flag| flag.load(Ordering::SeqCst))
    }
}

/// The turn grant of one turn, with the MCP client that uses it. The grant and
/// the client end when the turn drops it.
pub struct TurnServer {
    port: u16,
    grant: LaunchGrant,
    definitions: Vec<ToolDefinition>,
    client: Mutex<Option<Client>>,
    ended: Arc<AtomicBool>,
}

impl TurnServer {
    /// CVL-FR-IULT: open the grant of a turn. `ends` are the flags that the
    /// tools set when a call ends the turn.
    pub fn open(
        project_id: &str,
        tools: Vec<DynamicTool>,
        ends: Vec<Arc<AtomicBool>>,
    ) -> Result<Arc<TurnServer>, EndpointUnavailable> {
        let endpoint = agent_mcp_endpoint()?;
        let served = TurnTools { project_id: project_id.to_string(), tools, ends };
        let definitions = served.definitions();
        let grant = endpoint.agent_grant(Arc::new(served))?;
        Ok(Arc::new(TurnServer {
            port: endpoint.port(),
            grant,
            definitions,
            client: Mutex::new(None),
            ended: Arc::default(),
        }))
    }

    /// CVL-FR-KQJD: one proxy for each tool of the grant, under its own name.
    pub fn proxies(self: &Arc<Self>) -> Vec<DynamicTool> {
        self.definitions.iter().map(|definition| self.proxy(definition.clone())).collect()
    }

    fn proxy(self: &Arc<Self>, definition: ToolDefinition) -> DynamicTool {
        let server = Arc::clone(self);
        let name = definition.name.to_string();
        DynamicTool::new(
            definition.name,
            definition.description,
            definition.parameters,
            move |arguments: Value| {
                let server = Arc::clone(&server);
                let name = name.clone();
                Box::pin(async move { server.call(name, arguments).await })
            },
        )
    }

    /// CVL-FR-15: whether the result of a call said that the turn ends.
    pub fn ended(&self) -> bool {
        self.ended.load(Ordering::SeqCst)
    }

    /// CVL-FR-IDBZ: connect, and check that `tools/list` gives the tools that
    /// the model is offered. The error is a reason code for the log.
    pub async fn connect(self: Arc<Self>) -> Result<(), &'static str> {
        let http = crate::tls::loopback_http_client().map_err(|_| "no_http_client")?;
        let url = format!("http://127.0.0.1:{}{}", self.port, super::MCP_PATH);
        let config = StreamableHttpClientTransportConfig::with_uri(url)
            .auth_header(self.grant.token().expose().to_string())
            .max_json_response_size(MAX_ANSWER);
        let transport = StreamableHttpClientTransport::with_client(http, config);
        let mode =
            ClientLifecycleMode::Discover { preferred_versions: vec![ProtocolVersion::LATEST] };
        let client = ClientConfig::default()
            .serve_with_lifecycle(transport, mode)
            .await
            .map_err(|_| "not_connected")?;
        let listed = client.peer().list_all_tools().await.map_err(|_| "no_tool_list")?;
        let same = listed.len() == self.definitions.len()
            && listed.iter().zip(&self.definitions).all(|(tool, definition)| {
                tool.name == definition.name.as_str()
                    && tool.description.as_deref() == Some(definition.description.as_str())
                    && definition.parameters.as_object() == Some(tool.input_schema.as_ref())
            });
        if !same {
            return Err("other_tools");
        }
        *lock(&self.client) = Some(client);
        Ok(())
    }

    /// CVL-FR-RWWP: one `tools/call`.
    async fn call(&self, name: String, arguments: Value) -> Result<ToolOutput, ToolExecutionError> {
        let failed = || {
            ToolExecutionError::other(TOOL_FAILED).with_retryable(false).with_code(TOOL_FAILED_CODE)
        };
        let peer = lock(&self.client).as_ref().map(|client| client.peer().clone());
        let Some(peer) = peer else { return Err(failed()) };
        let arguments = match arguments {
            Value::Object(arguments) => arguments,
            _ => serde_json::Map::new(),
        };
        let params = CallToolRequestParams::new(name).with_arguments(arguments);
        match peer.call_tool_once(params).await {
            Ok(CallToolResponse::Complete(result)) => self.outcome_of(result),
            _ => Err(failed()),
        }
    }

    /// AME-FR-ZJRC, AME-FR-PTSI: the outcome of the tool, as the loop reads the
    /// outcome of each tool.
    fn outcome_of(&self, result: CallToolResult) -> Result<ToolOutput, ToolExecutionError> {
        let meta = result.meta.as_ref();
        let read = |key: &str| meta.and_then(|meta| meta.get(key));
        if read(META_ENDS_TURN).and_then(Value::as_bool) == Some(true) {
            self.ended.store(true, Ordering::SeqCst);
        }
        let text = result
            .content
            .iter()
            .filter_map(|block| block.as_text().map(|text| text.text.as_str()))
            .collect::<Vec<_>>()
            .join("\n\n");
        if result.is_error != Some(true) {
            return Ok(ToolOutput::text(text));
        }
        let kind = kind_of(read(META_KIND).and_then(Value::as_str).unwrap_or_default());
        let mut error = ToolExecutionError::new(kind, text);
        if let Some(retryable) = read(META_RETRYABLE).and_then(Value::as_bool) {
            error = error.with_retryable(retryable);
        }
        Err(match read(META_CODE).and_then(Value::as_str) {
            Some(code) => error.with_code(code),
            None => error,
        })
    }
}

/// How long the client has to connect and to list the tools. The server is in
/// this process, so only a fault takes this long.
pub const CONNECT_LIMIT: Duration = Duration::from_secs(30);

fn kind_of(name: &str) -> ToolErrorKind {
    use ToolErrorKind as K;
    [
        K::InvalidArgs,
        K::Timeout,
        K::Cancelled,
        K::NotFound,
        K::PermissionDenied,
        K::RateLimited,
        K::Provider,
        K::Network,
    ]
    .into_iter()
    .find(|kind| kind.as_str() == name)
    .unwrap_or(K::Other)
}
