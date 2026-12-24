//! What Codex reports that a turn used (GXD-FR-FIUG). It writes a
//! `turn.completed` event with `usage` for each turn of the session, and
//! reports no cost.

use serde_json::{Map, Value};

use crate::implementation_agents::TurnUsage;

/// The usage of each `turn.completed` event, added up. The input tokens
/// include the cached input.
pub fn reported_usage(stdout: &str) -> Option<TurnUsage> {
    let number =
        |usage: &Map<String, Value>, key: &str| usage.get(key).and_then(Value::as_u64).unwrap_or(0);
    stdout
        .lines()
        .filter_map(|line| serde_json::from_str::<Map<String, Value>>(line.trim()).ok())
        .filter(|event| event.get("type").and_then(Value::as_str) == Some("turn.completed"))
        .filter_map(|event| event.get("usage").and_then(Value::as_object).cloned())
        .fold(None, |sum: Option<TurnUsage>, usage| {
            let mut sum = sum.unwrap_or_default();
            sum.input = sum.input.saturating_add(number(&usage, "input_tokens"));
            sum.output = sum.output.saturating_add(number(&usage, "output_tokens"));
            Some(sum)
        })
}
