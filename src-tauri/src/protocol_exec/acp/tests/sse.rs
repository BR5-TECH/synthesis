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

// RDG-FR-PIKV: a reader of results with files permits a longer event, and such
// an event is whole when it comes in parts.
#[test]
fn a_reader_holds_an_event_up_to_its_own_limit() {
    let mut parser = SseParser::with_limit(2 * MAX_EVENT_BYTES);
    let mut line = b"data: ".to_vec();
    line.resize(MAX_EVENT_BYTES + 100, b'a');
    assert!(parser.push(&line).unwrap().is_empty());
    let events = parser.push(b"\n\n").unwrap();
    assert_eq!(events.iter().map(String::len).collect::<Vec<_>>(), [MAX_EVENT_BYTES + 94]);
}
