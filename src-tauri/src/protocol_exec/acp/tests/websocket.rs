//! The `acp_websocket` transport (EAP-FR-LMOC, PAB-FR-CNTI, PAB-FR-NYOG).

use futures_util::{SinkExt, StreamExt};
use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tokio_tungstenite::tungstenite::Message;

use super::*;

/// What the server saw.
#[derive(Default)]
struct Seen {
    authorization: Option<String>,
    messages: Vec<Value>,
    closed: bool,
}

/// A WebSocket ACP agent on 127.0.0.1. With `require`, a handshake without
/// that bearer secret is refused 401. It sends a binary frame before the
/// answer, which the client ignores.
// The handshake callback type of tungstenite returns its large response by
// value; the test cannot change that signature.
#[allow(clippy::result_large_err)]
fn agent_server(
    require: Option<&'static str>,
) -> (String, Arc<Mutex<Seen>>, std::thread::JoinHandle<()>) {
    let seen: Arc<Mutex<Seen>> = Arc::default();
    let state = Arc::clone(&seen);
    let (sender, receiver) = std::sync::mpsc::channel();
    let server = std::thread::spawn(move || {
        block_on(async move {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            sender.send(listener.local_addr().unwrap().port()).unwrap();
            let Ok((stream, _)) = listener.accept().await else { return };
            let header_state = Arc::clone(&state);
            let check =
                move |request: &Request, response: Response| -> Result<Response, ErrorResponse> {
                    let header = request
                        .headers()
                        .get("authorization")
                        .and_then(|v| v.to_str().ok())
                        .map(str::to_string);
                    header_state.lock().unwrap().authorization = header.clone();
                    match require {
                        Some(secret) if header.as_deref() != Some(&format!("Bearer {secret}")) => {
                            let mut refusal = ErrorResponse::new(None);
                            *refusal.status_mut() =
                                tokio_tungstenite::tungstenite::http::StatusCode::UNAUTHORIZED;
                            Err(refusal)
                        }
                        _ => Ok(response),
                    }
                };
            let Ok(mut socket) = tokio_tungstenite::accept_hdr_async(stream, check).await else {
                return;
            };
            while let Some(Ok(frame)) = socket.next().await {
                match frame {
                    Message::Text(text) => {
                        let message: Value = serde_json::from_str(text.as_str()).unwrap();
                        state.lock().unwrap().messages.push(message.clone());
                        socket.send(Message::binary(vec![1, 2, 3])).await.unwrap();
                        let answer = initialize_answer(&message["id"]);
                        socket.send(Message::text(answer.to_string())).await.unwrap();
                    }
                    Message::Close(_) => {
                        state.lock().unwrap().closed = true;
                        break;
                    }
                    _ => {}
                }
            }
        });
    });
    let port = receiver.recv().unwrap();
    (format!("ws://127.0.0.1:{port}/acp"), seen, server)
}

// PAB-FR-CNTI / PAB-FR-NYOG / EAP-FR-LMOC: the handshake carries the bearer
// secret, `initialize` goes as one text frame, a binary frame is ignored, and
// the connection closes with a close frame.
#[test]
fn a_websocket_verification_sends_the_bearer_and_closes() {
    let (url, seen, server) = agent_server(Some("s3cret-token"));
    let summary =
        verify(&remote_connector(), &AcpEndpoint::WebSocket { url }, Some("s3cret-token")).unwrap();
    assert_eq!(summary.name, "test-agent");
    // The server ends after the close frame.
    server.join().unwrap();
    let seen = seen.lock().unwrap();
    assert_eq!(seen.authorization.as_deref(), Some("Bearer s3cret-token"));
    assert_eq!(seen.messages.len(), 1);
    assert_eq!(seen.messages[0]["method"], "initialize");
    assert!(seen.closed);
}

// PAB-FR-RLOE: a refused handshake is `rejected`.
#[test]
fn a_refused_handshake_is_rejected() {
    let (url, _, _) = agent_server(Some("expected"));
    let error =
        verify(&remote_connector(), &AcpEndpoint::WebSocket { url }, Some("other")).unwrap_err();
    assert_eq!(error, "rejected");
}

// PAB-FR-RLOE: a port that nothing listens on is `unreachable`.
#[test]
fn a_closed_port_is_unreachable() {
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let url = format!("ws://127.0.0.1:{port}/acp");
    let error = verify(&remote_connector(), &AcpEndpoint::WebSocket { url }, None).unwrap_err();
    assert_eq!(error, "unreachable");
}
