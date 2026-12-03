//! DGC-FR-WQPB: the Logs section.

use super::{Context, DiagnosticItem, Status};
use crate::logging::{LogFilter, LogLevel, BUFFER, BUFFER_CAPACITY};

/// How many records of at least `level` the buffer holds.
fn at_least(level: LogLevel) -> usize {
    let filter = LogFilter { min_level: level, ..LogFilter::default() };
    BUFFER.query(&filter, None, 1).map(|page| page.matched_total).unwrap_or(0)
}

pub fn rows(_context: &Context) -> Vec<DiagnosticItem> {
    let debug = at_least(LogLevel::Debug);
    let info = at_least(LogLevel::Info);
    let warn = at_least(LogLevel::Warn);
    let error = at_least(LogLevel::Error);
    vec![
        DiagnosticItem::new("Capacity", BUFFER_CAPACITY.to_string(), Status::Info),
        DiagnosticItem::new("Records held", debug.to_string(), Status::Info),
        // Each count is its own read, and other threads log between them, so
        // a difference is never taken below zero.
        DiagnosticItem::new("Debug records", debug.saturating_sub(info).to_string(), Status::Info),
        DiagnosticItem::new("Info records", info.saturating_sub(warn).to_string(), Status::Info),
        DiagnosticItem::new(
            "Warning records",
            warn.saturating_sub(error).to_string(),
            Status::Info,
        ),
        DiagnosticItem::new("Error records", error.to_string(), Status::Info),
    ]
}
