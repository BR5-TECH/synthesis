use super::*;
use crate::logging::{LogBuffer, LogFilter, LogLevel, LogRecord};
use crate::ticket_search::tests::Fixture;
use crate::ticket_search::SourceError;

fn call(
    fixture: &Fixture,
    buffer: &'static LogBuffer,
    query: &str,
    limit: Option<i64>,
) -> Result<TicketSearchOutput, PlanRefusal> {
    TicketSearchTool::with_buffer(fixture.handle(), buffer)
        .run(&TicketSearchArgs { query: query.into(), limit })
}

fn records(buffer: &LogBuffer) -> Vec<LogRecord> {
    let filter = LogFilter { min_level: LogLevel::Debug, ..LogFilter::default() };
    buffer.query(&filter, None, 100).unwrap().records
}

// TKS-FR-RMTV, TKS-FR-UTIE, TKS-FR-ARAQ, TKS-FR-SSFG: the result shape, the
// limit, and records with no query and no title.
#[test]
fn a_result_carries_the_notice_and_the_records_hold_no_text() {
    let fixture = Fixture::new();
    fixture.enable();
    static BUFFER: LogBuffer = LogBuffer::new();
    let buffer = &BUFFER;

    let output = call(&fixture, buffer, "export crashes", Some(99)).unwrap();
    let json = serde_json::to_value(&output).unwrap();
    assert_eq!(json["notice"], NOTICE);
    assert!(json.get("indexState").is_none());
    assert_eq!(json["tickets"][0]["number"], 1);
    assert_eq!(json["tickets"][0]["type"], "Bug");
    assert_eq!(call(&fixture, buffer, "zzzz", None).unwrap().tickets, []);
    assert_eq!(normalize_limit(None), 5);
    assert_eq!((normalize_limit(Some(-3)), normalize_limit(Some(99))), (1, 20));

    let records = records(buffer);
    assert_eq!(records.len(), 2);
    assert!(records.iter().all(|r| r.level == LogLevel::Info));
    let text = serde_json::to_string(&records).unwrap();
    assert!(!text.contains("export") && !text.contains("Export"), "{text}");
}

// TKS-FR-HTIS: a blank query and a search that is off are refusals.
#[test]
fn a_blank_query_or_a_search_that_is_off_is_refused() {
    let fixture = Fixture::new();
    static BUFFER: LogBuffer = LogBuffer::new();
    let buffer = &BUFFER;

    let off = call(&fixture, buffer, "export", None).unwrap_err();
    assert_eq!((off.code, off.retryable), ("ticket_search_off", false));
    let blank = call(&fixture, buffer, "  ", None).unwrap_err();
    assert_eq!((blank.code, blank.retryable), ("invalid_arguments", true));
    assert!(records(buffer).iter().all(|r| r.level == LogLevel::Warn));
}

// TKS-FR-IGTZ: a partial index is named, so that the agent does not report
// that a ticket does not exist.
#[test]
fn a_partial_index_is_named_in_the_result() {
    let fixture = Fixture::new();
    *fixture.source.failures.lock().unwrap() =
        vec![Some(SourceError::Failed("github_unreachable".into()))];
    fixture.enable();

    static BUFFER: LogBuffer = LogBuffer::new();

    let output = call(&fixture, &BUFFER, "export", None).unwrap();

    assert_eq!(
        output.index_state.as_deref(),
        Some(
            "The ticket index is not complete, and its last update failed. Last successful \
             update: never. A ticket that is not in this result can exist."
        )
    );
}
