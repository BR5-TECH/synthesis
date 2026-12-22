use serde_json::json;

use super::*;

/// The parts of a line, with nothing to mask.
fn parts(line: &str) -> Option<Vec<ActivityPart>> {
    super::parts(line, &|text| text.to_string())
}

fn item(event: &str, item: Value) -> Vec<ActivityPart> {
    parts(&json!({ "type": event, "item": item }).to_string()).expect("a line with parts")
}

fn call(event: &str, of: Value) -> (CallFacts, CallDetail) {
    let part = item(event, of).remove(0);
    (part.call.expect("a call"), part.detail.unwrap_or_default())
}

/// CDX-FR-RXWF, CDX-FR-VGBS: a command starts and ends with the ID of its item,
/// and the item holds its exit status and its output.
#[test]
fn a_command_starts_and_ends_with_its_item() {
    let command = "/bin/zsh -lc 'ls no-such-dir .'";
    let (started, detail) = call(
        "item.started",
        json!({ "id": "item_2", "type": "command_execution", "command": command,
                "aggregated_output": "", "exit_code": null, "status": "in_progress" }),
    );
    assert_eq!((started.id.as_str(), started.event), ("item_2", CallEvent::Started));
    assert_eq!(started.target.as_deref(), Some("ls no-such-dir ."));
    assert_eq!((started.outcome, started.exit_code, started.title), (None, None, None));
    assert!(started.shell);
    assert_eq!(detail.output, None, "nothing came back yet");

    let (ended, detail) = call(
        "item.completed",
        json!({ "id": "item_2", "type": "command_execution", "command": command,
                "aggregated_output": "ls: no-such-dir\n", "exit_code": 1, "status": "failed" }),
    );
    assert_eq!((ended.event, ended.outcome), (CallEvent::Ended, Some(CallOutcome::Failed)));
    assert_eq!(ended.exit_code, Some(1));
    assert_eq!(detail.output.expect("an output").text, "ls: no-such-dir\n");

    let (fine, _) = call(
        "item.completed",
        json!({ "id": "item_3", "type": "command_execution", "command": "true", "exit_code": 0, "status": "completed" }),
    );
    assert_eq!((fine.outcome, fine.exit_code), (Some(CallOutcome::Ok), Some(0)));
}

/// CDX-FR-VGBS: the shell wrapper is no part of the command.
#[test]
fn the_shell_wrapper_is_left_out() {
    for (command, shown) in [
        ("/bin/zsh -lc false", "false"),
        ("bash -lc 'echo '\"'\"'hi'\"'\"''", "echo 'hi'"),
        ("bash -lc 'echo '\\''hi'\\'''", "echo 'hi'"),
        ("/bin/bash -lc \"echo \\\"$HOME\\\" \\n\"", "echo \"$HOME\" \\n"),
        ("cargo test", "cargo test"),
        ("ssh -lc 'x'", "ssh -lc 'x'"),
        ("bash -lc '", "'"),
    ] {
        assert_eq!(unwrapped(command), shown, "{command}");
    }
}

/// CDX-FR-BJOB: a file change names its paths, and no line.
#[test]
fn a_file_change_names_its_paths() {
    let (change, detail) = call(
        "item.completed",
        json!({ "id": "item_4", "type": "file_change", "status": "completed", "changes": [
            { "path": "/w/new.txt", "kind": "add" }, { "path": "/w/notes.txt", "kind": "update" },
        ] }),
    );
    assert_eq!(change.tool.as_deref(), Some("Edit"));
    assert_eq!(change.target.as_deref(), Some("/w/new.txt and 1 more"));
    assert_eq!((change.added, change.removed), (None, None));
    assert_eq!(detail.input.expect("the paths").text, "add /w/new.txt\nupdate /w/notes.txt");
    assert_eq!(detail.patch, None);

    let (refused, _) = call(
        "item.completed",
        json!({ "id": "item_5", "type": "file_change", "status": "failed", "changes": [] }),
    );
    assert_eq!((refused.outcome, refused.target), (Some(CallOutcome::Failed), None));
}

/// CDX-FR-RXWF, CDX-FR-FSCK: a served tool, and the milestone tool among them.
#[test]
fn a_served_tool_is_a_call() {
    let mcp = |tool: &str, more: Value| {
        let mut of =
            json!({ "id": "item_6", "type": "mcp_tool_call", "server": "synthesis", "tool": tool });
        of.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        call("item.completed", of)
    };
    let result = json!({ "arguments": { "a": 1 }, "error": null,
                         "result": { "content": [{ "type": "text", "text": "stored" }] } });
    let (asked, detail) = mcp("escalate_to_user", result.clone());
    assert_eq!(asked.target.as_deref(), Some("synthesis.escalate_to_user"));
    assert!(!asked.protocol);
    assert_eq!(asked.outcome, Some(CallOutcome::Ok));
    assert_eq!(detail.output.expect("an output").text, "stored");
    assert!(mcp("update_milestones", result.clone()).0.protocol);
    assert!(mcp("read_milestones", result.clone()).0.protocol);
    let mut other = result;
    other["server"] = json!("other");
    assert!(!mcp("update_milestones", other).0.protocol, "a tool of another server");
    assert_eq!(
        mcp("escalate_to_user", json!({ "status": "declined" })).0.outcome,
        Some(CallOutcome::Failed)
    );

    let (failed, detail) = mcp("escalate_to_user", json!({ "error": { "message": "no" } }));
    assert_eq!(failed.outcome, Some(CallOutcome::Failed));
    assert!(detail.output.expect("the error").text.contains("no"));
}

/// CDX-FR-RXWF: a search and a collaboration tool are calls.
#[test]
fn a_search_and_an_agent_are_calls() {
    let (search, _) =
        call("item.completed", json!({ "id": "a", "type": "web_search", "query": "tauri" }));
    assert_eq!(
        (search.tool.as_deref(), search.target.as_deref()),
        (Some("WebSearch"), Some("tauri"))
    );
    let agent =
        json!({ "id": "b", "type": "collab_tool_call", "tool": "wait", "receiver_thread_ids": [] });
    let (agent, _) = call("item.completed", agent);
    assert_eq!((agent.tool.as_deref(), agent.target.as_deref()), (Some("Agent"), Some("wait")));
}

/// CDX-FR-FSCK, CDX-FR-28: the wrapper is a diagnostic. An update, and a
/// message that is not complete, give the durable sink nothing.
#[test]
fn what_is_no_call_makes_none() {
    let wrapper =
        item("item.started", json!({ "id": "item_1", "type": "tool_call", "tool": "exec" }));
    assert_eq!((wrapper[0].kind, wrapper[0].call.is_none()), (ActivityKind::Diagnostic, true));

    let running =
        json!({ "id": "c", "type": "command_execution", "command": "x", "status": "in_progress" });
    assert!(item("item.updated", running).is_empty());
    let message = json!({ "id": "d", "type": "agent_message", "text": "One.\nTwo." });
    assert!(item("item.updated", message.clone()).is_empty());
    let message = item("item.completed", message).remove(0);
    assert_eq!(
        (message.kind, message.text.as_deref()),
        (ActivityKind::Message, Some("One.\nTwo."))
    );

    for line in [
        "{}",
        "x",
        r#"{"type":"turn.started"}"#,
        r#"{"type":"item.completed","item":{"id":"e","type":"todo_list"}}"#,
    ] {
        assert_eq!(parts(line), None, "{line}");
    }
}

/// EAC-FR-29: a secret that the quotes of a shell split shows whole once they
/// are gone, and it is masked then.
#[test]
fn a_secret_that_shell_quotes_split_is_masked() {
    let mask = |text: &str| text.replace("ab'cd-secret", "***");
    let line = json!({ "type": "item.completed", "item": {
        "id": "a", "type": "command_execution", "status": "completed", "exit_code": 0,
        "command": "bash -lc 'echo ab'\\''cd-secret'",
    } });
    let part = super::parts(&line.to_string(), &mask).expect("parts").remove(0);
    assert_eq!(part.call.expect("a call").target.as_deref(), Some("echo ***"));
    assert_eq!(part.detail.expect("a detail").input.expect("an input").text, "echo ***");
}
