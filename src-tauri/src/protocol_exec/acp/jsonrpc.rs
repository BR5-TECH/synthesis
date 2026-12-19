//! A JSON-RPC 2.0 client connection over one [`MessageTransport`].
//!
//! The connection sends requests and notifications, matches each response to
//! its request by id, and hands every request and notification of the agent to
//! an [`IncomingHandler`]. A request the handler does not know is answered with
//! the error -32601 (`../tools/EAP-execute-acp-agent.md`, "Wire methods").

use std::time::Duration;

use serde_json::{json, Value};

use super::{BoxFuture, MessageTransport, TransportError};

/// JSON-RPC: the method is not found.
pub const METHOD_NOT_FOUND: i64 = -32601;

/// Why a request gave no result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RpcError {
    /// The transport failed.
    Transport(TransportError),
    /// The agent answered with a JSON-RPC error. The message is the agent's
    /// own text and stays out of every log record.
    Remote { code: i64, message: String },
}

impl From<TransportError> for RpcError {
    fn from(error: TransportError) -> Self {
        RpcError::Transport(error)
    }
}

/// What the agent sends to the client: a request that wants an answer, or a
/// notification.
pub trait IncomingHandler: Send + Sync {
    /// Answer one request of the agent. `Err((code, message))` is a JSON-RPC
    /// error answer. The future owns what it needs, so the connection can
    /// keep reading while it waits (a permission that waits on the author, a
    /// wait for a terminal's exit).
    fn on_request(
        &self,
        method: &str,
        params: Value,
    ) -> BoxFuture<'static, Result<Value, (i64, String)>>;

    /// Take one notification of the agent.
    fn on_notification<'a>(&'a self, method: &'a str, params: &'a Value) -> BoxFuture<'a, ()>;
}

/// The handler of a connection that serves nothing: every request of the
/// agent is answered -32601, and every notification is dropped.
pub struct RefuseAll;

impl IncomingHandler for RefuseAll {
    fn on_request(
        &self,
        _method: &str,
        _params: Value,
    ) -> BoxFuture<'static, Result<Value, (i64, String)>> {
        Box::pin(async { Err((METHOD_NOT_FOUND, "method not found".to_string())) })
    }

    fn on_notification<'a>(&'a self, _method: &'a str, _params: &'a Value) -> BoxFuture<'a, ()> {
        Box::pin(async {})
    }
}

/// JSON-RPC: an internal error, for a handler that failed.
const INTERNAL_ERROR: i64 = -32603;

/// One message read from the connection: a message of the agent, or the
/// answer to a request of the agent that is ready to send.
pub struct Incoming(IncomingKind);

enum IncomingKind {
    Message(Value),
    Answer(Value),
}

/// The answer message to the agent's request `id`.
fn answer_message(id: Value, answer: Result<Value, (i64, String)>) -> Value {
    match answer {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err((code, message)) => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": code, "message": message },
        }),
    }
}

/// One JSON-RPC client connection.
///
/// A request of the agent is answered at once where its handler is ready at
/// once. Otherwise the handler runs on a task of its own, and its answer is
/// sent when it is ready, so a later request, a notification, the answer of
/// a prompt, a stop, and a steering interrupt are not held behind it. Each
/// answer carries the id of its request.
pub struct JsonRpcConnection {
    transport: Box<dyn MessageTransport>,
    handler: Box<dyn IncomingHandler>,
    next_id: u64,
    /// The handlers of the agent's requests that still wait.
    pending: tokio::task::JoinSet<Value>,
}

impl JsonRpcConnection {
    pub fn new(transport: Box<dyn MessageTransport>, handler: Box<dyn IncomingHandler>) -> Self {
        JsonRpcConnection { transport, handler, next_id: 0, pending: tokio::task::JoinSet::new() }
    }

    /// Send a notification. No answer is expected.
    pub async fn notify(&mut self, method: &str, params: Value) -> Result<(), TransportError> {
        let message = json!({ "jsonrpc": "2.0", "method": method, "params": params });
        self.transport.send(&message).await
    }

    /// EAP-FR-CYPO: the session later calls belong to.
    pub fn bind_session(&mut self, session_id: &str) {
        self.transport.bind_session(session_id);
    }

    /// Send a request and wait at most `limit` for its response. Requests and
    /// notifications of the agent that arrive before it are handled on the
    /// way.
    pub async fn request(
        &mut self,
        method: &str,
        params: Value,
        limit: Duration,
    ) -> Result<Value, RpcError> {
        match tokio::time::timeout(limit, self.request_unbounded(method, params)).await {
            Ok(result) => result,
            Err(_) => Err(RpcError::Transport(TransportError::TimedOut)),
        }
    }

    async fn request_unbounded(&mut self, method: &str, params: Value) -> Result<Value, RpcError> {
        let id = self.start_request(method, params).await?;
        loop {
            let Some(incoming) = self.next_message().await? else {
                return Err(RpcError::Transport(TransportError::Closed));
            };
            if let Some(answer) = self.handle(incoming, id).await? {
                return answer;
            }
        }
    }

    /// Send a request and return its id, without waiting for the answer. The
    /// answer is read with [`Self::next_message`] and [`Self::handle`], so the
    /// caller can do other things while it waits (EAP-FR-BTUF).
    pub async fn start_request(
        &mut self,
        method: &str,
        params: Value,
    ) -> Result<u64, TransportError> {
        let id = self.next_id;
        self.next_id += 1;
        let message = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        self.transport.send(&message).await?;
        Ok(id)
    }

    /// The next message of the agent, or an answer of a handler that is
    /// ready to send. `None` where the agent ended the channel. Cancel-safe:
    /// it only reads, and [`Self::handle`] sends.
    pub async fn next_message(&mut self) -> Result<Option<Incoming>, TransportError> {
        loop {
            tokio::select! {
                biased;
                Some(joined) = self.pending.join_next(), if !self.pending.is_empty() => {
                    // A handler task that was cancelled has no answer.
                    if let Ok(answer) = joined {
                        return Ok(Some(Incoming(IncomingKind::Answer(answer))));
                    }
                }
                message = self.transport.receive() => {
                    return Ok(message?.map(|m| Incoming(IncomingKind::Message(m))));
                }
            }
        }
    }

    /// Handle one message: answer a request of the agent, take a
    /// notification, send a ready answer, or give the response to request
    /// `awaiting`.
    pub async fn handle(
        &mut self,
        incoming: Incoming,
        awaiting: u64,
    ) -> Result<Option<Result<Value, RpcError>>, RpcError> {
        match incoming.0 {
            IncomingKind::Message(message) => self.dispatch(message, awaiting).await,
            IncomingKind::Answer(answer) => {
                self.transport.send(&answer).await?;
                Ok(None)
            }
        }
    }

    /// The transport, for what only one transport has (EAP-FR-QJIB,
    /// EAP-FR-JHGK).
    pub fn transport_mut(&mut self) -> &mut dyn MessageTransport {
        self.transport.as_mut()
    }

    /// Cancel every handler that still waits, and wait until each one has
    /// ended, so nothing it holds stays held. Its request gets no answer.
    pub async fn abandon_requests(&mut self) {
        self.pending.abort_all();
        while self.pending.join_next().await.is_some() {}
    }

    /// Handle one incoming message. `Some` is the response to request `id`.
    async fn dispatch(
        &mut self,
        incoming: Value,
        id: u64,
    ) -> Result<Option<Result<Value, RpcError>>, RpcError> {
        let Some(object) = incoming.as_object() else {
            return Err(RpcError::Transport(TransportError::Protocol("not_an_object")));
        };
        let method = object.get("method").and_then(Value::as_str);
        let params = object.get("params").cloned().unwrap_or(Value::Null);
        match (method, object.get("id")) {
            // A request of the agent.
            (Some(method), Some(request_id)) => {
                let request_id = request_id.clone();
                let mut answer = self.handler.on_request(method, params);
                // A handler that is ready at once is answered in place, in
                // the order the requests came.
                let first = std::future::poll_fn(|cx| {
                    std::task::Poll::Ready(std::future::Future::poll(answer.as_mut(), cx))
                })
                .await;
                if let std::task::Poll::Ready(answer) = first {
                    self.transport.send(&answer_message(request_id, answer)).await?;
                    return Ok(None);
                }
                self.pending.spawn(async move {
                    use futures_util::FutureExt;
                    let answer = std::panic::AssertUnwindSafe(answer).catch_unwind().await;
                    let answer = answer.unwrap_or_else(|_| {
                        Err((INTERNAL_ERROR, "the request could not be served".to_string()))
                    });
                    answer_message(request_id, answer)
                });
                Ok(None)
            }
            // A notification of the agent.
            (Some(method), None) => {
                self.handler.on_notification(method, &params).await;
                Ok(None)
            }
            // A response. One to another request is dropped.
            (None, Some(response_id)) => {
                if response_id.as_u64() != Some(id) {
                    return Ok(None);
                }
                if let Some(error) = object.get("error") {
                    let code = error.get("code").and_then(Value::as_i64).unwrap_or(0);
                    let message = error.get("message").and_then(Value::as_str).unwrap_or_default();
                    return Ok(Some(Err(RpcError::Remote { code, message: message.to_string() })));
                }
                match object.get("result") {
                    Some(result) => Ok(Some(Ok(result.clone()))),
                    None => Err(RpcError::Transport(TransportError::Protocol("no_result"))),
                }
            }
            (None, None) => Err(RpcError::Transport(TransportError::Protocol("not_a_message"))),
        }
    }

    /// End the connection (EAP-FR-ZEWQ). A handler that still waits is
    /// cancelled first.
    pub async fn close(&mut self) {
        self.abandon_requests().await;
        self.transport.close().await;
    }
}
