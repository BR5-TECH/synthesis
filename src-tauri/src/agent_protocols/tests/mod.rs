//! The tests of `../../../specifications/core/PAB-protocol-agent-backends.md`.
//!
//! The vault, the Agent Card fetch, and the ACP connection are doubles here,
//! so no test reaches a keyring, the network, or a container runtime. The
//! transports themselves are tested in `crate::protocol_exec::acp`.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;

use serde_json::{json, Value};

use super::*;
use crate::ai_shared::SecretUnavailable;
use crate::protocol_exec::acp::connect::AcpEndpoint;
use crate::protocol_exec::acp::{BoxFuture, MessageTransport, TransportError};

mod a2a_cards;
mod config_rules;
mod launch_material;
mod listing;
mod outcome_logs;
mod settings;
mod verification;

// -- Doubles ---------------------------------------------------------------

#[derive(Default)]
struct MemorySecrets {
    entries: StdMutex<HashMap<String, String>>,
    locked: StdMutex<bool>,
    /// Mutating calls, in order: ("set" | "delete", id).
    calls: StdMutex<Vec<(&'static str, String)>>,
    presence_calls: AtomicUsize,
}

impl MemorySecrets {
    fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }
    fn lock_it(&self) {
        *self.locked.lock().unwrap() = true;
    }
    fn unlock(&self) {
        *self.locked.lock().unwrap() = false;
    }
    fn stored(&self, id: &str) -> Option<String> {
        self.entries.lock().unwrap().get(id).cloned()
    }
    fn put(&self, id: &str, secret: &str) {
        self.entries.lock().unwrap().insert(id.to_string(), secret.to_string());
    }
    fn calls(&self) -> Vec<(&'static str, String)> {
        self.calls.lock().unwrap().clone()
    }
}

impl SecretStore for MemorySecrets {
    fn set(&self, id: &str, secret: &str) -> Result<(), SecretUnavailable> {
        self.calls.lock().unwrap().push(("set", id.to_string()));
        if *self.locked.lock().unwrap() {
            return Err(SecretUnavailable("locked".into()));
        }
        self.put(id, secret);
        Ok(())
    }
    fn get(&self, id: &str) -> Result<Option<String>, SecretUnavailable> {
        if *self.locked.lock().unwrap() {
            return Err(SecretUnavailable("locked".into()));
        }
        Ok(self.stored(id))
    }
    fn delete(&self, id: &str) -> Result<(), SecretUnavailable> {
        self.calls.lock().unwrap().push(("delete", id.to_string()));
        if *self.locked.lock().unwrap() {
            return Err(SecretUnavailable("locked".into()));
        }
        self.entries.lock().unwrap().remove(id);
        Ok(())
    }
    fn presence(&self, ids: &[&str]) -> Result<HashMap<String, bool>, SecretUnavailable> {
        self.presence_calls.fetch_add(1, Ordering::SeqCst);
        if *self.locked.lock().unwrap() {
            return Err(SecretUnavailable("locked".into()));
        }
        let entries = self.entries.lock().unwrap();
        Ok(ids.iter().map(|id| ((*id).to_string(), entries.contains_key(*id))).collect())
    }
}

/// The Agent Card fetch: a fixed answer, and a record of each call.
#[derive(Default)]
struct FakeFetcher {
    answer: StdMutex<Option<Result<String, String>>>,
    calls: StdMutex<Vec<(String, Option<String>)>>,
}

impl FakeFetcher {
    fn answering(&self, answer: Result<String, String>) {
        *self.answer.lock().unwrap() = Some(answer);
    }
    fn calls(&self) -> Vec<(String, Option<String>)> {
        self.calls.lock().unwrap().clone()
    }
}

impl CardFetcher for Arc<FakeFetcher> {
    fn fetch(&self, url: &str, bearer: Option<&str>, _timeout: Duration) -> Result<String, String> {
        self.calls.lock().unwrap().push((url.to_string(), bearer.map(str::to_string)));
        self.answer.lock().unwrap().clone().unwrap_or_else(|| Err(ERR_UNREACHABLE.into()))
    }
}

/// How the fake ACP agent behaves.
#[derive(Clone)]
enum AgentScript {
    /// Answer `initialize` with this result.
    Answer(Value),
    /// The connection fails to open.
    OpenFails(TransportError),
}

/// The ACP connection: a scripted agent, and a record of each open.
struct FakeConnector {
    script: StdMutex<AgentScript>,
    opens: StdMutex<Vec<(AcpEndpoint, Option<String>)>>,
    closes: AtomicUsize,
}

impl FakeConnector {
    fn new() -> Arc<Self> {
        Arc::new(FakeConnector {
            script: StdMutex::new(AgentScript::Answer(agent_result())),
            opens: StdMutex::default(),
            closes: AtomicUsize::new(0),
        })
    }
    fn script(&self, script: AgentScript) {
        *self.script.lock().unwrap() = script;
    }
    fn opens(&self) -> Vec<(AcpEndpoint, Option<String>)> {
        self.opens.lock().unwrap().clone()
    }
}

struct ScriptedAgent {
    result: Value,
    inbox: VecDeque<Value>,
    connector: Arc<FakeConnector>,
}

impl MessageTransport for ScriptedAgent {
    fn send<'a>(&'a mut self, message: &'a Value) -> BoxFuture<'a, Result<(), TransportError>> {
        Box::pin(async move {
            self.inbox
                .push_back(json!({ "jsonrpc": "2.0", "id": message["id"], "result": self.result }));
            Ok(())
        })
    }
    fn receive(&mut self) -> BoxFuture<'_, Result<Option<Value>, TransportError>> {
        Box::pin(async move { Ok(self.inbox.pop_front()) })
    }
    fn close(&mut self) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            self.connector.closes.fetch_add(1, Ordering::SeqCst);
        })
    }
}

struct ConnectorHandle(Arc<FakeConnector>);

impl AcpConnector for ConnectorHandle {
    fn open<'a>(
        &'a self,
        endpoint: &'a AcpEndpoint,
        bearer: Option<crate::agentic::SecretString>,
        _limit: Duration,
    ) -> BoxFuture<'a, Result<Box<dyn MessageTransport>, TransportError>> {
        Box::pin(async move {
            self.0
                .opens
                .lock()
                .unwrap()
                .push((endpoint.clone(), bearer.as_ref().map(|b| b.expose().to_string())));
            let script = self.0.script.lock().unwrap().clone();
            match script {
                AgentScript::OpenFails(error) => Err(error),
                AgentScript::Answer(result) => Ok(Box::new(ScriptedAgent {
                    result,
                    inbox: VecDeque::new(),
                    connector: Arc::clone(&self.0),
                }) as Box<dyn MessageTransport>),
            }
        })
    }
}

/// The `initialize` result of the fake agent.
fn agent_result() -> Value {
    json!({
        "protocolVersion": 1,
        "agentInfo": { "name": "coder", "title": "Coder", "version": "1.2.0" },
        "agentCapabilities": { "loadSession": true, "sessionCapabilities": { "close": {} } },
        "authMethods": [{ "id": "device", "name": "Device login" }],
    })
}

/// A card that serves JSON-RPC 1.0 at a secure URL, streams, needs a bearer
/// scheme, and holds the skills `code` and `review`.
fn card() -> Value {
    json!({
        "name": "Remote coder",
        "description": "Writes code",
        "version": "3.1.0",
        "supportedInterfaces": [
            { "url": "https://agent.example/grpc", "protocolBinding": "GRPC", "protocolVersion": "1.0" },
            { "url": "https://agent.example/rpc", "protocolBinding": "JSONRPC", "protocolVersion": "1.0", "tenant": "t1" },
        ],
        "capabilities": { "streaming": true },
        "defaultInputModes": ["text/plain"],
        "defaultOutputModes": ["text/plain"],
        "securitySchemes": { "token": { "httpAuthSecurityScheme": { "scheme": "Bearer" } } },
        "security": [{ "token": [] }],
        "skills": [
            { "id": "code", "name": "Code", "description": "Writes code", "tags": ["code"], "inputModes": ["text/plain"], "outputModes": ["text/plain"] },
            { "id": "review", "name": "Review", "description": "Reviews code", "tags": [] },
        ],
    })
}

struct Harness {
    store: GlobalSettingsStore,
    backends: ProtocolBackends,
    secrets: Arc<MemorySecrets>,
    fetcher: Arc<FakeFetcher>,
    connector: Arc<FakeConnector>,
}

fn harness() -> Harness {
    let secrets = MemorySecrets::new();
    let fetcher = Arc::new(FakeFetcher::default());
    fetcher.answering(Ok(card().to_string()));
    let connector = FakeConnector::new();
    let handle = Arc::clone(&connector);
    let backends = ProtocolBackends::new(
        secrets.clone(),
        Box::new(fetcher.clone()),
        Box::new(move |_: &GlobalSettingsStore| -> Box<dyn AcpConnector> {
            Box::new(ConnectorHandle(Arc::clone(&handle)))
        }),
    );
    Harness { store: GlobalSettingsStore::in_memory(), backends, secrets, fetcher, connector }
}

/// A sample bearer secret. Not a real credential.
const SECRET: &str = "pab-test-secret-0001";

fn a2a_config(secret: Option<&str>) -> ProtocolBackendConfig {
    ProtocolBackendConfig {
        protocol: Protocol::A2a,
        transport: Transport::A2aJsonrpc,
        url: Some("https://agent.example".into()),
        auth: ConfigAuth {
            kind: if secret.is_some() { AUTH_BEARER.into() } else { AUTH_NONE.into() },
            secret: secret.map(str::to_string),
        },
        ..ProtocolBackendConfig::default()
    }
}

fn ws_config() -> ProtocolBackendConfig {
    ProtocolBackendConfig {
        protocol: Protocol::Acp,
        transport: Transport::AcpWebsocket,
        url: Some("wss://acp.example/ws".into()),
        auth: ConfigAuth { kind: AUTH_NONE.into(), secret: None },
        ..ProtocolBackendConfig::default()
    }
}

fn stdio_config() -> ProtocolBackendConfig {
    ProtocolBackendConfig {
        protocol: Protocol::Acp,
        transport: Transport::AcpStdio,
        image: Some("example/agent:1".into()),
        command: Some(vec!["agent".into(), "--acp".into()]),
        env_vars: Some(vec!["MODE=test".into()]),
        auth: ConfigAuth { kind: AUTH_NONE.into(), secret: None },
        ..ProtocolBackendConfig::default()
    }
}

impl Harness {
    fn create(&self, name: &str, config: &ProtocolBackendConfig) -> ProtocolBackend {
        verify_impl(&self.store, &self.backends, None, Some(name), config).unwrap()
    }
    fn records(&self) -> Vec<ProtocolBackendRecord> {
        self.store.load_protocol_registry().unwrap()
    }
}
