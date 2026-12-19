use std::time::Duration;

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::mpsc;

use super::*;

/// What the test server received: the request line, the headers, and the body.
#[derive(Debug, Default)]
struct Received {
    head: String,
    body: Vec<u8>,
}

/// A local HTTP server that answers each connection with the response that
/// `answer` gives for the request path. It sends what each request held on
/// the returned channel.
async fn serve(
    answer: impl Fn(&str) -> Vec<u8> + Send + Sync + 'static,
) -> (String, mpsc::UnboundedReceiver<Received>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let (tx, rx) = mpsc::unbounded_channel();
    let answer = std::sync::Arc::new(answer);
    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                return;
            };
            let mut data = Vec::new();
            let mut buf = [0u8; 4096];
            let (head, body) = loop {
                let n = socket.read(&mut buf).await.unwrap_or(0);
                if n == 0 {
                    break (String::from_utf8_lossy(&data).into_owned(), Vec::new());
                }
                data.extend_from_slice(&buf[..n]);
                if let Some(end) = data.windows(4).position(|w| w == b"\r\n\r\n") {
                    let head = String::from_utf8_lossy(&data[..end]).into_owned();
                    let length = head
                        .lines()
                        .find_map(|l| {
                            let (k, v) = l.split_once(':')?;
                            k.eq_ignore_ascii_case("content-length")
                                .then(|| v.trim().parse::<usize>().ok())?
                        })
                        .unwrap_or(0);
                    let mut body = data[end + 4..].to_vec();
                    while body.len() < length {
                        let n = socket.read(&mut buf).await.unwrap_or(0);
                        if n == 0 {
                            break;
                        }
                        body.extend_from_slice(&buf[..n]);
                    }
                    break (head, body);
                }
            };
            let path =
                head.lines().next().and_then(|l| l.split(' ').nth(1)).unwrap_or("/").to_string();
            let reply = answer(&path);
            if !reply.is_empty() {
                let _ = socket.write_all(&reply).await;
                let _ = socket.shutdown().await;
            } else {
                // An empty answer means "never respond": hold the socket open.
                tokio::spawn(async move {
                    tokio::time::sleep(Duration::from_secs(120)).await;
                    drop(socket);
                });
            }
            let _ = tx.send(Received { head, body });
        }
    });
    (base, rx)
}

fn response(status: &str, headers: &[(&str, &str)], body: &[u8]) -> Vec<u8> {
    let mut out = format!("HTTP/1.1 {status}\r\ncontent-length: {}\r\n", body.len());
    for (k, v) in headers {
        out.push_str(&format!("{k}: {v}\r\n"));
    }
    out.push_str("connection: close\r\n\r\n");
    let mut bytes = out.into_bytes();
    bytes.extend_from_slice(body);
    bytes
}

fn request(method: &str, url: &str) -> HttpRequest {
    HttpRequest {
        method: method.to_string(),
        url: url.to_string(),
        headers: Vec::new(),
        body_base64: None,
    }
}

fn body_of(response: &HttpResponse) -> Vec<u8> {
    BASE64.decode(&response.body_base64).unwrap()
}

// OHR-FR-DHRK: the command sends the method, the headers, and the body, and
// returns the status, the status text, the headers, and the body.
#[tokio::test]
async fn sends_the_request_and_returns_the_response() {
    let (base, mut seen) = serve(|_| {
        response(
            "201 Created",
            &[("content-type", "application/json"), ("x-trace", "abc")],
            br#"{"id":7}"#,
        )
    })
    .await;
    let mut req = request("post", &format!("{base}/pets?limit=2"));
    req.headers =
        vec![("content-type".into(), "application/json".into()), ("x-api-key".into(), "k".into())];
    req.body_base64 = Some(BASE64.encode(br#"{"name":"rex"}"#));

    let res = execute(&req, Duration::from_secs(10)).await.unwrap();

    assert_eq!(res.status, 201);
    assert_eq!(res.status_text, "Created");
    assert_eq!(res.url, format!("{base}/pets?limit=2"));
    assert!(res.headers.iter().any(|(k, v)| k == "x-trace" && v == "abc"));
    assert_eq!(body_of(&res), br#"{"id":7}"#);
    assert!(!res.truncated);
    let got = seen.recv().await.unwrap();
    assert!(got.head.starts_with("POST /pets?limit=2 HTTP/1.1"));
    assert!(got.head.to_ascii_lowercase().contains("x-api-key: k"));
    assert_eq!(got.body, br#"{"name":"rex"}"#);
}

// OHR-FR-TJVU: a status of 400 or more is a result, not an error.
#[tokio::test]
async fn an_error_status_is_a_result() {
    let (base, _seen) = serve(|_| response("404 Not Found", &[], b"missing")).await;
    let res =
        execute(&request("GET", &format!("{base}/x")), Duration::from_secs(10)).await.unwrap();
    assert_eq!(res.status, 404);
    assert_eq!(res.status_text, "Not Found");
    assert_eq!(body_of(&res), b"missing");

    let (base, _seen) = serve(|_| response("500 Internal Server Error", &[], b"")).await;
    let res = execute(&request("GET", &base), Duration::from_secs(10)).await.unwrap();
    assert_eq!(res.status, 500);
}

// OHR-FR-QZEB: only an absolute http or https URL is sent.
#[tokio::test]
async fn rejects_a_url_that_is_not_http() {
    for url in
        ["/v1/pets", "pets", "file:///etc/passwd", "ftp://example.com/x", "tauri://localhost/x", ""]
    {
        let err = execute(&request("GET", url), Duration::from_secs(1)).await.unwrap_err();
        assert_eq!(err.kind, HttpRequestErrorKind::InvalidRequest, "{url}");
    }
}

// OHR-FR-LSMC: an unsupported method, a bad header, or a bad body is refused
// and nothing is sent.
#[tokio::test]
async fn rejects_a_bad_method_header_or_body() {
    let (base, mut seen) = serve(|_| response("200 OK", &[], b"")).await;
    let url = format!("{base}/x");

    let err = execute(&request("CONNECT", &url), Duration::from_secs(1)).await.unwrap_err();
    assert_eq!(err.kind, HttpRequestErrorKind::InvalidRequest);

    let mut bad_header = request("GET", &url);
    bad_header.headers = vec![("bad header".into(), "v".into())];
    let err = execute(&bad_header, Duration::from_secs(1)).await.unwrap_err();
    assert_eq!(err.kind, HttpRequestErrorKind::InvalidRequest);

    let mut bad_value = request("GET", &url);
    bad_value.headers = vec![("x-a".into(), "line\nbreak".into())];
    let err = execute(&bad_value, Duration::from_secs(1)).await.unwrap_err();
    assert_eq!(err.kind, HttpRequestErrorKind::InvalidRequest);

    let mut bad_body = request("POST", &url);
    bad_body.body_base64 = Some("!!not base64!!".into());
    let err = execute(&bad_body, Duration::from_secs(1)).await.unwrap_err();
    assert_eq!(err.kind, HttpRequestErrorKind::InvalidRequest);

    // Nothing reached the server: the first request it receives is the valid
    // one sent after the refusals.
    execute(&request("GET", &format!("{base}/valid")), Duration::from_secs(10)).await.unwrap();
    let first = seen.recv().await.unwrap();
    assert!(first.head.starts_with("GET /valid "), "{}", first.head);
}

// OHR-FR-LSMC: each accepted method is sent, in any letter case.
#[tokio::test]
async fn accepts_each_supported_method() {
    for method in ["get", "POST", "PUT", "Patch", "DELETE", "HEAD", "OPTIONS", "TRACE"] {
        let (base, mut seen) = serve(|_| response("204 No Content", &[], b"")).await;
        let res = execute(&request(method, &base), Duration::from_secs(10)).await.unwrap();
        assert_eq!(res.status, 204, "{method}");
        let got = seen.recv().await.unwrap();
        assert!(got.head.starts_with(&method.to_ascii_uppercase()), "{method}");
    }
}

// OHR-FR-NKEO: redirects are followed, and the final URL is returned.
#[tokio::test]
async fn follows_a_redirect() {
    let (base, _seen) = serve(|path| {
        if path == "/old" {
            response("302 Found", &[("location", "/new")], b"")
        } else {
            response("200 OK", &[], b"here")
        }
    })
    .await;
    let res =
        execute(&request("GET", &format!("{base}/old")), Duration::from_secs(10)).await.unwrap();
    assert_eq!(res.status, 200);
    assert_eq!(res.url, format!("{base}/new"));
    assert_eq!(body_of(&res), b"here");
}

// OHR-FR-NKEO: a chain of more than 10 redirects is a network error.
#[tokio::test]
async fn stops_after_ten_redirects() {
    let (base, _seen) = serve(|path| {
        let n: u32 = path.trim_start_matches("/r").parse().unwrap_or(0);
        let next = format!("/r{}", n + 1);
        response("302 Found", &[("location", next.as_str())], b"")
    })
    .await;
    let err =
        execute(&request("GET", &format!("{base}/r0")), Duration::from_secs(10)).await.unwrap_err();
    assert_eq!(err.kind, HttpRequestErrorKind::Network);
    assert!(!err.message.contains("127.0.0.1"), "{}", err.message);
}

// OHR-FR-FPBA: a server that does not answer within the limit gives `timeout`.
#[tokio::test]
async fn a_slow_server_times_out() {
    let (base, _seen) = serve(|_| Vec::new()).await;
    let err = execute(&request("GET", &format!("{base}/slow")), Duration::from_millis(300))
        .await
        .unwrap_err();
    assert_eq!(err.kind, HttpRequestErrorKind::Timeout);
}

// OHR-FR-HYIG: a body longer than 10 MiB is cut at 10 MiB and flagged.
#[tokio::test]
async fn a_long_body_is_truncated() {
    let big = vec![b'a'; MAX_BODY_BYTES + 1024];
    let (base, _seen) = serve(move |_| response("200 OK", &[], &big)).await;
    let res = execute(&request("GET", &base), Duration::from_secs(20)).await.unwrap();
    assert!(res.truncated);
    assert_eq!(body_of(&res).len(), MAX_BODY_BYTES);
}

// OHR-FR-HYIG: a body of exactly 10 MiB is whole.
#[tokio::test]
async fn a_body_at_the_limit_is_whole() {
    let big = vec![b'b'; MAX_BODY_BYTES];
    let (base, _seen) = serve(move |_| response("200 OK", &[], &big)).await;
    let res = execute(&request("GET", &base), Duration::from_secs(20)).await.unwrap();
    assert!(!res.truncated);
    assert_eq!(body_of(&res).len(), MAX_BODY_BYTES);
}

// OHR-FR-XCWD: a refused connection is a network error whose message holds
// no URL.
#[tokio::test]
async fn a_refused_connection_is_a_network_error() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    drop(listener);
    let err = execute(
        &request("GET", &format!("http://{addr}/secret-path?token=abc")),
        Duration::from_secs(5),
    )
    .await
    .unwrap_err();
    assert_eq!(err.kind, HttpRequestErrorKind::Network);
    assert!(!err.message.contains("secret-path"), "{}", err.message);
    assert!(!err.message.contains("token=abc"), "{}", err.message);
}

// OHR-FR-ZOMP: a cookie that one response sets is not sent with the next call.
#[tokio::test]
async fn keeps_no_cookie_between_calls() {
    let (base, mut seen) =
        serve(|_| response("200 OK", &[("set-cookie", "sid=1; Path=/")], b"")).await;
    for _ in 0..2 {
        execute(&request("GET", &base), Duration::from_secs(10)).await.unwrap();
    }
    seen.recv().await.unwrap();
    let second = seen.recv().await.unwrap();
    assert!(!second.head.to_ascii_lowercase().contains("cookie"));
}

// OHR-FR-BUGE: the log fields hold the method, the host, the status or the
// error kind, and the duration, and nothing of the path, query, headers, or body.
#[test]
fn the_log_fields_hold_no_request_content() {
    let mut req = request("post", "https://api.example.com/v1/users?token=s3cret");
    req.headers = vec![("authorization".into(), "Bearer s3cret".into())];
    req.body_base64 = Some(BASE64.encode(b"password=s3cret"));
    let ok: Result<HttpResponse, HttpRequestError> = Ok(HttpResponse {
        status: 200,
        status_text: "OK".into(),
        url: req.url.clone(),
        headers: vec![("set-cookie".into(), "s3cret".into())],
        body_base64: BASE64.encode(b"s3cret"),
        truncated: false,
    });
    let fields = outcome_fields(&req, &ok, Duration::from_millis(42));
    assert_eq!(fields["method"], "POST");
    assert_eq!(fields["host"], "api.example.com");
    assert_eq!(fields["status"], 200);
    assert_eq!(fields["duration_ms"], 42);
    let text = serde_json::to_string(&fields).unwrap();
    assert!(!text.contains("s3cret"), "{text}");
    assert!(!text.contains("/v1/users"), "{text}");

    let err: Result<HttpResponse, HttpRequestError> =
        Err(HttpRequestError::new(HttpRequestErrorKind::Timeout, "operation timed out"));
    let fields = outcome_fields(&req, &err, Duration::from_millis(1));
    assert_eq!(fields["kind"], "timeout");
    assert!(!fields.contains_key("status"));
    let text = serde_json::to_string(&fields).unwrap();
    assert!(!text.contains("s3cret"), "{text}");
}

// OHR-FR-WNXA: the payloads have the field names of the contract surface.
#[test]
fn payloads_use_the_contract_field_names() {
    let req: HttpRequest = serde_json::from_value(serde_json::json!({
        "method": "GET",
        "url": "https://a.example",
        "headers": [["accept", "application/json"]],
        "bodyBase64": null
    }))
    .unwrap();
    assert_eq!(req.headers, vec![("accept".to_string(), "application/json".to_string())]);

    let res = serde_json::to_value(HttpResponse {
        status: 200,
        status_text: "OK".into(),
        url: "https://a.example/".into(),
        headers: vec![],
        body_base64: String::new(),
        truncated: false,
    })
    .unwrap();
    for key in ["status", "statusText", "url", "headers", "bodyBase64", "truncated"] {
        assert!(res.get(key).is_some(), "{key}");
    }
    let err = serde_json::to_value(HttpRequestError::invalid("x")).unwrap();
    assert_eq!(err["kind"], "invalid_request");
    assert_eq!(err["message"], "x");
}

// OHR-FR-NKEO: a chain of exactly 10 redirects is followed to its end.
#[tokio::test]
async fn follows_ten_redirects() {
    let (base, _seen) = serve(|path| {
        let n: u32 = path.trim_start_matches("/r").parse().unwrap_or(0);
        if n == 10 {
            response("200 OK", &[], b"end")
        } else {
            let next = format!("/r{}", n + 1);
            response("302 Found", &[("location", next.as_str())], b"")
        }
    })
    .await;
    let res =
        execute(&request("GET", &format!("{base}/r0")), Duration::from_secs(10)).await.unwrap();
    assert_eq!(res.status, 200);
    assert_eq!(res.url, format!("{base}/r10"));
}

// OHR-FR-FPBA: a body that stops after the headers gives `timeout`.
#[tokio::test]
async fn a_stalled_body_times_out() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut buf = [0u8; 4096];
        let _ = socket.read(&mut buf).await;
        let _ = socket.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 100\r\n\r\npartial").await;
        tokio::time::sleep(Duration::from_secs(120)).await;
        drop(socket);
    });
    let err = execute(&request("GET", &base), Duration::from_millis(500)).await.unwrap_err();
    assert_eq!(err.kind, HttpRequestErrorKind::Timeout);
}

// OHR-FR-XCWD: a connection that closes in the middle of the body is a
// network error.
#[tokio::test]
async fn a_body_cut_short_is_a_network_error() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut buf = [0u8; 4096];
        let _ = socket.read(&mut buf).await;
        let _ = socket.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 100\r\n\r\npartial").await;
        let _ = socket.shutdown().await;
    });
    let err = execute(&request("GET", &base), Duration::from_secs(10)).await.unwrap_err();
    assert_eq!(err.kind, HttpRequestErrorKind::Network);
}

// OHR-FR-DHRK: repeated response headers are all returned, in order.
#[tokio::test]
async fn repeated_response_headers_are_kept() {
    let (base, _seen) =
        serve(|_| response("200 OK", &[("x-multi", "one"), ("x-multi", "two")], b"")).await;
    let res = execute(&request("GET", &base), Duration::from_secs(10)).await.unwrap();
    let values: Vec<&str> =
        res.headers.iter().filter(|(k, _)| k == "x-multi").map(|(_, v)| v.as_str()).collect();
    assert_eq!(values, vec!["one", "two"]);
}

/// The records this process logged under the backend domain.
fn backend_records() -> Vec<crate::logging::LogRecord> {
    let filter = crate::logging::LogFilter {
        min_level: crate::logging::LogLevel::Debug,
        domains: vec![Domain::Backend],
        ..Default::default()
    };
    crate::logging::BUFFER.query(&filter, None, 5000).unwrap().records
}

// OHR-FR-BUGE: a result logs INFO and an error logs WARN, under the backend
// domain, with no content of the request.
#[test]
fn log_outcome_picks_the_level_by_the_outcome() {
    let req = request("GET", "https://api.example.com/v1/secret-path?token=s3cret");
    let ok: Result<HttpResponse, HttpRequestError> = Ok(HttpResponse {
        status: 201,
        status_text: "Created".into(),
        url: req.url.clone(),
        headers: vec![],
        body_base64: String::new(),
        truncated: false,
    });
    log_outcome(&logging::Unpublished, &req, &ok, Duration::from_millis(5));
    let err: Result<HttpResponse, HttpRequestError> =
        Err(HttpRequestError::new(HttpRequestErrorKind::Network, "connection refused"));
    log_outcome(&logging::Unpublished, &req, &err, Duration::from_millis(5));

    let records = backend_records();
    let sent = records.iter().find(|r| r.message == "HTTP request sent").expect("an INFO record");
    assert_eq!(sent.level, crate::logging::LogLevel::Info);
    assert_eq!(sent.fields["status"], 201);
    let failed =
        records.iter().find(|r| r.message == "HTTP request failed").expect("a WARN record");
    assert_eq!(failed.level, crate::logging::LogLevel::Warn);
    assert_eq!(failed.fields["kind"], "network");
    let text = serde_json::to_string(&records).unwrap();
    assert!(!text.contains("s3cret"), "{text}");
    assert!(!text.contains("secret-path"), "{text}");
}

// OHR-FR-BUGE: a URL that does not parse gives an empty host.
#[test]
fn the_host_of_a_bad_url_is_empty() {
    assert_eq!(host_of("not a url"), "");
    assert_eq!(host_of("https://api.example.com:8443/x"), "api.example.com");
}

// OHR-FR-XCWD: a TLS failure is a network error with a reason. The server
// answers the TLS handshake with plain HTTP.
#[tokio::test]
async fn a_tls_failure_is_a_network_error() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("https://{}/x", listener.local_addr().unwrap());
    tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut buf = [0u8; 4096];
        let _ = socket.read(&mut buf).await;
        let _ = socket.write_all(b"HTTP/1.1 400 Bad Request\r\ncontent-length: 0\r\n\r\n").await;
        let _ = socket.shutdown().await;
    });
    let err = execute(&request("GET", &url), Duration::from_secs(10)).await.unwrap_err();
    assert_eq!(err.kind, HttpRequestErrorKind::Network);
    assert!(!err.message.is_empty());
}
