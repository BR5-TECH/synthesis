//! The `acp_http` transport: streamable HTTP of the ACP remote transport RFD,
//! draft of 2026-10-30 (EAP-FR-ZHNE, EAP-FR-CYPO).
//!
//! - `initialize` is a `POST` answered `200` with the `Acp-Connection-Id`
//!   header and the response in the body.
//! - Every later `POST` carries `Acp-Connection-Id`, and `Acp-Session-Id` on a
//!   session call, and is answered `202`. Its response arrives on a `GET`
//!   stream of server-sent events, opened with `Accept: text/event-stream`.
//! - Every cookie the server sets is sent back for the life of the connection.
//! - `DELETE` with `Acp-Connection-Id` ends the connection.
//!
//! The client is the shared one of `crate::tls` (AAP-FR-WMCX), which offers
//! HTTP/2 through ALPN.

use std::collections::{BTreeMap, VecDeque};
use std::time::Duration;

use reqwest013::header::{HeaderMap, HeaderValue};
use serde_json::Value;

use super::sse::SseParser;
use super::{require_object, BoxFuture, MessageTransport, TransportError};
use crate::agentic::SecretString;

pub const HEADER_CONNECTION_ID: &str = "acp-connection-id";
pub const HEADER_SESSION_ID: &str = "acp-session-id";

/// The most bytes of one `POST` answer that are read.
const MAX_ANSWER_BYTES: usize = 16 * 1024 * 1024;

/// One streamable HTTP connection to an ACP agent.
pub struct HttpTransport {
    client: reqwest013::Client,
    tls: crate::tls::TlsRecord,
    url: String,
    bearer: Option<SecretString>,
    /// The limit of one request, and of the opening of the event stream.
    limit: Duration,
    connection_id: Option<String>,
    session_id: Option<String>,
    cookies: BTreeMap<String, String>,
    inbox: VecDeque<Value>,
    stream: Option<(reqwest013::Response, SseParser)>,
    /// The session the open stream was opened for, so a new session opens a
    /// new stream (EAP-FR-CYPO).
    stream_session: Option<String>,
}

impl HttpTransport {
    /// A connection to `url`. Nothing is sent until the first message.
    pub fn new(
        url: &str,
        bearer: Option<SecretString>,
        limit: Duration,
    ) -> Result<Self, TransportError> {
        let (client, tls) =
            crate::tls::rig_http_client().map_err(|_| TransportError::Unreachable)?;
        Ok(HttpTransport {
            client,
            tls,
            url: url.to_string(),
            bearer,
            limit,
            connection_id: None,
            session_id: None,
            cookies: BTreeMap::new(),
            inbox: VecDeque::new(),
            stream: None,
            stream_session: None,
        })
    }

    /// The connection id the server gave, once `initialize` was answered.
    pub fn connection_id(&self) -> Option<&str> {
        self.connection_id.as_deref()
    }

    fn headers(&self, session_call: bool) -> Result<HeaderMap, TransportError> {
        let mut headers = HeaderMap::new();
        if let Some(secret) = &self.bearer {
            let mut value = HeaderValue::from_str(&format!("Bearer {}", secret.expose()))
                .map_err(|_| TransportError::Protocol("invalid_secret"))?;
            value.set_sensitive(true);
            headers.insert("authorization", value);
        }
        if !self.cookies.is_empty() {
            let joined =
                self.cookies.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("; ");
            let mut value = HeaderValue::from_str(&joined)
                .map_err(|_| TransportError::Protocol("invalid_cookie"))?;
            value.set_sensitive(true);
            headers.insert("cookie", value);
        }
        if let Some(id) = &self.connection_id {
            let value = HeaderValue::from_str(id)
                .map_err(|_| TransportError::Protocol("invalid_connection_id"))?;
            headers.insert(HEADER_CONNECTION_ID, value);
        }
        if session_call {
            if let Some(id) = &self.session_id {
                let value = HeaderValue::from_str(id)
                    .map_err(|_| TransportError::Protocol("invalid_session_id"))?;
                headers.insert(HEADER_SESSION_ID, value);
            }
        }
        Ok(headers)
    }

    /// EAP-FR-CYPO: keep each cookie the server sets.
    fn keep_cookies(&mut self, headers: &HeaderMap) {
        for value in headers.get_all("set-cookie") {
            let Ok(text) = value.to_str() else { continue };
            let pair = text.split(';').next().unwrap_or_default();
            if let Some((name, value)) = pair.split_once('=') {
                let name = name.trim();
                if !name.is_empty() {
                    self.cookies.insert(name.to_string(), value.trim().to_string());
                }
            }
        }
    }

    fn failure(&self, error: &reqwest013::Error) -> TransportError {
        if let Some(failure) = self.tls.take() {
            return TransportError::Tls(failure);
        }
        if error.is_timeout() {
            return TransportError::TimedOut;
        }
        TransportError::Unreachable
    }

    fn status_failure(status: u16) -> TransportError {
        match status {
            401 | 403 => TransportError::Rejected,
            _ => TransportError::Protocol("unexpected_status"),
        }
    }

    /// Read a whole answer body, bounded.
    async fn read_body(
        &self,
        mut response: reqwest013::Response,
    ) -> Result<Vec<u8>, TransportError> {
        let mut body = Vec::new();
        loop {
            match response.chunk().await {
                Ok(Some(chunk)) => {
                    body.extend_from_slice(&chunk);
                    if body.len() > MAX_ANSWER_BYTES {
                        return Err(TransportError::Protocol("answer_too_large"));
                    }
                }
                Ok(None) => return Ok(body),
                Err(error) => return Err(self.failure(&error)),
            }
        }
    }

    /// Queue the messages of an answer body: one JSON object, or events.
    fn queue_body(&mut self, content_type: &str, body: &[u8]) -> Result<(), TransportError> {
        if body.iter().all(u8::is_ascii_whitespace) {
            return Ok(());
        }
        if content_type.starts_with("text/event-stream") {
            let mut parser = SseParser::new();
            let mut events = parser.push(body).map_err(|_| TransportError::Protocol("event"))?;
            events.extend(parser.push(b"\n\n").map_err(|_| TransportError::Protocol("event"))?);
            for data in events {
                self.inbox.push_back(parse_message(&data)?);
            }
            return Ok(());
        }
        let text = std::str::from_utf8(body).map_err(|_| TransportError::Protocol("body"))?;
        self.inbox.push_back(parse_message(text)?);
        Ok(())
    }

    async fn post(&mut self, message: &Value) -> Result<(), TransportError> {
        let session_call = message.get("params").and_then(|p| p.get("sessionId")).is_some();
        let headers = self.headers(session_call)?;
        let request = self
            .client
            .post(&self.url)
            .headers(headers)
            .header("content-type", "application/json")
            .header("accept", "application/json, text/event-stream")
            .body(message.to_string())
            .timeout(self.limit);
        let response = request.send().await.map_err(|e| self.failure(&e))?;
        self.keep_cookies(response.headers());
        let status = response.status().as_u16();
        let first = self.connection_id.is_none();
        match status {
            200 => {
                if first {
                    let id = response
                        .headers()
                        .get(HEADER_CONNECTION_ID)
                        .and_then(|v| v.to_str().ok())
                        .filter(|v| !v.is_empty())
                        .ok_or(TransportError::Protocol("no_connection_id"))?;
                    self.connection_id = Some(id.to_string());
                }
                let content_type = response
                    .headers()
                    .get("content-type")
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("application/json")
                    .to_ascii_lowercase();
                let body = self.read_body(response).await?;
                self.queue_body(&content_type, &body)
            }
            202 if !first => Ok(()),
            other => Err(Self::status_failure(other)),
        }
    }

    /// EAP-FR-CYPO: open the event stream of the connection, or of the bound
    /// session.
    async fn open_stream(&mut self) -> Result<(), TransportError> {
        let headers = self.headers(true)?;
        let open =
            self.client.get(&self.url).headers(headers).header("accept", "text/event-stream");
        let response = match tokio::time::timeout(self.limit, open.send()).await {
            Ok(Ok(response)) => response,
            Ok(Err(error)) => return Err(self.failure(&error)),
            Err(_) => return Err(TransportError::TimedOut),
        };
        self.keep_cookies(response.headers());
        let status = response.status().as_u16();
        if status != 200 {
            return Err(Self::status_failure(status));
        }
        self.stream = Some((response, SseParser::new()));
        self.stream_session = self.session_id.clone();
        Ok(())
    }
}

fn parse_message(text: &str) -> Result<Value, TransportError> {
    let value: Value =
        serde_json::from_str(text).map_err(|_| TransportError::Protocol("unparsable_message"))?;
    Ok(value)
}

impl MessageTransport for HttpTransport {
    fn send<'a>(&'a mut self, message: &'a Value) -> BoxFuture<'a, Result<(), TransportError>> {
        Box::pin(async move {
            require_object(message)?;
            self.post(message).await
        })
    }

    fn receive(&mut self) -> BoxFuture<'_, Result<Option<Value>, TransportError>> {
        Box::pin(async move {
            loop {
                if let Some(message) = self.inbox.pop_front() {
                    return Ok(Some(message));
                }
                if self.connection_id.is_none() {
                    return Ok(None);
                }
                if self.stream.is_none() || self.stream_session != self.session_id {
                    self.open_stream().await?;
                }
                let Some((response, parser)) = self.stream.as_mut() else {
                    return Ok(None);
                };
                let chunk = response.chunk().await;
                match chunk {
                    Ok(Some(bytes)) => {
                        let events =
                            parser.push(&bytes).map_err(|_| TransportError::Protocol("event"))?;
                        for data in events {
                            self.inbox.push_back(parse_message(&data)?);
                        }
                    }
                    Ok(None) => {
                        self.stream = None;
                        return Ok(None);
                    }
                    Err(_) => {
                        self.stream = None;
                        return Err(TransportError::Unreachable);
                    }
                }
            }
        })
    }

    fn bind_session(&mut self, session_id: &str) {
        self.session_id = Some(session_id.to_string());
    }

    fn close(&mut self) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            self.stream = None;
            if self.connection_id.is_none() {
                return;
            }
            let Ok(headers) = self.headers(false) else { return };
            let request = self.client.delete(&self.url).headers(headers).timeout(self.limit);
            let _ = request.send().await;
            self.connection_id = None;
        })
    }
}
