//! The `acp_stdio` transport and the ACP verification of a container
//! (PAB-FR-BIGE, PAB-FR-SDWL, EAP-FR-KGSE).

use super::*;

// PAB-FR-BIGE / PAB-FR-SDWL: the verification starts the container, sends
// `initialize` over stdin, reads the answer from stdout, and removes the
// container.
#[test]
fn a_stdio_verification_reads_the_answer_and_removes_the_container() {
    let launcher = PipeLauncher::new(|message| match message["method"].as_str() {
        Some("initialize") => vec![initialize_answer(&message["id"])],
        _ => Vec::new(),
    });
    let removed = Arc::clone(&launcher.removed);
    let specs = Arc::clone(&launcher.specs);
    let connector = TransportConnector { launcher: Box::new(launcher) };
    let summary = verify(&connector, &AcpEndpoint::Stdio { spec: stdio_spec() }, None).unwrap();
    assert_eq!(summary.name, "test-agent");
    assert_eq!(summary.protocol_version, 1);
    assert!(summary.load_session && summary.resume_session && summary.close_session);
    assert_eq!(summary.auth_methods[0].name, "Log in");
    assert!(removed.load(Ordering::SeqCst));
    assert_eq!(specs.lock().unwrap()[0].command, vec!["agent", "--acp"]);
}

// PAB-FR-BIGE: a container that could not start is `image_unavailable` with
// the runtime's message, and it is removed.
#[test]
fn a_container_that_could_not_start_is_image_unavailable() {
    let mut launcher = PipeLauncher::new(|_| Vec::new());
    launcher.failure = Some("pull access denied for example/agent".into());
    let removed = Arc::clone(&launcher.removed);
    let connector = TransportConnector { launcher: Box::new(launcher) };
    let error = verify(&connector, &AcpEndpoint::Stdio { spec: stdio_spec() }, None).unwrap_err();
    assert_eq!(error, "image_unavailable:pull access denied for example/agent");
    assert!(removed.load(Ordering::SeqCst));
}

// PAB-FR-BIGE: a launcher that refuses the image gives its message.
#[test]
fn a_refused_start_is_image_unavailable() {
    let error =
        verify(&remote_connector(), &AcpEndpoint::Stdio { spec: stdio_spec() }, None).unwrap_err();
    assert_eq!(error, "image_unavailable:no runtime");
}

// PAB-FR-CNTI: an agent that speaks another version is refused, and one
// that answers with something else is a protocol error.
#[test]
fn a_wrong_answer_is_typed() {
    let other_version = PipeLauncher::new(|message| {
        vec![json!({ "jsonrpc": "2.0", "id": message["id"], "result": { "protocolVersion": 7 } })]
    });
    let connector = TransportConnector { launcher: Box::new(other_version) };
    let error = verify(&connector, &AcpEndpoint::Stdio { spec: stdio_spec() }, None).unwrap_err();
    assert_eq!(error, "protocol_version_unsupported");

    let garbage = PipeLauncher::new(|message| {
        vec![json!({ "jsonrpc": "2.0", "id": message["id"], "result": "hello" })]
    });
    let connector = TransportConnector { launcher: Box::new(garbage) };
    let error = verify(&connector, &AcpEndpoint::Stdio { spec: stdio_spec() }, None).unwrap_err();
    assert_eq!(error, "protocol_error");
}
