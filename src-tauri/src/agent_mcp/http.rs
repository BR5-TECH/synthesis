//! The HTTP side of the agent MCP endpoint (AME-FR-UAKL, AME-FR-UQMD,
//! AME-FR-DTWY, AME-FR-QVGE, AME-FR-WIPR, AME-FR-NWWL).

use std::convert::Infallible;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use http_body_util::{BodyExt, Full, Limited};
use hyper::body::{Bytes, Incoming};
use hyper::{Request, Response};

use rmcp::transport::streamable_http_server::session::never::NeverSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};

use super::handler::GrantHandler;
use super::{EndpointHandle, EndpointUnavailable, Shared};

/// AME-FR-JQSB: the most connections the endpoint holds at one time.
pub(super) const MAX_CONNECTIONS: usize = 64;
/// AME-FR-JQSB: how long the head and the body of one request may take.
pub(super) const READ_TIMEOUT: Duration = Duration::from_secs(10);
/// AME-FR-VQKD: how long the accept loop waits after a failed accept, so that
/// a machine out of file descriptors does not spin the thread.
const ACCEPT_BACKOFF: Duration = Duration::from_millis(100);
use crate::log_fields;
use crate::logging::{self, Domain, Unpublished, BUFFER};

/// AME-FR-UQMD: bind the listeners, then serve them on a thread of their own.
pub(super) fn start() -> Result<EndpointHandle, EndpointUnavailable> {
    let unavailable = |cause: String| EndpointUnavailable { cause };
    let bind =
        |port| std::net::TcpListener::bind(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port));
    // AME-FR-UQMD, EXA-FR-HMHO: the saved port, or a free one where another
    // program has it.
    let preferred = super::PREFERRED_PORT.load(std::sync::atomic::Ordering::SeqCst);
    let loopback = bind(preferred)
        .or_else(|error| {
            logging::log_warn(
                &Unpublished,
                &BUFFER,
                &[Domain::Ai, Domain::Backend],
                "agent MCP endpoint could not use its saved port",
                log_fields! { "port" => preferred, "cause" => error.to_string() },
            );
            bind(0)
        })
        .map_err(|e| unavailable(format!("bind 127.0.0.1: {e}")))?;
    let port = loopback.local_addr().map_err(|e| unavailable(e.to_string()))?.port();
    let mut listeners = vec![loopback];
    let mut addresses = vec![Ipv4Addr::LOCALHOST.to_string()];
    // AME-FR-UQMD: on Linux, the Docker bridge too, with the same port.
    let bridge = docker_bridge_address();
    if cfg!(target_os = "linux") && bridge.is_none() {
        logging::log_info(
            &Unpublished,
            &BUFFER,
            &[Domain::Ai, Domain::Backend],
            "agent MCP endpoint found no Docker bridge address",
            log_fields! { "interface" => "docker0" },
        );
    }
    if let Some(bridge) = bridge {
        match std::net::TcpListener::bind(SocketAddr::new(IpAddr::V4(bridge), port)) {
            Ok(listener) => {
                listeners.push(listener);
                addresses.push(bridge.to_string());
            }
            Err(e) => logging::log_warn(
                &Unpublished,
                &BUFFER,
                &[Domain::Ai, Domain::Backend],
                "agent MCP endpoint does not listen on the Docker bridge",
                log_fields! { "cause" => e.to_string() },
            ),
        }
    }
    for listener in &listeners {
        listener.set_nonblocking(true).map_err(|e| unavailable(e.to_string()))?;
    }
    // AME-FR-PHOG: the names and addresses that a caller reaches this machine by.
    let mut hosts: Vec<String> =
        ["localhost", "127.0.0.1", "::1"].into_iter().map(str::to_string).collect();
    hosts.extend(crate::tools::agent_exec::host_aliases().map(str::to_string));
    hosts.extend(bridge.map(|address| address.to_string()));
    let shared = Arc::new(Shared { hosts, ..Shared::default() });
    // Everything that can fail is done before the start is reported.
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .map_err(|e| unavailable(format!("no server runtime: {e}")))?;
    let listeners = {
        let _in_runtime = runtime.enter();
        listeners
            .into_iter()
            .map(tokio::net::TcpListener::from_std)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| unavailable(format!("no listener: {e}")))?
    };
    let served = shared.clone();
    let server = std::thread::Builder::new()
        .name("agent-mcp-endpoint".into())
        .spawn(move || runtime.block_on(serve(listeners, served)))
        .map_err(|e| unavailable(format!("no server thread: {e}")))?;
    logging::log_info(
        &Unpublished,
        &BUFFER,
        &[Domain::Ai, Domain::Backend],
        "agent MCP endpoint started",
        log_fields! { "port" => port, "addresses" => addresses.join(",") },
    );
    Ok(EndpointHandle { port, shared, server })
}

async fn serve(listeners: Vec<tokio::net::TcpListener>, shared: Arc<Shared>) {
    let accepts: Vec<_> = listeners
        .into_iter()
        .map(|listener| tokio::spawn(accept_loop(listener, shared.clone())))
        .collect();
    for accept in accepts {
        let _ = accept.await;
    }
}

async fn accept_loop(listener: tokio::net::TcpListener, shared: Arc<Shared>) {
    let slots = Arc::new(tokio::sync::Semaphore::new(MAX_CONNECTIONS));
    let mut failing = false;
    loop {
        let stream = match listener.accept().await {
            Ok((stream, _)) => {
                failing = false;
                stream
            }
            Err(error) => {
                // One record for a run of failures, and a pause between tries.
                if !failing {
                    logging::log_warn(
                        &Unpublished,
                        &BUFFER,
                        &[Domain::Ai, Domain::Backend],
                        "agent MCP endpoint could not accept a connection",
                        log_fields! { "cause" => error.to_string() },
                    );
                }
                failing = true;
                tokio::time::sleep(ACCEPT_BACKOFF).await;
                continue;
            }
        };
        // AME-FR-JQSB: a connection past the cap is closed at once.
        let Ok(slot) = slots.clone().try_acquire_owned() else {
            super::refused("too_many_connections");
            drop(stream);
            continue;
        };
        let shared = shared.clone();
        tokio::spawn(async move {
            let _slot = slot;
            let service = hyper::service::service_fn(move |request| {
                let shared = shared.clone();
                async move { Ok::<_, Infallible>(respond(&shared, request).await) }
            });
            let io = hyper_util::rt::TokioIo::new(stream);
            let _ = hyper::server::conn::http1::Builder::new()
                .timer(hyper_util::rt::TokioTimer::new())
                .header_read_timeout(READ_TIMEOUT)
                // One request for each connection. An idle one would hold a place
                // of AME-FR-JQSB, and could close just as its client uses it.
                .keep_alive(false)
                .serve_connection(io, service)
                .await;
        });
    }
}

type Body = http_body_util::combinators::BoxBody<Bytes, Infallible>;

fn status_reply(status: u16) -> Response<Body> {
    let mut response = Response::new(Full::new(Bytes::new()).boxed());
    if let Ok(status) = hyper::StatusCode::from_u16(status) {
        *response.status_mut() = status;
    }
    response
}

/// AME-FR-QVGE: the JSON-RPC error of a body that is not one message.
fn malformed(code: i64, message: &str) -> Response<Body> {
    super::refused("malformed");
    let body = serde_json::json!({
        "jsonrpc": "2.0", "id": null, "error": { "code": code, "message": message }
    });
    let mut response = Response::new(Full::new(Bytes::from(body.to_string())).boxed());
    *response.status_mut() = hyper::StatusCode::BAD_REQUEST;
    response.headers_mut().insert(
        hyper::header::CONTENT_TYPE,
        hyper::header::HeaderValue::from_static("application/json"),
    );
    response
}

/// AME-FR-HYVI, AME-FR-DTWY, AME-FR-QVGE, AME-FR-PHOG: one HTTP request. The
/// token is checked first, then the body is read, and then `rmcp` answers the
/// message for the grant of the token.
async fn respond(shared: &Shared, request: Request<Incoming>) -> Response<Body> {
    if request.uri().path() != super::MCP_PATH {
        return status_reply(404);
    }
    match request.method().as_str() {
        "POST" => {}
        "GET" => return status_reply(405),
        _ => return status_reply(404),
    }
    let authorization =
        request.headers().get(hyper::header::AUTHORIZATION).and_then(|value| value.to_str().ok());
    let Some(grant) = shared.admits(authorization) else {
        super::refused("unauthorized");
        return status_reply(401);
    };
    let (parts, incoming) = request.into_parts();
    // AME-FR-QVGE / AME-FR-JQSB: the body is read up to the limit and the
    // timeout; a longer one is too large, and a slower one is refused.
    let read = Limited::new(incoming, grant.tools.body_limit()).collect();
    let body = match tokio::time::timeout(READ_TIMEOUT, read).await {
        Ok(Ok(collected)) => collected.to_bytes(),
        Ok(Err(_)) => {
            super::refused("too_large");
            return status_reply(413);
        }
        Err(_) => {
            super::refused("timed_out");
            return status_reply(408);
        }
    };
    match serde_json::from_slice::<serde_json::Value>(&body) {
        Err(_) => return malformed(-32700, "Parse error"),
        Ok(message) if message.get("jsonrpc").and_then(|v| v.as_str()) != Some("2.0") => {
            return malformed(-32600, "Invalid request: one JSON-RPC message");
        }
        Ok(_) => {}
    }
    let has_origin = parts.headers.contains_key(hyper::header::ORIGIN);
    let limit = grant.tools.body_limit();
    let connection = grant.tools.is_connection();
    let handler = GrantHandler { grant };
    let service = StreamableHttpService::new(
        move || Ok(handler.clone()),
        Arc::new(NeverSessionManager::default()),
        StreamableHttpServerConfig::default()
            .with_legacy_session_mode(false)
            .with_json_response(true)
            .with_max_request_body_bytes(limit)
            .with_allowed_hosts(shared.hosts.iter().cloned())
            .enforce_origin_validation(),
    );
    let authorization = parts.headers.get(hyper::header::AUTHORIZATION).cloned();
    let response = service.handle(Request::from_parts(parts, Full::new(body))).await;
    // EXA-FR-QSHG: a connection that the author removed during the call gets no
    // result of it.
    let still = authorization.as_ref().and_then(|value| value.to_str().ok());
    if connection && shared.admits(still).is_none() {
        super::refused("unauthorized");
        return status_reply(401);
    }
    match response.status().as_u16() {
        403 if has_origin => super::refused("forbidden_origin"),
        403 => super::refused("forbidden_host"),
        404 => super::refused("unknown_method"),
        _ => {}
    }
    response
}

/// AME-FR-UQMD: the IPv4 address of `docker0`, where this machine has one.
#[cfg(target_os = "linux")]
fn docker_bridge_address() -> Option<Ipv4Addr> {
    if_addrs::get_if_addrs().ok()?.into_iter().find_map(|interface| match interface.addr {
        if_addrs::IfAddr::V4(v4) if interface.name == "docker0" => Some(v4.ip),
        _ => None,
    })
}

#[cfg(not(target_os = "linux"))]
fn docker_bridge_address() -> Option<Ipv4Addr> {
    None
}
