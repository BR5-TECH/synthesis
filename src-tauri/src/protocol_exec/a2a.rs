//! The A2A 1.0 JSON-RPC client (`../tools/EAA-execute-a2a-agent.md`
//! EAA-FR-CKRV, EAA-FR-TXOD, EAA-FR-HUVA).
//!
//! Every request is one JSON-RPC 2.0 call, posted to the interface URL of the
//! stored Agent Card with `Content-Type: application/json` and the header
//! `A2A-Version: 1.0`. A call that streams is answered with server-sent
//! events, and each event holds one JSON-RPC response. The client is the
//! shared one of `crate::tls` (AAP-FR-WMCX).
//!
//! No error of this module holds the URL, a header, or the secret.

use std::time::Duration;

use reqwest013::header::{HeaderMap, HeaderValue};
use serde_json::{json, Value};

use super::acp::sse::SseParser;
use super::acp::TransportError;
use crate::agentic::SecretString;

/// EAA-FR-CKRV: the version header of every request.
pub const VERSION_HEADER: &str = "a2a-version";
/// EAA-FR-CKRV: the protocol version this build speaks.
pub const VERSION: &str = "1.0";

/// EAA-FR-WZKG: `TaskNotFoundError`.
pub const TASK_NOT_FOUND: i64 = -32001;
/// EAA-FR-UJOB: `TaskNotCancelableError`.
pub const TASK_NOT_CANCELABLE: i64 = -32002;
/// EAA-FR-WZKG: `UnsupportedOperationError`.
pub const UNSUPPORTED_OPERATION: i64 = -32004;
/// EAA-FR-KFLR: `VersionNotSupportedError`.
pub const VERSION_NOT_SUPPORTED: i64 = -32009;

/// The most bytes of one non-streaming answer that are read.
const MAX_ANSWER_BYTES: usize = 16 * 1024 * 1024;

/// Why a call did not give a result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum A2aError {
    /// The transport failed: no connection, an HTTP 401 or 403, a
    /// certificate, a time limit, or an answer that is not JSON-RPC.
    Transport(TransportError),
    /// The agent answered with a JSON-RPC error. The message is the agent's
    /// own and is masked by the caller before it is shown.
    Rpc { code: i64, message: String },
}

/// Where the agent is, as the stored card names it.
pub struct A2aEndpoint {
    pub url: String,
    /// EAA-FR-CKRV: the interface's tenant, where the card names one.
    pub tenant: Option<String>,
    /// PAB-FR-NYOG: the bearer secret of a `bearer` backend.
    pub bearer: Option<SecretString>,
}

/// One A2A client for one turn.
pub struct A2aClient {
    client: reqwest013::Client,
    tls: crate::tls::TlsRecord,
    endpoint: A2aEndpoint,
    /// The limit of one non-streaming call, and of the opening of a stream.
    limit: Duration,
    next_id: u64,
    /// The most bytes of one answer, and of one event of a stream.
    answer_limit: usize,
    /// The HTTP status of the last request that the server refused.
    last_status: Option<u16>,
    /// Whether the last request can have reached the server.
    request_left: bool,
}

/// One open event stream of a call.
pub struct A2aStream {
    response: reqwest013::Response,
    parser: SseParser,
    pending: std::collections::VecDeque<String>,
    ended: bool,
}

/// One event of a stream.
#[derive(Clone, Debug, PartialEq)]
pub enum StreamItem {
    /// The `result` of the event's JSON-RPC response.
    Result(Value),
    /// The event's JSON-RPC response held an error.
    Error { code: i64, message: String },
    /// The event did not parse as a JSON-RPC response (EAA-FR-HUVA).
    Unparsed,
}

impl A2aClient {
    pub fn new(endpoint: A2aEndpoint, limit: Duration) -> Result<Self, A2aError> {
        let (client, tls) = crate::tls::rig_http_client()
            .map_err(|_| A2aError::Transport(TransportError::Unreachable))?;
        Ok(A2aClient {
            client,
            tls,
            endpoint,
            limit,
            next_id: 0,
            answer_limit: MAX_ANSWER_BYTES,
            last_status: None,
            request_left: false,
        })
    }

    /// Permit an answer of up to `bytes`, for a caller whose results hold files.
    pub fn with_answer_limit(mut self, bytes: usize) -> Self {
        self.answer_limit = bytes;
        self
    }

    pub fn last_status(&self) -> Option<u16> {
        self.last_status
    }

    pub fn request_left(&self) -> bool {
        self.request_left
    }

    fn headers(&self) -> Result<HeaderMap, A2aError> {
        let mut headers = HeaderMap::new();
        headers.insert("content-type", HeaderValue::from_static("application/json"));
        headers.insert(VERSION_HEADER, HeaderValue::from_static(VERSION));
        if let Some(secret) = &self.endpoint.bearer {
            let mut value = HeaderValue::from_str(&format!("Bearer {}", secret.expose()))
                .map_err(|_| A2aError::Transport(TransportError::Protocol("invalid_secret")))?;
            value.set_sensitive(true);
            headers.insert("authorization", value);
        }
        Ok(headers)
    }

    /// EAA-FR-TXOD: one JSON-RPC request with `params` and the tenant.
    fn body(&mut self, method: &str, mut params: Value) -> Value {
        self.next_id += 1;
        if let (Some(tenant), Some(object)) = (&self.endpoint.tenant, params.as_object_mut()) {
            object.insert("tenant".into(), json!(tenant));
        }
        json!({ "jsonrpc": "2.0", "id": self.next_id, "method": method, "params": params })
    }

    fn failure(&self, error: &reqwest013::Error) -> A2aError {
        if let Some(failure) = self.tls.take() {
            return A2aError::Transport(TransportError::Tls(failure));
        }
        if error.is_timeout() {
            return A2aError::Transport(TransportError::TimedOut);
        }
        A2aError::Transport(TransportError::Unreachable)
    }

    fn status_failure(status: u16) -> A2aError {
        match status {
            401 | 403 => A2aError::Transport(TransportError::Rejected),
            _ => A2aError::Transport(TransportError::Protocol("unexpected_status")),
        }
    }

    async fn post(
        &mut self,
        method: &str,
        params: Value,
        accept: &'static str,
    ) -> Result<reqwest013::Response, A2aError> {
        let headers = self.headers()?;
        let body = self.body(method, params);
        let request = self
            .client
            .post(&self.endpoint.url)
            .headers(headers)
            .header("accept", accept)
            .body(body.to_string());
        self.last_status = None;
        self.request_left = false;
        let response = match tokio::time::timeout(self.limit, request.send()).await {
            Ok(Ok(response)) => response,
            Ok(Err(error)) => {
                self.request_left = !error.is_connect();
                return Err(self.failure(&error));
            }
            Err(_) => return Err(A2aError::Transport(TransportError::TimedOut)),
        };
        self.request_left = true;
        let status = response.status().as_u16();
        if status != 200 {
            self.last_status = Some(status);
            return Err(Self::status_failure(status));
        }
        Ok(response)
    }

    /// A call that answers with one JSON-RPC response: `GetTask` and
    /// `CancelTask`.
    pub async fn call(&mut self, method: &str, params: Value) -> Result<Value, A2aError> {
        let mut response = self.post(method, params, "application/json").await?;
        let content_type = content_type(&response);
        let mut body = Vec::new();
        loop {
            match tokio::time::timeout(self.limit, response.chunk()).await {
                Ok(Ok(Some(chunk))) => {
                    body.extend_from_slice(&chunk);
                    if body.len() > self.answer_limit {
                        return Err(A2aError::Transport(TransportError::Protocol(
                            "answer_too_large",
                        )));
                    }
                }
                Ok(Ok(None)) => break,
                Ok(Err(error)) => return Err(self.failure(&error)),
                Err(_) => return Err(A2aError::Transport(TransportError::TimedOut)),
            }
        }
        // A server may answer a unary call as one event.
        let text = if content_type.starts_with("text/event-stream") {
            let mut parser = SseParser::new();
            let mut events = parser.push(&body).unwrap_or_default();
            events.extend(parser.push(b"\n\n").unwrap_or_default());
            events.into_iter().next().unwrap_or_default()
        } else {
            String::from_utf8_lossy(&body).into_owned()
        };
        match read_response(&text) {
            StreamItem::Result(result) => Ok(result),
            StreamItem::Error { code, message } => Err(A2aError::Rpc { code, message }),
            StreamItem::Unparsed => {
                Err(A2aError::Transport(TransportError::Protocol("unparsable_answer")))
            }
        }
    }

    /// EAA-FR-HUVA: a call that answers with a stream of events:
    /// `SendStreamingMessage` and `SubscribeToTask`. An answer that is one
    /// JSON-RPC response and not a stream gives that response as the only
    /// event.
    pub async fn stream(&mut self, method: &str, params: Value) -> Result<A2aStream, A2aError> {
        let response = self.post(method, params, "text/event-stream").await?;
        let mut stream = A2aStream {
            response,
            parser: SseParser::with_limit(self.answer_limit),
            pending: Default::default(),
            ended: false,
        };
        if !content_type(&stream.response).starts_with("text/event-stream") {
            // One JSON object: read it whole, then end.
            let mut body = Vec::new();
            while let Ok(Some(chunk)) = stream.response.chunk().await {
                body.extend_from_slice(&chunk);
                if body.len() > self.answer_limit {
                    break;
                }
            }
            stream.pending.push_back(String::from_utf8_lossy(&body).into_owned());
            stream.ended = true;
        }
        Ok(stream)
    }
}

fn content_type(response: &reqwest013::Response) -> String {
    response
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("application/json")
        .to_ascii_lowercase()
}

/// EAA-FR-HUVA: read one JSON-RPC response.
pub fn read_response(text: &str) -> StreamItem {
    let Ok(value) = serde_json::from_str::<Value>(text) else {
        return StreamItem::Unparsed;
    };
    if let Some(error) = value.get("error") {
        return StreamItem::Error {
            code: error.get("code").and_then(Value::as_i64).unwrap_or(0),
            message: error.get("message").and_then(Value::as_str).unwrap_or_default().to_string(),
        };
    }
    match value.get("result") {
        Some(result) if result.is_object() => StreamItem::Result(result.clone()),
        _ => StreamItem::Unparsed,
    }
}

impl A2aStream {
    /// The next event, or `None` where the server ended the stream. A broken
    /// connection is `Err`. Cancel-safe: a dropped call loses no event.
    pub async fn next(&mut self) -> Result<Option<StreamItem>, TransportError> {
        loop {
            if let Some(data) = self.pending.pop_front() {
                return Ok(Some(read_response(&data)));
            }
            if self.ended {
                return Ok(None);
            }
            match self.response.chunk().await {
                Ok(Some(bytes)) => match self.parser.push(&bytes) {
                    Ok(events) => self.pending.extend(events),
                    Err(_) => return Err(TransportError::Protocol("event")),
                },
                Ok(None) => {
                    self.ended = true;
                    if let Ok(events) = self.parser.push(b"\n\n") {
                        self.pending.extend(events);
                    }
                }
                Err(_) => {
                    self.ended = true;
                    return Err(TransportError::Unreachable);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // EAA-FR-HUVA: a response holds a result or an error; anything else does
    // not parse.
    #[test]
    fn a_response_is_a_result_an_error_or_unparsed() {
        let result = read_response(r#"{"jsonrpc":"2.0","id":1,"result":{"task":{"id":"t"}}}"#);
        assert_eq!(result, StreamItem::Result(json!({ "task": { "id": "t" } })));
        let error = read_response(
            r#"{"jsonrpc":"2.0","id":1,"error":{"code":-32001,"message":"no task"}}"#,
        );
        assert_eq!(error, StreamItem::Error { code: -32001, message: "no task".into() });
        assert_eq!(read_response("not json"), StreamItem::Unparsed);
        assert_eq!(read_response(r#"{"jsonrpc":"2.0","id":1}"#), StreamItem::Unparsed);
    }
}
