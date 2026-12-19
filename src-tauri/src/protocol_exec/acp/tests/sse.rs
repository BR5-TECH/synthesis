//! The server-sent events reader (EAP-FR-ZHNE).

use super::super::sse::{SseParser, MAX_EVENT_BYTES};

// EAP-FR-ZHNE: an event is its data lines up to a blank line, and a chunk
// boundary inside a line changes nothing.
#[test]
fn events_are_whole_across_chunk_boundaries() {
    let mut parser = SseParser::new();
    assert!(parser.push(b"data: {\"a\"").unwrap().is_empty());
    let events = parser.push(b":1}\n\ndata: x\r\ndata: y\n\n").unwrap();
    assert_eq!(events, vec!["{\"a\":1}".to_string(), "x\ny".to_string()]);
}

// EAP-FR-ZHNE: comments and the other fields carry no data.
#[test]
fn comments_and_other_fields_are_dropped() {
    let mut parser = SseParser::new();
    let events = parser.push(b": keep-alive\nevent: message\nid: 7\nretry: 10\n\n").unwrap();
    assert!(events.is_empty());
}

// EAP-FR-ZHNE: an event that grows past the limit is refused.
#[test]
fn an_event_past_the_limit_is_refused() {
    let mut parser = SseParser::new();
    let big = vec![b'a'; MAX_EVENT_BYTES + 1];
    assert!(parser.push(&big).is_err());
}
