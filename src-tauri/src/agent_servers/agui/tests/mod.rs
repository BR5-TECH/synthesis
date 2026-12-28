//! The tests of the AG-UI server. `input` and `encode` test the rules, and
//! `endpoint` uses a real socket and the desk of `fake_desk`. The desk of the
//! application is tested with a scripted model in
//! `agent_conversations::tests::agui_desk`.

mod encode;
mod endpoint;
mod input;

use serde_json::{json, Value};

use crate::agent_servers::Running;
use crate::agui_events::tests::faults;

/// The conversation of a client, made from the events as the protocol says.
pub(crate) struct Shown(Vec<Value>);

impl Shown {
    /// The client that sent `input`.
    fn of(input: &Value) -> Shown {
        Shown(input["messages"].as_array().unwrap().clone())
    }

    pub(crate) fn take(&mut self, event: &Value) {
        assert_eq!(faults(event), Vec::<String>::new(), "AGS-FR-FEKC: {event}");
        let at = |messages: &[Value], id: &Value| messages.iter().position(|m| m["id"] == *id);
        match event["type"].as_str().unwrap() {
            "TEXT_MESSAGE_START" => {
                assert!(at(&self.0, &event["messageId"]).is_none(), "one start: {event}");
                self.0.push(json!({
                    "id": event["messageId"], "name": event["name"], "content": "", "open": true,
                }));
            }
            "TEXT_MESSAGE_CONTENT" => {
                let at = at(&self.0, &event["messageId"]).expect("an open message");
                let text = self.0[at]["content"].as_str().unwrap().to_string();
                self.0[at]["content"] = json!(text + event["delta"].as_str().unwrap());
            }
            "TEXT_MESSAGE_END" => {
                let at = at(&self.0, &event["messageId"]).expect("an open message");
                self.0[at]["open"] = json!(false);
            }
            "MESSAGES_SNAPSHOT" => {
                assert!(self.0.iter().all(|m| m["open"] != true), "a snapshot closes first");
                self.0 = event["messages"].as_array().unwrap().clone();
            }
            "ACTIVITY_SNAPSHOT" => {
                assert!(at(&self.0, &event["messageId"]).is_none(), "one panel: {event}");
                self.0.push(json!({
                    "id": event["messageId"], "role": "activity",
                    "activityType": event["activityType"], "content": event["content"],
                }));
            }
            "RUN_FINISHED" | "RUN_ERROR" => {
                assert!(self.0.iter().all(|m| m["open"] != true), "the end closes first");
            }
            _ => {}
        }
    }

    /// The texts of the conversation.
    pub(crate) fn texts(&self) -> Vec<String> {
        let said = self.0.iter().filter(|m| m["role"] != "tool");
        said.filter_map(|m| m["content"].as_str()).map(str::to_string).collect()
    }
}

/// The input of a run with one message.
pub(crate) fn says(thread: &str, text: &str) -> Value {
    json!({
        "threadId": thread, "runId": "r1", "protocolVersion": "1.0",
        "messages": [{ "id": "u1", "role": "user", "content": text }],
    })
}

/// The input of a run with no message.
pub(crate) fn starts(synthesis: Value) -> Value {
    json!({
        "threadId": "gerald", "runId": "r1", "messages": [],
        "forwardedProps": { "synthesis": synthesis },
    })
}

/// A run that a client reads.
pub(crate) struct Reader {
    response: reqwest013::Response,
    buffer: Vec<u8>,
    pub shown: Shown,
}

pub(crate) async fn post(running: &Running, input: &Value) -> reqwest013::Response {
    let request = reqwest013::Client::new().post(format!("http://{}/agui", running.address));
    let request = request.header("authorization", format!("Bearer {}", running.token));
    request.body(input.to_string()).send().await.expect("an answer")
}

impl Reader {
    pub(crate) async fn open(running: &Running, input: &Value) -> Reader {
        let response = post(running, input).await;
        assert_eq!(response.status().as_u16(), 200);
        assert_eq!(response.headers()["content-type"], "text/event-stream");
        Reader { response, buffer: Vec::new(), shown: Shown::of(input) }
    }

    /// The next event, or `None` at the end of the stream.
    pub(crate) async fn next(&mut self) -> Option<Value> {
        loop {
            if let Some(end) = self.buffer.windows(2).position(|w| w == b"\n\n") {
                let event: Vec<u8> = self.buffer.drain(..end + 2).collect();
                let data = event.strip_prefix(b"data: ").expect("one data line");
                let event: Value = serde_json::from_slice(data).expect("json");
                self.shown.take(&event);
                return Some(event);
            }
            let chunk = self.response.chunk().await.expect("a whole stream")?;
            self.buffer.extend_from_slice(&chunk);
        }
    }

    /// The events up to one of the type `last`.
    pub(crate) async fn until(&mut self, last: &str) -> Vec<Value> {
        let mut events = Vec::new();
        while let Some(event) = self.next().await {
            let is_last = event["type"] == last;
            events.push(event);
            if is_last {
                return events;
            }
        }
        panic!("no {last} in {events:?}");
    }

    /// Each event up to the end of the stream.
    pub(crate) async fn rest(&mut self) -> Vec<Value> {
        let mut events = Vec::new();
        while let Some(event) = self.next().await {
            events.push(event);
        }
        events
    }
}

pub(crate) fn types(events: &[Value]) -> Vec<&str> {
    events.iter().map(|e| e["type"].as_str().unwrap()).collect()
}
