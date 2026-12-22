//! The HTTP side of the agent MCP endpoint (AME-FR-UAKL, AME-FR-UQMD,
//! AME-FR-DTWY, AME-FR-QVGE, AME-FR-WIPR, AME-FR-NWWL).

use std::convert::Infallible;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use http_body_util::{BodyExt, Full, Limited};
use hyper::body::{Bytes, Incoming};
use hyper::{Request, Response};

use super::{answer, EndpointHandle, EndpointUnavailable, Shared, BODY_LIMIT};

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
    let loopback = std::net::TcpListener::bind(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0))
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
    let shared = Arc::new(Shared::default());
    let served = shared.clone();
    std::thread::Builder::new()
        .name("agent-mcp-endpoint".into())
        .spawn(move || serve(listeners, served))
        .map_err(|e| unavailable(format!("no server thread: {e}")))?;
    logging::log_info(
        &Unpublished,
        &BUFFER,
        &[Domain::Ai, Domain::Backend],
        "agent MCP endpoint started",
        log_fields! { "port" => port, "addresses" => addresses.join(",") },
    );
    Ok(EndpointHandle { port, shared })
}

fn serve(listeners: Vec<std::net::TcpListener>, shared: Arc<Shared>) {
    let runtime = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
        Ok(runtime) => runtime,
        Err(e) => {
            logging::log_error(
                &Unpublished,
                &BUFFER,
                &[Domain::Ai, Domain::Backend],
                "agent MCP endpoint has no runtime",
                log_fields! { "cause" => e.to_string() },
            );
            return;
        }
    };
    runtime.block_on(async move {
        let mut tasks = Vec::new();
        for listener in listeners {
            let Ok(listener) = tokio::net::TcpListener::from_std(listener) else { continue };
            tasks.push(tokio::spawn(accept_loop(listener, shared.clone())));
        }
        for task in tasks {
            let _ = task.await;
        }
    });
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
                .serve_connection(io, service)
                .await;
        });
    }
}

async fn respond(shared: &Shared, request: Request<Incoming>) -> Response<Full<Bytes>> {
    let method = request.method().as_str().to_string();
    let path = request.uri().path().to_string();
    let authorization = request
        .headers()
        .get(hyper::header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);
    // AME-FR-HYVI: the body of a request without a live token is never read.
    let admitted =
        method == "POST" && path == super::MCP_PATH && shared.admits(authorization.as_deref());
    let answered = if admitted {
        // AME-FR-QVGE / AME-FR-JQSB: the body is read up to the limit and the
        // timeout; a longer one is too large, and a slower one is refused.
        let read = Limited::new(request.into_body(), BODY_LIMIT).collect();
        match tokio::time::timeout(READ_TIMEOUT, read).await {
            Ok(Ok(collected)) => {
                let body = collected.to_bytes();
                answer(shared, &method, &path, authorization.as_deref(), Some(&body))
            }
            Ok(Err(_)) => answer(shared, &method, &path, authorization.as_deref(), None),
            Err(_) => {
                super::refused("timed_out");
                super::Reply::status(408).into()
            }
        }
    } else {
        answer(shared, &method, &path, authorization.as_deref(), Some(&[]))
    };
    let reply = settle(answered).await;
    let mut response = Response::builder().status(reply.status);
    let bytes = match reply.body {
        Some(body) => {
            response = response.header(hyper::header::CONTENT_TYPE, "application/json");
            Bytes::from(body.to_string())
        }
        None => Bytes::new(),
    };
    response.body(Full::new(bytes)).unwrap_or_else(|_| Response::new(Full::new(Bytes::new())))
}

/// AME-FR-WAOV / AME-FR-KABK / AME-FR-BCTT: the reply of a request. A call
/// that waits is answered when its tool gives the answer, with no time limit,
/// and its end is logged with the waited time. The grant's order is not held
/// here (AME-FR-CEML).
async fn settle(answered: super::Answered) -> super::Reply {
    let (id, tool, answer, grant_end) = match answered {
        super::Answered::Now(reply) => return reply,
        super::Answered::Later { id, tool, answer, grant_end } => (id, tool, answer, grant_end),
    };
    // AME-FR-BCTT: a call whose connection closes is dropped here, and the
    // guard logs that end.
    let mut watch =
        WaitWatch { tool: tool.clone(), started: std::time::Instant::now(), ended: None };
    let answer = match grant_end {
        Some(grant_end) => tokio::select! {
            answer = answer => answer,
            // AME-FR-GMVJ: the grant ended while the call waited.
            _ = grant_end.wait() => super::ToolAnswer::Refused(super::TURN_ENDED.to_string()),
        },
        None => answer.await,
    };
    watch.ended = Some(match &answer {
        super::ToolAnswer::Refused(message) if message == super::TURN_ENDED => "grant_ended",
        _ => "answered",
    });
    super::jsonrpc::tool_result(id, &tool, answer)
}

/// AME-FR-BCTT: logs the end of one waiting call, with the waited time. A
/// call dropped before it ended is one whose connection closed.
struct WaitWatch {
    tool: String,
    started: std::time::Instant,
    ended: Option<&'static str>,
}

impl Drop for WaitWatch {
    fn drop(&mut self) {
        logging::log_info(
            &Unpublished,
            &BUFFER,
            &[Domain::Ai, Domain::Backend],
            "agent MCP waiting call ended",
            log_fields! {
                "tool" => self.tool.as_str(),
                "ended" => self.ended.unwrap_or("connection_closed"),
                "waited_s" => self.started.elapsed().as_secs() as i64,
            },
        );
    }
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
