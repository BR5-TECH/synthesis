//! The JSON-RPC connection and the `initialize` exchange (EAP-FR-UTRW,
//! PAB-FR-CNTI, PAB-FR-SDWL).

use super::super::initialize::{initialize, initialize_params, read_initialize, InitializeError};
use super::super::jsonrpc::{JsonRpcConnection, RefuseAll, RpcError, METHOD_NOT_FOUND};
use super::*;

// PAB-FR-CNTI / EAP-FR-UTRW: `initialize` sends protocol version 1, this
// application as the client, and the capabilities of the caller.
#[test]
fn initialize_params_name_the_client_and_version_one() {
    let params = initialize_params(json!({}));
    assert_eq!(params["protocolVersion"], 1);
    assert_eq!(params["clientInfo"]["name"], "synthesis");
    assert_eq!(params["clientInfo"]["title"], "Synthesis");
    assert_eq!(params["clientInfo"]["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(params["clientCapabilities"], json!({}));
}

// PAB-FR-SDWL: the answer gives the agent info, the protocol version, the
// session capabilities, and each auth method.
#[test]
fn an_initialize_answer_is_read_with_its_capabilities() {
    let answer = initialize_answer(&json!(0));
    let read = read_initialize(&answer["result"]).unwrap();
    assert_eq!(read.name, "test-agent");
    assert_eq!(read.title.as_deref(), Some("Test agent"));
    assert_eq!(read.version.as_deref(), Some("0.9.0"));
    assert!(read.load_session && read.resume_session && read.close_session);
    assert_eq!(read.auth_methods.len(), 1);
    assert_eq!(read.auth_methods[0].id, "login");

    let bare = read_initialize(&json!({ "protocolVersion": 1 })).unwrap();
    assert!(!bare.load_session && !bare.resume_session && !bare.close_session);
    assert!(bare.auth_methods.is_empty());
}

// PAB-FR-CNTI: another protocol version is refused, and an answer with no
// version is a protocol error.
#[test]
fn another_protocol_version_is_refused() {
    assert_eq!(
        read_initialize(&json!({ "protocolVersion": 2 })),
        Err(InitializeError::VersionUnsupported(2))
    );
    assert!(matches!(
        read_initialize(&json!({})),
        Err(InitializeError::Transport(TransportError::Protocol(_)))
    ));
}

// EAP-FR-UTRW: a request of the agent that arrives before the answer is
// answered -32601, a response to another id is dropped, and the answer to the
// request is returned.
#[test]
fn agent_requests_are_refused_on_the_way_to_the_answer() {
    let transport = ScriptedTransport::new(|message| {
        if message.get("method").and_then(Value::as_str) != Some("initialize") {
            return Vec::new();
        }
        vec![
            json!({ "jsonrpc": "2.0", "id": 99, "method": "fs/read_text_file", "params": {} }),
            json!({ "jsonrpc": "2.0", "method": "session/update", "params": {} }),
            json!({ "jsonrpc": "2.0", "id": 42, "result": {} }),
            initialize_answer(&message["id"]),
        ]
    });
    let sent = Arc::clone(&transport.sent);
    let mut connection = JsonRpcConnection::new(Box::new(transport), Box::new(RefuseAll));
    let answer = block_on(initialize(&mut connection, json!({}), LIMIT)).unwrap();
    assert_eq!(answer.name, "test-agent");
    let sent = sent.lock().unwrap();
    let refusal = sent.iter().find(|m| m.get("id") == Some(&json!(99))).unwrap();
    assert_eq!(refusal["error"]["code"], METHOD_NOT_FOUND);
}

// PAB-FR-RLOE: an agent that ends the channel before it answers is a
// protocol error, and a JSON-RPC error answer is the agent's own.
#[test]
fn a_closed_channel_and_an_error_answer_are_typed() {
    let mut silent = JsonRpcConnection::new(
        Box::new(ScriptedTransport::new(|_| Vec::new())),
        Box::new(RefuseAll),
    );
    let closed = block_on(silent.request("initialize", json!({}), LIMIT)).unwrap_err();
    assert_eq!(closed, RpcError::Transport(TransportError::Closed));
    assert_eq!(TransportError::Closed.code(), "protocol_error");

    let refusing = ScriptedTransport::new(|message| {
        vec![
            json!({ "jsonrpc": "2.0", "id": message["id"], "error": { "code": -32000, "message": "no" } }),
        ]
    });
    let mut connection = JsonRpcConnection::new(Box::new(refusing), Box::new(RefuseAll));
    let error = block_on(initialize(&mut connection, json!({}), LIMIT)).unwrap_err();
    assert_eq!(error, InitializeError::Transport(TransportError::Protocol("initialize_refused")));
}

// EAP-FR-LMOC: a message that is not one JSON object is never sent.
#[test]
fn a_json_array_is_never_sent() {
    let launcher = PipeLauncher::new(|_| Vec::new());
    let container = block_on(launcher.start(stdio_spec())).unwrap();
    let mut transport = super::super::stdio::StdioTransport::new(container);
    let refused = block_on(transport.send(&json!([{ "jsonrpc": "2.0" }])));
    assert_eq!(refused, Err(TransportError::Protocol("not_an_object")));
}
