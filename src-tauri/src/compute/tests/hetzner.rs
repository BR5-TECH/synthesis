//! The Hetzner adapter against a fake API on this computer.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use crate::agentic::SecretString;
use crate::compute::hetzner::Hetzner;
use crate::compute::provider::{ComputeProvider, MachineRequest, ServerTypeLocation};
use crate::compute::{
    ERR_CAPACITY, ERR_IMAGE_MISSING, ERR_PROVIDER_INVALID, ERR_PROVISIONING_FAILED,
    ERR_TOKEN_REJECTED,
};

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
        "public_net": { "ipv4": { "id": 9, "ip": "192.0.2.7" } },
        "labels": { "synthesis-managed": "true" },
    })
}

fn server_type(name: &str, architecture: &str) -> Value {
    json!({
        "name": name, "architecture": architecture, "cores": 4, "memory": 8.0,
        "prices": [
            { "location": "nbg1", "price_hourly": { "gross": "9" } },
            { "location": "fsn1", "price_hourly": { "gross": "0.25" } },
        ],
        "locations": [
            { "name": "nbg1", "deprecation": { "announced": "2026-01-01T00:00:00Z" } },
            { "name": "fsn1", "deprecation": null, "available": architecture == "x86" },
        ],
    })
}

fn happy(line: &str) -> (u16, Value) {
    match line.split('?').next().unwrap() {
        "GET /servers" if line.contains("name=") => (200, json!({ "servers": [] })),
        "GET /servers" => (200, json!({ "servers": [server("running")] })),
        "POST /ssh_keys" => (201, json!({ "ssh_key": { "id": 7 } })),
        "POST /servers" => (201, json!({ "server": server("initializing") })),
        "GET /server_types" => (200, json!({ "server_types": [server_type("cx33", "x86")] })),
        "GET /images" => (200, json!({ "images": [{ "os_flavor": "ubuntu" }] })),
        "PUT /primary_ips/9" => (200, json!({})),
        "GET /pricing" => (
            200,
            json!({ "pricing": { "currency": "EUR", "primary_ips": [
                { "type": "ipv6", "prices": [
                    { "location": "fsn1", "price_hourly": { "gross": "5" } },
                ] },
                { "type": "ipv4", "prices": [
                    { "location": "fsn1", "price_hourly": { "gross": "0.5" } },
                ] },
            ] } }),
        ),
        "GET /servers/42" => (200, json!({ "server": server("running") })),
        "DELETE /servers/42" | "DELETE /ssh_keys/7" => (200, json!({})),
        _ => (404, json!({ "error": { "code": "not_found" } })),
    }
}

// CPV-FR-HETZ, CPV-FR-DIMG, CPV-FR-THTZ, CPV-FR-LABL, CPV-FR-NOSC: the calls
// of the adapter. The token is in the authorization header alone, the key
// resource is removed after the create call, and the address, which has a price
// of its own, ends with the server.
#[test]
fn a_server_is_priced_created_listed_and_deleted() {
    let (base, seen) = serve(happy);
    let adapter = hetzner(base);

    let quote = adapter.quote().unwrap();
    assert_eq!((quote.price.hourly, quote.price.currency.as_str()), (0.75, "EUR"));
    assert_eq!(quote.architecture.as_deref(), Some("amd64"));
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
    let address = calls.iter().find(|c| c.line == "PUT /primary_ips/9").unwrap();
    assert_eq!(address.body, json!({ "auto_delete": true }));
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

// CPV-FR-THTZ: the setup of a VM needs an image with `apt`.
#[test]
fn the_test_refuses_an_image_that_the_setup_cannot_use() {
    let fedora: fn(&str) -> (u16, Value) = |line| match line.starts_with("GET /images") {
        true => (200, json!({ "images": [{ "os_flavor": "fedora" }] })),
        false => happy(line),
    };
    let none: fn(&str) -> (u16, Value) = |line| match line.starts_with("GET /images") {
        true => (200, json!({ "images": [] })),
        false => happy(line),
    };
    for (answer, code) in [(fedora, ERR_PROVIDER_INVALID), (none, ERR_IMAGE_MISSING)] {
        assert_eq!(hetzner(serve(answer).0).quote().unwrap_err().code, code);
    }
}

// CPV-FR-SYAH: each type has its architecture, its price with the address, and
// whether a new server can have it in a location.
#[test]
fn the_server_types_say_where_they_are_offered() {
    let (base, _) = serve(|line| match line.starts_with("GET /server_types") {
        true => (
            200,
            json!({ "server_types": [server_type("cx33", "x86"), server_type("cax21", "arm")] }),
        ),
        false => happy(line),
    });
    let types = hetzner(base).server_types().unwrap();
    let places = |index: usize| {
        let of = |place: &ServerTypeLocation| (place.name.clone(), place.hourly, place.offered);
        types[index].locations.iter().map(of).collect::<Vec<_>>()
    };
    let (nbg, fsn) = ("nbg1".to_string(), "fsn1".to_string());
    assert_eq!(places(0), [(nbg.clone(), 9.0, false), (fsn.clone(), 0.75, true)]);
    assert_eq!(places(1), [(nbg, 9.0, false), (fsn, 0.75, false)]);
    assert_eq!(types[1].architecture, "arm64");
}

// CPV-FR-ZSIQ: only a key that no provisioning uses goes, and a key that went
// meanwhile does not stop the others.
#[test]
fn the_left_keys_of_the_installation_are_removed() {
    let (base, seen) = serve(|line| match line.split('?').next().unwrap() {
        "GET /ssh_keys" => (
            200,
            json!({ "ssh_keys": [
                { "id": 1, "name": "gone" }, { "id": 2, "name": "used" }, { "id": 3, "name": "left" },
            ] }),
        ),
        "DELETE /ssh_keys/3" => (204, json!({})),
        _ => (404, json!({ "error": { "code": "not_found" } })),
    });
    hetzner(base).remove_left_keys("me", &|name| name == "used").unwrap();
    let lines: Vec<String> = seen.lock().unwrap().iter().map(|call| call.line.clone()).collect();
    assert!(lines[0].contains("label_selector=synthesis-owner%3Dme&"), "{lines:?}");
    assert_eq!(lines[1..], ["DELETE /ssh_keys/1", "DELETE /ssh_keys/3"]);
}

// CPV-FR-ERRS: a refusal gets its typed code and no text of the vendor. A limit
// of the project comes with the status of a bad token.
#[test]
fn a_refusal_of_the_vendor_is_typed() {
    let (base, _) = serve(|line| match line.split('?').next().unwrap() {
        "GET /servers/1" => (401, json!({ "error": { "message": "bad token hz-token" } })),
        "GET /servers/2" => (403, json!({ "error": { "code": "resource_limit_exceeded" } })),
        "GET /servers/3" => (403, json!({ "error": { "code": "maintenance" } })),
        _ => (403, json!({ "error": { "code": "forbidden" } })),
    });
    let adapter = hetzner(base);
    for (id, code) in [
        ("1", ERR_TOKEN_REJECTED),
        ("2", ERR_CAPACITY),
        ("3", ERR_PROVISIONING_FAILED),
        ("4", ERR_TOKEN_REJECTED),
    ] {
        let refused = adapter.status(id).unwrap_err();
        assert_eq!(refused.code, code, "{id}");
        assert!(!refused.message.contains("hz-token"));
    }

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
