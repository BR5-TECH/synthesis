//! What the stream of one A2A turn told so far, and the activity of each
//! event (EAA-FR-HUVA, EAA-FR-RFKO, EAA-FR-XNRD).

use serde_json::Value;

use super::super::descriptor::ActivityKind;
use crate::tools::agent_exec::protocol::LIMIT_STDOUT;

pub(super) const WORKING: &str = "TASK_STATE_WORKING";
pub(super) const COMPLETED: &str = "TASK_STATE_COMPLETED";
pub(super) const FAILED: &str = "TASK_STATE_FAILED";
pub(super) const CANCELED: &str = "TASK_STATE_CANCELED";
pub(super) const REJECTED: &str = "TASK_STATE_REJECTED";
pub(super) const INPUT_REQUIRED: &str = "TASK_STATE_INPUT_REQUIRED";
pub(super) const AUTH_REQUIRED: &str = "TASK_STATE_AUTH_REQUIRED";

/// EAA-FR-XNRD: a terminal state.
pub(super) fn is_terminal(state: &str) -> bool {
    matches!(state, COMPLETED | FAILED | CANCELED | REJECTED)
}

/// EAA-FR-XNRD: a state that ends the stream.
pub(super) fn is_settled(state: &str) -> bool {
    is_terminal(state) || matches!(state, INPUT_REQUIRED | AUTH_REQUIRED)
}

/// The text of a message: its `text` parts, joined with a line break.
pub(super) fn message_text(message: &Value) -> String {
    parts(message)
        .iter()
        .filter_map(|part| part.get("text").and_then(Value::as_str))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The `data` values of a message or an artifact.
pub(super) fn data_parts(holder: &Value) -> Vec<Value> {
    parts(holder).iter().filter_map(|part| part.get("data").cloned()).collect()
}

fn parts(holder: &Value) -> Vec<Value> {
    holder.get("parts").and_then(Value::as_array).cloned().unwrap_or_default()
}

fn is_agent(message: &Value) -> bool {
    message.get("role").and_then(Value::as_str).is_none_or(|role| role != "ROLE_USER")
}

/// One activity of one event (EAA-FR-RFKO).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Observed {
    pub kind: ActivityKind,
    pub summary: String,
    /// The text that is scanned for milestone markers, where the event held
    /// agent text.
    pub text: Option<String>,
}

/// The task as the stream told it.
#[derive(Default)]
pub(super) struct TaskView {
    pub task_id: Option<String>,
    pub context_id: Option<String>,
    pub state: Option<String>,
    /// The message of the latest status.
    pub status_message: Option<Value>,
    /// EAA-FR-FYWE: the text of the last agent message.
    pub agent_text: Option<String>,
    /// Whether an agent text was cut to the stdout limit.
    pub truncated: bool,
    /// EAA-FR-FYWE: every artifact, in the order it first arrived.
    pub artifacts: Vec<(String, Value)>,
    /// EAA-FR-XNRD: a `message` that answered with no task.
    pub direct: Option<Value>,
}

impl TaskView {
    /// EAA-FR-XNRD: whether the stream reached a state that ends it, or a
    /// message with no task.
    pub(super) fn settled(&self) -> bool {
        self.direct.is_some() || self.state.as_deref().is_some_and(is_settled)
    }

    fn keep_agent_text(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        if text.len() > LIMIT_STDOUT {
            let mut end = LIMIT_STDOUT;
            while !text.is_char_boundary(end) {
                end -= 1;
            }
            self.agent_text = Some(text[..end].to_string());
            self.truncated = true;
        } else {
            self.agent_text = Some(text.to_string());
        }
    }

    fn ids(&mut self, holder: &Value, task_key: &str) {
        if let Some(id) = holder.get(task_key).and_then(Value::as_str).filter(|v| !v.is_empty()) {
            self.task_id = Some(id.to_string());
        }
        if let Some(id) = holder.get("contextId").and_then(Value::as_str).filter(|v| !v.is_empty())
        {
            self.context_id = Some(id.to_string());
        }
    }

    /// EAA-FR-RFKO: the activity of a status: a state change to `WORKING` is
    /// `started`, to a terminal state `finished`, a status message's text is
    /// `message`, and anything else `unrecognized`.
    fn status(&mut self, status: &Value) -> Observed {
        let state = status.get("state").and_then(Value::as_str).unwrap_or_default().to_string();
        let changed = !state.is_empty() && self.state.as_deref() != Some(state.as_str());
        if !state.is_empty() {
            self.state = Some(state.clone());
        }
        let message = status.get("message").filter(|m| m.is_object()).cloned();
        let text = message.as_ref().map(message_text).unwrap_or_default();
        if let Some(message) = &message {
            if is_agent(message) {
                self.keep_agent_text(&text);
            }
        }
        self.status_message = message;
        let text_option = (!text.is_empty()).then(|| text.clone());
        let task = self.task_id.clone().unwrap_or_default();
        if changed && state == WORKING {
            return Observed {
                kind: ActivityKind::Started,
                summary: format!("The agent works on task {task}"),
                text: text_option,
            };
        }
        if changed && is_terminal(&state) {
            let summary = match text_option.as_deref() {
                Some(text) => format!("Task {task} ended: {}: {text}", readable(&state)),
                None => format!("Task {task} ended: {}", readable(&state)),
            };
            return Observed { kind: ActivityKind::Finished, summary, text: text_option };
        }
        match text_option {
            Some(text) => {
                Observed { kind: ActivityKind::Message, summary: text.clone(), text: Some(text) }
            }
            None => Observed {
                kind: ActivityKind::Unrecognized,
                summary: format!("Task {task} is {}", readable(&state)),
                text: None,
            },
        }
    }

    fn artifact(&mut self, artifact: &Value, append: bool) -> Observed {
        let id = artifact.get("artifactId").and_then(Value::as_str).unwrap_or_default().to_string();
        let name = artifact
            .get("name")
            .and_then(Value::as_str)
            .filter(|n| !n.is_empty())
            .unwrap_or(id.as_str())
            .to_string();
        match self.artifacts.iter_mut().find(|(held, _)| *held == id) {
            Some((_, held)) if append => {
                let mut joined = parts(held);
                joined.extend(parts(artifact));
                if let Some(object) = held.as_object_mut() {
                    object.insert("parts".into(), Value::Array(joined));
                }
            }
            Some((_, held)) => *held = artifact.clone(),
            None => self.artifacts.push((id, artifact.clone())),
        }
        Observed { kind: ActivityKind::ToolResult, summary: format!("Artifact {name}"), text: None }
    }

    /// EAA-FR-HUVA, EAA-FR-RFKO: take one `StreamResponse`. It holds exactly
    /// one of `task`, `message`, `statusUpdate`, and `artifactUpdate`;
    /// anything else is `unrecognized`.
    pub(super) fn observe(&mut self, result: &Value) -> Observed {
        let unrecognized = || Observed {
            kind: ActivityKind::Unrecognized,
            summary: "An event that this build does not read".to_string(),
            text: None,
        };
        let present: Vec<&str> = ["task", "message", "statusUpdate", "artifactUpdate"]
            .into_iter()
            .filter(|key| result.get(*key).is_some_and(Value::is_object))
            .collect();
        let [key] = present.as_slice() else { return unrecognized() };
        let body = &result[*key];
        match *key {
            "task" => {
                self.ids(body, "id");
                if let Some(artifacts) = body.get("artifacts").and_then(Value::as_array) {
                    for artifact in artifacts {
                        let _ = self.artifact(artifact, false);
                    }
                }
                if let Some(history) = body.get("history").and_then(Value::as_array) {
                    if let Some(last) = history.iter().rev().find(|m| is_agent(m)) {
                        self.keep_agent_text(&message_text(last));
                    }
                }
                match body.get("status") {
                    Some(status) => self.status(status),
                    None => unrecognized(),
                }
            }
            "statusUpdate" => {
                self.ids(body, "taskId");
                match body.get("status") {
                    Some(status) => self.status(status),
                    None => unrecognized(),
                }
            }
            "artifactUpdate" => {
                self.ids(body, "taskId");
                let append = body.get("append").and_then(Value::as_bool).unwrap_or(false);
                match body.get("artifact").filter(|a| a.is_object()) {
                    Some(artifact) => self.artifact(artifact, append),
                    None => unrecognized(),
                }
            }
            _ => {
                let text = message_text(body);
                if self.task_id.is_none() && body.get("taskId").is_none() {
                    // EAA-FR-XNRD: a message with no task is the answer.
                    if let Some(id) = body.get("contextId").and_then(Value::as_str) {
                        self.context_id = Some(id.to_string());
                    }
                    self.direct = Some(body.clone());
                }
                if is_agent(body) {
                    self.keep_agent_text(&text);
                }
                if text.is_empty() {
                    return unrecognized();
                }
                Observed { kind: ActivityKind::Message, summary: text.clone(), text: Some(text) }
            }
        }
    }
}

/// A state for a person: `TASK_STATE_INPUT_REQUIRED` reads `input required`.
pub(super) fn readable(state: &str) -> String {
    let short = state.strip_prefix("TASK_STATE_").unwrap_or(state);
    if short.is_empty() {
        return "unknown".to_string();
    }
    short.to_ascii_lowercase().replace('_', " ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn status(task: &str, state: &str, text: Option<&str>) -> Value {
        let mut status = json!({ "state": state });
        if let Some(text) = text {
            status["message"] = json!({
                "messageId": "m", "role": "ROLE_AGENT", "parts": [{ "text": text }]
            });
        }
        json!({ "statusUpdate": { "taskId": task, "contextId": "ctx", "status": status } })
    }

    // EAA-FR-RFKO: a change to WORKING is `started`, a status message is
    // `message`, an artifact is `tool_result` with its name, a terminal state
    // is `finished`, and anything else is `unrecognized`.
    #[test]
    fn each_event_gives_its_activity() {
        let mut view = TaskView::default();
        let first = view.observe(&json!({
            "task": { "id": "t1", "contextId": "ctx", "status": { "state": "TASK_STATE_SUBMITTED" } }
        }));
        assert_eq!(first.kind, ActivityKind::Unrecognized);
        assert_eq!(view.task_id.as_deref(), Some("t1"));
        assert_eq!(view.context_id.as_deref(), Some("ctx"));
        assert_eq!(view.observe(&status("t1", WORKING, None)).kind, ActivityKind::Started);
        let said = view.observe(&status("t1", WORKING, Some("Reading the code.")));
        assert_eq!(said.kind, ActivityKind::Message);
        assert_eq!(said.summary, "Reading the code.");
        assert_eq!(said.text.as_deref(), Some("Reading the code."));
        let artifact = view.observe(&json!({ "artifactUpdate": {
            "taskId": "t1", "contextId": "ctx",
            "artifact": { "artifactId": "a1", "name": "result", "parts": [{ "data": {} }] }
        }}));
        assert_eq!(artifact.kind, ActivityKind::ToolResult);
        assert_eq!(artifact.summary, "Artifact result");
        assert!(!view.settled());
        let done = view.observe(&status("t1", COMPLETED, Some("Done.")));
        assert_eq!(done.kind, ActivityKind::Finished);
        assert!(done.summary.contains("completed"));
        assert!(view.settled());
        assert_eq!(view.agent_text.as_deref(), Some("Done."));
    }

    // EAA-FR-HUVA: a result with none, or more than one, of the four members
    // is `unrecognized`, and the stream goes on.
    #[test]
    fn a_result_without_exactly_one_member_is_unrecognized() {
        let mut view = TaskView::default();
        for result in [
            json!({}),
            json!({ "task": { "id": "t" }, "message": { "parts": [] } }),
            json!({ "other": {} }),
        ] {
            assert_eq!(view.observe(&result).kind, ActivityKind::Unrecognized);
        }
        assert!(!view.settled());
    }

    // EAA-FR-XNRD: the interrupted states end the stream as the terminal
    // ones do, and a message with no task is an answer.
    #[test]
    fn interrupted_states_and_a_bare_message_settle_the_stream() {
        for state in [INPUT_REQUIRED, AUTH_REQUIRED, FAILED, CANCELED, REJECTED] {
            let mut view = TaskView::default();
            view.observe(&status("t", state, None));
            assert!(view.settled(), "{state}");
        }
        let mut view = TaskView::default();
        let observed = view.observe(&json!({ "message": {
            "messageId": "m", "role": "ROLE_AGENT", "contextId": "c9", "parts": [{ "text": "hi" }]
        }}));
        assert_eq!(observed.kind, ActivityKind::Message);
        assert!(view.settled());
        assert_eq!(view.context_id.as_deref(), Some("c9"));
    }

    // EAA-FR-FYWE: an appended artifact chunk joins the parts of its
    // artifact; a new one replaces it.
    #[test]
    fn artifact_chunks_append() {
        let mut view = TaskView::default();
        let chunk = |text: &str, append: bool| {
            json!({ "artifactUpdate": { "taskId": "t", "contextId": "c", "append": append,
                "artifact": { "artifactId": "a", "parts": [{ "text": text }] } } })
        };
        view.observe(&chunk("one", false));
        view.observe(&chunk("two", true));
        assert_eq!(message_text(&view.artifacts[0].1), "one\ntwo");
        view.observe(&chunk("three", false));
        assert_eq!(message_text(&view.artifacts[0].1), "three");
    }
}
