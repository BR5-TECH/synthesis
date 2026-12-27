use super::*;

/// One entry of each measured shape, as Mistral Vibe 3.2.9 wrote them.
const TURN: &str = include_str!("../../tests/fixtures/mistral_vibe/turn.jsonl");

fn part_of(line: &str) -> Option<ActivityPart> {
    parts(line, &|text| text.to_string()).map(|mut parts| parts.remove(0))
}

/// The call of the measured entry whose tool is `tool`.
fn measured(tool: &str) -> ActivityPart {
    let name = format!("\"toolName\":\"{tool}\"");
    part_of(TURN.lines().find(|line| line.contains(&name)).expect(tool)).expect(tool)
}

// MVC-FR-FIUS, MVC-FR-IRSG, MVC-FR-YKSE, MVC-FR-GVII, EAC-FR-XVPD: each measured
// call has its name, its target, its end, and the marks that a reader needs.
#[test]
fn each_measured_call_is_read() {
    use CallOutcome::{Failed, Ok};
    for (tool, name, target, outcome, kind, protocol) in [
        ("file_system.bash", "Shell", "echo hi; exit 3", Failed, ActivityKind::Command, false),
        ("file_system.edit", "Edit", "/workspace/a.txt", Ok, ActivityKind::FileChange, false),
        ("file_system.write_file", "Write", "/workspace/b.txt", Failed, ActivityKind::Error, false),
        (
            "mcp_synthesis.update_milestones",
            "MCP",
            "synthesis.update_milestones",
            Failed,
            ActivityKind::Error,
            true,
        ),
        ("agents.spawn", "Agent", "Say X", Ok, ActivityKind::ToolCall, false),
    ] {
        let part = measured(tool);
        let call = part.call.expect(tool);
        assert_eq!((call.tool.as_deref(), call.target.as_deref()), (Some(name), Some(target)));
        assert_eq!((call.event, call.outcome), (CallEvent::Ended, Some(outcome)), "{tool}");
        assert_eq!((part.kind, call.protocol), (kind, protocol), "{tool}");
        assert_eq!(call.shell, tool == "file_system.bash", "{tool}");
        assert!(call.id.starts_with("effect-"), "{tool}: {}", call.id);
    }
}

// MVC-FR-IRSG: a shell call has the description of the agent and both streams, and a call that
// the CLI cancelled says why.
#[test]
fn a_call_carries_its_texts() {
    let shell = measured("file_system.bash");
    assert_eq!(shell.call.expect("a call").title.as_deref(), Some("Say hi"));
    assert_eq!(shell.detail.expect("texts").output.expect("an output").text, "hi\n");

    let line = r#"{"type":"effect","id":"e","detail":{"kind":"shell","toolName":"file_system.bash",
        "input":{"command":"cd /w && make"}},"state":{"status":"completed","outputText":"",
        "output":{"stdout":"out","stderr":"err"},"display":{"success":true}}}"#;
    let part = part_of(&line.replace('\n', "")).expect("a call");
    assert_eq!(part.summary, "$ make");
    assert_eq!(part.detail.expect("texts").output.expect("an output").text, "out\nerr");

    let served = measured("mcp_synthesis.update_milestones").detail.expect("texts");
    assert!(served.output.expect("why").text.contains("whole time budget of 60000 ms"));
    assert!(served.input.expect("arguments").text.contains("milestones"));
}

// MVC-FR-BFCD: an edit has its change with line numbers, and several places stand apart.
#[test]
fn an_edit_carries_its_change() {
    let edit = measured("file_system.edit");
    let call = edit.call.expect("a call");
    assert_eq!((call.added, call.removed), (Some(1), Some(1)));
    let lines = edit.detail.and_then(|detail| detail.patch).expect("a patch").lines;
    let read: Vec<_> = lines.iter().map(|l| (l.kind, l.old, l.new, l.text.as_str())).collect();
    assert_eq!(
        read,
        [(PatchLineKind::Del, Some(1), None, "hello"), (PatchLineKind::Add, None, Some(1), "bye"),]
    );

    let line = r#"{"type":"effect","id":"e","detail":{"kind":"file_edit","toolName":"file_system.edit","input":{"filePath":"/w/a"}},"state":{"status":"completed","output":{"occurrences":[{"startLine":3,"newStartLine":3,"oldText":"a","newText":"b"},{"oldText":"a","newText":"b"}]}}}"#;
    let patch = part_of(line).and_then(|part| part.detail).and_then(|d| d.patch).expect("a patch");
    let hunks: Vec<_> = patch
        .lines
        .iter()
        .filter(|line| line.kind == PatchLineKind::Hunk)
        .map(|line| line.text.as_str())
        .collect();
    assert_eq!(hunks, ["@@ -3 +3 @@", "@@ -? +? @@"]);
}

// EAC-FR-29: a text that shows a secret only after its escapes are gone is masked.
#[test]
fn the_decoded_texts_are_masked() {
    let line = r#"{"type":"effect","id":"e","detail":{"kind":"shell","toolName":"file_system.bash","input":{"command":"echo sec\u0072et"}},"state":{"status":"completed"}}"#;
    let part = parts(line, &|text| text.replace("secret", "…")).expect("parts").remove(0);
    assert_eq!(part.call.expect("a call").target.as_deref(), Some("echo …"));
    assert!(!part.summary.contains("secret"));
}

// MVC-FR-BFCD, MVC-FR-YKSE: a call of each other kind has its name, its target, and its end.
#[test]
fn each_kind_of_call_has_a_name_and_a_target() {
    use CallOutcome::{Ok, Stopped};
    let entry = |kind: &str, tool: &str, input: &str, status: &str| {
        format!(
            r#"{{"type":"effect","id":"e","detail":{{"kind":"{kind}","toolName":"{tool}","input":{input}}},"state":{{"status":"{status}"}}}}"#
        )
    };
    for (kind, tool, input, status, name, target, outcome, protocol) in [
        (
            "file_read",
            "file_system.read_file",
            r#"{"filePath":"/w/a"}"#,
            "completed",
            "Read",
            Some("/w/a"),
            Ok,
            false,
        ),
        ("file_search", "x", r#"{"pattern":"fn"}"#, "completed", "Search", Some("fn"), Ok, false),
        ("web_search", "x", r#"{"query":"q"}"#, "completed", "WebSearch", Some("q"), Ok, false),
        (
            "web_fetch",
            "x",
            r#"{"url":"https://a"}"#,
            "cancelled",
            "WebFetch",
            Some("https://a"),
            Stopped,
            false,
        ),
        (
            "process",
            "process.start",
            r#"{"command":"serve"}"#,
            "completed",
            "Process",
            Some("serve"),
            Ok,
            false,
        ),
        (
            "process",
            "process.list",
            "{}",
            "skipped",
            "Process",
            Some("process.list"),
            Stopped,
            false,
        ),
        (
            "tool",
            "mcp_synthesis.read_milestones",
            "{}",
            "completed",
            "MCP",
            Some("synthesis.read_milestones"),
            Ok,
            true,
        ),
        (
            "tool",
            "search_tool_functions",
            "{}",
            "completed",
            "search_tool_functions",
            None,
            Ok,
            true,
        ),
        ("tool", "vibe.todo", "{}", "completed", "vibe.todo", None, Ok, false),
    ] {
        let call =
            part_of(&entry(kind, tool, input, status)).and_then(|part| part.call).expect(tool);
        assert_eq!((call.tool.as_deref(), call.target.as_deref()), (Some(name), target), "{tool}");
        assert_eq!((call.outcome, call.protocol), (Some(outcome), protocol), "{tool}");
    }
    let written = entry("file_write", "x", r#"{"filePath":"/w/a","content":"new"}"#, "completed");
    let part = part_of(&written).expect("a call");
    assert_eq!(part.kind, ActivityKind::FileChange);
    assert_eq!(part.call.expect("a call").added, None, "it can replace a file");
    assert!(part.detail.and_then(|detail| detail.patch).is_some());
}
