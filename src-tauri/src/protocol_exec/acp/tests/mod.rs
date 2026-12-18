//! The tests of the ACP connection layer (`../tools/EAP-execute-acp-agent.md`
//! and the ACP verification of `PAB-protocol-agent-backends.md`).
//!
//! Every agent here runs in the test process: a scripted transport, a
//! WebSocket server and an HTTP server on 127.0.0.1, or a stdio agent behind
//! an in-memory pipe. No test reaches a container runtime or the network.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};

use super::connect::{AcpConnector, AcpEndpoint, TransportConnector};
use super::container::{
    StdioContainer, StdioContainerHandle, StdioContainerLauncher, StdioContainerSpec,
};
use super::{BoxFuture, MessageTransport, TransportError};

mod container;
mod http;
mod rpc;
mod sandboxed;
mod sse;
mod stdio;
mod websocket;

/// A generous limit: no test below waits for it to pass.
const LIMIT: Duration = Duration::from_secs(30);

/// The `initialize` answer of a well-behaved agent.
fn initialize_answer(id: &Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": {
            "protocolVersion": 1,
            "agentInfo": { "name": "test-agent", "title": "Test agent", "version": "0.9.0" },
            "agentCapabilities": {
                "loadSession": true,
                "sessionCapabilities": { "resume": {}, "close": {} },
            },
            "authMethods": [{ "id": "login", "name": "Log in" }],
        },
    })
}

/// What an in-process agent answers to one message.
type Replies = dyn Fn(&Value) -> Vec<Value> + Send + Sync;

/// A transport that answers each sent message with the messages `reply`
/// gives, and records what was sent.
struct ScriptedTransport {
    inbox: VecDeque<Value>,
    sent: Arc<Mutex<Vec<Value>>>,
    closed: Arc<AtomicBool>,
    reply: Box<Replies>,
}

impl ScriptedTransport {
    fn new(reply: impl Fn(&Value) -> Vec<Value> + Send + Sync + 'static) -> Self {
        ScriptedTransport {
            inbox: VecDeque::new(),
            sent: Arc::default(),
            closed: Arc::default(),
            reply: Box::new(reply),
        }
    }
}

impl MessageTransport for ScriptedTransport {
    fn send<'a>(&'a mut self, message: &'a Value) -> BoxFuture<'a, Result<(), TransportError>> {
        Box::pin(async move {
            self.sent.lock().unwrap().push(message.clone());
            let replies = (self.reply)(message);
            self.inbox.extend(replies);
            Ok(())
        })
    }

    fn receive(&mut self) -> BoxFuture<'_, Result<Option<Value>, TransportError>> {
        Box::pin(async move { Ok(self.inbox.pop_front()) })
    }

    fn close(&mut self) -> BoxFuture<'_, ()> {
        Box::pin(async move { self.closed.store(true, Ordering::SeqCst) })
    }
}

/// A launcher that refuses every start: the remote transports need none.
struct NoContainers;

impl StdioContainerLauncher for NoContainers {
    fn start(
        &self,
        _spec: StdioContainerSpec,
    ) -> BoxFuture<'_, Result<StdioContainer, TransportError>> {
        Box::pin(async { Err(TransportError::ImageUnavailable("no runtime".into())) })
    }
}

fn remote_connector() -> TransportConnector {
    TransportConnector { launcher: Box::new(NoContainers) }
}

/// A runtime of the test's own, as a command body has.
fn block_on<F: std::future::Future>(future: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(future)
}

/// The handle of an in-process stdio agent.
struct FakeHandle {
    failure: Option<String>,
    removed: Arc<AtomicBool>,
}

impl StdioContainerHandle for FakeHandle {
    fn start_failure(&mut self) -> BoxFuture<'_, Option<String>> {
        let failure = self.failure.clone();
        Box::pin(async move { failure })
    }

    fn remove(self: Box<Self>) -> BoxFuture<'static, ()> {
        let removed = Arc::clone(&self.removed);
        Box::pin(async move { removed.store(true, Ordering::SeqCst) })
    }
}

/// An in-process stdio agent: `agent` gets each line the client writes and
/// gives the lines to write back. With `failure`, the container "could not
/// start": both pipes end at once.
struct PipeLauncher {
    agent: Arc<Replies>,
    failure: Option<String>,
    removed: Arc<AtomicBool>,
    specs: Arc<Mutex<Vec<StdioContainerSpec>>>,
}

impl PipeLauncher {
    fn new(agent: impl Fn(&Value) -> Vec<Value> + Send + Sync + 'static) -> Self {
        PipeLauncher {
            agent: Arc::new(agent),
            failure: None,
            removed: Arc::default(),
            specs: Arc::default(),
        }
    }
}

impl StdioContainerLauncher for PipeLauncher {
    fn start(
        &self,
        spec: StdioContainerSpec,
    ) -> BoxFuture<'_, Result<StdioContainer, TransportError>> {
        Box::pin(async move {
            use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
            self.specs.lock().unwrap().push(spec);
            let (client_in, agent_in) = tokio::io::duplex(64 * 1024);
            let (mut agent_out, client_out) = tokio::io::duplex(64 * 1024);
            if self.failure.is_none() {
                let agent = Arc::clone(&self.agent);
                tokio::spawn(async move {
                    let mut lines = BufReader::new(agent_in).lines();
                    while let Ok(Some(line)) = lines.next_line().await {
                        let Ok(message) = serde_json::from_str::<Value>(&line) else { continue };
                        for reply in agent(&message) {
                            let text = format!("{reply}\n");
                            if agent_out.write_all(text.as_bytes()).await.is_err() {
                                return;
                            }
                        }
                    }
                });
            } else {
                drop(agent_in);
                drop(agent_out);
            }
            Ok(StdioContainer {
                stdin: Box::new(client_in),
                stdout: Box::new(client_out),
                handle: Box::new(FakeHandle {
                    failure: self.failure.clone(),
                    removed: Arc::clone(&self.removed),
                }),
                stderr: None,
                exec: None,
            })
        })
    }
}

fn stdio_spec() -> StdioContainerSpec {
    StdioContainerSpec {
        name: "synthesis-acp-test".into(),
        image: "example/agent:1".into(),
        command: vec!["agent".into(), "--acp".into()],
        env_vars: vec!["MODE=test".into()],
        mounts: Vec::new(),
        workdir: None,
    }
}

/// Run `connector` against `endpoint` through the verification of PAB.
fn verify(
    connector: &dyn AcpConnector,
    endpoint: &AcpEndpoint,
    bearer: Option<&str>,
) -> Result<crate::agent_protocols::AcpAgentSummary, String> {
    crate::agent_protocols::verify_acp(
        connector,
        endpoint,
        bearer.map(|b| crate::agentic::SecretString::new(b.to_string())),
        LIMIT,
    )
}
