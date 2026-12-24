//! OpenAPI HTTP request — `specifications/core/OHR-openapi-http-request.md`.
//!
//! The API view of an OpenAPI file (`OAV-openapi-view.md`) sends each request
//! of "Try it out" through this command. A request from the webview to another
//! origin fails the CORS check of most APIs, so the backend sends it and
//! returns the response as the server gave it (OHR-FR-DHRK).
//!
//! The command keeps no cookie and no state from one call to the next
//! (OHR-FR-ZOMP). Its log records hold the method, the host, the status, and
//! the duration, and never the path, the query, a header, or a body
//! (OHR-FR-BUGE).

use std::time::{Duration, Instant};

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use serde::{Deserialize, Serialize};

use crate::log_fields;
use crate::logging::{self, Domain, Fields, LogSink};

#[cfg(test)]
mod tests;

/// OHR-FR-FPBA: the time limit of one call.
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
/// OHR-FR-NKEO: the largest number of redirects the command follows.
pub const MAX_REDIRECTS: usize = 10;
/// OHR-FR-HYIG: the largest response body the command reads.
pub const MAX_BODY_BYTES: usize = 10 * 1024 * 1024;

/// OHR-FR-LSMC: the methods the command accepts.
const METHODS: [&str; 8] = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS", "TRACE"];

/// The `HttpRequest` payload of the contract surface.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HttpRequest {
    pub method: String,
    pub url: String,
    #[serde(default)]
    pub headers: Vec<(String, String)>,
    #[serde(default)]
    pub body_base64: Option<String>,
}

/// The `HttpResponse` payload of the contract surface.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HttpResponse {
    pub status: u16,
    pub status_text: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body_base64: String,
    pub truncated: bool,
}

/// The `kind` of an `HttpRequestError`.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum HttpRequestErrorKind {
    InvalidRequest,
    Timeout,
    Network,
}

impl HttpRequestErrorKind {
    pub fn as_str(self) -> &'static str {
        match self {
            HttpRequestErrorKind::InvalidRequest => "invalid_request",
            HttpRequestErrorKind::Timeout => "timeout",
            HttpRequestErrorKind::Network => "network",
        }
    }
}

/// The `HttpRequestError` payload of the contract surface. The message holds
/// no URL, no header, and no body.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HttpRequestError {
    pub kind: HttpRequestErrorKind,
    pub message: String,
}

impl HttpRequestError {
    fn new(kind: HttpRequestErrorKind, message: impl Into<String>) -> Self {
        Self { kind, message: message.into() }
    }

    fn invalid(message: impl Into<String>) -> Self {
        Self::new(HttpRequestErrorKind::InvalidRequest, message)
    }
}

/// A request that passed the checks of OHR-FR-QZEB and OHR-FR-LSMC.
struct Checked {
    method: reqwest013::Method,
    url: url::Url,
    headers: reqwest013::header::HeaderMap,
    body: Option<Vec<u8>>,
}

/// OHR-FR-QZEB, OHR-FR-LSMC: check the request before anything is sent.
fn check(request: &HttpRequest) -> Result<Checked, HttpRequestError> {
    let upper = request.method.to_ascii_uppercase();
    if !METHODS.contains(&upper.as_str()) {
        return Err(HttpRequestError::invalid("the method is not supported"));
    }
    let method = reqwest013::Method::from_bytes(upper.as_bytes())
        .map_err(|_| HttpRequestError::invalid("the method is not supported"))?;
    let url = url::Url::parse(&request.url)
        .map_err(|_| HttpRequestError::invalid("the URL is not an absolute URL"))?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        return Err(HttpRequestError::invalid("the URL must use the http or https scheme"));
    }
    let mut headers = reqwest013::header::HeaderMap::new();
    for (name, value) in &request.headers {
        let name = reqwest013::header::HeaderName::from_bytes(name.as_bytes())
            .map_err(|_| HttpRequestError::invalid("a header name is not valid"))?;
        let value = reqwest013::header::HeaderValue::from_str(value)
            .map_err(|_| HttpRequestError::invalid("a header value is not valid"))?;
        headers.append(name, value);
    }
    let body = match &request.body_base64 {
        None => None,
        Some(text) => Some(
            BASE64
                .decode(text)
                .map_err(|_| HttpRequestError::invalid("the body is not valid base64"))?,
        ),
    };
    Ok(Checked { method, url, headers, body })
}

/// OHR-FR-ZOMP: a client with no cookie store, built for one call.
fn client(timeout: Duration) -> Result<reqwest013::Client, HttpRequestError> {
    let record = crate::tls::TlsRecord::new();
    crate::tls::roots()
        .reqwest013_builder(&record)
        .map_err(|e| HttpRequestError::new(HttpRequestErrorKind::Network, e.to_string()))?
        .redirect(reqwest013::redirect::Policy::limited(MAX_REDIRECTS))
        .timeout(timeout)
        .build()
        .map_err(|e| HttpRequestError::new(HttpRequestErrorKind::Network, e.to_string()))
}

/// OHR-FR-XCWD, OHR-FR-FPBA: the error of a failed send or read. The URL is
/// removed from the error before its text is used.
fn map_error(error: reqwest013::Error) -> HttpRequestError {
    let kind = if error.is_timeout() {
        HttpRequestErrorKind::Timeout
    } else {
        HttpRequestErrorKind::Network
    };
    let error = error.without_url();
    let mut message = error.to_string();
    let mut source = std::error::Error::source(&error);
    while let Some(cause) = source {
        message.push_str(": ");
        message.push_str(&cause.to_string());
        source = cause.source();
    }
    HttpRequestError::new(kind, message)
}

/// OHR-FR-DHRK: send one request and read its response.
pub async fn execute(
    request: &HttpRequest,
    timeout: Duration,
) -> Result<HttpResponse, HttpRequestError> {
    let checked = check(request)?;
    let client = client(timeout)?;
    let mut builder = client.request(checked.method, checked.url).headers(checked.headers);
    if let Some(body) = checked.body {
        builder = builder.body(body);
    }
    let mut response = builder.send().await.map_err(map_error)?;
    let status = response.status();
    let url = response.url().to_string();
    let headers = response
        .headers()
        .iter()
        .map(|(name, value)| {
            (name.as_str().to_string(), String::from_utf8_lossy(value.as_bytes()).into_owned())
        })
        .collect();
    // OHR-FR-HYIG: read the body in chunks and stop at the limit.
    let mut body = Vec::new();
    let mut truncated = false;
    while let Some(chunk) = response.chunk().await.map_err(map_error)? {
        let room = MAX_BODY_BYTES - body.len();
        if chunk.len() > room {
            body.extend_from_slice(&chunk[..room]);
            truncated = true;
            break;
        }
        body.extend_from_slice(&chunk);
    }
    Ok(HttpResponse {
        status: status.as_u16(),
        status_text: status.canonical_reason().unwrap_or("").to_string(),
        url,
        headers,
        body_base64: BASE64.encode(&body),
        truncated,
    })
}

/// OHR-FR-BUGE: the host of the URL, and nothing else of it.
fn host_of(url: &str) -> String {
    url::Url::parse(url).ok().and_then(|u| u.host_str().map(str::to_string)).unwrap_or_default()
}

/// OHR-FR-BUGE: the fields of the record of one call.
pub fn outcome_fields(
    request: &HttpRequest,
    outcome: &Result<HttpResponse, HttpRequestError>,
    elapsed: Duration,
) -> Fields {
    let mut fields = log_fields! {
        "method" => request.method.to_ascii_uppercase(),
        "host" => host_of(&request.url),
        "duration_ms" => elapsed.as_millis() as u64,
    };
    match outcome {
        Ok(response) => {
            fields.insert("status".to_string(), serde_json::json!(response.status));
        }
        Err(error) => {
            fields.insert("kind".to_string(), serde_json::json!(error.kind.as_str()));
        }
    }
    fields
}

/// OHR-FR-BUGE: one record for each call.
pub fn log_outcome<S: LogSink + Clone + Send + 'static>(
    sink: &S,
    request: &HttpRequest,
    outcome: &Result<HttpResponse, HttpRequestError>,
    elapsed: Duration,
) {
    let fields = outcome_fields(request, outcome, elapsed);
    match outcome {
        Ok(_) => logging::log_info(
            sink,
            &logging::BUFFER,
            &[Domain::Backend],
            "HTTP request sent",
            fields,
        ),
        Err(_) => logging::log_warn(
            sink,
            &logging::BUFFER,
            &[Domain::Backend],
            "HTTP request failed",
            fields,
        ),
    }
}

/// OHR-FR-WNXA: `"send an HTTP request"`.
#[tauri::command]
pub async fn send_http_request(
    app: crate::runtime::AppHandle,
    request: HttpRequest,
) -> Result<HttpResponse, HttpRequestError> {
    let started = Instant::now();
    let outcome = execute(&request, REQUEST_TIMEOUT).await;
    log_outcome(&app, &request, &outcome, started.elapsed());
    outcome
}
