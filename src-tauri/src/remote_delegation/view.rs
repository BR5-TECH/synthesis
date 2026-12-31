//! What the answers of a remote agent say about one task: the merge of the
//! responses and stream events of A2A 1.0, and the outcome of a settled state.
//! Everything here is data of the remote agent.

use serde_json::Value;

pub const COMPLETED: &str = "TASK_STATE_COMPLETED";
pub const FAILED: &str = "TASK_STATE_FAILED";
pub const CANCELED: &str = "TASK_STATE_CANCELED";
pub const REJECTED: &str = "TASK_STATE_REJECTED";
pub const INPUT_REQUIRED: &str = "TASK_STATE_INPUT_REQUIRED";
pub const AUTH_REQUIRED: &str = "TASK_STATE_AUTH_REQUIRED";

/// RDG-FR-TFNA: the most characters of one result.
pub const MAX_RESULT_CHARS: usize = 12_000;
/// The most characters of a failure text and of a question.
const MAX_DETAIL_CHARS: usize = 300;
const MAX_QUESTION_CHARS: usize = 4000;
const CUT_LINE: &str = "\n[The result was cut here.]";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    pub task_id: Option<String>,
    pub context_id: Option<String>,
    pub state: Option<String>,
    status_message: Option<Value>,
    artifacts: Vec<Value>,
    /// A message that answered a send with no task (RDG-FR-FBTA).
    direct: Option<Value>,
}

fn id_of(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).filter(|id| !id.is_empty()).map(str::to_string)
}

impl View {
    /// The view of a task that is known already.
    pub fn of(task_id: Option<String>, context_id: Option<String>) -> Self {
        Self { task_id, context_id, ..Self::default() }
    }

    /// Take one `SendMessageResponse`, `StreamResponse`, or `Task`.
    pub fn apply(&mut self, value: &Value) {
        if let Some(task) = value.get("task") {
            self.apply_task(task);
        } else if let Some(update) = value.get("statusUpdate") {
            self.identify(update, "taskId");
            self.apply_status(update.get("status"));
        } else if let Some(update) = value.get("artifactUpdate") {
            self.identify(update, "taskId");
            self.apply_artifact(update);
        } else if let Some(message) = value.get("message") {
            if self.task_id.is_none() {
                self.direct = Some(message.clone());
            }
        } else if value.get("status").is_some() {
            self.apply_task(value);
        }
    }

    fn identify(&mut self, value: &Value, task_key: &str) {
        if let Some(id) = id_of(value, task_key) {
            self.task_id = Some(id);
        }
        if let Some(context) = id_of(value, "contextId") {
            self.context_id = Some(context);
        }
    }

    fn apply_task(&mut self, task: &Value) {
        self.identify(task, "id");
        self.apply_status(task.get("status"));
        if let Some(artifacts) = task.get("artifacts").and_then(Value::as_array) {
            self.artifacts = artifacts.clone();
        }
    }

    fn apply_status(&mut self, status: Option<&Value>) {
        let Some(status) = status else { return };
        if let Some(state) = status.get("state").and_then(Value::as_str) {
            self.state = Some(state.to_string());
        }
        self.status_message = status.get("message").cloned();
    }

    fn apply_artifact(&mut self, update: &Value) {
        let Some(artifact) = update.get("artifact") else { return };
        let id = artifact.get("artifactId").cloned();
        let append = update.get("append").and_then(Value::as_bool).unwrap_or(false);
        match self.artifacts.iter_mut().find(|a| a.get("artifactId").cloned() == id) {
            Some(held) if append => {
                let more = artifact.get("parts").and_then(Value::as_array).cloned();
                if let Some(parts) = held.get_mut("parts").and_then(Value::as_array_mut) {
                    parts.extend(more.unwrap_or_default());
                }
            }
            Some(held) => *held = artifact.clone(),
            None => self.artifacts.push(artifact.clone()),
        }
    }

    /// Whether no more is to come until this application sends again.
    pub fn is_settled(&self) -> bool {
        self.direct.is_some()
            || self.state.as_deref().is_some_and(|s| {
                [COMPLETED, FAILED, CANCELED, REJECTED, INPUT_REQUIRED, AUTH_REQUIRED].contains(&s)
            })
    }

    pub fn is_direct(&self) -> bool {
        self.direct.is_some()
    }

    fn parts(&self) -> impl Iterator<Item = &Value> {
        let holders: Vec<&Value> = match &self.direct {
            Some(message) => vec![message],
            // A status message of a completed task can carry the answer.
            None => self.artifacts.iter().chain(self.status_message.as_ref()).collect(),
        };
        holders
            .into_iter()
            .filter_map(|holder| holder.get("parts").and_then(Value::as_array))
            .flatten()
    }

    /// RDG-FR-TFNA: the text and data of the artifacts and the last message.
    pub fn result_text(&self) -> Option<String> {
        let texts: Vec<String> = self.parts().filter_map(part_text).collect();
        (!texts.is_empty()).then(|| cut(&texts.join("\n\n"), MAX_RESULT_CHARS))
    }

    /// The file parts: a `raw` or a `url` part.
    pub fn file_parts(&self) -> Vec<FilePart> {
        self.parts().filter_map(FilePart::of).collect()
    }

    fn status_text(&self) -> Option<String> {
        let parts = self.status_message.as_ref()?.get("parts")?.as_array()?;
        let text: Vec<String> = parts.iter().filter_map(part_text).collect();
        (!text.is_empty()).then(|| text.join("\n"))
    }

    pub fn question(&self) -> String {
        let text = self.status_text().unwrap_or_else(|| "The remote agent asks for input.".into());
        cut(&text, MAX_QUESTION_CHARS)
    }

    pub fn failure_detail(&self) -> Option<String> {
        let text = self.status_text()?;
        let line: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
        Some(line.chars().take(MAX_DETAIL_CHARS).collect())
    }
}

fn part_text(part: &Value) -> Option<String> {
    if let Some(text) = part.get("text").and_then(Value::as_str) {
        return (!text.is_empty()).then(|| text.to_string());
    }
    let data = part.get("data")?;
    Some(data.to_string())
}

fn cut(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_string();
    }
    let kept: String = text.chars().take(limit).collect();
    format!("{kept}{CUT_LINE}")
}

/// One returned file as the answer holds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilePart {
    pub name: String,
    pub media_type: String,
    pub content: FileContent,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileContent {
    Raw(String),
    Url(String),
}

impl FilePart {
    fn of(part: &Value) -> Option<Self> {
        let content = match (part.get("raw").and_then(Value::as_str), part.get("url")) {
            (Some(raw), _) => FileContent::Raw(raw.to_string()),
            (None, Some(Value::String(url))) if !url.is_empty() => FileContent::Url(url.clone()),
            _ => return None,
        };
        let name = part.get("filename").and_then(Value::as_str).unwrap_or_default();
        let name = match (&content, name) {
            (FileContent::Url(url), "") => url::Url::parse(url)
                .ok()
                .and_then(|u| u.path_segments().and_then(|mut s| s.next_back().map(str::to_string)))
                .unwrap_or_default(),
            _ => name.to_string(),
        };
        let media_type = part
            .get("mediaType")
            .and_then(Value::as_str)
            .filter(|m| !m.is_empty())
            .unwrap_or("application/octet-stream")
            .to_string();
        Some(Self { name: super::files::plain_name(&name), media_type, content })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // RDG-FR-TFNA, RDG-FR-YPCE, RDG-FR-FBTA: a stream of events gives one view
    // with the appended artifact parts, the files, and the settled state. A
    // message with no task is a settled answer.
    #[test]
    fn stream_events_merge_into_one_settled_view() {
        let mut view = View::default();
        for event in [
            json!({ "task": { "id": "t", "contextId": "c", "status": { "state": "TASK_STATE_WORKING" } } }),
            json!({ "artifactUpdate": { "taskId": "t", "artifact": { "artifactId": "a", "parts": [{ "text": "one" }] } } }),
            json!({ "artifactUpdate": { "taskId": "t", "append": true, "artifact": { "artifactId": "a", "parts": [
                { "data": { "n": 2 } },
                { "raw": "aGk=", "filename": "../x.txt", "mediaType": "text/plain" },
                { "url": "https://h.example/files/report.pdf?sig=1" },
            ] } } }),
        ] {
            view.apply(&event);
            assert!(!view.is_settled());
        }
        view.apply(&json!({ "statusUpdate": { "taskId": "t", "status": { "state": COMPLETED } } }));
        assert!(view.is_settled());
        assert_eq!((view.task_id.as_deref(), view.context_id.as_deref()), (Some("t"), Some("c")));
        assert_eq!(view.result_text().as_deref(), Some("one\n\n{\"n\":2}"));
        let names: Vec<String> = view.file_parts().into_iter().map(|f| f.name).collect();
        assert_eq!(names, ["x.txt", "report.pdf"]);

        let mut direct = View::default();
        direct.apply(&json!({ "message": { "parts": [{ "text": "hi" }] } }));
        assert!(direct.is_settled() && direct.is_direct());
        assert_eq!(direct.result_text().as_deref(), Some("hi"));
    }
}
