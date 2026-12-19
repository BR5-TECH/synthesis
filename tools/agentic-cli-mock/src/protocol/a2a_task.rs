//! The A2A scenario schema and the tasks of the `a2a` mode (ACM-FR-YPFX).

use bytes::Bytes;
use serde::Deserialize;
use serde_json::{json, Map, Value};
use tokio::sync::mpsc::UnboundedSender;

use super::body::event;

/// A2A 1.0 task states.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum TaskState {
    #[serde(rename = "TASK_STATE_SUBMITTED")]
    Submitted,
    #[serde(rename = "TASK_STATE_WORKING")]
    Working,
    #[serde(rename = "TASK_STATE_COMPLETED")]
    Completed,
    #[serde(rename = "TASK_STATE_FAILED")]
    Failed,
    #[serde(rename = "TASK_STATE_CANCELED")]
    Canceled,
    #[serde(rename = "TASK_STATE_INPUT_REQUIRED")]
    InputRequired,
    #[serde(rename = "TASK_STATE_REJECTED")]
    Rejected,
    #[serde(rename = "TASK_STATE_AUTH_REQUIRED")]
    AuthRequired,
}

impl TaskState {
    pub fn as_str(self) -> &'static str {
        match self {
            TaskState::Submitted => "TASK_STATE_SUBMITTED",
            TaskState::Working => "TASK_STATE_WORKING",
            TaskState::Completed => "TASK_STATE_COMPLETED",
            TaskState::Failed => "TASK_STATE_FAILED",
            TaskState::Canceled => "TASK_STATE_CANCELED",
            TaskState::InputRequired => "TASK_STATE_INPUT_REQUIRED",
            TaskState::Rejected => "TASK_STATE_REJECTED",
            TaskState::AuthRequired => "TASK_STATE_AUTH_REQUIRED",
        }
    }

    /// A terminal state ends the task for good.
    pub fn terminal(self) -> bool {
        matches!(
            self,
            TaskState::Completed | TaskState::Failed | TaskState::Canceled | TaskState::Rejected
        )
    }
}

/// The script of one `SendStreamingMessage`, in order.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Turn {
    /// ACM-FR-ISWY: a text that the text parts of the message must hold.
    #[serde(default)]
    pub holds: Option<String>,
    #[serde(default)]
    pub events: Vec<Event>,
}

/// One scripted event of a turn.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "snake_case")]
pub enum Event {
    /// A `task` event: the whole task, after its state is set.
    Task {
        state: TaskState,
        #[serde(default)]
        text: Option<String>,
    },
    /// A `statusUpdate` event. `text` and `data` make the status message.
    Status {
        state: TaskState,
        #[serde(default)]
        text: Option<String>,
        #[serde(default)]
        data: Option<Value>,
    },
    /// An `artifactUpdate` event.
    Artifact {
        #[serde(default)]
        artifact_id: Option<String>,
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        text: Option<String>,
        #[serde(default)]
        data: Option<Value>,
        #[serde(default)]
        append: bool,
        #[serde(default)]
        last_chunk: bool,
    },
    /// A `message` event: one agent message.
    Message {
        #[serde(default)]
        text: Option<String>,
        #[serde(default)]
        data: Option<Value>,
    },
    /// A `result` that the mock sends as it is.
    Raw(Value),
    /// End the stream here. The events after it wait for `SubscribeToTask`.
    Close,
    /// Keep the stream open until `CancelTask` arrives.
    Hold,
}

/// The parts that `text` and `data` give.
fn parts(text: &Option<String>, data: &Option<Value>) -> Vec<Value> {
    let mut parts = Vec::new();
    if let Some(text) = text {
        parts.push(json!({ "text": text }));
    }
    if let Some(data) = data {
        parts.push(json!({ "data": data, "mediaType": "application/json" }));
    }
    parts
}

/// The stream of a task that is open now.
pub struct Live {
    pub sender: UnboundedSender<Bytes>,
    pub request_id: Value,
    /// True where a `hold` event keeps the stream open for `CancelTask`.
    pub awaits_cancel: bool,
}

impl Live {
    pub fn send(&self, result: Value) {
        let response = json!({ "jsonrpc": "2.0", "id": self.request_id, "result": result });
        let _ = self.sender.send(event(&response));
    }
}

/// One task of the `a2a` mode.
pub struct Task {
    pub id: String,
    pub context_id: String,
    pub state: TaskState,
    status_message: Option<Value>,
    artifacts: Vec<Value>,
    history: Vec<Value>,
    /// The events after a `close`, for `SubscribeToTask`.
    pub pending: Vec<Event>,
    pub live: Option<Live>,
    /// The turn that last played on the task.
    pub turn: usize,
    messages: u64,
    artifact_count: u64,
}

impl Task {
    pub fn new(id: String, context_id: String, turn: usize) -> Task {
        Task {
            id,
            context_id,
            state: TaskState::Submitted,
            status_message: None,
            artifacts: Vec::new(),
            history: Vec::new(),
            pending: Vec::new(),
            live: None,
            turn,
            messages: 0,
            artifact_count: 0,
        }
    }

    /// Keep a message of the client in the history.
    pub fn receive(&mut self, mut message: Value) {
        if let Some(object) = message.as_object_mut() {
            object.insert("taskId".into(), json!(self.id));
            object.insert("contextId".into(), json!(self.context_id));
        }
        self.history.push(message);
    }

    fn agent_message(&mut self, parts: Vec<Value>) -> Value {
        self.messages += 1;
        json!({
            "messageId": format!("{}-message-{}", self.id, self.messages),
            "role": "ROLE_AGENT",
            "parts": parts,
            "contextId": self.context_id,
            "taskId": self.id,
        })
    }

    fn status(&self) -> Value {
        let mut status = json!({ "state": self.state.as_str() });
        if let Some(message) = &self.status_message {
            status["message"] = message.clone();
        }
        status
    }

    /// The A2A `Task` object.
    pub fn snapshot(&self) -> Value {
        json!({
            "id": self.id,
            "contextId": self.context_id,
            "status": self.status(),
            "artifacts": self.artifacts,
            "history": self.history,
        })
    }

    fn set_status(&mut self, state: TaskState, parts: Vec<Value>) {
        self.state = state;
        self.status_message = if parts.is_empty() {
            None
        } else {
            let message = self.agent_message(parts);
            self.history.push(message.clone());
            Some(message)
        };
    }

    /// The `statusUpdate` result of the current status.
    pub fn status_update(&self) -> Value {
        json!({ "statusUpdate": {
            "taskId": self.id,
            "contextId": self.context_id,
            "status": self.status(),
        } })
    }

    /// End the task with `TASK_STATE_CANCELED`. The live stream gets the
    /// status and ends.
    pub fn cancel(&mut self) {
        self.set_status(TaskState::Canceled, Vec::new());
        self.pending.clear();
        if let Some(live) = self.live.take() {
            live.send(self.status_update());
        }
    }

    /// Apply one event and give the stream `result` that it makes. `None`
    /// for `close` and `hold`, which the caller plays.
    fn apply(&mut self, event: &Event) -> Option<Value> {
        let result = match event {
            Event::Task { state, text } => {
                let parts = parts(text, &None);
                self.set_status(*state, parts);
                json!({ "task": self.snapshot() })
            }
            Event::Status { state, text, data } => {
                self.set_status(*state, parts(text, data));
                self.status_update()
            }
            Event::Artifact { artifact_id, name, text, data, append, last_chunk } => {
                self.artifact(artifact_id, name, parts(text, data), *append, *last_chunk)
            }
            Event::Message { text, data } => {
                let message = self.agent_message(parts(text, data));
                self.history.push(message.clone());
                json!({ "message": message })
            }
            Event::Raw(value) => value.clone(),
            Event::Close | Event::Hold => return None,
        };
        Some(result)
    }

    fn artifact(
        &mut self,
        artifact_id: &Option<String>,
        name: &Option<String>,
        parts: Vec<Value>,
        append: bool,
        last_chunk: bool,
    ) -> Value {
        let id = artifact_id.clone().unwrap_or_else(|| {
            self.artifact_count += 1;
            format!("{}-artifact-{}", self.id, self.artifact_count)
        });
        let mut artifact = Map::new();
        artifact.insert("artifactId".into(), json!(id));
        if let Some(name) = name {
            artifact.insert("name".into(), json!(name));
        }
        artifact.insert("parts".into(), json!(parts));
        let artifact = Value::Object(artifact);
        let known = self.artifacts.iter_mut().find(|a| a["artifactId"] == json!(id));
        match known {
            Some(known) if append => {
                if let Some(list) = known["parts"].as_array_mut() {
                    list.extend(parts);
                }
            }
            Some(known) => *known = artifact.clone(),
            None => self.artifacts.push(artifact.clone()),
        }
        let mut update = json!({
            "taskId": self.id,
            "contextId": self.context_id,
            "artifact": artifact,
        });
        if append {
            update["append"] = json!(true);
        }
        if last_chunk {
            update["lastChunk"] = json!(true);
        }
        json!({ "artifactUpdate": update })
    }

    /// Play `events` on the stream `live`. A `close` ends the stream and keeps
    /// the events after it. A `hold` keeps the stream open for `CancelTask`.
    pub fn play(&mut self, events: &[Event], mut live: Live) {
        self.pending.clear();
        for (index, event) in events.iter().enumerate() {
            match event {
                Event::Close => {
                    self.pending = events[index + 1..].to_vec();
                    return;
                }
                Event::Hold => {
                    self.pending = events[index + 1..].to_vec();
                    live.awaits_cancel = true;
                    self.live = Some(live);
                    return;
                }
                other => {
                    if let Some(result) = self.apply(other) {
                        live.send(result);
                    }
                }
            }
        }
    }
}
