//! The Hetzner adapter against a fake API on this computer.

use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use super::fake_api;
use crate::agentic::SecretString;
use crate::compute::hetzner::Hetzner;
use crate::compute::provider::{
    ComputeProvider, CpuKind, MachineRequest, Power, Purpose, Resize, ServerTypeLocation,
};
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

/// The fake API with JSON answers.
fn serve(answer: fn(&str) -> (u16, Value)) -> (String, Arc<Mutex<Vec<Seen>>>) {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let record = seen.clone();
    let (base, _) = fake_api::serve(move |call| {
        record.lock().unwrap().push(Seen {
            line: call.line.clone(),
            authorization: call.headers.get("authorization").cloned().unwrap_or_default(),
            body: serde_json::from_str(&call.body).unwrap_or(Value::Null),
        });
        let (status, reply) = answer(&call.line);
        (status, reply.to_string())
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
        pause: std::time::Duration::from_millis(1),
    }
}

fn server(status: &str) -> Value {
    json!({
        "id": 42, "name": "synth-a", "status": status,
        "public_net": { "ipv4": { "id": 9, "ip": "192.0.2.7" } },
        "labels": { "synthesis-managed": "true" },
        "server_type": { "name": "cx33" }, "location": { "name": "fsn1" },
    })
}

fn server_type(name: &str, architecture: &str) -> Value {
    json!({
        "name": name, "architecture": architecture, "cores": 4, "memory": 8.0, "disk": 80,
        "cpu_type": if architecture == "x86" { "shared" } else { "dedicated" },
        "prices": [
            { "location": "nbg1", "price_hourly": { "gross": "9" } },
            { "location": "fsn1", "price_hourly": { "gross": "0.25" }, "price_monthly": { "gross": "150" } },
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
                    { "location": "fsn1", "price_hourly": { "gross": "0.5" }, "price_monthly": { "gross": "3" } },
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
            ..Default::default()
        })
        .unwrap();
    assert_eq!(made.vendor_id, "42");
    assert_eq!(made.power, Power::Starting);
    let address = adapter.wait_ready("42", &|| false, std::time::Duration::from_secs(5)).unwrap();
    assert_eq!(address, "192.0.2.7");
    assert_eq!(adapter.list(Purpose::Run).unwrap().len(), 1);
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
        .provision(&MachineRequest { name: "synth-a".to_string(), ..Default::default() })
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

// CPV-FR-SYAH, MSZ-FR-YDYV: each type has its architecture, its disk, the kind of
// its processors, its price with the address, and whether a new server can have it in a location.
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
    // CLH-FR-FWUP.
    let monthly = types[0].locations.iter().map(|place| place.monthly);
    assert!(monthly.eq([None, Some(153.0)]));
    let facts = types.iter().map(|t| (&*t.architecture, t.disk_gb, t.cpu));
    let (shared, dedicated) = (Some(CpuKind::Shared), Some(CpuKind::Dedicated));
    assert!(facts.eq([("amd64", Some(80), shared), ("arm64", Some(80), dedicated)]));
}

// CPV-FR-IDEQ, CLH-FR-ZLJS, CLH-FR-ESOH: each change of a server waits for the end
// of its action, keeps the disk where it need not grow, and gives a typed failure.
// The cloud hosts have a label of their own.
#[test]
fn a_server_stops_and_changes_its_type() {
    let (base, seen) = serve(|line| match line.split('?').next().unwrap() {
        "GET /servers" => (200, json!({ "servers": [server("off")] })),
        "POST /servers/1/actions/change_type" => {
            (201, json!({ "action": { "id": 5, "status": "running" } }))
        }
        "GET /servers/1/actions/5" => (200, json!({ "action": { "id": 5, "status": "success" } })),
        "POST /servers/2/actions/change_type" => (
            201,
            json!({ "action": {
            "id": 6, "status": "error", "error": { "code": "resource_unavailable" },
        } }),
        ),
        "POST /servers/3/actions/change_type" => {
            (422, json!({ "error": { "code": "invalid_server_type" } }))
        }
        _ => (201, json!({ "action": { "id": 7, "status": "success" } })),
    });
    let adapter = hetzner(base);
    adapter.stop("1", false).unwrap();
    adapter.stop("1", true).unwrap();
    let size = |disk_gb| Resize { server_type: "cx43".to_string(), disk_gb };
    adapter.resize("1", &size(None)).unwrap();
    assert_eq!(adapter.resize("2", &size(Some(160))).unwrap_err().code, ERR_CAPACITY);
    assert_eq!(adapter.resize("3", &size(None)).unwrap_err().code, ERR_PROVIDER_INVALID);
    // CLH-FR-RXVQ: what the price of a VM with no record needs.
    let found = adapter.list(Purpose::Host).unwrap().remove(0);
    let size = (found.server_type.as_deref(), found.location.as_deref());
    assert_eq!((found.power, size), (Power::Stopped, (Some("cx33"), Some("fsn1"))));
    let calls: Vec<(String, Value)> =
        seen.lock().unwrap().iter().map(|call| (call.line.clone(), call.body.clone())).collect();
    let lines: Vec<&str> = calls.iter().map(|(line, _)| line.as_str()).collect();
    assert_eq!(
        lines[..4],
        [
            "POST /servers/1/actions/shutdown",
            "POST /servers/1/actions/poweroff",
            "POST /servers/1/actions/change_type",
            "GET /servers/1/actions/5",
        ]
    );
    assert_eq!(calls[2].1, json!({ "server_type": "cx43", "upgrade_disk": false }));
    assert_eq!(calls[4].1["upgrade_disk"], json!(true));
    assert!(lines[6].contains("label_selector=synthesis-host&"), "{lines:?}");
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
    hetzner(base).remove_left_keys(Purpose::Run, "me", &|name| name == "used").unwrap();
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
    let full = hetzner(base)
        .provision(&MachineRequest { name: "synth-b".to_string(), ..Default::default() });
    assert_eq!(full.unwrap_err().code, ERR_CAPACITY);
}
