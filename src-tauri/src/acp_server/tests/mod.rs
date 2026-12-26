//! The tests of the ACP server. `protocol` uses a real socket and a desk of its
//! own. The desk of the application is tested with a scripted model in
//! `agent_conversations::tests::acp_desk`.

mod options;
mod protocol;

use std::sync::{Arc, Mutex};

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::StatusCode;
use tokio_tungstenite::tungstenite::{Error, Message};

use super::*;

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

/// A client that reads whole messages.
pub(crate) struct Client {
    socket: Socket,
    next: i64,
}

impl Client {
    pub(crate) async fn upgrade(
        running: &super::listener::Running,
        path: &str,
        headers: &[(&'static str, String)],
    ) -> Result<(Socket, Option<String>), StatusCode> {
        let mut request =
            format!("ws://{}{path}", running.address).into_client_request().expect("request");
        for (name, value) in headers {
            request.headers_mut().insert(*name, value.parse().expect("header"));
        }
        match tokio_tungstenite::connect_async(request).await {
            Ok((socket, response)) => {
                let id = response.headers().get("acp-connection-id");
                Ok((socket, id.and_then(|v| v.to_str().ok()).map(str::to_string)))
            }
            Err(Error::Http(response)) => Err(response.status()),
            Err(other) => panic!("no answer to the upgrade: {other}"),
        }
    }

    /// A client that is connected and initialized.
    pub(crate) async fn connect(running: &super::listener::Running, version: i64) -> Self {
        let bearer = [("authorization", format!("Bearer {}", running.token))];
        let (socket, _) = Self::upgrade(running, "/acp", &bearer).await.expect("upgrade");
        let mut client = Client { socket, next: 0 };
        let info = json!({ "name": "test", "version": "1" });
        client
            .call("initialize", json!({ "protocolVersion": version, "info": info }))
            .await
            .expect("initialize");
        client
    }

    pub(crate) async fn send(&mut self, method: &str, params: Value) -> i64 {
        self.next += 1;
        let message =
            json!({ "jsonrpc": "2.0", "id": self.next, "method": method, "params": params });
        self.raw(&message.to_string()).await;
        self.next
    }

    pub(crate) async fn notify(&mut self, method: &str, params: Value) {
        let message = json!({ "jsonrpc": "2.0", "method": method, "params": params });
        self.raw(&message.to_string()).await;
    }

    async fn raw(&mut self, text: &str) {
        self.socket.send(Message::text(text.to_string())).await.expect("send");
    }

    pub(crate) async fn read(&mut self) -> Value {
        loop {
            match self.socket.next().await.expect("open").expect("frame") {
                Message::Text(text) => return serde_json::from_str(text.as_str()).expect("json"),
                _ => continue,
            }
        }
    }

    /// The answer to `id`, and each update before it.
    pub(crate) async fn answer(&mut self, id: i64) -> (Result<Value, Value>, Vec<Value>) {
        let mut updates = Vec::new();
        loop {
            let message = self.read().await;
            if message["method"] == "session/update" {
                updates.push(message["params"]["update"].clone());
            } else if message["id"] == json!(id) {
                let result = match message.get("error") {
                    Some(error) => Err(error.clone()),
                    None => Ok(message["result"].clone()),
                };
                return (result, updates);
            }
        }
    }

    pub(crate) async fn call(&mut self, method: &str, params: Value) -> Result<Value, Value> {
        let id = self.send(method, params).await;
        self.answer(id).await.0
    }

    /// The updates up to the one that `last` accepts.
    pub(crate) async fn updates_until(&mut self, last: impl Fn(&Value) -> bool) -> Vec<Value> {
        let mut updates = Vec::new();
        loop {
            let message = self.read().await;
            if message["method"] == "session/update" {
                let update = message["params"]["update"].clone();
                let done = last(&update);
                updates.push(update);
                if done {
                    return updates;
                }
            }
        }
    }
}

pub(crate) fn prompt(session: &str, text: &str) -> Value {
    json!({ "sessionId": session, "prompt": [{ "type": "text", "text": text }] })
}
