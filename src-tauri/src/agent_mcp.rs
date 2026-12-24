//! The MCP server of the application
//! (`specifications/core/AME-agent-mcp-endpoint.md`).
//!
//! One HTTP MCP server per process, on `127.0.0.1`, that every agent calls the
//! tools of the application through: a conversation turn, an agentic CLI that
//! the executor launched, and an external harness that the author connected.
//! The token of a request selects its grant, and the grant holds the tools and
//! the project. A request with no live token reaches no tool.
//!
//! The server runs on threads of its own with its own Tokio runtime, so it
//! does not depend on the runtime of the code that started it.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use serde_json::Value;

use crate::agentic::SecretString;
use crate::log_fields;
use crate::logging::{self, Domain, Unpublished, BUFFER};

mod handler;
mod http;
pub mod skills;
pub mod turn;

/// AME-FR-TPCE: the variable of the launch environment that holds the token.
pub const TOKEN_ENV: &str = "SYNTHESIS_MCP_TOKEN";
/// AME-FR-RQPI: the server name `initialize` answers with.
pub const SERVER_NAME: &str = "synthesis";
/// AME-FR-DTWY: the one path the endpoint serves.
pub const MCP_PATH: &str = "/mcp";
/// AME-FR-QVGE: the largest request body of a launch grant.
pub const LAUNCH_BODY_LIMIT: usize = 64 * 1024;
/// AME-FR-QVGE: the largest request body of a turn grant or a connection grant.
pub const AGENT_BODY_LIMIT: usize = 4 * 1024 * 1024;

/// AME-FR-VCVJ: what a served tool answers.
#[derive(Clone, Debug, PartialEq)]
pub enum ToolAnswer {
    /// The call was accepted. The value is the tool's data (TLC-FR-08).
    Data(Value),
    /// The tool refused the call, with the message the agent reads.
    Refused(String),
}

/// AME-FR-WAOV: the answer a waiting call gives later.
pub type WaitingAnswer = std::pin::Pin<Box<dyn std::future::Future<Output = ToolAnswer> + Send>>;

/// AME-FR-VCVJ / AME-FR-WAOV: how a served tool answers one call.
pub enum ToolCall {
    /// The answer, at once.
    Ready(ToolAnswer),
    /// A waiting answer. The endpoint holds the response open until the
    /// future gives the answer. A tool that drops the cause of the wait
    /// gives `Refused` with [`TURN_ENDED`] (AME-FR-GMVJ).
    Waiting(WaitingAnswer),
}

impl From<ToolAnswer> for ToolCall {
    fn from(answer: ToolAnswer) -> Self {
        ToolCall::Ready(answer)
    }
}

/// AME-FR-GMVJ: the text of a waiting call whose grant ended.
pub const TURN_ENDED: &str = "The turn has ended.";

/// AME-FR-XLJK: the tools one grant serves.
pub trait ServedTools: Send + Sync {
    /// The `tools/list` entries: name, description, and input schema of each.
    fn definitions(&self) -> Vec<Value>;
    /// One call. `None` where the grant serves no tool of that name.
    fn call(&self, name: &str, arguments: Value) -> Option<ToolCall>;
}

/// One call of an agent tool, on its way to the thread that runs it.
pub type AgentCall = std::pin::Pin<
    Box<
        dyn std::future::Future<
                Output = Result<rig::tool::ToolOutput, rig::tool::ToolExecutionError>,
            > + Send,
    >,
>;

/// AME-FR-JNOZ: the tools of a turn grant or of a connection grant.
pub trait AgentTools: Send + Sync {
    /// The kind of the grant, for the log: `turn` or `connection`.
    fn kind(&self) -> &'static str;
    /// AME-FR-GPRQ: the project that each call runs in.
    fn project_id(&self) -> &str;
    fn definitions(&self) -> Vec<rig::completion::ToolDefinition>;
    /// One call. `None` where the grant serves no tool of that name.
    fn call(&self, name: &str, arguments: Value) -> Option<AgentCall>;
    /// AME-FR-ZJRC: whether an accepted call ended the turn of the caller.
    fn ended(&self) -> bool {
        false
    }
    /// The instructions of the server for this grant.
    fn instructions(&self) -> Option<String> {
        None
    }
    /// AME-FR-OLKK: the skills of the grant, where it has any.
    fn skills(&self) -> Option<Arc<dyn skills::SkillSource>> {
        None
    }
}

/// AME-FR-JNOZ: what a grant serves.
#[derive(Clone)]
enum Granted {
    Launch(Arc<dyn ServedTools>),
    Agent(Arc<dyn AgentTools>),
}

impl Granted {
    fn is_connection(&self) -> bool {
        matches!(self, Granted::Agent(agent) if agent.kind() == "connection")
    }

    fn skills(&self) -> Option<Arc<dyn skills::SkillSource>> {
        match self {
            Granted::Launch(_) => None,
            Granted::Agent(agent) => agent.skills(),
        }
    }

    /// AME-FR-QVGE.
    fn body_limit(&self) -> usize {
        match self {
            Granted::Launch(_) => LAUNCH_BODY_LIMIT,
            Granted::Agent(_) => AGENT_BODY_LIMIT,
        }
    }
}

/// AME-FR-AYEH: why the endpoint did not start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EndpointUnavailable {
    pub cause: String,
}

/// One live grant. `order` makes the calls of a launch grant run one at a time
/// (AME-FR-XLJK).
struct Grant {
    tools: Granted,
    order: tokio::sync::Mutex<()>,
    /// AME-FR-GMVJ: told when the grant ends, so a waiting call ends too.
    ended: Arc<GrantEnd>,
}

/// AME-FR-GMVJ: the end of one grant, as a waiting call watches it.
#[derive(Default)]
pub struct GrantEnd {
    ended: std::sync::atomic::AtomicBool,
    notify: tokio::sync::Notify,
}

impl GrantEnd {
    fn end(&self) {
        self.ended.store(true, std::sync::atomic::Ordering::SeqCst);
        self.notify.notify_waiters();
    }

    /// A future that ends when the grant ends.
    pub async fn wait(&self) {
        loop {
            let notified = self.notify.notified();
            if self.ended.load(std::sync::atomic::Ordering::SeqCst) {
                return;
            }
            notified.await;
        }
    }
}

/// What the server and the grants share. Grants are found by the SHA-256 of
/// their token, so a lookup does not compare the token itself.
#[derive(Default)]
pub(crate) struct Shared {
    /// AME-FR-PHOG: the hosts that a request can name.
    hosts: Vec<String>,
    grants: Mutex<HashMap<[u8; 32], Arc<Grant>>>,
}

impl Shared {
    /// AME-FR-HYVI: the live grant that an `Authorization` value names.
    fn admits(&self, authorization: Option<&str>) -> Option<Arc<Grant>> {
        let key = token_key(bearer_token(authorization)?);
        if let Some(grant) = lock(&self.grants).get(&key) {
            return Some(Arc::clone(grant));
        }
        // AME-FR-JNOZ: a connection grant lives as long as its connection.
        let tools = CONNECTIONS.get()?(&key)?;
        Some(Arc::new(Grant {
            tools: Granted::Agent(tools),
            order: tokio::sync::Mutex::new(()),
            ended: Arc::default(),
        }))
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    match mutex.lock() {
        Ok(held) => held,
        Err(poisoned) => poisoned.into_inner(),
    }
}

pub(crate) fn token_key(token: &str) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    Sha256::digest(token.as_bytes()).into()
}

/// The running endpoint (AME contract surface).
pub struct EndpointHandle {
    port: u16,
    shared: Arc<Shared>,
    server: std::thread::JoinHandle<()>,
}

impl EndpointHandle {
    /// AME-FR-UQMD: the port, the same for the life of the process.
    pub fn port(&self) -> u16 {
        self.port
    }

    /// AME-FR-XLJK: a new grant for one launch, bound to `tools`.
    pub fn grant(&self, tools: Arc<dyn ServedTools>) -> Result<LaunchGrant, EndpointUnavailable> {
        self.grant_of(Granted::Launch(tools))
    }

    /// AME-FR-JNOZ: a new grant for one conversation turn.
    pub fn agent_grant(
        &self,
        tools: Arc<dyn AgentTools>,
    ) -> Result<LaunchGrant, EndpointUnavailable> {
        self.grant_of(Granted::Agent(tools))
    }

    fn grant_of(&self, tools: Granted) -> Result<LaunchGrant, EndpointUnavailable> {
        let token = new_token()?;
        let key = token_key(&token);
        let grant = Grant {
            tools,
            order: tokio::sync::Mutex::new(()),
            ended: Arc::new(GrantEnd::default()),
        };
        lock(&self.shared.grants).insert(key, Arc::new(grant));
        Ok(LaunchGrant { token: SecretString::new(token), key, shared: self.shared.clone() })
    }
}

/// AME-FR-XLJK / AME-FR-BYBK: the grant of one launch. It ends when dropped.
pub struct LaunchGrant {
    token: SecretString,
    key: [u8; 32],
    shared: Arc<Shared>,
}

impl LaunchGrant {
    /// AME-FR-TPCE: the token, for the launch environment alone.
    pub fn token(&self) -> &SecretString {
        &self.token
    }
}

impl Drop for LaunchGrant {
    fn drop(&mut self) {
        // AME-FR-GMVJ: the waiting calls of the grant end with it.
        if let Some(grant) = lock(&self.shared.grants).remove(&self.key) {
            grant.ended.end();
        }
    }
}

impl std::fmt::Debug for LaunchGrant {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("LaunchGrant(..)")
    }
}

/// A new token: 32 random bytes, as hexadecimal text.
pub(crate) fn new_token() -> Result<String, EndpointUnavailable> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes)
        .map_err(|e| EndpointUnavailable { cause: format!("no random token: {e}") })?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// AME-FR-UQMD: the port that the endpoint uses where it is free, `0` for none.
static PREFERRED_PORT: std::sync::atomic::AtomicU16 = std::sync::atomic::AtomicU16::new(0);

/// EXA-FR-DRNT: set the port before the endpoint starts.
pub fn prefer_port(port: Option<u16>) {
    PREFERRED_PORT.store(port.unwrap_or(0), std::sync::atomic::Ordering::SeqCst);
}

/// How the endpoint finds the tools of a connection grant from the key of a
/// token. The connections live in the settings of the application, so a removed
/// one gets `401` at once (EXA-FR-QSHG).
pub type ConnectionLookup = Box<dyn Fn(&[u8; 32]) -> Option<Arc<dyn AgentTools>> + Send + Sync>;

static CONNECTIONS: OnceLock<ConnectionLookup> = OnceLock::new();

/// Set the lookup, once, at the start of the application.
pub fn install_connections(lookup: ConnectionLookup) {
    let _ = CONNECTIONS.set(lookup);
}

/// The port of the endpoint, where it runs.
pub fn running_port() -> Option<u16> {
    lock(ENDPOINT.get()?).as_ref().map(|endpoint| endpoint.port())
}

static ENDPOINT: OnceLock<Mutex<Option<Arc<EndpointHandle>>>> = OnceLock::new();

/// AME-FR-UAKL / AME-FR-AYEH: the endpoint of this process, started at the
/// first call. A start that fails is logged and tried again at the next call.
pub fn agent_mcp_endpoint() -> Result<Arc<EndpointHandle>, EndpointUnavailable> {
    let cell = ENDPOINT.get_or_init(|| Mutex::new(None));
    let mut held = lock(cell);
    // AME-FR-AYEH: a server whose thread ended is started again.
    if let Some(endpoint) = held.as_ref().filter(|endpoint| !endpoint.server.is_finished()) {
        return Ok(endpoint.clone());
    }
    match http::start() {
        Ok(endpoint) => {
            let endpoint = Arc::new(endpoint);
            *held = Some(endpoint.clone());
            Ok(endpoint)
        }
        Err(error) => {
            // AME-FR-AYEH / AME-FR-NWWL.
            logging::log_error(
                &Unpublished,
                &BUFFER,
                &[Domain::Ai, Domain::Backend],
                "agent MCP endpoint could not start",
                log_fields! { "cause" => error.cause.as_str() },
            );
            Err(error)
        }
    }
}

/// AME-FR-HYVI: the token of a `Bearer` value, where it holds one.
fn bearer_token(authorization: Option<&str>) -> Option<&str> {
    authorization
        .and_then(|value| value.strip_prefix("Bearer "))
        .map(str::trim)
        .filter(|token| !token.is_empty())
}

/// AME-FR-NWWL: a refused request, with its reason code alone.
pub(crate) fn refused(reason: &str) {
    logging::log_warn(
        &Unpublished,
        &BUFFER,
        &[Domain::Ai, Domain::Backend],
        "agent MCP request refused",
        log_fields! { "reason" => reason },
    );
}

#[cfg(test)]
pub(crate) mod tests;
