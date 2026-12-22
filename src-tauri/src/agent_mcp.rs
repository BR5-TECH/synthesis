//! The agent MCP endpoint (`specifications/core/AME-agent-mcp-endpoint.md`).
//!
//! One HTTP MCP server per process, on `127.0.0.1`, that the agentic CLIs the
//! executor launches call back into while their turn runs. Each launch gets a
//! grant: a token of its own, bound to the served tools of that launch alone.
//! A request with no live token reaches no tool.
//!
//! The server runs on a thread of its own with its own Tokio runtime, so it
//! does not depend on the runtime of the launch that started it.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use serde_json::Value;

use crate::agentic::SecretString;
use crate::log_fields;
use crate::logging::{self, Domain, Unpublished, BUFFER};

mod http;
mod jsonrpc;

pub use jsonrpc::{Answered, Reply};

/// AME-FR-TPCE: the variable of the launch environment that holds the token.
pub const TOKEN_ENV: &str = "SYNTHESIS_MCP_TOKEN";
/// AME-FR-RQPI: the server name `initialize` answers with.
pub const SERVER_NAME: &str = "synthesis";
/// AME-FR-DTWY: the one path the endpoint serves.
pub const MCP_PATH: &str = "/mcp";
/// AME-FR-QVGE: the largest request body.
pub const BODY_LIMIT: usize = 64 * 1024;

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

/// AME-FR-AYEH: why the endpoint did not start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EndpointUnavailable {
    pub cause: String,
}

/// One live grant. `order` makes the calls of one grant run one at a time
/// (AME-FR-XLJK).
struct Grant {
    tools: Arc<dyn ServedTools>,
    order: Mutex<()>,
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
    grants: Mutex<HashMap<[u8; 32], Arc<Grant>>>,
}

impl Shared {
    /// AME-FR-HYVI: whether an `Authorization` value names a live grant.
    fn admits(&self, authorization: Option<&str>) -> bool {
        bearer_token(authorization).is_some_and(|token| self.grant_for(token).is_some())
    }

    fn grant_for(&self, token: &str) -> Option<Arc<Grant>> {
        let key = token_key(token);
        lock(&self.grants).get(&key).cloned()
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    match mutex.lock() {
        Ok(held) => held,
        Err(poisoned) => poisoned.into_inner(),
    }
}

fn token_key(token: &str) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    Sha256::digest(token.as_bytes()).into()
}

/// The running endpoint (AME contract surface).
pub struct EndpointHandle {
    port: u16,
    shared: Arc<Shared>,
}

impl EndpointHandle {
    /// AME-FR-UQMD: the port, the same for the life of the process.
    pub fn port(&self) -> u16 {
        self.port
    }

    /// AME-FR-XLJK: a new grant for one launch, bound to `tools`.
    pub fn grant(&self, tools: Arc<dyn ServedTools>) -> Result<LaunchGrant, EndpointUnavailable> {
        let mut bytes = [0u8; 32];
        getrandom::fill(&mut bytes)
            .map_err(|e| EndpointUnavailable { cause: format!("no random token: {e}") })?;
        let token: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        let key = token_key(&token);
        let grant = Grant { tools, order: Mutex::new(()), ended: Arc::new(GrantEnd::default()) };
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

static ENDPOINT: OnceLock<Mutex<Option<Arc<EndpointHandle>>>> = OnceLock::new();

/// AME-FR-UAKL / AME-FR-AYEH: the endpoint of this process, started at the
/// first call. A start that fails is logged and tried again at the next call.
pub fn agent_mcp_endpoint() -> Result<Arc<EndpointHandle>, EndpointUnavailable> {
    let cell = ENDPOINT.get_or_init(|| Mutex::new(None));
    let mut held = lock(cell);
    if let Some(endpoint) = held.as_ref() {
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

/// AME-FR-HYVI, AME-FR-DTWY, AME-FR-QVGE: one HTTP request, answered. Pure of
/// the network, so the rules are tested without a socket.
pub(crate) fn answer(
    shared: &Shared,
    method: &str,
    path: &str,
    authorization: Option<&str>,
    body: Option<&[u8]>,
) -> Answered {
    if path != MCP_PATH {
        return Reply::status(404).into();
    }
    if method == "GET" {
        return Reply::status(405).into();
    }
    if method != "POST" {
        return Reply::status(404).into();
    }
    let Some(grant) = bearer_token(authorization).and_then(|t| shared.grant_for(t)) else {
        refused("unauthorized");
        return Reply::status(401).into();
    };
    let Some(body) = body else {
        refused("too_large");
        return Reply::status(413).into();
    };
    // AME-FR-CEML: the order holds while the call is applied, and a waiting
    // call leaves it before it waits.
    let _one_at_a_time = lock(&grant.order);
    match jsonrpc::answer(grant.tools.as_ref(), body) {
        Answered::Later { id, tool, answer, .. } => {
            Answered::Later { id, tool, answer, grant_end: Some(grant.ended.clone()) }
        }
        now => now,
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
