//! The `acp-websocket` mode (ACM-FR-TKDQ, ACM-FR-PHBX).
//!
//! Each WebSocket connection gets its own scenario engine. Each text frame is
//! one JSON-RPC message in each direction. A binary frame is ignored. Where
//! the scenario has a `bearer`, a handshake without it gets HTTP 401.

use std::sync::Arc;

use futures_util::{SinkExt, StreamExt};
use serde_json::Value;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, oneshot};
use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tokio_tungstenite::tungstenite::http::StatusCode;
use tokio_tungstenite::tungstenite::Message;

use super::server::{accept_until_stopped, Shared};

pub async fn serve(listener: TcpListener, shared: Arc<Shared>, stopped: oneshot::Receiver<()>) {
    accept_until_stopped(listener, stopped, |stream| {
        tokio::spawn(connection(stream, Arc::clone(&shared)));
    })
    .await;
}

async fn connection(stream: TcpStream, shared: Arc<Shared>) {
    let check = |request: &Request, response: Response| {
        if shared.authorized(request.headers()) {
            Ok(response)
        } else {
            let mut refusal = ErrorResponse::new(None);
            *refusal.status_mut() = StatusCode::UNAUTHORIZED;
            Err(refusal)
        }
    };
    let Ok(socket) = tokio_tungstenite::accept_hdr_async(stream, check).await else {
        return;
    };
    let (mut sink, mut source) = socket.split();
    let (output, mut outgoing) = mpsc::unbounded_channel::<Value>();
    // An engine that ends on a failure drops `output`, and the writer then
    // closes the WebSocket.
    let input = shared.spawn_engine(
        Box::new(move |message| {
            let _ = output.send(message);
        }),
        Box::new(|| {}),
    );
    let reader = async move {
        while let Some(Ok(frame)) = source.next().await {
            match frame {
                Message::Text(text) => {
                    if let Ok(message) = serde_json::from_str::<Value>(text.as_str()) {
                        let _ = input.send(message);
                    }
                }
                Message::Close(_) => break,
                _ => {}
            }
        }
        // Dropping `input` ends the engine.
    };
    let writer = async move {
        while let Some(message) = outgoing.recv().await {
            if sink.send(Message::text(message.to_string())).await.is_err() {
                return;
            }
        }
        let _ = sink.close().await;
    };
    tokio::join!(reader, writer);
}
