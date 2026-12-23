//! The Hetzner adapter against a fake API on this computer.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use crate::agentic::SecretString;
use crate::compute::hetzner::Hetzner;
use crate::compute::provider::{ComputeProvider, MachineRequest};
use crate::compute::{ERR_CAPACITY, ERR_TOKEN_REJECTED};

/// One recorded call: the request line, the authorization, and the body.
#[derive(Clone)]
struct Seen {
    line: String,
    authorization: String,
    body: Value,
}

/// An HTTP server that answers each call with `answer`.
fn serve(answer: fn(&str) -> (u16, Value)) -> (String, Arc<Mutex<Vec<Seen>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let record = seen.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let (mut length, mut authorization) = (0, String::new());
            loop {
                let mut header = String::new();
                reader.read_line(&mut header).unwrap();
                if header.trim().is_empty() {
                    break;
                }
                let lower = header.to_ascii_lowercase();
                if let Some(value) = lower.strip_prefix("content-length:") {
                    length = value.trim().parse().unwrap();
                }
                if lower.starts_with("authorization:") {
                    authorization = header.trim().to_string();
                }
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            let line = line.trim().trim_end_matches(" HTTP/1.1").to_string();
            let (status, reply) = answer(&line);
            record.lock().unwrap().push(Seen {
                line,
                authorization,
                body: serde_json::from_slice(&body).unwrap_or(Value::Null),
            });
            let reply = reply.to_string();
            let _ = write!(
                stream,
                "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",
                reply.len()
            );
        }
    });
    (base, seen)
}

fn hetzner(base: String) -> Hetzner {
    Hetzner {
        base,
        token: SecretString::new("hz-token".to_string()),
        server_type: "cx33".to_string(),
        location: "fsn1".to_string(),
        image: "docker-ce".to_string(),
    }
}

fn server(status: &str) -> Value {
    json!({
        "id": 42, "name": "synth-a", "status": status,
        "public_net": { "ipv4": { "ip": "192.0.2.7" } },
        "labels": { "synthesis-managed": "true" },
    })
}

fn happy(line: &str) -> (u16, Value) {
    match line.split('?').next().unwrap() {
        "GET /servers" if line.contains("name=") => (200, json!({ "servers": [] })),
        "GET /servers" => (200, json!({ "servers": [server("running")] })),
        "POST /ssh_keys" => (201, json!({ "ssh_key": { "id": 7 } })),
        "POST /servers" => (201, json!({ "server": server("initializing") })),
        "GET /server_types" => (
            200,
            json!({ "server_types": [{ "prices": [
                { "location": "nbg1", "price_hourly": { "gross": "9" } },
                { "location": "fsn1", "price_hourly": { "gross": "0.0119" } },
            ] }] }),
        ),
        "GET /pricing" => (200, json!({ "pricing": { "currency": "EUR" } })),
        "GET /servers/42" => (200, json!({ "server": server("running") })),
        "DELETE /servers/42" | "DELETE /ssh_keys/7" => (200, json!({})),
        _ => (404, json!({ "error": { "code": "not_found" } })),
    }
}

// CPV-FR-HETZ, CPV-FR-DIMG, CPV-FR-THTZ, CPV-FR-LABL, CPV-FR-NOSC: the calls
// of the adapter. The token is in the authorization header alone, and the key
// resource is removed after the create call.
#[test]
fn a_server_is_priced_created_listed_and_deleted() {
    let (base, seen) = serve(happy);
    let adapter = hetzner(base);

    let quote = adapter.quote().unwrap();
    assert_eq!((quote.hourly, quote.currency.as_str()), (0.0119, "EUR"));
    let made = adapter
        .provision(&MachineRequest {
            name: "synth-a".to_string(),
            labels: [("synthesis-managed".to_string(), "true".to_string())].into(),
            user_data: "#cloud-config".to_string(),
            public_key: "ssh-ed25519 AAAA".to_string(),
        })
        .unwrap();
    assert_eq!(made.vendor_id, "42");
    assert!(!made.running);
    let address = adapter.wait_ready("42", &|| false, std::time::Duration::from_secs(5)).unwrap();
    assert_eq!(address, "192.0.2.7");
    assert_eq!(adapter.list().unwrap().len(), 1);
    adapter.destroy("42").unwrap();
    adapter.destroy("43").expect("a server that is gone is destroyed");

    let calls = seen.lock().unwrap().clone();
    let lines: Vec<&str> = calls.iter().map(|c| c.line.as_str()).collect();
    assert!(lines.contains(&"DELETE /ssh_keys/7"), "{lines:?}");
    assert!(lines.iter().any(|l| l.contains("label_selector=synthesis-managed%3Dtrue")));
    let create = calls.iter().find(|c| c.line == "POST /servers").unwrap();
    assert_eq!(create.body["image"], "docker-ce");
    assert_eq!(create.body["ssh_keys"], json!(["synth-a"]));
    assert!(calls.iter().all(|c| c.authorization.ends_with("Bearer hz-token")));
    assert!(calls
        .iter()
        .all(|c| !c.line.contains("hz-token") && !c.body.to_string().contains("hz-token")));
}

// CPV-FR-IDEM: a name the vendor already holds is that server, with no create.
#[test]
fn a_repeated_provisioning_makes_no_second_server() {
    let (base, seen) = serve(|line| match line.split('?').next().unwrap() {
        "GET /servers" => (200, json!({ "servers": [server("running")] })),
        _ => (500, json!({})),
    });
    let made = hetzner(base)
        .provision(&MachineRequest {
            name: "synth-a".to_string(),
            labels: Default::default(),
            user_data: String::new(),
            public_key: String::new(),
        })
        .unwrap();
    assert_eq!(made.vendor_id, "42");
    assert!(seen.lock().unwrap().iter().all(|call| call.line.starts_with("GET ")));
}

// CPV-FR-ERRS: a refusal gets its typed code and no text of the vendor.
#[test]
fn a_refusal_of_the_vendor_is_typed() {
    let (base, _) = serve(|line| match line.split('?').next().unwrap() {
        "GET /servers/1" => (401, json!({ "error": { "message": "bad token hz-token" } })),
        _ => (403, json!({})),
    });
    let rejected = hetzner(base).status("1").unwrap_err();
    assert_eq!(rejected.code, ERR_TOKEN_REJECTED);
    assert!(!rejected.message.contains("hz-token"));

    let (base, _) = serve(|line| match line.split('?').next().unwrap() {
        "GET /servers" => (200, json!({ "servers": [] })),
        "POST /ssh_keys" => (201, json!({ "ssh_key": { "id": 7 } })),
        "POST /servers" => (422, json!({ "error": { "code": "resource_unavailable" } })),
        _ => (200, json!({})),
    });
    let full = hetzner(base).provision(&MachineRequest {
        name: "synth-b".to_string(),
        labels: Default::default(),
        user_data: String::new(),
        public_key: String::new(),
    });
    assert_eq!(full.unwrap_err().code, ERR_CAPACITY);
}
