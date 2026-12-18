//! EAP-FR-PNWU: one `session/update` read as one activity.
//!
//! The reading is total: an update of a kind this build does not know is
//! `unrecognized`, and nothing is dropped (EAC-FR-33).

use serde_json::Value;

use super::super::descriptor::ActivityKind;

/// One update, read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct UpdateRead {
    pub kind: ActivityKind,
    pub summary: String,
    /// The text of an `agent_message_chunk`, which is part of the answer
    /// (EAP-FR-FKAI).
    pub message_text: Option<String>,
}

fn text_of(value: Option<&Value>) -> Option<&str> {
    value.and_then(Value::as_str).filter(|s| !s.is_empty())
}

/// The text of a content block: a `text` block's text, or the kind of any
/// other block.
fn content_text(content: Option<&Value>) -> String {
    let Some(content) = content else { return String::new() };
    if let Some(text) = text_of(content.get("text")) {
        return text.to_string();
    }
    match text_of(content.get("type")) {
        Some(kind) => format!("[{kind}]"),
        None => String::new(),
    }
}

/// A tool call's title, kind, and status on one line.
fn tool_summary(update: &Value) -> String {
    let title = text_of(update.get("title"));
    let kind = text_of(update.get("kind"));
    let status = text_of(update.get("status"));
    let id = text_of(update.get("toolCallId"));
    let mut parts: Vec<&str> = Vec::new();
    match title {
        Some(title) => parts.push(title),
        None => parts.extend(id),
    }
    parts.extend(kind);
    parts.extend(status);
    parts.join(" · ")
}

/// A plan's entries on one line.
fn plan_summary(update: &Value) -> String {
    let entries: Vec<&Value> = update
        .get("entries")
        .and_then(Value::as_array)
        .map(|a| a.iter().collect())
        .unwrap_or_default();
    let steps: Vec<String> = entries
        .iter()
        .map(|entry| {
            let content = text_of(entry.get("content")).unwrap_or("");
            match text_of(entry.get("status")) {
                Some(status) => format!("{content} ({status})"),
                None => content.to_string(),
            }
        })
        .collect();
    let noun = if steps.len() == 1 { "step" } else { "steps" };
    format!("{} {noun}: {}", steps.len(), steps.join("; "))
}

/// A usage update's numbers on one line.
fn usage_summary(update: &Value) -> String {
    let mut parts = Vec::new();
    for key in ["used", "size", "inputTokens", "outputTokens", "totalTokens"] {
        if let Some(value) = update.get(key).and_then(Value::as_u64) {
            parts.push(format!("{key} {value}"));
        }
    }
    if let Some(cost) = update.get("cost") {
        if let (Some(amount), Some(currency)) =
            (cost.get("amount").and_then(Value::as_f64), text_of(cost.get("currency")))
        {
            parts.push(format!("cost {amount} {currency}"));
        }
    }
    if parts.is_empty() {
        "usage".to_string()
    } else {
        parts.join(", ")
    }
}

/// EAP-FR-PNWU: the `params` of one `session/update`, read.
pub(super) fn read_update(params: &Value) -> UpdateRead {
    let update = params.get("update").unwrap_or(&Value::Null);
    let kind = text_of(update.get("sessionUpdate")).unwrap_or("");
    let (kind, summary, message_text) = match kind {
        "agent_message_chunk" => {
            let text = content_text(update.get("content"));
            let message = update
                .get("content")
                .and_then(|c| c.get("text"))
                .and_then(Value::as_str)
                .map(str::to_string);
            (ActivityKind::Message, text, message)
        }
        "agent_thought_chunk" => {
            (ActivityKind::Reasoning, content_text(update.get("content")), None)
        }
        "tool_call" => (ActivityKind::ToolCall, tool_summary(update), None),
        "tool_call_update" => (ActivityKind::ToolResult, tool_summary(update), None),
        "plan" => (ActivityKind::Plan, plan_summary(update), None),
        "usage_update" => (ActivityKind::Usage, usage_summary(update), None),
        "" => (ActivityKind::Unrecognized, "session/update".to_string(), None),
        other => (ActivityKind::Unrecognized, other.to_string(), None),
    };
    UpdateRead { kind, summary, message_text }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn update(body: Value) -> Value {
        json!({ "sessionId": "s1", "update": body })
    }

    // EAP-FR-PNWU: each update kind gives its activity kind.
    #[test]
    fn each_update_kind_gives_its_activity_kind() {
        let cases = [
            (
                json!({"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"Hi"}}),
                ActivityKind::Message,
            ),
            (
                json!({"sessionUpdate":"agent_thought_chunk","content":{"type":"text","text":"hm"}}),
                ActivityKind::Reasoning,
            ),
            (
                json!({"sessionUpdate":"tool_call","toolCallId":"t1","title":"Read file","kind":"read","status":"pending"}),
                ActivityKind::ToolCall,
            ),
            (
                json!({"sessionUpdate":"tool_call_update","toolCallId":"t1","status":"completed"}),
                ActivityKind::ToolResult,
            ),
            (
                json!({"sessionUpdate":"plan","entries":[{"content":"Write","priority":"high","status":"pending"}]}),
                ActivityKind::Plan,
            ),
            (json!({"sessionUpdate":"usage_update","used":10,"size":100}), ActivityKind::Usage),
            (
                json!({"sessionUpdate":"current_mode_update","currentModeId":"x"}),
                ActivityKind::Unrecognized,
            ),
            (json!({"nothing":true}), ActivityKind::Unrecognized),
        ];
        for (body, kind) in cases {
            assert_eq!(read_update(&update(body.clone())).kind, kind, "{body}");
        }
    }

    // EAP-FR-PNWU, EAP-FR-FKAI: a message chunk carries its text for the
    // answer, and no other kind does.
    #[test]
    fn only_a_message_chunk_carries_answer_text() {
        let read = read_update(&update(
            json!({"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"Hi"}}),
        ));
        assert_eq!(read.message_text.as_deref(), Some("Hi"));
        assert_eq!(read.summary, "Hi");
        let thought = read_update(&update(
            json!({"sessionUpdate":"agent_thought_chunk","content":{"type":"text","text":"Hi"}}),
        ));
        assert_eq!(thought.message_text, None);
    }

    // EAP-FR-PNWU: the summaries of a tool call, a plan, and a usage update.
    #[test]
    fn summaries_name_what_the_update_holds() {
        let tool = read_update(&update(
            json!({"sessionUpdate":"tool_call","toolCallId":"t1","title":"Run tests","kind":"execute","status":"pending"}),
        ));
        assert_eq!(tool.summary, "Run tests · execute · pending");
        let plan = read_update(&update(json!({"sessionUpdate":"plan","entries":[
            {"content":"Read","status":"completed"},{"content":"Write","status":"pending"}]})));
        assert_eq!(plan.summary, "2 steps: Read (completed); Write (pending)");
        let usage =
            read_update(&update(json!({"sessionUpdate":"usage_update","used":10,"size":100})));
        assert_eq!(usage.summary, "used 10, size 100");
    }
}
