//! The HTTP side of the endpoint (AGS-FR-EASV to AGS-FR-JVPO).

use std::convert::Infallible;
use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;

use http_body_util::combinators::BoxBody;
use http_body_util::{BodyExt, Full, Limited, StreamBody};
use hyper::body::{Bytes, Frame, Incoming};
use hyper::header::{HeaderValue, ALLOW, CACHE_CONTROL, CONTENT_TYPE};
use hyper::{Request, Response, StatusCode};
use tokio::net::TcpStream;
use tokio::time::Instant;

use super::super::access::{self, Running, Server, DOMAINS, MAX_MESSAGE, REQUEST_LIMIT};
use super::super::Desk;
use super::threads::Threads;
use super::{input, run};
use crate::logging::{log_info, log_warn, Unpublished, BUFFER};

const SERVER: Server =
    Server { name: "AG-UI", scheme: "http", path: "/agui", file: "agui-server.json" };

type Body = BoxBody<Bytes, Infallible>;

/// AGS-FR-VRZA: a request that starts no run, with the reason for its client.
fn refuse(status: u16, reason: &str) -> Response<Body> {
    // AGS-FR-UIEP: the reason can hold a part of the request.
    let fields = crate::log_fields! { "status" => status };
    log_warn(&Unpublished, &BUFFER, DOMAINS, "agui request refused", fields);
    let text = serde_json::json!({ "error": reason }).to_string();
    let mut response = Response::new(Full::new(Bytes::from(text)).boxed());
    if let Ok(status) = StatusCode::from_u16(status) {
        *response.status_mut() = status;
    }
    let headers = response.headers_mut();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    if status == 405 {
        headers.insert(ALLOW, HeaderValue::from_static("POST"));
    }
    response
}

async fn respond(
    opened: Instant,
    token: &str,
    desk: Arc<dyn Desk>,
    threads: Arc<Threads>,
    request: Request<Incoming>,
) -> Response<Body> {
    if let Some(status) = access::refused(request.headers(), token) {
        return refuse(status, "The request is not allowed.");
    }
    if request.uri().path() != SERVER.path {
        return refuse(404, "There is nothing at this path.");
    }
    if request.method() != hyper::Method::POST {
        return refuse(405, "Send the input of a run with POST.");
    }
    let read = Limited::new(request.into_body(), MAX_MESSAGE).collect();
    let body = match tokio::time::timeout_at(opened + REQUEST_LIMIT, read).await {
        Ok(Ok(body)) => body.to_bytes(),
        Ok(Err(e)) if e.is::<http_body_util::LengthLimitError>() => {
            return refuse(413, "The request is too large.");
        }
        Ok(Err(_)) => return refuse(400, "The request ended early."),
        Err(_) => return refuse(408, "The request took too long."),
    };
    let input = match input::parse(&body) {
        Ok(input) => input,
        Err(reason) => return refuse(400, &reason),
    };
    if input.ignored {
        let fields = crate::log_fields! {};
        let message = "agui client sent tools or a context, which are ignored";
        log_info(&Unpublished, &BUFFER, DOMAINS, message, fields);
    }
    let (at, on, wanted) = (Arc::clone(&threads), Arc::clone(&desk), input.clone());
    let ground =
        tauri::async_runtime::spawn_blocking(move || at.ground(on.as_ref(), &wanted)).await;
    let ground = match ground {
        Ok(Ok(ground)) => ground,
        Ok(Err(reason)) => return refuse(400, &reason),
        Err(_) => return refuse(500, "The operation did not return."),
    };
    let mut events = run::start(desk, threads, input, ground);
    let frames = futures_util::stream::poll_fn(move |context| {
        events.poll_recv(context).map(|event| event.map(|event| Ok(Frame::data(event))))
    });
    let mut response = Response::new(BodyExt::boxed(StreamBody::new(frames)));
    let headers = response.headers_mut();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("text/event-stream"));
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    response
}

async fn take(stream: TcpStream, token: Arc<String>, desk: Arc<dyn Desk>, threads: Arc<Threads>) {
    let opened = Instant::now();
    let service = hyper::service::service_fn(move |request| {
        let (token, desk, threads) = (token.clone(), desk.clone(), threads.clone());
        async move { Ok::<_, Infallible>(respond(opened, &token, desk, threads, request).await) }
    });
    let _ = hyper::server::conn::http1::Builder::new()
        .timer(hyper_util::rt::TokioTimer::new())
        .header_read_timeout(REQUEST_LIMIT)
        // One run for each connection, so the end of the run is its end too.
        .keep_alive(false)
        .serve_connection(hyper_util::rt::TokioIo::new(stream), service)
        .await;
}

/// Bind `address` and serve `desk`. With `folder`, write the address file there.
pub fn start(
    address: SocketAddr,
    desk: Arc<dyn Desk>,
    folder: Option<&Path>,
) -> Result<Running, String> {
    let threads = Arc::<Threads>::default();
    access::start(&SERVER, address, folder, move |stream, token| {
        take(stream, token, desk.clone(), threads.clone())
    })
}
