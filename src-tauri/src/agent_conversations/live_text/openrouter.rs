//! LVT-FR-NVWR: the answer of OpenRouter that comes in parts, put together to the shape
//! of one that comes whole. One reader then reads both.

use std::collections::BTreeMap;

use futures_util::{Stream, StreamExt};
use openrouter_rs::error::OpenRouterError;
use openrouter_rs::types::completion::CompletionsResponse;
use serde_json::{json, Value};

use super::super::*;
use super::stream::{Said, TextSink};

#[derive(Default)]
struct Call {
    id: Option<String>,
    name: Option<String>,
    arguments: String,
}

#[derive(Default)]
struct Parts {
    text: String,
    calls: BTreeMap<u32, Call>,
    details: Vec<Value>,
    finish_reason: Option<Value>,
    /// The fields that stand on each part, or on the last one alone.
    whole: serde_json::Map<String, Value>,
}

impl Parts {
    fn take(&mut self, part: &CompletionsResponse, sink: &TextSink) {
        let value = serde_json::to_value(part).unwrap_or_default();
        for name in ["id", "created", "model", "provider", "usage"] {
            if let Some(found) = value.get(name).filter(|found| !found.is_null()) {
                self.whole.insert(name.to_string(), found.clone());
            }
        }
        for choice in &part.choices {
            if let Some(text) = choice.content().filter(|text| !text.is_empty()) {
                self.text.push_str(text);
                sink(Said::Text(text));
            }
            for detail in choice.reasoning_details().unwrap_or_default() {
                self.details.extend(serde_json::to_value(detail));
            }
            for piece in choice.partial_tool_calls().unwrap_or_default() {
                let mut at = piece.index.unwrap_or(0);
                // Some providers give each call the same number, or none.
                let id = piece.id.as_ref().filter(|id| !id.is_empty());
                match id.map(|id| self.calls.iter().find(|(_, c)| c.id.as_ref() == Some(id))) {
                    Some(Some((held, _))) => at = *held,
                    Some(None) if self.calls.get(&at).is_some_and(|c| c.id.is_some()) => {
                        at = self.calls.keys().last().map_or(0, |last| last + 1);
                    }
                    None if piece.index.is_none() => {
                        at = self.calls.keys().last().copied().unwrap_or(0);
                    }
                    _ => {}
                }
                let call = self.calls.entry(at).or_default();
                if let Some(id) = id {
                    call.id = Some(id.clone());
                }
                if let Some(function) = &piece.function {
                    if let Some(name) = &function.name {
                        call.name = Some(name.clone());
                    }
                    call.arguments.push_str(function.arguments.as_deref().unwrap_or_default());
                }
            }
            if let Some(reason) = choice.finish_reason() {
                self.finish_reason = serde_json::to_value(reason).ok();
            }
        }
    }

    /// `None` where the answer has no end, so a part of it is missing.
    fn whole(mut self) -> Option<CompletionsResponse> {
        let reason = self.finish_reason?;
        let calls: Vec<Value> = self
            .calls
            .into_iter()
            .map(|(index, call)| {
                json!({
                    "id": call.id, "type": "function", "index": index,
                    "function": { "name": call.name, "arguments": call.arguments },
                })
            })
            .collect();
        let mut message = json!({ "role": "assistant", "content": self.text });
        if !calls.is_empty() {
            message["tool_calls"] = Value::Array(calls);
        }
        if !self.details.is_empty() {
            message["reasoning_details"] = Value::Array(self.details);
        }
        let choice = json!({ "index": 0, "finish_reason": reason, "message": message });
        self.whole.insert("choices".into(), json!([choice]));
        self.whole.insert("object".into(), json!("chat.completion"));
        serde_json::from_value(Value::Object(self.whole)).ok()
    }
}

/// Read the stream to its end, and give each text to `sink`.
// Reason: `CallFailure` is the error of the whole completion seam; a box would change about 26 signatures.
#[allow(clippy::result_large_err)]
pub(in super::super) async fn whole_of(
    mut stream: impl Stream<Item = Result<CompletionsResponse, OpenRouterError>> + Unpin,
    sink: &TextSink,
) -> Result<CompletionsResponse, CallFailure> {
    let mut parts = Parts::default();
    while let Some(part) = stream.next().await {
        parts.take(&part.map_err(|error| openrouter_failure(&error))?, sink);
    }
    parts.whole().ok_or_else(|| CallFailure::unreachable(class::RESET))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(choice: Value, more: Value) -> CompletionsResponse {
        let mut value = json!({
            "id": "gen-1", "created": 1, "model": "m", "object": "chat.completion.chunk",
            "provider": "Up", "choices": [choice],
        });
        value.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        serde_json::from_value(value).unwrap()
    }

    fn read(parts: Vec<CompletionsResponse>) -> (Result<CompletionsResponse, CallFailure>, String) {
        let seen = Arc::<Mutex<String>>::default();
        let kept = Arc::clone(&seen);
        let sink: TextSink = Arc::new(move |said| match said {
            Said::Text(text) => kept.lock().unwrap().push_str(text),
            Said::Again => kept.lock().unwrap().clear(),
            Said::Reasoning(_) | Said::Activity(_) => {}
        });
        let stream = futures_util::stream::iter(parts.into_iter().map(Ok));
        let whole = tauri::async_runtime::block_on(whole_of(stream, &sink));
        let seen = seen.lock().unwrap().clone();
        (whole, seen)
    }

    // LVT-FR-NVWR: the text, the tool calls, the tokens, the cost, and the upstream of an
    // answer in parts are those of a whole one.
    #[test]
    fn the_parts_of_an_answer_give_the_whole_one() {
        let delta = |delta: Value| json!({ "index": 0, "finish_reason": null, "delta": delta });
        let piece = |id: Value, name: Value, arguments: &str| {
            let function = json!({ "name": name, "arguments": arguments });
            json!({ "tool_calls": [{ "index": 1, "id": id, "type": "function", "function": function }] })
        };
        let end = json!({ "index": 0, "finish_reason": "tool_calls", "delta": { "content": "" } });
        let usage = json!({ "usage": {
            "prompt_tokens": 100, "completion_tokens": 7, "total_tokens": 107, "cost": 0.5,
            "prompt_tokens_details": { "cached_tokens": 80 },
        }});
        let none = json!({});
        let parts = vec![
            part(delta(json!({ "role": "assistant", "content": "I look " })), none.clone()),
            part(delta(json!({ "content": "it up." })), none.clone()),
            part(delta(piece(json!("c1"), json!("recall"), "{\"que")), none.clone()),
            part(delta(piece(Value::Null, Value::Null, "ry\":\"x\"}")), none.clone()),
            part(end, none),
            part(delta(json!({ "content": "" })), usage),
        ];
        let (whole, seen) = read(parts.clone());
        assert_eq!(seen, "I look it up.");
        let reply = reply_from_openrouter(&whole.unwrap(), "live-parts", 1);
        assert_eq!(reply.text, "I look it up.");
        assert_eq!(reply.tool_calls.len(), 1);
        assert_eq!(reply.tool_calls[0].id.to_string(), "c1");
        assert_eq!(reply.tool_calls[0].function.arguments_value(), json!({ "query": "x" }));
        assert_eq!(reply.input_tokens, Some(InputTokens { cached: 80, uncached: 20 }));
        assert_eq!((reply.output_tokens, reply.reported_money), (Some(7), Some(0.5)));
        assert_eq!(reply.served_by.as_deref(), Some("Up"));
        assert_eq!(reply.finish_reason.as_deref(), Some("tool_calls"));

        let (cut, seen) = read(parts[..2].to_vec());
        assert_eq!(seen, "I look it up.");
        assert_eq!(cut.unwrap_err().class, class::RESET, "an answer with no end is not whole");
    }

    // LVT-FR-NVWR: two calls stay two, also where a provider numbers them badly.
    #[test]
    fn two_calls_with_one_number_or_none_stay_two() {
        for (name, first, second) in [
            ("a number each", json!(0), json!(1)),
            ("one number", json!(0), json!(0)),
            ("no number", Value::Null, Value::Null),
        ] {
            let piece = |index: &Value, id: Value, arguments: &str| {
                let call = json!({
                    "index": index, "id": id, "type": "function",
                    "function": { "name": id.as_str().map(|_| "recall"), "arguments": arguments },
                });
                let delta = json!({ "tool_calls": [call] });
                part(json!({ "index": 0, "finish_reason": null, "delta": delta }), json!({}))
            };
            let end = json!({ "index": 0, "finish_reason": "tool_calls", "delta": {} });
            let mut parts = Vec::new();
            for (index, id, word) in [(&first, "c1", "a"), (&second, "c2", "b")] {
                parts.push(piece(index, json!(id), "{\"query\":"));
                // Where the calls share a number, each piece of the second names it.
                let id = if name == "one number" { json!(id) } else { Value::Null };
                parts.push(piece(index, id, &format!("\"{word}\"}}")));
            }
            parts.push(part(end, json!({})));
            let reply = reply_from_openrouter(&read(parts).0.unwrap(), "live-two", 1);
            let made: Vec<_> = reply
                .tool_calls
                .iter()
                .map(|c| (c.id.to_string(), c.function.arguments_value()["query"].clone()))
                .collect();
            assert_eq!(made, [("c1".into(), json!("a")), ("c2".into(), json!("b"))], "{name}");
        }
    }
}
