//! A mock A2A server on 127.0.0.1. A test gives the answer of each request, and
//! reads the requests that came.

use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use http_body_util::{BodyExt, Full};
use hyper::body::Bytes;
use serde_json::{json, Value};

/// The longest wait of a test for a request. A pass never takes it.
const PATIENCE: Duration = Duration::from_secs(30);

#[derive(Clone, Debug)]
pub(crate) struct Request {
    pub method: String,
    pub path: String,
    pub authorization: Option<String>,
    pub version: Option<String>,
    pub body: Value,
}

impl Request {
    /// The JSON-RPC method of the body, or the HTTP method and the path.
    pub fn name(&self) -> String {
        match self.body.get("method").and_then(Value::as_str) {
            Some(method) => method.to_string(),
            None => format!("{} {}", self.method, self.path),
        }
    }

    /// The A2A message of a send, over either binding.
    pub fn message(&self) -> &Value {
        self.body
            .pointer("/params/message")
            .or_else(|| self.body.get("message"))
            .unwrap_or(&Value::Null)
    }
}

pub(crate) enum Reply {
    Json(Value),
    /// A stream of these events.
    Events(Vec<Value>),
    Bytes(Vec<u8>),
    Status(u16),
    /// A permanent redirect to this URL.
    Redirect(String),
    /// The request is read, and the connection closes with no answer.
    Hangup,
    /// The request is read, and no answer comes while the connection is open.
    Silent,
}

type Answer = dyn Fn(&Request) -> Reply + Send + Sync;

#[derive(Default)]
struct Seen {
    requests: Mutex<Vec<Request>>,
    came: Condvar,
}

pub(crate) struct MockServer {
    pub url: String,
    seen: Arc<Seen>,
    stop: Option<tokio::sync::oneshot::Sender<()>>,
}

impl MockServer {
    /// Start a server. `answer` gets the base URL, so a card can name it.
    pub fn start(answer: impl Fn(&str, &Request) -> Reply + Send + Sync + 'static) -> Self {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a local port");
        listener.set_nonblocking(true).expect("a nonblocking socket");
        let url = format!("http://{}", listener.local_addr().expect("an address"));
        let base = url.clone();
        let answer: Arc<Answer> = Arc::new(move |request| answer(&base, request));
        let seen = Arc::new(Seen::default());
        let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
        let record = seen.clone();
        std::thread::spawn(move || {
            let runtime =
                tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
            runtime.block_on(async move {
                let listener = tokio::net::TcpListener::from_std(listener).unwrap();
                tokio::select! {
                    () = serve(listener, answer, record) => {}
                    _ = stopped => {}
                }
            });
        });
        Self { url, seen, stop: Some(stop) }
    }

    pub fn requests(&self) -> Vec<Request> {
        self.seen.requests.lock().unwrap().clone()
    }

    /// The names of the requests that are not a read of a card.
    pub fn calls(&self) -> Vec<String> {
        self.requests()
            .iter()
            .map(Request::name)
            .filter(|n| n != "GET /" && n != "GET /.well-known/agent-card.json")
            .collect()
    }

    /// Wait until a request of this name came.
    pub fn wait_for(&self, name: &str) -> Request {
        let requests = self.seen.requests.lock().unwrap();
        let (requests, _) = self
            .seen
            .came
            .wait_timeout_while(requests, PATIENCE, |all| !all.iter().any(|r| r.name() == name))
            .unwrap();
        requests
            .iter()
            .find(|r| r.name() == name)
            .unwrap_or_else(|| panic!("no request {name}"))
            .clone()
    }
}

impl Drop for MockServer {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
    }
}

async fn serve(listener: tokio::net::TcpListener, answer: Arc<Answer>, seen: Arc<Seen>) {
    loop {
        let Ok((stream, _)) = listener.accept().await else { return };
        let (answer, seen) = (answer.clone(), seen.clone());
        tokio::spawn(async move {
            let service = hyper::service::service_fn(move |request| {
                handle(request, answer.clone(), seen.clone())
            });
            let _ = hyper::server::conn::http1::Builder::new()
                .serve_connection(hyper_util::rt::TokioIo::new(stream), service)
                .await;
        });
    }
}

async fn handle(
    request: hyper::Request<hyper::body::Incoming>,
    answer: Arc<Answer>,
    seen: Arc<Seen>,
) -> Result<hyper::Response<Full<Bytes>>, std::io::Error> {
    let (parts, body) = request.into_parts();
    let header =
        |name: &str| parts.headers.get(name).and_then(|v| v.to_str().ok()).map(str::to_string);
    let bytes = body.collect().await.map(|b| b.to_bytes()).unwrap_or_default();
    let request = Request {
        method: parts.method.to_string(),
        path: parts.uri.path().to_string(),
        authorization: header("authorization"),
        version: header("a2a-version"),
        body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    };
    let reply = answer(&request);
    let id = request.body.get("id").cloned();
    let rpc = request.body.get("jsonrpc").is_some();
    seen.requests.lock().unwrap().push(request);
    seen.came.notify_all();
    let wrap = |value: Value| match rpc {
        true => json!({ "jsonrpc": "2.0", "id": id, "result": value }),
        false => value,
    };
    let mut location = None;
    let (status, content_type, body) = match reply {
        Reply::Json(value) => (200, "application/json", wrap(value).to_string().into_bytes()),
        Reply::Events(events) => {
            let text: String =
                events.into_iter().map(|e| format!("data: {}\n\n", wrap(e))).collect();
            (200, "text/event-stream", text.into_bytes())
        }
        Reply::Bytes(bytes) => (200, "application/octet-stream", bytes),
        Reply::Redirect(target) => {
            location = Some(target);
            (301, "text/plain", Vec::new())
        }
        Reply::Status(status) => (status, "text/plain", Vec::new()),
        Reply::Hangup => return Err(std::io::ErrorKind::ConnectionAborted.into()),
        Reply::Silent => std::future::pending().await,
    };
    let mut response =
        hyper::Response::builder().status(status).header("content-type", content_type);
    if let Some(location) = location {
        response = response.header("location", location);
    }
    Ok(response.body(Full::new(Bytes::from(body))).expect("a response"))
}
