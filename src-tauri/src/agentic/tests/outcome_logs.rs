//! The outcome records of a selection and of a detection (AIC-FR-GBLX).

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

fn field<'a>(record: &'a crate::logging::LogRecord, name: &str) -> Option<&'a str> {
    record.fields.get(name).and_then(|value| value.as_str())
}

// AIC-FR-GBLX: a selection that succeeds is an `INFO` record with the vendor
// and the code `ok`, and one refused as not verified is a `WARN` record with
// that code.
#[test]
fn a_selection_records_its_vendor_and_its_outcome_code() {
    static BUFFER: LogBuffer = LogBuffer::new();
    let h = claude_harness();
    verify_integration_impl(&h.store, &h.ai, "claude_code", &claude_config(Some(SAMPLE_TOKEN)))
        .unwrap();

    let ok = set_active_impl(&h.store, &h.ai, "claude_code");
    log_selection_outcome(&Silent, &BUFFER, "active", Some("claude_code"), &ok);
    let refused = set_active_impl(&h.store, &h.ai, "claude_agent_api");
    log_selection_outcome(&Silent, &BUFFER, "active", Some("claude_agent_api"), &refused);
    let project = set_project_impl(&h.store, &h.ai, "", Some("claude_code"));
    log_selection_outcome(&Silent, &BUFFER, "project", Some("claude_code"), &project);

    let records = records(&BUFFER);
    assert_eq!(records.len(), 3);
    assert_eq!(records[0].level, LogLevel::Info);
    assert_eq!(field(&records[0], "vendor"), Some("claude_code"));
    assert_eq!(field(&records[0], "outcome"), Some("ok"));
    assert_eq!(records[1].level, LogLevel::Warn);
    assert_eq!(field(&records[1], "outcome"), Some(ERR_NOT_VERIFIED));
    assert_eq!(field(&records[2], "scope"), Some("project"));
    assert_eq!(field(&records[2], "outcome"), Some(ERR_NO_PROJECT));
}

// AIC-FR-GBLX: an error of the store is the code `store_failed`, and its text,
// which can name a path, is in no record.
#[test]
fn a_store_failure_is_a_code_and_never_its_text() {
    static BUFFER: LogBuffer = LogBuffer::new();
    let failed: Result<(), String> = Err("could not write /Users/someone/synthesis.toml".into());
    log_selection_outcome(&Silent, &BUFFER, "active", Some("codex"), &failed);
    let _ = BUFFER.take_pending_flush(Instant::now() + Duration::from_secs(1));
    let (text, count) = BUFFER.export_text(&LogFilter::default()).unwrap();
    assert_eq!(count, 1);
    assert!(text.contains("store_failed"));
    assert!(!text.contains("/Users/someone"));
}

// AIC-FR-GBLX: a detection records whether a binary was found and never its
// path, and a refused detection records its code.
#[test]
fn a_detection_records_whether_a_binary_was_found_and_no_path() {
    static BUFFER: LogBuffer = LogBuffer::new();
    let found: Result<DetectedBinary, String> =
        Ok(DetectedBinary { path: Some("/Users/someone/bin/claude".into()) });
    log_detect_outcome(&Silent, &BUFFER, "claude_code", &found);
    let refused: Result<DetectedBinary, String> = Err(ERR_NOT_A_CLI_INTEGRATION.into());
    log_detect_outcome(&Silent, &BUFFER, "claude_agent_api", &refused);

    let records = records(&BUFFER);
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].fields.get("found"), Some(&serde_json::json!(true)));
    assert_eq!(records[1].level, LogLevel::Warn);
    assert_eq!(field(&records[1], "outcome"), Some(ERR_NOT_A_CLI_INTEGRATION));
    let (text, _) = BUFFER.export_text(&LogFilter::default()).unwrap();
    assert!(!text.contains("/Users/someone"));
}

// AIC-FR-GBLX: a stage selection is one record with the stage, the vendor and
// the outcome code. A stage outside the closed set is logged as `unknown`,
// never as the text it carried.
#[test]
fn a_stage_selection_records_its_stage_vendor_and_outcome_code() {
    static BUFFER: LogBuffer = LogBuffer::new();
    let h = claude_harness();
    verify_integration_impl(&h.store, &h.ai, "claude_code", &claude_config(Some(SAMPLE_TOKEN)))
        .unwrap();

    let ok = set_project_stage_impl(&h.store, &h.ai, "/dev/acme", "work", Some("claude_code"));
    log_stage_selection_outcome(&Silent, &BUFFER, "work", Some("claude_code"), &ok);
    let refused = set_project_stage_impl(&h.store, &h.ai, "/dev/acme", "review", Some("codex"));
    log_stage_selection_outcome(&Silent, &BUFFER, "review", Some("codex"), &refused);
    let odd = set_project_stage_impl(&h.store, &h.ai, "/dev/acme", "../x", None);
    log_stage_selection_outcome(&Silent, &BUFFER, "../x", None, &odd);

    let records = records(&BUFFER);
    assert_eq!(records.len(), 3);
    assert_eq!(records[0].level, LogLevel::Info);
    assert_eq!(field(&records[0], "scope"), Some("stage"));
    assert_eq!(field(&records[0], "stage"), Some("work"));
    assert_eq!(field(&records[0], "vendor"), Some("claude_code"));
    assert_eq!(field(&records[0], "outcome"), Some("ok"));
    assert_eq!(records[1].level, LogLevel::Warn);
    assert_eq!(field(&records[1], "stage"), Some("review"));
    assert_eq!(field(&records[1], "outcome"), Some(ERR_NOT_VERIFIED));
    assert_eq!(field(&records[2], "stage"), Some("unknown"));
    assert_eq!(field(&records[2], "outcome"), Some(ERR_UNKNOWN_STAGE));
}
