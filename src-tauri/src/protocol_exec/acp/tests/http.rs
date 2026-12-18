//! The `acp_http` transport (EAP-FR-ZHNE, EAP-FR-CYPO, PAB-FR-CNTI,
//! PAB-FR-NYOG).

use std::convert::Infallible;

use http_body_util::{BodyExt, Full};
use hyper::body::Bytes;

use super::super::http::HttpTransport;
use super::super::jsonrpc::{JsonRpcConnection, RefuseAll};
use super::*;

/// One request the server saw.
#[derive(Clone, Debug)]
struct Seen {
    method: String,
    authorization: Option<String>,
    connection_id: Option<String>,
    session_id: Option<String>,
    cookie: Option<String>,
    body: Option<Value>,
}

type Reply = hyper::Response<Full<Bytes>>;

fn reply(status: u16, body: String, headers: &[(&str, &str)]) -> Reply {
    let mut builder = hyper::Response::builder().status(status);
    for (name, value) in headers {
        builder = builder.header(*name, *value);
    }
    builder.body(Full::new(Bytes::from(body))).unwrap()
}

/// A streamable HTTP ACP agent on 127.0.0.1. `initialize` is answered 200
/// with a connection id and a cookie; a later request is answered 202 and its
/// response goes on the event stream. With `status`, every request is
/// answered with that status.
fn agent_server(status: Option<u16>) -> (String, Arc<Mutex<Vec<Seen>>>) {
    let seen: Arc<Mutex<Vec<Seen>>> = Arc::default();
    let state = Arc::clone(&seen);
    let pending: Arc<Mutex<Vec<Value>>> = Arc::default();
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap().block_on(async move {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            sender.send(listener.local_addr().unwrap().port()).unwrap();
            loop {
                let Ok((stream, _)) = listener.accept().await else { return };
                let (state, pending) = (Arc::clone(&state), Arc::clone(&pending));
                tokio::spawn(async move {
                    let handler = hyper::service::service_fn(
                        move |request: hyper::Request<hyper::body::Incoming>| {
                            let (state, pending) = (Arc::clone(&state), Arc::clone(&pending));
                            async move {
                                let header = |name: &str| {
                                    request.headers().get(name).and_then(|v| v.to_str().ok()).map(str::to_string)
                                };
                                let mut entry = Seen {
                                    method: request.method().to_string(),
                                    authorization: header("authorization"),
                                    connection_id: header("acp-connection-id"),
                                    session_id: header("acp-session-id"),
                                    cookie: header("cookie"),
                                    body: None,
                                };
                                let bytes = request.into_body().collect().await.map(|b| b.to_bytes()).unwrap_or_default();
                                entry.body = serde_json::from_slice(&bytes).ok();
                                state.lock().unwrap().push(entry.clone());
                                if let Some(status) = status {
                                    return Ok::<_, Infallible>(reply(status, String::new(), &[]));
                                }
                                match entry.method.as_str() {
                                    "POST" => {
                                        let message = entry.body.unwrap_or_default();
                                        if message["method"] == "initialize" {
                                            let answer = initialize_answer(&message["id"]);
                                            return Ok(reply(
                                                200,
                                                answer.to_string(),
                                                &[
                                                    ("content-type", "application/json"),
                                                    ("acp-connection-id", "conn-1"),
                                                    ("set-cookie", "route=a1; Path=/"),
                                                ],
                                            ));
                                        }
                                        let answer = json!({ "jsonrpc": "2.0", "id": message["id"], "result": { "ok": true } });
                                        pending.lock().unwrap().push(answer);
                                        Ok(reply(202, String::new(), &[]))
                                    }
                                    "GET" => {
                                        let events: String = pending
                                            .lock()
                                            .unwrap()
                                            .drain(..)
                                            .map(|m| format!(": ping\ndata: {m}\n\n"))
                                            .collect();
                                        Ok(reply(200, events, &[("content-type", "text/event-stream")]))
                                    }
                                    _ => Ok(reply(204, String::new(), &[])),
                                }
                            }
                        },
                    );
                    let io = hyper_util::rt::TokioIo::new(stream);
                    let _ = hyper::server::conn::http1::Builder::new().serve_connection(io, handler).await;
                });
            }
        });
    });
    let port = receiver.recv().unwrap();
    (format!("http://127.0.0.1:{port}/acp"), seen)
}

// PAB-FR-CNTI / PAB-FR-NYOG / EAP-FR-ZHNE: `initialize` is one POST with the
// bearer secret, answered 200 with the connection id, and the close is a
// DELETE that carries the connection id and the cookie.
#[test]
fn an_http_verification_posts_initialize_and_deletes_the_connection() {
    let (url, seen) = agent_server(None);
    let summary =
        verify(&remote_connector(), &AcpEndpoint::Http { url }, Some("tok-12345678")).unwrap();
    assert_eq!(summary.name, "test-agent");
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 2);
    assert_eq!(seen[0].method, "POST");
    assert_eq!(seen[0].authorization.as_deref(), Some("Bearer tok-12345678"));
    assert_eq!(seen[0].connection_id, None);
    assert_eq!(seen[0].body.as_ref().unwrap()["method"], "initialize");
    assert_eq!(seen[1].method, "DELETE");
    assert_eq!(seen[1].connection_id.as_deref(), Some("conn-1"));
    assert_eq!(seen[1].cookie.as_deref(), Some("route=a1"));
}

// EAP-FR-ZHNE / EAP-FR-CYPO: a later request is answered 202, its response
// comes on the GET event stream, and a session call carries the session id.
#[test]
fn a_later_response_arrives_on_the_event_stream() {
    let (url, seen) = agent_server(None);
    block_on(async {
        let transport = HttpTransport::new(&url, None, LIMIT).unwrap();
        let mut connection = JsonRpcConnection::new(Box::new(transport), Box::new(RefuseAll));
        connection.request("initialize", json!({}), LIMIT).await.unwrap();
        connection.bind_session("sess-9");
        let result = connection
            .request("session/prompt", json!({ "sessionId": "sess-9", "prompt": [] }), LIMIT)
            .await
            .unwrap();
        assert_eq!(result, json!({ "ok": true }));
        connection.close().await;
    });
    let seen = seen.lock().unwrap();
    let methods: Vec<&str> = seen.iter().map(|s| s.method.as_str()).collect();
    assert_eq!(methods, vec!["POST", "POST", "GET", "DELETE"]);
    assert_eq!(seen[1].session_id.as_deref(), Some("sess-9"));
    assert_eq!(seen[1].connection_id.as_deref(), Some("conn-1"));
    assert_eq!(seen[2].session_id.as_deref(), Some("sess-9"));
    assert_eq!(seen[2].cookie.as_deref(), Some("route=a1"));
}

// PAB-FR-RLOE: an HTTP 401 or 403 is `rejected`.
#[test]
fn a_401_or_403_is_rejected() {
    for status in [401, 403] {
        let (url, _) = agent_server(Some(status));
        let error = verify(&remote_connector(), &AcpEndpoint::Http { url }, None).unwrap_err();
        assert_eq!(error, "rejected");
    }
}

// EAP-FR-ZHNE: an `initialize` answer without a connection id is not this
// transport.
#[test]
fn an_answer_without_a_connection_id_is_a_protocol_error() {
    let (url, _) = agent_server(Some(200));
    let error = verify(&remote_connector(), &AcpEndpoint::Http { url }, None).unwrap_err();
    assert_eq!(error, "protocol_error");
}
