//! EAC-FR-PSOV, EAC-FR-RIUD: a sandbox launch reaches the agent MCP endpoint
//! through the sandbox gateway, on the one port the VM boots with.

use super::*;

// EAC-FR-PSOV, EAC-FR-RIUD, EAC-FR-UEFI: a sandbox launch names the host alias
// of the VM in its MCP attachment, and the port of the endpoint is part of what
// the VM boots with.
#[test]
fn a_sandbox_launch_reaches_the_endpoint_through_the_gateway() {
    let harness = harness_for("claude_code");
    let sandbox = RecordingSandbox::replying(&valid_claude_stdout());
    launch(
        &harness,
        RecordingRuntime::replying(""),
        sandbox.clone(),
        microsandbox(),
        scope(),
        TurnKind::Work,
    )
    .expect("runs");
    let port = crate::agent_mcp::agent_mcp_endpoint().expect("the endpoint").port();
    assert_eq!(sandbox.only_boot().network.served_port, Some(port));
    let process = sandbox.only_process();
    let at = process.vendor_args.iter().position(|a| a == "--mcp-config").expect("attached");
    let config: serde_json::Value = serde_json::from_str(&process.vendor_args[at + 1]).unwrap();
    assert_eq!(
        config["mcpServers"]["synthesis"]["url"],
        format!("http://host.microsandbox.internal:{port}/mcp")
    );
    assert!(process.env.contains_key(crate::agent_mcp::TOKEN_ENV));
}
