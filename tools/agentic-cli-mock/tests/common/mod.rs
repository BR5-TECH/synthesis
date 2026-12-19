//! Helpers of the server mode tests: start the real executable, read its
//! `listening` line, and talk to it over loopback with a small HTTP/1.1
//! client.

// Each test file uses a different part of these helpers.
#![allow(dead_code)]

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use bytes::Bytes;
use http_body_util::{BodyExt, Full};
use hyper::body::Incoming;
use hyper::{Method, Request, Response};
use hyper_util::rt::TokioIo;
use serde_json::Value;
use tokio::net::TcpStream;

pub const MOCK: &str = env!("CARGO_BIN_EXE_agentic-cli-mock");

/// The path of a shipped example scenario.
pub fn example(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/protocol").join(name)
}

/// The JSON of a shipped example scenario.
pub fn example_json(name: &str) -> Value {
    serde_json::from_str(&std::fs::read_to_string(example(name)).expect("example")).expect("json")
}

/// One running mock in a server mode.
pub struct Mock {
    child: Child,
    /// For example `127.0.0.1:53211`.
    pub address: String,
    _directory: tempfile::TempDir,
}

impl Mock {
    /// Start `mode` with `scenario` and wait for its `listening` line.
    pub fn start(mode: &str, scenario: &Value) -> Mock {
        let directory = tempfile::tempdir().expect("temp dir");
        let path = directory.path().join("scenario.json");
        std::fs::write(&path, scenario.to_string()).expect("write scenario");
        let mut child = Command::new(MOCK)
            .args(["--protocol", mode, "--scenario"])
            .arg(&path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("launch the mock");
        let mut line = String::new();
        let stdout = child.stdout.take().expect("stdout");
        BufReader::new(stdout).read_line(&mut line).expect("listening line");
        let address = line.strip_prefix("listening ").expect("listening line").trim_end();
        assert!(address.starts_with("127.0.0.1:"), "{line}");
        Mock { child, address: address.to_string(), _directory: directory }
    }

    pub fn url(&self) -> String {
        format!("http://{}", self.address)
    }

    /// Close stdin and wait for the exit. Returns the exit code and the
    /// stderr text.
    pub fn finish(mut self) -> (i32, String) {
        drop(self.child.stdin.take());
        let output = self.child.wait_with_output().expect("wait");
        let stderr = String::from_utf8(output.stderr).expect("utf-8");
        (output.status.code().expect("exit code"), stderr)
    }
}

/// The one failure record in `stderr`.
pub fn record(stderr: &str) -> Value {
    assert_eq!(stderr.lines().count(), 1, "one failure record: {stderr}");
    assert!(stderr.ends_with('\n'), "{stderr}");
    serde_json::from_str(stderr.trim_end()).expect("record")
}

/// A request to `path` on the mock at `address`.
pub fn request(method: Method, address: &str, path: &str) -> hyper::http::request::Builder {
    Request::builder().method(method).uri(path).header("host", address)
}

/// Send one request on a new connection.
pub async fn send(address: &str, request: Request<Full<Bytes>>) -> Response<Incoming> {
    let stream = TcpStream::connect(address).await.expect("connect");
    let (mut sender, connection) =
        hyper::client::conn::http1::handshake(TokioIo::new(stream)).await.expect("handshake");
    tokio::spawn(connection);
    sender.send_request(request).await.expect("response")
}

/// A request body that holds `value`.
pub fn json_body(value: &Value) -> Full<Bytes> {
    Full::new(Bytes::from(value.to_string()))
}

pub fn empty() -> Full<Bytes> {
    Full::new(Bytes::new())
}

/// The whole body of `response`, as JSON.
pub async fn body_json(response: Response<Incoming>) -> Value {
    let bytes = response.into_body().collect().await.expect("body").to_bytes();
    serde_json::from_slice(&bytes).expect("json body")
}

/// A reader of a server-sent event stream.
pub struct Events {
    body: Incoming,
    buffer: String,
}

impl Events {
    pub fn new(response: Response<Incoming>) -> Events {
        let content_type = response.headers().get("content-type").expect("content type");
        assert_eq!(content_type, "text/event-stream");
        Events { body: response.into_body(), buffer: String::new() }
    }

    /// The data of the next event, as JSON. `None` at the end of the stream.
    pub async fn next(&mut self) -> Option<Value> {
        loop {
            if let Some(end) = self.buffer.find("\n\n") {
                let event: String = self.buffer.drain(..end + 2).collect();
                let data: Vec<&str> =
                    event.lines().filter_map(|line| line.strip_prefix("data: ")).collect();
                return Some(serde_json::from_str(&data.join("\n")).expect("event json"));
            }
            match self.body.frame().await {
                Some(Ok(frame)) => {
                    if let Ok(data) = frame.into_data() {
                        self.buffer.push_str(std::str::from_utf8(&data).expect("utf-8"));
                    }
                }
                _ => return None,
            }
        }
    }

    /// Every event up to the end of the stream.
    pub async fn rest(mut self) -> Vec<Value> {
        let mut events = Vec::new();
        while let Some(event) = self.next().await {
            events.push(event);
        }
        events
    }
}
