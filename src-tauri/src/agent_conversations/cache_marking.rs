//! CVL-FR-TUBB: the HTTP client of an `anthropic` call, which puts the marks of
//! [`CacheMarks`] in the body of the request.
//!
//! The framework marks the tools, the prompt, and the moving end, and gives no way to
//! mark a place inside a message. The provider takes four marks. The mark of the
//! prompt covers the tools, which stand before it, so the mark of the tools gives its
//! place to one of these.

use bytes::Bytes;
use rig::http_client::{
    HttpClientExt, LazyBody, MultipartForm, Request, Response, Result as HttpResult,
    StreamingResponse,
};
use rig::wasm_compat::WasmCompatSend;
use serde_json::{json, Value};
use std::future::Future;

use super::live_part::{split_at_cuts, CacheMarks};

/// The body of a Messages request with `marks` in it, or `None` where it is no such
/// body or no mark finds its place. The caller then sends the body as it is.
pub(super) fn marked_body(body: &[u8], marks: &CacheMarks) -> Option<Bytes> {
    let mut value: Value = serde_json::from_slice(body).ok()?;
    let mut left = marks.0.iter().cloned().peekable();
    let mut placed = 0;
    for message in value.get_mut("messages")?.as_array_mut()? {
        let Some(cuts) = left.peek_mut() else { break };
        if message.get("role").and_then(Value::as_str) != Some("user") {
            continue;
        }
        let blocks = match message.get("content") {
            Some(Value::String(text)) => vec![json!({ "type": "text", "text": text })],
            Some(Value::Array(blocks)) => blocks.clone(),
            _ => continue,
        };
        let longest = cuts.iter().max_by_key(|cut| cut.at.len()).map(|cut| cut.at.clone());
        let opens = |block: &Value| {
            let text = block.get("text").and_then(Value::as_str);
            text.zip(longest.as_deref()).is_some_and(|(text, at)| text.starts_with(at))
        };
        if !blocks.iter().any(opens) {
            continue;
        }
        let mut out = Vec::with_capacity(blocks.len() + 2);
        for block in blocks {
            let Some(text) = block.get("text").and_then(Value::as_str) else {
                out.push(block);
                continue;
            };
            for (part, marked) in split_at_cuts(text, cuts) {
                let mut piece = block.clone();
                piece["text"] = Value::String(part);
                if marked {
                    piece["cache_control"] = json!({ "type": "ephemeral", "ttl": "1h" });
                    placed += 1;
                }
                out.push(piece);
            }
        }
        message["content"] = Value::Array(out);
        left.next();
    }
    if placed == 0 {
        return None;
    }
    for tool in value.get_mut("tools").and_then(Value::as_array_mut).into_iter().flatten() {
        if let Some(tool) = tool.as_object_mut() {
            tool.remove("cache_control");
        }
    }
    serde_json::to_vec(&value).ok().map(Bytes::from)
}

/// The client that sends each request with its marks.
#[derive(Clone, Debug, Default)]
pub(super) struct CacheMarking<C> {
    inner: C,
    marks: CacheMarks,
}

impl<C> CacheMarking<C> {
    pub(super) fn new(inner: C, marks: CacheMarks) -> Self {
        Self { inner, marks }
    }

    fn marked<T: Into<Bytes>>(&self, request: Request<T>) -> Request<Bytes> {
        let (mut parts, body) = request.into_parts();
        let body: Bytes = body.into();
        match marked_body(&body, &self.marks) {
            Some(marked) => {
                // The client counts the new body itself.
                parts.headers.remove(http::header::CONTENT_LENGTH);
                Request::from_parts(parts, marked)
            }
            None => Request::from_parts(parts, body),
        }
    }
}

impl<C: HttpClientExt> HttpClientExt for CacheMarking<C> {
    fn send<T, U>(
        &self,
        req: Request<T>,
    ) -> impl Future<Output = HttpResult<Response<LazyBody<U>>>> + WasmCompatSend + 'static
    where
        T: Into<Bytes>,
        T: WasmCompatSend,
        U: From<Bytes>,
        U: WasmCompatSend + 'static,
    {
        self.inner.send::<Bytes, U>(self.marked(req))
    }

    fn send_multipart<U>(
        &self,
        req: Request<MultipartForm>,
    ) -> impl Future<Output = HttpResult<Response<LazyBody<U>>>> + WasmCompatSend + 'static
    where
        U: From<Bytes>,
        U: WasmCompatSend + 'static,
    {
        self.inner.send_multipart(req)
    }

    fn send_streaming<T>(
        &self,
        req: Request<T>,
    ) -> impl Future<Output = HttpResult<StreamingResponse>> + WasmCompatSend
    where
        T: Into<Bytes> + WasmCompatSend,
    {
        let req = self.marked(req);
        self.inner.send_streaming(req)
    }
}

#[cfg(test)]
mod tests {
    use super::super::live_part::Cut;
    use super::*;

    // CVL-FR-TUBB: the marks stand at the end of the last replayed opening and of the
    // durable part, the tools give their mark up, and no text changes. A tool result
    // that repeats the text of an opening is no opening.
    #[test]
    fn a_body_gets_its_marks_and_keeps_its_text() {
        let cut = |at: &str, marked| Cut { at: at.into(), marked };
        let marks = CacheMarks(vec![
            vec![cut("skills", false), cut("skills first", true)],
            vec![cut("second", true)],
        ]);
        let mark = json!({ "type": "ephemeral", "ttl": "1h" });
        let body = json!({
            "cache_control": mark,
            "tools": [{ "name": "a" }, { "name": "b", "cache_control": mark }],
            "system": [{ "type": "text", "text": "prompt", "cache_control": mark }],
            "messages": [
                { "role": "user", "content": [{ "type": "text", "text": "skills first" }] },
                { "role": "assistant", "content": [{ "type": "tool_use", "id": "1", "name": "a", "input": {} }] },
                { "role": "user", "content": [{ "type": "tool_result", "tool_use_id": "1", "content": "second" }] },
                { "role": "user", "content": "second\n\nlive" },
            ],
        });
        let sent = marked_body(body.to_string().as_bytes(), &marks).expect("a marked body");
        let sent: Value = serde_json::from_slice(&sent).unwrap();
        assert_eq!(
            sent["messages"][0]["content"],
            json!([
                { "type": "text", "text": "skills" },
                { "type": "text", "text": " first", "cache_control": mark },
            ])
        );
        assert_eq!(sent["messages"][2], body["messages"][2]);
        assert_eq!(
            sent["messages"][3]["content"],
            json!([
                { "type": "text", "text": "second", "cache_control": mark },
                { "type": "text", "text": "\n\nlive" },
            ])
        );
        let marked = sent.to_string().matches("cache_control").count();
        assert_eq!(marked, 4, "{sent}");
        assert!(sent["tools"][1].get("cache_control").is_none());
    }

    // CVL-FR-TUBB: a body in which no mark finds its place is sent as it is.
    #[test]
    fn a_body_with_no_place_for_a_mark_is_left_alone() {
        let marks = CacheMarks(vec![vec![Cut { at: "other".into(), marked: true }]]);
        let body = json!({ "messages": [{ "role": "user", "content": "text" }] }).to_string();
        assert_eq!(marked_body(body.as_bytes(), &marks), None);
        assert_eq!(marked_body(b"not json", &marks), None);
    }
}
