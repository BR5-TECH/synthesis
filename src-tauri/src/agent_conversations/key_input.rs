//! The key input of a tool call (CVL-FR-DUUO, CVL-FR-IQZS).
//!
//! The one argument that identifies a call, so that a surface can show what the
//! agent searched for or read. It goes into the turn record alone: no log
//! record carries it (AGC-FR-SEZK).

/// CVL-FR-IQZS: the longest key input a report carries, in characters.
pub(super) const KEY_INPUT_MAX_CHARS: usize = 200;

/// CVL-FR-DUUO: the arguments that identify a call of each tool, in the order
/// they are tried. A tool that this table does not name has no key input.
///
/// The tools carry their current names (PVC-FR-RWDM). `task_id`,
/// `draft_id`, and their camelCase forms are the aliases of `task_id` that
/// `read_task` and `measure_document` still accept (PVC-FR-SQAF).
fn key_arguments(tool: &str) -> &'static [&'static str] {
    match tool {
        "search_specifications"
        | "search_tasks"
        | "search_notes"
        | "search_documents"
        | "search_skills"
        | "search_tickets" => &["query"],
        "read_file" | "create_document" => &["path"],
        "measure_document" => &["path", "task_id", "change_id", "draft_id", "changeId", "draftId"],
        "read_task" => &["task_id", "change_id", "draft_id", "changeId", "draftId"],
        "get_document" => &["id"],
        "view_image" => &["image"],
        "load_skill" | "propose_new_task" => &["name"],
        // MRT-FR-NFTM.
        "remember" => &["title"],
        "recall" => &["query"],
        "confirm_memory" | "forget" => &["id"],
        "read_discussion" => &["discussion_id"],
        "propose_task_edits" | "propose_prompt_changes" | "propose_diagram_changes" => &["path"],
        // AGC-FR-HVQD: the tool list shows what Meta asked its advisors.
        super::advisors::ADVISORS_TOOL_NAME => &["brief"],
        crate::tools::web_search::ENTRY_TYPE | crate::tools::web_search::ANTHROPIC_NAME => {
            &["query"]
        }
        crate::tools::web_fetch::ENTRY_TYPE => &["url"],
        _ => &[],
    }
}

/// CVL-FR-DUUO: the key input of a call of `tool` with these arguments, or
/// `None` where the tool has none or the argument is absent, empty, or not text.
pub(super) fn key_input_of(tool: &str, arguments: &serde_json::Value) -> Option<String> {
    // CVL-FR-FWZZ: an MCP tool names its server and its tool, and no argument.
    if tool.starts_with(crate::mcp::tool::NAME_PREFIX) {
        return crate::mcp::tool::key_input_for(tool).map(|value| cut_key_input(&value));
    }
    // DLT-FR-TBFB: a delegation shows who it gave a task to.
    if tool == super::delegate_tool::DELEGATE_TOOL_NAME {
        let agents: Vec<&str> = arguments
            .get("tasks")?
            .as_array()?
            .iter()
            // DLG-FR-IBEU: a task with no agent goes to a copy of the caller.
            .map(|task| task.get("agent").and_then(serde_json::Value::as_str).unwrap_or("copy"))
            .collect();
        return (!agents.is_empty()).then(|| cut_key_input(&agents.join(", ")));
    }
    // RAT-FR-EWIR: work for remote agents shows which agents it names.
    if tool == super::remote_tool::REMOTE_TOOL_NAME {
        let agents: Vec<&str> = arguments
            .get("tasks")?
            .as_array()?
            .iter()
            .filter_map(|task| task.get("agent").and_then(serde_json::Value::as_str))
            .collect();
        return (!agents.is_empty()).then(|| cut_key_input(&agents.join(", ")));
    }
    key_arguments(tool)
        .iter()
        .filter_map(|name| arguments.get(*name).and_then(serde_json::Value::as_str))
        .map(str::trim)
        // The path that the tool made, which the Dashboard opens (DSH-FR-VJQK).
        .map(|value| match tool == crate::tools::create_document::NAME {
            true => value.trim_start_matches("./"),
            false => value,
        })
        .find(|value| !value.is_empty())
        // MEM-FR-ZSLS: the refused title of an entry goes into no record.
        .filter(|value| {
            tool != crate::tools::memory_tools::REMEMBER
                || !crate::agent_memory::text::looks_like_credential(value)
        })
        .map(cut_key_input)
}

/// CVL-FR-DUUO: the same, for a provider-native call, whose arguments the
/// provider reports as JSON text. Text that is not a JSON object has no key
/// input.
pub(super) fn native_key_input_of(tool: &str, arguments: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(arguments).ok()?;
    key_input_of(tool, &value)
}

/// CVL-FR-IQZS: cut a trimmed value at 200 characters, counted by character. A
/// cut value ends in `…`.
pub(super) fn cut_key_input(value: &str) -> String {
    let value = value.trim();
    if value.chars().count() <= KEY_INPUT_MAX_CHARS {
        return value.to_string();
    }
    let mut cut: String = value.chars().take(KEY_INPUT_MAX_CHARS - 1).collect();
    cut.push('…');
    cut
}

#[cfg(test)]
mod tests {
    use super::*;

    // CVL-FR-DUUO: each tool of the table gives the argument the table names.
    #[test]
    fn each_tool_gives_the_argument_that_identifies_its_call() {
        let cases = [
            ("search_specifications", serde_json::json!({ "query": "tabs", "limit": 3 }), "tabs"),
            ("search_tasks", serde_json::json!({ "query": "changes" }), "changes"),
            ("search_tickets", serde_json::json!({ "query": "export" }), "export"),
            ("search_notes", serde_json::json!({ "query": "notes" }), "notes"),
            ("search_documents", serde_json::json!({ "query": "docs" }), "docs"),
            ("search_skills", serde_json::json!({ "query": "skills" }), "skills"),
            // WST-FR-IZIW
            ("web_search", serde_json::json!({ "query": "push" }), "push"),
            ("read_file", serde_json::json!({ "path": "src/a.rs" }), "src/a.rs"),
            ("create_document", serde_json::json!({ "path": "./docs/HLD.md" }), "docs/HLD.md"),
            ("measure_document", serde_json::json!({ "path": "doc.md" }), "doc.md"),
            ("measure_document", serde_json::json!({ "task_id": "d-0" }), "d-0"),
            ("measure_document", serde_json::json!({ "change_id": "d-1" }), "d-1"),
            ("measure_document", serde_json::json!({ "task_id": "d-3" }), "d-3"),
            ("read_task", serde_json::json!({ "change_id": "d-2" }), "d-2"),
            ("read_task", serde_json::json!({ "task_id": "d-4" }), "d-4"),
            ("read_task", serde_json::json!({ "changeId": "d-5" }), "d-5"),
            ("measure_document", serde_json::json!({ "draftId": "d-6" }), "d-6"),
            ("get_document", serde_json::json!({ "id": "doc-9" }), "doc-9"),
            ("load_skill", serde_json::json!({ "name": "engineer" }), "engineer"),
            ("propose_task_edits", serde_json::json!({ "path": "p.md" }), "p.md"),
            ("propose_new_task", serde_json::json!({ "name": "split" }), "split"),
            ("propose_prompt_changes", serde_json::json!({ "path": "q.md" }), "q.md"),
            // MRT-FR-NFTM.
            ("remember", serde_json::json!({ "title": "Editor", "body": "Zed." }), "Editor"),
            ("recall", serde_json::json!({ "query": "editor" }), "editor"),
            ("confirm_memory", serde_json::json!({ "id": "m1" }), "m1"),
            ("forget", serde_json::json!({ "id": "m2", "reason": "wrong" }), "m2"),
            ("read_discussion", serde_json::json!({ "discussion_id": "d1" }), "d1"),
            // DLT-FR-TBFB.
            (
                "delegate_tasks",
                serde_json::json!({ "tasks": [{ "title": "a" }, { "agent": "sec" }] }),
                "copy, sec",
            ),
        ];
        for (tool, arguments, expected) in cases {
            assert_eq!(key_input_of(tool, &arguments).as_deref(), Some(expected), "{tool}");
        }
        assert_eq!(
            native_key_input_of("openrouter:web_search", r#"{"query":"rust 1.95"}"#).as_deref(),
            Some("rust 1.95"),
        );
        assert_eq!(
            native_key_input_of("openrouter:web_fetch", r#"{"url":"https://example.com/a"}"#)
                .as_deref(),
            Some("https://example.com/a"),
        );
    }

    // CVL-FR-DUUO, AGC-FR-HVQD: a call of the advisors tool names the brief
    // that Meta gave.
    #[test]
    fn an_advisors_call_names_its_brief() {
        let args = serde_json::json!({ "brief": "  What is the risk?  " });
        assert_eq!(key_input_of("ask_advisors", &args).as_deref(), Some("What is the risk?"));
        assert_eq!(key_input_of("ask_advisors", &serde_json::json!({})), None);
    }

    // CVL-FR-DUUO: a tool the table does not name, and an argument that is
    // absent, empty, or not text, give no key input.
    #[test]
    fn a_call_with_nothing_to_identify_it_has_no_key_input() {
        assert_eq!(key_input_of("list_skills", &serde_json::json!({})), None);
        assert_eq!(key_input_of("ask_user_comment", &serde_json::json!({ "question": "q" })), None);
        assert_eq!(key_input_of("read_file", &serde_json::json!({})), None);
        assert_eq!(key_input_of("read_file", &serde_json::json!({ "path": "   " })), None);
        assert_eq!(key_input_of("read_file", &serde_json::json!({ "path": 7 })), None);
        // MEM-FR-ZSLS: the title of a refused entry goes into no record.
        let secret = serde_json::json!({ "title": "ghp_abcdefghijklmnop0123" });
        assert_eq!(key_input_of("remember", &secret), None);
        assert_eq!(native_key_input_of("openrouter:web_search", "not json"), None);
    }

    // CVL-FR-IQZS: the value is trimmed and cut at 200 characters, counted by
    // character, and a cut value ends in an ellipsis.
    #[test]
    fn a_long_key_input_is_cut_at_two_hundred_characters() {
        let exact = "é".repeat(KEY_INPUT_MAX_CHARS);
        assert_eq!(cut_key_input(&exact), exact);
        let long = format!("  {}  ", "ж".repeat(KEY_INPUT_MAX_CHARS + 50));
        let cut = cut_key_input(&long);
        assert_eq!(cut.chars().count(), KEY_INPUT_MAX_CHARS);
        assert!(cut.ends_with('…'));
        assert!(cut.starts_with('ж'));
        assert_eq!(
            key_input_of("search_notes", &serde_json::json!({ "query": "  padded  " })).as_deref(),
            Some("padded"),
        );
    }
}
