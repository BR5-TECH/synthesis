//! The events of one AG-UI run, made into the parts of a model reply
//! (RAC-FR-BWNL to RAC-FR-KQEA). It reads nothing and writes nothing.
//!
//! All of it is data of the remote agent. A type, a field, or a union member
//! that this build does not know is ignored. A known field with a value of a
//! wrong type fails the run.

use serde_json::Value;

/// RAC-FR-GAQF: the most characters of the message of a `RUN_ERROR`.
const MAX_MESSAGE_CHARS: usize = 400;
/// LVT-FR-CYTT: the most characters of one piece of activity.
const MAX_ACTIVITY_CHARS: usize = 200;
/// The most tool calls, panels, or interrupts of one run.
const MAX_ENTRIES: usize = 64;
/// The most characters of the name of a tool or of an interrupt id.
const MAX_NAME_CHARS: usize = 128;
const PANEL_ACTIVITY: &str = "a2ui-surface";

/// What a run tells the author while it runs.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Heard<'a> {
    Text(&'a str),
    Reasoning(&'a str),
    Activity(&'a str),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Call {
    pub id: String,
    pub name: String,
    /// The arguments as the agent wrote them.
    pub arguments: String,
    /// Set where the stream holds a result: the work of the agent itself.
    pub result: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Interrupted {
    pub id: String,
    pub message: String,
    pub options: Vec<String>,
    pub tool_call_id: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Usage {
    pub input: Option<u64>,
    pub output: Option<u64>,
    pub cached: Option<u64>,
    pub cache_write: Option<u64>,
    pub reasoning: Option<u64>,
}

/// A run that ended with its final event.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Run {
    pub text: String,
    pub calls: Vec<Call>,
    /// The content of each `a2ui-surface` activity message.
    pub surfaces: Vec<Value>,
    pub interrupts: Vec<Interrupted>,
    pub cancelled: bool,
    pub usage: Usage,
}

impl Run {
    /// Whether the run said, called, showed, and asked nothing.
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
            && self.calls.is_empty()
            && self.surfaces.is_empty()
            && self.interrupts.is_empty()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Fault {
    /// The stream is not an AG-UI run. The text names the fault alone.
    Invalid(&'static str),
    /// `RUN_ERROR`, with the message of the agent.
    Failed(String),
}

#[derive(Default)]
pub(super) struct Assembly {
    started: bool,
    /// The messages that are not of the assistant.
    other_messages: Vec<String>,
    run: Run,
    /// The message that the last text went to.
    current_text: Option<String>,
    /// The messages of the last `MESSAGES_SNAPSHOT`.
    snapshot: Vec<Value>,
    surfaces: Vec<(String, Value)>,
    open_text: Option<String>,
    open_call: Option<String>,
}

type Event = serde_json::Map<String, Value>;

/// The text of `key`, where it is present. Another type is a fault.
fn optional<'a>(event: &'a Event, key: &str) -> Result<Option<&'a str>, Fault> {
    match event.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => Ok(Some(text)),
        Some(_) => Err(Fault::Invalid("field_type")),
    }
}

fn required<'a>(event: &'a Event, key: &str) -> Result<&'a str, Fault> {
    optional(event, key)?.ok_or(Fault::Invalid("field_missing"))
}

fn count(entry: &Event, key: &str) -> Result<Option<u64>, Fault> {
    match entry.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => value.as_u64().map(Some).ok_or(Fault::Invalid("field_type")),
    }
}

fn cut(text: &str, limit: usize) -> String {
    text.chars().take(limit).collect()
}

/// The text of a tool result: a string, or the text parts of a list.
fn result_text(content: &Value) -> String {
    let text = match content {
        Value::String(text) => text.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter_map(|p| p.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n"),
        other => other.to_string(),
    };
    // A result with no text is a result all the same.
    match text.is_empty() {
        true => "(no output)".to_string(),
        false => text,
    }
}

impl Assembly {
    /// Read the data of one server-sent event. `Some` is the run that ended.
    pub(super) fn read(
        &mut self,
        data: &str,
        hear: &mut dyn FnMut(Heard<'_>),
    ) -> Result<Option<Run>, Fault> {
        let value: Value = serde_json::from_str(data).map_err(|_| Fault::Invalid("not_json"))?;
        let event = value.as_object().ok_or(Fault::Invalid("not_an_event"))?;
        let kind = required(event, "type")?;
        if !self.started {
            if kind != "RUN_STARTED" && kind != "RUN_ERROR" {
                return Err(Fault::Invalid("no_run_started"));
            }
            self.started = true;
        }
        match kind {
            "RUN_ERROR" => {
                let message = optional(event, "message")?.unwrap_or_default();
                return Err(Fault::Failed(cut(message, MAX_MESSAGE_CHARS)));
            }
            "RUN_FINISHED" => {
                self.finish(event)?;
                return Ok(Some(std::mem::take(&mut self.run)));
            }
            "TEXT_MESSAGE_START" => {
                let id = required(event, "messageId")?;
                let role = optional(event, "role")?.unwrap_or("assistant");
                self.open_text = (role == "assistant").then(|| id.to_string());
                if role != "assistant" && self.other_messages.len() < MAX_ENTRIES {
                    self.other_messages.push(id.to_string());
                }
            }
            "TEXT_MESSAGE_CONTENT" => {
                let id = required(event, "messageId")?;
                let delta = required(event, "delta")?;
                if !self.other_messages.iter().any(|other| other == id) {
                    self.say(id, delta, hear);
                }
            }
            "TEXT_MESSAGE_CHUNK" => {
                let role = optional(event, "role")?.unwrap_or("assistant");
                if let Some(id) = optional(event, "messageId")? {
                    self.open_text = (role == "assistant").then(|| id.to_string());
                }
                if let (Some(id), Some(delta)) = (self.open_text.clone(), optional(event, "delta")?)
                {
                    self.say(&id, delta, hear);
                }
            }
            "TOOL_CALL_START" => {
                let id = required(event, "toolCallId")?;
                let name = required(event, "toolCallName")?;
                self.call(id, name)?;
            }
            "TOOL_CALL_ARGS" => {
                let id = required(event, "toolCallId")?;
                let delta = required(event, "delta")?;
                self.argue(id, delta);
            }
            "TOOL_CALL_CHUNK" => {
                let id = optional(event, "toolCallId")?.map(str::to_string);
                if let Some(id) = &id {
                    if let Some(name) = optional(event, "toolCallName")? {
                        self.call(id, name)?;
                    }
                    self.open_call = Some(id.clone());
                }
                if let (Some(id), Some(delta)) = (self.open_call.clone(), optional(event, "delta")?)
                {
                    self.argue(&id, delta);
                }
            }
            "TOOL_CALL_RESULT" => {
                let id = required(event, "toolCallId")?;
                let content = event.get("content").ok_or(Fault::Invalid("field_missing"))?;
                if let Some(call) = self.run.calls.iter_mut().find(|c| c.id == id) {
                    call.result = Some(result_text(content));
                }
            }
            "REASONING_MESSAGE_CONTENT"
            | "REASONING_MESSAGE_CHUNK"
            | "THINKING_TEXT_MESSAGE_CONTENT" => {
                if let Some(delta) = optional(event, "delta")? {
                    hear(Heard::Reasoning(delta));
                }
            }
            "STEP_STARTED" => tell(hear, required(event, "stepName")?),
            "SUBAGENT_STARTED" => {
                if let Some(name) = optional(event, "name")? {
                    tell(hear, name);
                }
            }
            "ACTIVITY_SNAPSHOT" => self.activity(event, hear)?,
            "MESSAGES_SNAPSHOT" => {
                let messages = event.get("messages").and_then(Value::as_array);
                self.snapshot = messages.ok_or(Fault::Invalid("field_type"))?.clone();
            }
            // RAC-FR-KQEA.
            _ => {}
        }
        Ok(None)
    }

    fn say(&mut self, id: &str, delta: &str, hear: &mut dyn FnMut(Heard<'_>)) {
        if delta.is_empty() {
            return;
        }
        if self.current_text.as_deref() != Some(id) {
            if !self.run.text.is_empty() {
                self.run.text.push_str("\n\n");
                hear(Heard::Text("\n\n"));
            }
            self.current_text = Some(id.to_string());
        }
        self.run.text.push_str(delta);
        hear(Heard::Text(delta));
    }

    fn call(&mut self, id: &str, name: &str) -> Result<(), Fault> {
        if name.is_empty() || name.chars().count() > MAX_NAME_CHARS || id.is_empty() {
            return Err(Fault::Invalid("tool_call"));
        }
        if self.run.calls.iter().any(|c| c.id == id) {
            return Ok(());
        }
        if self.run.calls.len() == MAX_ENTRIES {
            return Err(Fault::Invalid("too_many_tool_calls"));
        }
        self.run.calls.push(Call {
            id: id.to_string(),
            name: name.to_string(),
            arguments: String::new(),
            result: None,
        });
        Ok(())
    }

    fn argue(&mut self, id: &str, delta: &str) {
        if let Some(call) = self.run.calls.iter_mut().find(|c| c.id == id) {
            call.arguments.push_str(delta);
        }
    }

    fn activity(&mut self, event: &Event, hear: &mut dyn FnMut(Heard<'_>)) -> Result<(), Fault> {
        let id = required(event, "messageId")?;
        let kind = required(event, "activityType")?;
        let content = event.get("content").and_then(Value::as_object);
        let content = content.ok_or(Fault::Invalid("field_type"))?;
        if kind == PANEL_ACTIVITY {
            let content = Value::Object(content.clone());
            let held = self.surfaces.iter().position(|(held, _)| held == id);
            match held {
                Some(at) => self.surfaces[at].1 = content,
                None if self.surfaces.len() < MAX_ENTRIES => {
                    self.surfaces.push((id.to_string(), content));
                }
                None => return Err(Fault::Invalid("too_many_panels")),
            }
            return Ok(());
        }
        let said = ["text", "message", "title"]
            .iter()
            .find_map(|key| content.get(*key).and_then(Value::as_str));
        tell(hear, said.unwrap_or(kind));
        Ok(())
    }

    fn finish(&mut self, event: &Event) -> Result<(), Fault> {
        if let Some(outcome) = event.get("outcome").filter(|o| !o.is_null()) {
            let outcome = outcome.as_object().ok_or(Fault::Invalid("field_type"))?;
            match required(outcome, "type")? {
                "cancelled" => self.run.cancelled = true,
                "interrupt" => self.interrupts(outcome)?,
                _ => {}
            }
        }
        if let Some(usage) = event.get("usage").filter(|u| !u.is_null()) {
            let entries = usage.as_array().ok_or(Fault::Invalid("field_type"))?;
            let total = &mut self.run.usage;
            for entry in entries {
                let entry = entry.as_object().ok_or(Fault::Invalid("field_type"))?;
                for (sum, key) in [
                    (&mut total.input, "inputTokens"),
                    (&mut total.output, "outputTokens"),
                    (&mut total.cached, "cachedInputTokens"),
                    (&mut total.cache_write, "cacheWriteInputTokens"),
                    (&mut total.reasoning, "reasoningTokens"),
                ] {
                    if let Some(tokens) = count(entry, key)? {
                        *sum = Some(sum.unwrap_or(0).saturating_add(tokens));
                    }
                }
            }
        }
        if self.run.text.is_empty() {
            self.take_snapshot_text();
        }
        self.run.surfaces = self.surfaces.drain(..).map(|(_, content)| content).collect();
        Ok(())
    }

    /// An agent can send its answer in a snapshot alone. The messages of the run
    /// input have ids that start with [`super::wire::OWN_ID`].
    fn take_snapshot_text(&mut self) {
        // Only what follows the last message of the run input: an agent that
        // keeps the thread sends its earlier answers too.
        let own = |m: &Value| {
            let id = m.get("id").and_then(Value::as_str).unwrap_or_default();
            id.starts_with(super::wire::OWN_ID)
        };
        let after = self.snapshot.iter().rposition(own).map_or(0, |at| at + 1);
        let replies: Vec<&str> = self.snapshot[after..]
            .iter()
            .filter(|m| m.get("role").and_then(Value::as_str) == Some("assistant"))
            .filter_map(|m| m.get("content").and_then(Value::as_str))
            .filter(|text| !text.is_empty())
            .collect();
        self.run.text = replies.join("\n\n");
    }

    fn interrupts(&mut self, outcome: &Event) -> Result<(), Fault> {
        let list = outcome.get("interrupts").and_then(Value::as_array);
        let list = list.ok_or(Fault::Invalid("field_type"))?;
        if list.is_empty() || list.len() > MAX_ENTRIES {
            return Err(Fault::Invalid("interrupts"));
        }
        for entry in list {
            let entry = entry.as_object().ok_or(Fault::Invalid("field_type"))?;
            let id = required(entry, "id")?;
            let reason = optional(entry, "reason")?.unwrap_or_default();
            let message = optional(entry, "message")?.filter(|m| !m.is_empty());
            let options = entry
                .get("responseSchema")
                .and_then(|s| s.get("enum"))
                .and_then(Value::as_array)
                .map(|values| values.iter().filter_map(Value::as_str).map(str::to_string).collect())
                .unwrap_or_default();
            self.run.interrupts.push(Interrupted {
                id: id.to_string(),
                message: message.unwrap_or(reason).to_string(),
                options,
                tool_call_id: optional(entry, "toolCallId")?.map(str::to_string),
            });
        }
        Ok(())
    }
}

fn tell(hear: &mut dyn FnMut(Heard<'_>), activity: &str) {
    if !activity.is_empty() {
        hear(Heard::Activity(&cut(activity, MAX_ACTIVITY_CHARS)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn read(events: &[Value]) -> (Result<Option<Run>, Fault>, Vec<String>) {
        let mut assembly = Assembly::default();
        let mut heard = Vec::new();
        let mut hear = |said: Heard<'_>| heard.push(format!("{said:?}"));
        let mut outcome = Ok(None);
        for event in events {
            outcome = assembly.read(&event.to_string(), &mut hear);
            if !matches!(outcome, Ok(None)) {
                break;
            }
        }
        (outcome, heard)
    }

    fn started() -> Value {
        json!({ "type": "RUN_STARTED", "threadId": "t", "runId": "r" })
    }

    fn finished() -> Value {
        json!({ "type": "RUN_FINISHED", "threadId": "t", "runId": "r" })
    }

    // RAC-FR-BWNL, RAC-FR-MXOZ, RAC-FR-BMXF, RAC-FR-NFFS, RAC-FR-FCOV,
    // RAC-FR-KQEA: one run with each part, in both event forms.
    #[test]
    fn a_run_gives_its_text_calls_panels_and_usage() {
        let (run, heard) = read(&[
            started(),
            json!({ "type": "STEP_STARTED", "stepName": "read" }),
            json!({ "type": "REASONING_MESSAGE_CONTENT", "messageId": "r1", "delta": "Hm" }),
            json!({ "type": "TEXT_MESSAGE_START", "messageId": "a", "role": "assistant" }),
            json!({ "type": "TEXT_MESSAGE_CONTENT", "messageId": "a", "delta": "One." }),
            json!({ "type": "TEXT_MESSAGE_END", "messageId": "a" }),
            json!({ "type": "TOOL_CALL_START", "toolCallId": "c1", "toolCallName": "search" }),
            json!({ "type": "TOOL_CALL_ARGS", "toolCallId": "c1", "delta": "{}" }),
            json!({ "type": "TOOL_CALL_END", "toolCallId": "c1" }),
            json!({ "type": "TOOL_CALL_RESULT", "messageId": "m", "toolCallId": "c1",
                "content": "found" }),
            json!({ "type": "TOOL_CALL_CHUNK", "toolCallId": "c2", "toolCallName": "read_task",
                "delta": "{\"a\":" }),
            json!({ "type": "TOOL_CALL_CHUNK", "delta": "1}" }),
            json!({ "type": "TEXT_MESSAGE_CHUNK", "messageId": "b", "delta": "Two." }),
            json!({ "type": "ACTIVITY_SNAPSHOT", "messageId": "s", "activityType": "a2ui-surface",
                "content": { "a2ui_operations": [] } }),
            json!({ "type": "A_LATER_EVENT", "value": 1 }),
            json!({ "type": "RUN_FINISHED", "threadId": "t", "runId": "r",
                "outcome": { "type": "a_later_outcome" }, "aLaterField": true,
                "usage": [{ "inputTokens": 10, "outputTokens": 2 }, { "inputTokens": 5 }] }),
        ]);
        let run = run.unwrap().unwrap();
        assert_eq!(run.text, "One.\n\nTwo.");
        let calls: Vec<_> = run
            .calls
            .iter()
            .map(|c| (c.name.as_str(), c.arguments.as_str(), c.result.as_deref()))
            .collect();
        assert_eq!(calls, [("search", "{}", Some("found")), ("read_task", "{\"a\":1}", None)]);
        assert_eq!(run.surfaces, [json!({ "a2ui_operations": [] })]);
        assert_eq!(
            (run.usage.input, run.usage.output, run.usage.cached),
            (Some(15), Some(2), None)
        );
        assert_eq!(
            heard,
            [
                "Activity(\"read\")",
                "Reasoning(\"Hm\")",
                "Text(\"One.\")",
                "Text(\"\\n\\n\")",
                "Text(\"Two.\")",
            ]
        );
    }

    // RAC-FR-KNCT, RAC-FR-CUDB.
    #[test]
    fn an_outcome_says_why_the_run_ended() {
        let outcome = |outcome: Value| {
            let mut end = finished();
            end["outcome"] = outcome;
            read(&[started(), end]).0.unwrap().unwrap()
        };
        assert!(outcome(json!({ "type": "cancelled" })).cancelled);
        let run = outcome(json!({ "type": "interrupt", "interrupts": [
            { "id": "i1", "reason": "input_required", "message": "Which one?",
              "responseSchema": { "enum": ["a", "b"] } },
            { "id": "i2", "reason": "approval", "toolCallId": "c1" },
        ] }));
        let read: Vec<_> =
            run.interrupts.iter().map(|i| (i.message.as_str(), i.options.len())).collect();
        assert_eq!(read, [("Which one?", 2), ("approval", 0)]);
    }

    // RAC-FR-KQEA, RAC-FR-GAQF.
    #[test]
    fn a_stream_that_is_no_run_is_a_fault() {
        let error = json!({ "type": "RUN_ERROR", "message": "x".repeat(500) });
        assert_eq!(read(&[error]).0, Err(Fault::Failed("x".repeat(400))));
        let wrong = [
            vec![finished()],
            vec![
                started(),
                json!({ "type": "TEXT_MESSAGE_CONTENT", "messageId": "a",
                "delta": 1 }),
            ],
            vec![started(), json!({ "type": "RUN_FINISHED", "usage": {} })],
            vec![started(), json!(["TEXT_MESSAGE_END"])],
        ];
        for events in wrong {
            let fault = read(&events).0;
            assert!(matches!(fault, Err(Fault::Invalid(_))), "{events:?}: {fault:?}");
        }
        let mut assembly = Assembly::default();
        let fault = assembly.read("data", &mut |_| {});
        assert_eq!(fault, Err(Fault::Invalid("not_json")));
    }
}
