//! The A2A 1.0 calls of a remote task over both bindings (RDG-FR-UGYK,
//! RDG-FR-YPCE). The JSON-RPC binding uses the client of
//! `crate::protocol_exec`; the HTTP+JSON binding is here. No error holds a URL,
//! a header, or the token.

use std::collections::VecDeque;
use std::time::Duration;

use serde_json::{json, Value};

use crate::agentic::SecretString;
use crate::delegation::remote::RemoteCause;
use crate::protocol_exec::a2a::{
    A2aClient, A2aEndpoint, A2aError, StreamItem, TASK_NOT_FOUND, VERSION, VERSION_HEADER,
};
use crate::protocol_exec::acp::sse::SseParser;
use crate::protocol_exec::acp::TransportError;
use crate::remote_agents::Binding;

/// The most bytes of one answer that is not a stream. A result can hold files.
const MAX_ANSWER_BYTES: usize = 48 * 1024 * 1024;
/// The limit of the opening of a stream, and of one read of a task.
pub const CALL_LIMIT: Duration = Duration::from_secs(60);
/// A server that does not honor `returnImmediately` answers when the work ends.
const BLOCKING_SEND_LIMIT: Duration = Duration::from_secs(60 * 60);

#[derive(Clone)]
pub struct Endpoint {
    pub url: String,
    pub binding: Binding,
    pub tenant: Option<String>,
    pub token: Option<String>,
}

/// Why a call gave no answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallError {
    /// The connection broke after the request started. The task can still run.
    Lost,
    /// No connection was made.
    Unreachable,
    /// The server is busy or has a fault for now. A read can be tried again.
    Temporary,
    TimedOut,
    /// The server does not know the task.
    UnknownTask,
    /// The server refused, or answered something that can not be read.
    Refused(RemoteCause),
}

impl From<A2aError> for CallError {
    fn from(error: A2aError) -> Self {
        match error {
            A2aError::Rpc { code: TASK_NOT_FOUND, .. } => Self::UnknownTask,
            A2aError::Rpc { .. } => Self::Refused(RemoteCause::RemoteFailed),
            A2aError::Transport(TransportError::Rejected) => Self::Refused(RemoteCause::Rejected),
            A2aError::Transport(TransportError::Tls(_)) => Self::Refused(RemoteCause::TlsUntrusted),
            A2aError::Transport(TransportError::Protocol(_)) => {
                Self::Refused(RemoteCause::ProtocolError)
            }
            A2aError::Transport(TransportError::Unreachable) => Self::Unreachable,
            A2aError::Transport(TransportError::TimedOut) => Self::TimedOut,
            A2aError::Transport(_) => Self::Lost,
        }
    }
}

/// What a refused HTTP status means, where it can pass.
fn passing(status: u16) -> Option<CallError> {
    match status {
        // A gateway lost the server, so the request can have arrived.
        502..=504 => Some(CallError::Lost),
        429 | 500..=599 => Some(CallError::Temporary),
        _ => None,
    }
}

/// A failure of the JSON-RPC client, with what it knows of the request.
fn rpc_error(client: &A2aClient, error: A2aError) -> CallError {
    if let Some(passing) = client.last_status().and_then(passing) {
        return passing;
    }
    match CallError::from(error) {
        // RDG-FR-QHMS: the request left, so the task can run.
        CallError::Unreachable if client.request_left() => CallError::Lost,
        other => other,
    }
}

/// An open answer of a streaming send.
pub enum Stream {
    Rpc(crate::protocol_exec::a2a::A2aStream),
    Rest {
        response: reqwest013::Response,
        parser: SseParser,
        pending: VecDeque<String>,
        ended: bool,
    },
}

impl Stream {
    /// The next event, or `None` where the server ended the stream. Cancel-safe.
    pub async fn next(&mut self) -> Result<Option<Value>, CallError> {
        match self {
            Self::Rpc(stream) => loop {
                match stream.next().await {
                    Ok(Some(StreamItem::Result(value))) => return Ok(Some(value)),
                    Ok(Some(StreamItem::Error { code, message })) => {
                        return Err(A2aError::Rpc { code, message }.into())
                    }
                    Ok(Some(StreamItem::Unparsed)) => continue,
                    Ok(None) => return Ok(None),
                    Err(_) => return Err(CallError::Lost),
                }
            },
            Self::Rest { response, parser, pending, ended } => loop {
                if let Some(data) = pending.pop_front() {
                    match serde_json::from_str::<Value>(&data) {
                        Ok(value) if value.get("error").is_some() => {
                            return Err(rest_error(200, &value))
                        }
                        Ok(value) => return Ok(Some(value)),
                        Err(_) => continue,
                    }
                }
                if *ended {
                    return Ok(None);
                }
                match response.chunk().await {
                    Ok(Some(bytes)) => match parser.push(&bytes) {
                        Ok(events) => pending.extend(events),
                        Err(_) => return Err(CallError::Refused(RemoteCause::ProtocolError)),
                    },
                    Ok(None) => {
                        *ended = true;
                        if let Ok(events) = parser.push(b"\n\n") {
                            pending.extend(events);
                        }
                    }
                    Err(_) => {
                        *ended = true;
                        return Err(CallError::Lost);
                    }
                }
            },
        }
    }
}

/// An HTTP+JSON error: the status, and the `reason` of its `ErrorInfo`.
fn rest_error(status: u16, body: &Value) -> CallError {
    let unknown_task =
        body.pointer("/error/details").and_then(Value::as_array).is_some_and(|details| {
            details
                .iter()
                .any(|d| d.get("reason").and_then(Value::as_str) == Some("TASK_NOT_FOUND"))
        });
    match status {
        _ if unknown_task => CallError::UnknownTask,
        401 | 403 => CallError::Refused(RemoteCause::Rejected),
        _ => passing(status).unwrap_or(CallError::Refused(RemoteCause::RemoteFailed)),
    }
}

/// The URL of one HTTP+JSON operation: the interface, the tenant, and each
/// segment encoded.
pub fn rest_url(url: &str, tenant: Option<&str>, segments: &[&str]) -> Result<String, CallError> {
    let refused = || CallError::Refused(RemoteCause::ProtocolError);
    let mut parsed = url::Url::parse(url).map_err(|_| refused())?;
    {
        let mut path = parsed.path_segments_mut().map_err(|()| refused())?;
        path.pop_if_empty();
        if let Some(tenant) = tenant {
            path.push(tenant);
        }
        for segment in segments {
            path.push(segment);
        }
    }
    Ok(parsed.to_string())
}

pub struct Client {
    endpoint: Endpoint,
}

impl Client {
    pub fn new(endpoint: Endpoint) -> Self {
        Self { endpoint }
    }

    fn rpc(&self, limit: Duration) -> Result<A2aClient, CallError> {
        let endpoint = A2aEndpoint {
            url: self.endpoint.url.clone(),
            tenant: self.endpoint.tenant.clone(),
            bearer: self.endpoint.token.clone().map(SecretString::new),
        };
        Ok(A2aClient::new(endpoint, limit)?.with_answer_limit(MAX_ANSWER_BYTES))
    }

    /// One JSON-RPC call with one answer.
    async fn rpc_call(
        &self,
        method: &str,
        params: Value,
        limit: Duration,
    ) -> Result<Value, CallError> {
        let mut client = self.rpc(limit)?;
        let answer = client.call(method, params).await;
        answer.map_err(|error| rpc_error(&client, error))
    }

    async fn rest(
        &self,
        get: bool,
        url: String,
        body: Option<Value>,
        limit: Duration,
    ) -> Result<reqwest013::Response, CallError> {
        let (client, tls) = crate::tls::rig_http_client().map_err(|_| CallError::Lost)?;
        let mut request = if get { client.get(url) } else { client.post(url) };
        request = request.header(VERSION_HEADER, VERSION).header("accept", "application/json");
        if let Some(token) = &self.endpoint.token {
            request = request.bearer_auth(token);
        }
        if let Some(body) = body {
            request = request.header("content-type", "application/json").body(body.to_string());
        }
        let response = match tokio::time::timeout(limit, request.send()).await {
            Ok(Ok(response)) => response,
            Ok(Err(_)) if tls.take().is_some() => {
                return Err(CallError::Refused(RemoteCause::TlsUntrusted))
            }
            Ok(Err(error)) if error.is_connect() => return Err(CallError::Unreachable),
            Ok(Err(_)) => return Err(CallError::Lost),
            Err(_) => return Err(CallError::TimedOut),
        };
        let status = response.status().as_u16();
        if !response.status().is_success() {
            let body = read_body(response).await.unwrap_or(Value::Null);
            return Err(rest_error(status, &body));
        }
        Ok(response)
    }

    /// The URL of an operation of this interface.
    fn url(&self, segments: &[&str]) -> Result<String, CallError> {
        rest_url(&self.endpoint.url, self.endpoint.tenant.as_deref(), segments)
    }

    /// `SendStreamingMessage`.
    pub async fn send_streaming(&self, message: Value) -> Result<Stream, CallError> {
        let params = json!({ "message": message });
        match self.endpoint.binding {
            Binding::JsonRpc => {
                let mut client = self.rpc(CALL_LIMIT)?;
                let stream = client.stream("SendStreamingMessage", params).await;
                Ok(Stream::Rpc(stream.map_err(|error| rpc_error(&client, error))?))
            }
            Binding::HttpJson => {
                let url = self.url(&["message:stream"])?;
                let response = self.rest(false, url, Some(params), CALL_LIMIT).await?;
                let one_answer = !response
                    .headers()
                    .get("content-type")
                    .and_then(|v| v.to_str().ok())
                    .is_some_and(|v| v.starts_with("text/event-stream"));
                let mut pending = VecDeque::new();
                let mut response = response;
                if one_answer {
                    // One JSON object, which is read whole.
                    let mut body = Vec::new();
                    while let Ok(Some(chunk)) = response.chunk().await {
                        body.extend_from_slice(&chunk);
                        if body.len() > MAX_ANSWER_BYTES {
                            break;
                        }
                    }
                    pending.push_back(String::from_utf8_lossy(&body).into_owned());
                }
                let parser = SseParser::with_limit(MAX_ANSWER_BYTES);
                Ok(Stream::Rest { response, parser, pending, ended: one_answer })
            }
        }
    }

    /// `SendMessage` with `returnImmediately`.
    pub async fn send(&self, message: Value) -> Result<Value, CallError> {
        let params = json!({
            "message": message,
            "configuration": { "returnImmediately": true },
        });
        match self.endpoint.binding {
            Binding::JsonRpc => self.rpc_call("SendMessage", params, BLOCKING_SEND_LIMIT).await,
            Binding::HttpJson => {
                let url = self.url(&["message:send"])?;
                let response = self.rest(false, url, Some(params), BLOCKING_SEND_LIMIT).await?;
                read_body(response).await
            }
        }
    }

    /// `GetTask`.
    pub async fn get_task(&self, task_id: &str) -> Result<Value, CallError> {
        match self.endpoint.binding {
            Binding::JsonRpc => {
                let params = json!({ "id": task_id });
                self.rpc_call("GetTask", params, CALL_LIMIT).await
            }
            Binding::HttpJson => {
                let url = self.url(&["tasks", task_id])?;
                read_body(self.rest(true, url, None, CALL_LIMIT).await?).await
            }
        }
    }

    /// `CancelTask`.
    pub async fn cancel_task(&self, task_id: &str) -> Result<(), CallError> {
        let limit = Duration::from_secs(10);
        match self.endpoint.binding {
            Binding::JsonRpc => {
                self.rpc_call("CancelTask", json!({ "id": task_id }), limit).await?;
            }
            Binding::HttpJson => {
                let url = self.url(&["tasks", &format!("{task_id}:cancel")])?;
                self.rest(false, url, Some(json!({})), limit).await?;
            }
        }
        Ok(())
    }
}

async fn read_body(mut response: reqwest013::Response) -> Result<Value, CallError> {
    let read = async {
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| CallError::Lost)? {
            body.extend_from_slice(&chunk);
            if body.len() > MAX_ANSWER_BYTES {
                return Err(CallError::Refused(RemoteCause::ProtocolError));
            }
        }
        serde_json::from_slice(&body).map_err(|_| CallError::Refused(RemoteCause::ProtocolError))
    };
    tokio::time::timeout(CALL_LIMIT, read).await.map_err(|_| CallError::Lost)?
}
