//! What happens in a run, as events of the protocol (AGS-FR-IWYH to
//! AGS-FR-VFYD). It holds the conversation as the client has it, because a
//! snapshot must hold all of it (AGS-FR-BJMH).

use std::collections::HashMap;

use serde_json::{json, Value};

use super::super::{Outcome as Ended, ToolState};
use super::input::RunInput;
use crate::agent_surfaces::AgentSurface;
use crate::agui_events::{
    Event, Interrupt, LiveBatch, Outcome, Role, TokenUsage, PROTOCOL_VERSION,
};
use crate::comments::{self, AnswerUsage, Discussion, Participant};

/// AGS-FR-GTBB.
const HISTORY: usize = 50;
/// AGS-FR-VINC: the type that other programs of AG-UI and A2UI use.
const PANEL_ACTIVITY: &str = "a2ui-surface";

/// The preview of one turn.
#[derive(Default)]
struct Preview {
    /// The number of the next batch.
    next: u64,
    /// Nothing more of it is sent: a batch is missing, or the turn ended.
    over: bool,
    /// The message that no stored comment confirmed yet.
    shown: Option<Shown>,
}

struct Shown {
    id: String,
    text: String,
    open: bool,
}

/// A comment of an agent.
pub struct Said<'a> {
    pub id: &'a str,
    pub agent: &'a str,
    pub model: Option<&'a str>,
    pub text: &'a str,
    pub usage: Option<AnswerUsage>,
}

pub struct Encoder {
    thread_id: String,
    run_id: String,
    live: bool,
    messages: Vec<Value>,
    previews: HashMap<String, Preview>,
    /// The agent of each turn.
    names: HashMap<String, String>,
    /// The tool calls with no result yet.
    calls: Vec<String>,
    interrupts: Vec<Interrupt>,
    usage: Vec<TokenUsage>,
}

fn assistant(id: &str, name: Option<&str>, text: &str) -> Value {
    let mut message = json!({ "id": id, "role": "assistant", "content": text });
    if let Some(name) = name {
        message["name"] = json!(name);
    }
    message
}

/// AGS-FR-VINC: the content of a panel: its A2UI messages, and its state.
fn panel_content(surface: &AgentSurface) -> Value {
    json!({ "a2ui_operations": surface.messages, "state": surface.state })
}

fn activity(id: &str, content: &Value) -> Value {
    json!({ "id": id, "role": "activity", "activityType": PANEL_ACTIVITY, "content": content })
}

impl Encoder {
    pub fn new(input: &RunInput) -> Self {
        Self {
            thread_id: input.thread_id.clone(),
            run_id: input.run_id.clone(),
            live: input.live,
            messages: input.messages.clone(),
            previews: HashMap::new(),
            names: HashMap::new(),
            calls: Vec::new(),
            interrupts: Vec::new(),
            usage: Vec::new(),
        }
    }

    pub fn started(&self) -> Event {
        Event::RunStarted {
            thread_id: self.thread_id.clone(),
            run_id: self.run_id.clone(),
            protocol_version: PROTOCOL_VERSION.to_string(),
        }
    }

    pub fn custom(name: &str, value: Value) -> Event {
        Event::Custom { name: format!("synthesis.{name}"), value }
    }

    fn snapshot(&self) -> Event {
        Event::MessagesSnapshot { messages: self.messages.clone() }
    }

    pub fn name_turn(&mut self, turn_id: &str, agent: &str) {
        self.names.entry(turn_id.to_string()).or_insert_with(|| agent.to_string());
    }

    /// AGS-FR-WKKJ, AGS-FR-BJMH: a part of the preview.
    pub fn live(&mut self, batch: &LiveBatch) -> Vec<Event> {
        let preview = self.previews.entry(batch.turn_id.clone()).or_default();
        if !self.live || preview.over {
            return Vec::new();
        }
        if batch.number != preview.next {
            return self.end_preview(&batch.turn_id);
        }
        preview.next += 1;
        let mut out = Vec::new();
        for event in &batch.events {
            match event {
                Event::TextMessageStart { message_id, .. } => {
                    out.extend(self.set_aside(&batch.turn_id));
                    let name = self.names.get(&batch.turn_id).cloned();
                    self.messages.push(assistant(message_id, name.as_deref(), ""));
                    out.push(Event::TextMessageStart {
                        message_id: message_id.clone(),
                        role: Role::Assistant,
                        name,
                    });
                    let shown = Shown { id: message_id.clone(), text: String::new(), open: true };
                    self.preview(&batch.turn_id).shown = Some(shown);
                }
                Event::TextMessageContent { delta, .. } => {
                    let Some(shown) = &mut self.preview(&batch.turn_id).shown else { continue };
                    shown.text.push_str(delta);
                    let (id, text) = (shown.id.clone(), shown.text.clone());
                    if let Some(message) = self.messages.iter_mut().find(|m| m["id"] == id) {
                        message["content"] = json!(text);
                    }
                    out.push(event.clone());
                }
                Event::TextMessageEnd { .. } => {
                    let Some(shown) = &mut self.preview(&batch.turn_id).shown else { continue };
                    shown.open = false;
                    out.push(event.clone());
                }
                Event::MessagesSnapshot { .. } => out.extend(self.set_aside(&batch.turn_id)),
                // The turn tells its calls and its end itself.
                _ => {}
            }
        }
        out
    }

    fn preview(&mut self, turn_id: &str) -> &mut Preview {
        self.previews.entry(turn_id.to_string()).or_default()
    }

    /// The message of the preview leaves the conversation.
    fn set_aside(&mut self, turn_id: &str) -> Vec<Event> {
        let Some(shown) = self.preview(turn_id).shown.take() else { return Vec::new() };
        self.messages.retain(|m| m["id"] != shown.id);
        let end = shown.open.then_some(Event::TextMessageEnd { message_id: shown.id });
        end.into_iter().chain([self.snapshot()]).collect()
    }

    /// The turn ended, or a batch is missing: what no comment confirmed goes.
    pub fn end_preview(&mut self, turn_id: &str) -> Vec<Event> {
        self.preview(turn_id).over = true;
        self.set_aside(turn_id)
    }

    /// AGS-FR-GVTZ: a stored comment of an agent.
    pub fn comment(&mut self, said: Said<'_>) -> Vec<Event> {
        let Said { id, agent, model, text, usage } = said;
        self.usage.extend(usage.map(|usage| TokenUsage {
            model: model.map(str::to_string),
            input_tokens: usage.input,
            cached_input_tokens: usage.cached_input,
            output_tokens: usage.output,
        }));
        let text = text.trim();
        if text.is_empty() {
            return Vec::new();
        }
        let is_it = |p: &&mut Preview| p.shown.as_ref().is_some_and(|s| s.text.trim() == text);
        if let Some(shown) = self.previews.values_mut().find(is_it).and_then(|p| p.shown.take()) {
            let end = shown.open.then_some(Event::TextMessageEnd { message_id: shown.id });
            return end.into_iter().collect();
        }
        let of_agent = |(turn, _): &(&String, &Preview)| {
            self.names.get(*turn).is_some_and(|name| name == agent)
        };
        let turns: Vec<String> =
            self.previews.iter().filter(of_agent).map(|(turn, _)| turn.clone()).collect();
        let mut out: Vec<Event> = turns.iter().flat_map(|turn| self.set_aside(turn)).collect();
        self.messages.push(assistant(id, Some(agent), text));
        let message_id = id.to_string();
        out.extend([
            Event::TextMessageStart {
                message_id: message_id.clone(),
                role: Role::Assistant,
                name: Some(agent.to_string()),
            },
            Event::TextMessageContent { message_id: message_id.clone(), delta: text.to_string() },
            Event::TextMessageEnd { message_id },
        ]);
        out
    }

    /// AGS-FR-KYVA: a tool call that started, or that ended.
    pub fn tool(
        &mut self,
        id: &str,
        name: &str,
        input: Option<&str>,
        state: ToolState,
    ) -> Vec<Event> {
        let id = id.to_string();
        let mut out = Vec::new();
        if !self.messages.iter().any(|m| m["id"] == id) {
            let arguments = match input {
                Some(input) => json!({ "input": input }).to_string(),
                None => "{}".to_string(),
            };
            let function = json!({ "name": name, "arguments": arguments });
            self.messages.push(json!({
                "id": id, "role": "assistant",
                "toolCalls": [{ "id": id, "type": "function", "function": function }],
            }));
            self.calls.push(id.clone());
            out.extend([
                Event::ToolCallStart { tool_call_id: id.clone(), tool_call_name: name.into() },
                Event::ToolCallArgs { tool_call_id: id.clone(), delta: arguments },
                Event::ToolCallEnd { tool_call_id: id.clone() },
            ]);
        }
        match state {
            ToolState::Running => {}
            ToolState::Done => out.extend(self.result(&id, "done")),
            ToolState::Failed => out.extend(self.result(&id, "failed")),
        }
        out
    }

    fn result(&mut self, call: &str, content: &str) -> Option<Event> {
        let at = self.calls.iter().position(|id| id == call)?;
        let tool_call_id = self.calls.remove(at);
        let message_id = format!("{tool_call_id}-r");
        self.messages.push(json!({
            "id": message_id, "role": "tool", "toolCallId": tool_call_id, "content": content,
        }));
        Some(Event::ToolCallResult { message_id, tool_call_id, content: content.to_string() })
    }

    /// AGS-FR-THFK.
    pub fn waits(&mut self, id: &str, text: &str) {
        self.interrupts.push(Interrupt {
            id: id.to_string(),
            reason: "author_input".to_string(),
            message: text.to_string(),
            response_schema: json!({ "type": "string" }),
        });
    }

    /// AGS-FR-VINC: the panel of the last comment.
    pub fn panel(&mut self, surface: &AgentSurface) -> Event {
        let content = panel_content(surface);
        self.messages.push(activity(&surface.id, &content));
        Event::ActivitySnapshot {
            message_id: surface.id.clone(),
            activity_type: PANEL_ACTIVITY.to_string(),
            content,
            replace: true,
        }
    }

    /// AGS-FR-GTBB, AGS-FR-ZXCG: `surface` reads the record of a panel.
    pub fn history(
        &mut self,
        discussion: &Discussion,
        surface: impl Fn(&str) -> Option<AgentSurface>,
    ) -> Event {
        let shown = discussion.comments.iter().rev();
        let shown =
            shown.filter(|c| !crate::conversation::answering::is_for_agent_alone(c)).take(HISTORY);
        let message = |c: &comments::Comment| {
            let text = comments::visible_body(&c.body);
            match &c.author {
                Participant::Human { .. } => {
                    json!({ "id": c.id, "role": "user", "content": text.trim() })
                }
                Participant::Agent { handle, .. } => assistant(&c.id, Some(handle), text.trim()),
            }
        };
        let mut shown: Vec<&comments::Comment> = shown.collect();
        shown.reverse();
        self.messages.clear();
        for comment in shown {
            self.messages.push(message(comment));
            let panels = comment.attachments.iter().filter_map(|a| match a {
                comments::Attachment::AgentSurface { surface_id } => surface(surface_id),
                _ => None,
            });
            self.messages.extend(panels.map(|s| activity(&s.id, &panel_content(&s))));
        }
        self.snapshot()
    }

    /// AGS-FR-OKNG, AGS-FR-THFK, AGS-FR-VFYD: the last events of the run.
    pub fn finish(&mut self, ended: &Ended) -> Vec<Event> {
        let turns: Vec<String> = self.previews.keys().cloned().collect();
        let mut out: Vec<Event> = turns.iter().flat_map(|turn| self.end_preview(turn)).collect();
        let calls = self.calls.clone();
        out.extend(calls.iter().filter_map(|call| self.result(call, "failed")));
        let interrupts = std::mem::take(&mut self.interrupts);
        let outcome = match ended {
            Ended::Failed(code) => {
                let message = format!("The run failed: {code}.");
                out.push(Event::RunError { message, code: code.clone() });
                return out;
            }
            Ended::Cancelled => Outcome::Cancelled,
            Ended::EndTurn if interrupts.is_empty() => Outcome::Success,
            Ended::EndTurn => Outcome::Interrupt { interrupts },
        };
        out.push(Event::RunFinished {
            thread_id: self.thread_id.clone(),
            run_id: self.run_id.clone(),
            outcome,
            usage: std::mem::take(&mut self.usage),
        });
        out
    }
}
