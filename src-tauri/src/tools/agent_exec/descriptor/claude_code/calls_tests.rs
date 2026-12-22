use serde_json::json;

use super::super::super::call::LIMIT_DETAIL_TEXT;
use super::*;

/// The parts of a line, with nothing to mask.
fn parts(line: &str) -> Option<Vec<ActivityPart>> {
    super::parts(line, &|text| text.to_string())
}

fn read(event: Value) -> Vec<ActivityPart> {
    parts(&event.to_string()).expect("a line with parts")
}

fn one(event: Value) -> ActivityPart {
    let mut parts = read(event);
    assert_eq!(parts.len(), 1);
    parts.remove(0)
}

fn uses(name: &str, input: Value) -> CallFacts {
    one(assistant(json!([{ "type": "tool_use", "id": "toolu_1", "name": name, "input": input }])))
        .call
        .expect("a call")
}

fn assistant(content: Value) -> Value {
    json!({ "type": "assistant", "message": { "content": content }, "parent_tool_use_id": null })
}

fn result(content: Value, is_error: Value, tool_use_result: Value) -> Value {
    json!({
        "type": "user",
        "message": { "content": [{
            "type": "tool_result", "tool_use_id": "toolu_1", "content": content, "is_error": is_error,
        }] },
        "parent_tool_use_id": null,
        "tool_use_result": tool_use_result,
    })
}

/// CCP-FR-TVTX: a `tool_use` block starts a call with its title, its target
/// and its whole command.
#[test]
fn a_tool_use_starts_a_call() {
    let part = one(assistant(json!([{
        "type": "tool_use", "id": "toolu_1", "name": "Bash",
        "input": { "command": "cd /work && pnpm test\necho done", "description": "Run the tests" },
    }])));
    assert_eq!(part.kind, ActivityKind::ToolCall);
    let call = part.call.expect("a call");
    assert_eq!((call.id.as_str(), call.event), ("toolu_1", CallEvent::Started));
    assert_eq!(call.tool.as_deref(), Some("Bash"));
    assert_eq!(call.title.as_deref(), Some("Run the tests"));
    assert_eq!(call.target.as_deref(), Some("pnpm test echo done"), "one line");
    assert!(call.shell && !call.protocol);
    let input = part.detail.expect("a detail").input.expect("an input");
    assert_eq!(input.text, "cd /work && pnpm test\necho done", "the command is whole");
}

/// CCP-FR-TVTX: where the target of each tool stands.
#[test]
fn a_call_names_what_it_is_about() {
    for (name, input, target) in [
        ("Read", json!({ "file_path": "/w/a.rs", "limit": 3 }), Some("/w/a.rs")),
        ("Grep", json!({ "pattern": "fn main", "path": "src" }), Some("fn main")),
        (
            "WebFetch",
            json!({ "url": "https://example.com", "prompt": "Sum up" }),
            Some("https://example.com"),
        ),
        ("Agent", json!({ "subagent_type": "Explore", "prompt": "Find it" }), Some("Explore")),
        ("Monitor", json!({}), None),
        ("Bash", json!({ "command": "" }), None),
    ] {
        let call = uses(name, input);
        assert_eq!(call.target.as_deref(), target, "{name}");
        assert_eq!(call.title, None, "{name} has no description");
        assert_eq!(call.shell, name == "Bash");
    }
    let served = uses("mcp__synthesis__escalate_to_user", json!({ "questions": [] }));
    assert_eq!(served.tool.as_deref(), Some("MCP"));
    assert_eq!(served.target.as_deref(), Some("synthesis.escalate_to_user"));
    assert!(!served.protocol, "a question to the author is work of the task");
}

/// CCP-FR-JYEX: the calls that are no work of the task.
#[test]
fn the_calls_of_the_protocol_are_marked() {
    for (name, marked) in [
        ("mcp__synthesis__update_milestones", true),
        ("mcp__synthesis__read_milestones", true),
        ("ToolSearch", true),
        ("StructuredOutput", true),
        ("mcp__synthesis__read_decisions", false),
        ("mcp__other__update_milestones", false),
        ("WebSearch", false),
    ] {
        assert_eq!(uses(name, json!({ "query": "x" })).protocol, marked, "{name}");
    }
}

/// CCP-FR-TJHN: a failed `Bash` result names its exit status in its first line.
#[test]
fn a_result_ends_its_call_with_its_outcome() {
    let failed = one(result(json!("Exit code 101\nFAILED one test"), json!(true), json!("Error")));
    let call = failed.call.expect("a call");
    assert_eq!((call.event, call.outcome), (CallEvent::Ended, Some(CallOutcome::Failed)));
    assert_eq!(call.exit_code, Some(101));
    let output = failed.detail.expect("a detail").output.expect("an output");
    assert!(output.text.ends_with("FAILED one test"));

    // A failure that is no exit status, and an output that only quotes one.
    let refused = one(result(json!("<tool_use_error>Blocked"), json!(true), json!(null)));
    assert_eq!(refused.call.expect("a call").exit_code, None);
    let quoted = one(result(json!("Exit code 1"), json!(false), json!({ "stdout": "" })));
    let quoted = quoted.call.expect("a call");
    assert_eq!((quoted.outcome, quoted.exit_code), (Some(CallOutcome::Ok), None));

    // Most tools give no `is_error` at all, and some give blocks.
    let blocks = json!([{ "type": "text", "text": "one" }, { "type": "image" }, { "type": "text", "text": "two" }]);
    let read = one(result(blocks, json!(null), json!(null)));
    assert_eq!(read.call.expect("a call").outcome, Some(CallOutcome::Ok));
    assert_eq!(read.detail.expect("a detail").output.expect("an output").text, "one\n[image]\ntwo");
}

/// CCP-FR-JREQ: a call that goes on in the background does not end with its
/// first answer. Its notification settles it.
#[test]
fn a_background_call_ends_with_its_notification() {
    let task = |subtype: &str, more: Value| {
        let mut event = json!({ "type": "system", "subtype": subtype, "tool_use_id": "toolu_1" });
        event.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        event
    };
    let moved = one(task("task_started", json!({ "is_backgrounded": true })));
    assert_eq!(moved.kind, ActivityKind::Diagnostic);
    assert_eq!(moved.call.expect("a call").event, CallEvent::Backgrounded);
    assert_eq!(parts(&task("task_started", json!({ "is_backgrounded": false })).to_string()), None);
    assert_eq!(parts(&task("task_progress", json!({})).to_string()), None);

    for answer in [json!({ "isAsync": true }), json!({ "backgroundTaskId": "b1", "stdout": "" })] {
        let call = one(result(json!("started"), json!(false), answer)).call.expect("a call");
        assert_eq!((call.event, call.outcome), (CallEvent::Backgrounded, None));
    }

    for (status, outcome) in [
        ("completed", CallOutcome::Ok),
        ("failed", CallOutcome::Failed),
        ("stopped", CallOutcome::Stopped),
    ] {
        let call =
            one(task("task_notification", json!({ "status": status }))).call.expect("a call");
        assert_eq!((call.event, call.outcome), (CallEvent::Settled, Some(outcome)));
    }
    let nameless = json!({ "type": "system", "subtype": "task_notification", "status": "stopped" });
    assert_eq!(parts(&nameless.to_string()), None);
}

/// CCP-FR-QEMZ: the patch and the line counts of an edit, from the result where
/// it holds hunks, and from the input otherwise.
#[test]
fn an_edit_names_its_lines() {
    let started = one(assistant(json!([{
        "type": "tool_use", "id": "toolu_1", "name": "Edit",
        "input": { "file_path": "/w/a.rs", "old_string": "one\ntwo", "new_string": "one\n2\n3" },
    }])));
    let call = started.call.expect("a call");
    assert_eq!((call.added, call.removed), (Some(2), Some(1)));
    assert!(started.detail.expect("a detail").patch.is_some());

    let everywhere =
        uses("Edit", json!({ "old_string": "a", "new_string": "b", "replace_all": true }));
    assert_eq!((everywhere.added, everywhere.removed), (None, None), "it is not known how many");
    let written = uses("Write", json!({ "file_path": "a", "content": "x\ny" }));
    assert_eq!((written.added, written.removed), (None, None), "the file can have been there");

    let hunks = json!({ "structuredPatch": [{
        "oldStart": 10, "oldLines": 2, "newStart": 10, "newLines": 2,
        "lines": [" same", "-old", "+new", "\\ No newline at end of file"],
    }] });
    let ended = one(result(json!("updated"), json!(null), hunks));
    let call = ended.call.expect("a call");
    assert_eq!((call.added, call.removed), (Some(1), Some(1)));
    let lines = ended.detail.expect("a detail").patch.expect("a patch").lines;
    let read: Vec<_> = lines.iter().map(|l| (l.old, l.new, l.text.as_str())).collect();
    assert_eq!(
        read,
        [
            (None, None, "@@ -10,2 +10,2 @@"),
            (Some(10), Some(10), "same"),
            (Some(11), None, "old"),
            (None, Some(11), "new"),
        ]
    );

    let created = json!({ "type": "create", "content": "a\nb\n", "structuredPatch": [] });
    let created = one(result(json!("created"), json!(null), created)).call.expect("a call");
    assert_eq!((created.added, created.removed), (Some(2), Some(0)));
}

/// EAC-FR-XVPD: each block is a part of its own, in order, with the call that
/// started the subagent.
#[test]
fn each_block_of_an_event_is_one_part() {
    let mut event = assistant(json!([
        { "type": "text", "text": "Two checks." },
        { "type": "tool_use", "id": "a", "name": "Bash", "input": { "command": "one" } },
        { "type": "tool_use", "id": "b", "name": "Bash", "input": { "command": "two" } },
        { "type": "novel" },
    ]));
    event["parent_tool_use_id"] = json!("toolu_agent");
    let parts = read(event);
    let kinds: Vec<_> = parts.iter().map(|part| part.kind).collect();
    use ActivityKind::*;
    assert_eq!(kinds, [Message, ToolCall, ToolCall, Unrecognized]);
    assert!(parts.iter().all(|part| part.parent_call_id.as_deref() == Some("toolu_agent")));
    assert_eq!(parts[2].call.as_ref().map(|call| call.id.as_str()), Some("b"));
}

/// CCP-FR-JYEX: a text of a `user` event is not a message of the agent.
#[test]
fn a_text_of_a_user_event_is_a_diagnostic() {
    let event = json!({ "type": "user", "message": { "content": [{ "type": "text", "text": "Find it" }] } });
    assert_eq!(one(event).kind, ActivityKind::Diagnostic);
}

/// EAC-FR-CNAK: an output over the bound keeps both of its ends.
#[test]
fn a_long_output_keeps_what_failed_at_its_end() {
    let long = format!("{}\nFAIL last", "x".repeat(LIMIT_DETAIL_TEXT));
    let output = one(result(json!(long), json!(null), json!(null))).detail.unwrap().output.unwrap();
    assert!(output.cut && output.text.ends_with("FAIL last"));
}

/// CCP-FR-27: a line that names no block and no call has no part of its own.
#[test]
fn a_line_with_no_call_is_read_as_it_always_was() {
    for line in [
        "not json",
        "{}",
        r#"{"type":"result","subtype":"success"}"#,
        r#"{"type":"tool_progress","tool_use_id":"x","heartbeat":true}"#,
        r#"{"type":"assistant","message":{"content":"text"}}"#,
        r#"{"type":"system","subtype":"init"}"#,
    ] {
        assert_eq!(parts(line), None, "{line}");
    }
}
