//! LVT-FR-ZZDH: a gateway that does not know `stream` answers a streamed call with the
//! whole reply. The provider made it and counts it, so it is read and not asked for again.

use bytes::Bytes;
use futures_util::{stream, StreamExt};
use http::header::{CONTENT_LENGTH, CONTENT_TYPE};
use http::HeaderValue;
use rig::http_client::{Result as HttpResult, StreamingResponse};
use serde_json::{json, Value};

/// The whole reply of the Chat Completions route, as the events of a stream. `None` where
/// the body is no such reply.
fn events_of(body: &[u8]) -> Option<Bytes> {
    let whole: Value = serde_json::from_slice(body).ok()?;
    let choice = whole.get("choices")?.get(0)?;
    let mut delta = choice.get("message").filter(|message| message.is_object())?.clone();
    // Only a part of a stream names the place of a call.
    let calls = delta.get_mut("tool_calls").and_then(Value::as_array_mut);
    for (at, call) in calls.into_iter().flatten().enumerate() {
        call.as_object_mut()?.insert("index".into(), json!(at));
    }
    let part = |choices: Value, usage: &Value| {
        let event = json!({
            "id": whole["id"], "created": whole["created"], "model": whole["model"],
            "object": "chat.completion.chunk", "choices": choices, "usage": usage,
        });
        format!("data: {event}\n\n")
    };
    let of_choice =
        |delta: Value, end: &Value| json!([{ "index": 0, "delta": delta, "finish_reason": end }]);
    let events = [
        part(of_choice(delta, &Value::Null), &Value::Null),
        part(of_choice(json!({}), &choice["finish_reason"]), &Value::Null),
        part(json!([]), &whole["usage"]),
        "data: [DONE]\n\n".to_string(),
    ];
    Some(Bytes::from(events.concat()))
}

fn is_json(response: &StreamingResponse) -> bool {
    let kind = response.headers().get(CONTENT_TYPE).and_then(|kind| kind.to_str().ok());
    response.status().is_success() && kind.is_some_and(|kind| kind.starts_with("application/json"))
}

/// `response`, with a whole reply in it given as a stream. Each other one passes unchanged.
pub(in super::super) async fn as_stream(
    response: StreamingResponse,
) -> HttpResult<StreamingResponse> {
    if !is_json(&response) {
        return Ok(response);
    }
    let (mut parts, mut body) = response.into_parts();
    let mut whole = Vec::new();
    while let Some(piece) = body.next().await {
        whole.extend_from_slice(&piece?);
    }
    let body = match events_of(&whole) {
        Some(events) => {
            parts.headers.insert(CONTENT_TYPE, HeaderValue::from_static("text/event-stream"));
            parts.headers.remove(CONTENT_LENGTH);
            events
        }
        None => Bytes::from(whole),
    };
    let body = stream::iter([Ok::<Bytes, rig::http_client::Error>(body)]);
    Ok(StreamingResponse::from_parts(parts, Box::pin(body)))
}

#[cfg(test)]
mod tests {
    use super::*;

    // LVT-FR-ZZDH: what is no reply stays as it is, so its failure is read as before.
    #[test]
    fn only_a_whole_reply_becomes_events() {
        for (name, body) in [
            ("an error", json!({ "error": { "message": "no" } }).to_string()),
            ("no choice", json!({ "choices": [] }).to_string()),
            ("another route", json!({ "output": [] }).to_string()),
            ("no JSON", "<html>".to_string()),
        ] {
            assert!(events_of(body.as_bytes()).is_none(), "{name}");
        }
    }
}
