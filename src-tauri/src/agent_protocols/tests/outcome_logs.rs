//! The outcome records of the commands (PAB-FR-EVWB, PAB-FR-MYFC).

use std::time::Instant;

use super::*;
use crate::logging::{LogBuffer, LogFilter, LogLevel, LogSink};

#[derive(Clone, Default)]
struct Silent;

impl LogSink for Silent {
    fn publish(&self, _state: &crate::logging::BufferState) {}
}

fn records(buffer: &'static LogBuffer) -> Vec<crate::logging::LogRecord> {
    let _ = buffer.take_pending_flush(Instant::now() + Duration::from_secs(1));
    buffer.query(&LogFilter::default(), None, 100).unwrap().records
}

// PAB-FR-EVWB: a success is an `ai` INFO record and a refusal a WARN record,
// each with the backend id, the protocol, the transport, and the code.
#[test]
fn each_outcome_names_the_backend_and_its_code() {
    static BUFFER: LogBuffer = LogBuffer::new();
    let subject = LogSubject {
        backend_id: Some("pab-1"),
        protocol: Some(Protocol::Acp),
        transport: Some(Transport::AcpWebsocket),
    };
    log_outcome(&Silent, &BUFFER, "verify", subject, &Ok::<(), String>(()));
    log_outcome(&Silent, &BUFFER, "verify", subject, &Err::<(), String>(ERR_REJECTED.into()));
    let records = records(&BUFFER);
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].level, LogLevel::Info);
    assert_eq!(records[1].level, LogLevel::Warn);
    let field = |i: usize, name: &str| {
        records[i].fields.get(name).and_then(|v| v.as_str()).map(str::to_string)
    };
    assert_eq!(field(0, "backendId").as_deref(), Some("pab-1"));
    assert_eq!(field(0, "protocol").as_deref(), Some("acp"));
    assert_eq!(field(0, "transport").as_deref(), Some("acp_websocket"));
    assert_eq!(field(0, "outcome").as_deref(), Some("ok"));
    assert_eq!(field(1, "outcome").as_deref(), Some(ERR_REJECTED));
    assert!(records.iter().all(|r| r.domains.contains(&crate::logging::Domain::Ai)));
}

// PAB-FR-EVWB / PAB-FR-MYFC: the detail of an error (a TLS host, a runtime
// message, an env name) and an error of the store are never logged.
#[test]
fn no_detail_of_an_error_is_logged() {
    static BUFFER: LogBuffer = LogBuffer::new();
    let subject = LogSubject::default();
    for error in [
        "tls_untrusted:unknown_issuer:private.example",
        "image_unavailable:pull access denied for registry.private/agent",
        "env_var_reserved:DOCKER_HOST",
        "could not write /Users/someone/synthesis.toml",
    ] {
        log_outcome(&Silent, &BUFFER, "verify", subject, &Err::<(), String>(error.into()));
    }
    let _ = BUFFER.take_pending_flush(Instant::now() + Duration::from_secs(1));
    let (text, count) = BUFFER.export_text(&LogFilter::default()).unwrap();
    assert_eq!(count, 4);
    for hidden in ["private.example", "registry.private", "DOCKER_HOST", "/Users/someone"] {
        assert!(!text.contains(hidden), "{hidden} reached a log record");
    }
    assert_eq!(outcome_code("tls_untrusted:expired:x"), "tls_untrusted");
    assert_eq!(outcome_code("image_unavailable:x"), ERR_IMAGE_UNAVAILABLE);
    assert_eq!(outcome_code("something else"), "store_failed");
}
