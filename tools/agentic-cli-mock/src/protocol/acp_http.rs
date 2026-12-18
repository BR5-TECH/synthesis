//! The `acp-http` mode: the streamable HTTP transport of EAP-FR-ZHNE and
//! EAP-FR-CYPO, served over HTTP/1.1 (ACM-FR-PHBX).
//!
//! - `initialize` is a `POST` with no `Acp-Connection-Id`. It opens a
//!   connection, which gets its own scenario engine, and is answered `200`
//!   with `Acp-Connection-Id`, one cookie, and the response in the body.
//! - Every later `POST` carries `Acp-Connection-Id` and the cookie, and is
//!   answered `202`. The client's answers to agent requests are such posts.
//! - Each message of the agent goes to a `GET` event stream. A stream opened
//!   with `Acp-Session-Id` gets the messages of that session: the answer to a
//!   post that carried that header, and each agent message whose
//!   `params.sessionId` names it. A stream opened without it gets the rest.
//!   A message waits until its stream is open.
//! - `DELETE` ends the connection and its engine.
//! - An engine that ends on a failed step answers the requests that wait with
//!   a JSON-RPC error. Then every stream of the connection ends, and a later
//!   post gets `410`.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};

use bytes::Bytes;
use http_body_util::BodyExt;
use hyper::body::Incoming;
use hyper::http::HeaderMap;
use hyper::{Method, Request, Response, StatusCode};
use serde_json::Value;
use tokio::net::TcpListener;
use tokio::sync::oneshot;

use super::body::{self, Body, Queue, SharedQueue};
use super::server::{accept_until_stopped, lock, serve_http, Shared};
use crate::diagnostics::{FailureRecord, MismatchType};

const CONNECTION_HEADER: &str = "acp-connection-id";
const SESSION_HEADER: &str = "acp-session-id";
const COOKIE_NAME: &str = "acp_mock";

/// Where the messages of the agent go on one connection.
#[derive(Default)]
struct Routes {
    /// The request ids whose answer is the body of the post (`initialize`).
    inline: HashMap<String, oneshot::Sender<Value>>,
    /// The session header of the post that carried each request id.
    requests: HashMap<String, Option<String>>,
    /// The waiting messages of each stream, keyed by session.
    queues: HashMap<Option<String>, SharedQueue>,
    /// The session header of the last post that carried one.
    last_session: Option<String>,
    /// ACM-FR-UOIL: the engine ended on a failed step. Every stream ends once
    /// it took the messages that wait, and a later post gets `410`.
    ended: bool,
}

impl Routes {
    fn queue(&mut self, session: Option<String>) -> SharedQueue {
        let ended = self.ended;
        let queue = self.queues.entry(session).or_default();
        if ended {
            lock(queue).close();
        }
        Arc::clone(queue)
    }

    /// The engine ended on a failed step: end every stream.
    fn end(&mut self) {
        self.ended = true;
        for queue in self.queues.values() {
            lock(queue).close();
        }
    }

    /// Put one message of the agent where its stream reads it.
    fn route(&mut self, message: Value) {
        let session = if message.get("method").is_none() {
            let id = message.get("id").map(Value::to_string).unwrap_or_default();
            if let Some(inline) = self.inline.remove(&id) {
                let _ = inline.send(message);
                return;
            }
            self.requests.remove(&id).unwrap_or_else(|| self.last_session.clone())
        } else {
            message["params"]["sessionId"]
                .as_str()
                .map(str::to_string)
                .or_else(|| self.last_session.clone())
        };
        lock(&self.queue(session)).push(message);
    }
}

/// One connection. Dropping it drops the engine's input and ends the engine.
struct Connection {
    cookie: String,
    input: mpsc::Sender<Value>,
    routes: Arc<Mutex<Routes>>,
}

struct Http {
    shared: Arc<Shared>,
    connections: Mutex<HashMap<String, Arc<Connection>>>,
    next: AtomicU64,
}

pub async fn serve(listener: TcpListener, shared: Arc<Shared>, stopped: oneshot::Receiver<()>) {
    let http =
        Arc::new(Http { shared, connections: Mutex::new(HashMap::new()), next: AtomicU64::new(0) });
    accept_until_stopped(listener, stopped, |stream| {
        let http = Arc::clone(&http);
        serve_http(stream, move |request| Arc::clone(&http).handle(request));
    })
    .await;
    // ACM-FR-UOIL: end every engine, so one that still waits reports it.
    lock(&http.connections).clear();
}

fn header<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name).and_then(|v| v.to_str().ok()).filter(|v| !v.is_empty())
}

fn has_cookie(headers: &HeaderMap, cookie: &str) -> bool {
    let wanted = format!("{COOKIE_NAME}={cookie}");
    headers
        .get_all("cookie")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .any(|v| v.split(';').any(|pair| pair.trim() == wanted))
}

impl Http {
    async fn handle(self: Arc<Self>, request: Request<Incoming>) -> Response<Body> {
        if !self.shared.authorized(request.headers()) {
            return body::status(StatusCode::UNAUTHORIZED);
        }
        let connection = header(request.headers(), CONNECTION_HEADER).map(str::to_string);
        if request.method() == Method::POST && connection.is_none() {
            return self.initialize(request).await;
        }
        let Some(id) = connection else {
            return body::status(StatusCode::BAD_REQUEST);
        };
        let Some(connection) = lock(&self.connections).get(&id).cloned() else {
            return body::status(StatusCode::NOT_FOUND);
        };
        // EAP-FR-CYPO: the client sends back the cookie of its connection.
        if !has_cookie(request.headers(), &connection.cookie) {
            self.shared.fail(FailureRecord::protocol_transport(MismatchType::UnexpectedRequest));
            return body::status(StatusCode::BAD_REQUEST);
        }
        let session = header(request.headers(), SESSION_HEADER).map(str::to_string);
        match *request.method() {
            Method::POST => post(&connection, session, request).await,
            Method::GET => {
                let queue = lock(&connection.routes).queue(session);
                body::stream(Queue::reader(&queue))
            }
            Method::DELETE => {
                lock(&self.connections).remove(&id);
                body::status(StatusCode::OK)
            }
            _ => body::status(StatusCode::METHOD_NOT_ALLOWED),
        }
    }

    /// The first post of a connection: `initialize`, answered in the body.
    async fn initialize(&self, request: Request<Incoming>) -> Response<Body> {
        let Some(message) = read_message(request).await else {
            return body::status(StatusCode::BAD_REQUEST);
        };
        let Some(request_id) = message.get("id").filter(|_| message["method"] == "initialize")
        else {
            return body::status(StatusCode::BAD_REQUEST);
        };
        let number = self.next.fetch_add(1, Ordering::SeqCst) + 1;
        let id = format!("connection-{number}");
        let cookie = format!("cookie-{number}");
        let routes = Arc::new(Mutex::new(Routes::default()));
        let (answer, answered) = oneshot::channel();
        lock(&routes).inline.insert(request_id.to_string(), answer);
        let output = Arc::clone(&routes);
        let ended = Arc::clone(&routes);
        let input = self.shared.spawn_engine(
            Box::new(move |message| lock(&output).route(message)),
            Box::new(move || lock(&ended).end()),
        );
        let _ = input.send(message);
        let Ok(result) = answered.await else {
            return body::status(StatusCode::INTERNAL_SERVER_ERROR);
        };
        let connection = Arc::new(Connection { cookie: cookie.clone(), input, routes });
        lock(&self.connections).insert(id.clone(), connection);
        let mut response = body::json(&result);
        let headers = response.headers_mut();
        headers.insert(CONNECTION_HEADER, id.parse().expect("header"));
        let set_cookie = format!("{COOKIE_NAME}={cookie}; Path=/; HttpOnly");
        headers.insert("set-cookie", set_cookie.parse().expect("header"));
        response
    }
}

/// A later post: record where its answer goes, give it to the engine, and
/// answer `202`.
async fn post(
    connection: &Connection,
    session: Option<String>,
    request: Request<Incoming>,
) -> Response<Body> {
    let Some(message) = read_message(request).await else {
        return body::status(StatusCode::BAD_REQUEST);
    };
    {
        let mut routes = lock(&connection.routes);
        if routes.ended {
            return body::status(StatusCode::GONE);
        }
        if session.is_some() {
            routes.last_session = session.clone();
        }
        if let (Some(id), Some(_)) = (message.get("id"), message.get("method")) {
            routes.requests.insert(id.to_string(), session);
        }
    }
    let _ = connection.input.send(message);
    body::status(StatusCode::ACCEPTED)
}

async fn read_message(request: Request<Incoming>) -> Option<Value> {
    let bytes: Bytes = request.into_body().collect().await.ok()?.to_bytes();
    serde_json::from_slice::<Value>(&bytes).ok().filter(Value::is_object)
}
