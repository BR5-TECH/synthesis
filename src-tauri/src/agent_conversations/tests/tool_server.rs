//! A turn and the MCP server of the application (CVL-FR-IULT, CVL-FR-RWWP,
//! CVL-FR-CHSF, CVL-FR-IDBZ).

use super::*;

// CVL-FR-IDBZ, AGC-FR-15: a turn whose tools are not available makes no model
// call, and the author can retry it.
#[test]
fn a_turn_with_no_tool_server_fails_before_its_first_model_call() {
    let h = Harness::new(vec![Ok("Never asked for.".to_string())]);
    h.app.manage(ToolServerDown);
    h.create_agent("arch", "");
    let (terminal, thread) = run_one(&h, "arch");
    assert_eq!(terminal.failure.as_deref(), Some(FAIL_TOOLS_UNAVAILABLE));
    assert!(terminal.retry_permitted);
    assert!(!is_repeated_automatically(FAIL_TOOLS_UNAVAILABLE));
    let turn = wait_for_record(&terminal.id, "agent turn ended");
    assert_eq!(require(&turn, "modelCalls"), "0");
    assert_eq!(folded(&h, "spec.md", &thread.id).comments.len(), 1, "nothing is appended");
}

// CVL-FR-RWWP, CVL-FR-CHSF, TLC-FR-ZGWH: a tool of the application is called through its MCP
// server, and a tool of a project's server and a tool that controls the loop are
// not.
#[test]
fn a_tool_of_the_application_goes_through_the_server() {
    let tool = |name: &str| {
        rig::tool::DynamicTool::new(
            rig::completion::message::ToolName::new(name).expect("a tool name"),
            "A tool.",
            serde_json::json!({ "type": "object", "properties": {} }),
            |_| {
                Box::pin(async {
                    // The server names its thread for the call.
                    let thread = std::thread::current().name().unwrap_or("none").to_string();
                    Ok(rig::tool::ToolOutput::text(thread))
                })
            },
        )
    };
    let tools = vec![tool("read_file"), tool("ask_advisors"), tool("mcp__tracker__find")];
    let (tools, server) =
        serve_turn_tools(tools, &["ask_advisors"], Vec::new(), std::sync::Arc::default());
    let h = Harness::new(vec![]);
    assert!(server.connect(h.app.handle(), &h.turns(), "t").is_ok(), "the server answers");
    let ran_on: Vec<bool> = tools
        .into_iter()
        .map(|tool| {
            let answer =
                tauri::async_runtime::block_on(
                    async move { tool.execute(serde_json::json!({})).await },
                );
            answer.expect("the tool answers").render() == "agent-mcp-call"
        })
        .collect();
    assert_eq!(ran_on, [true, false, false]);
}
