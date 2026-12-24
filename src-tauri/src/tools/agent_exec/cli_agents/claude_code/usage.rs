//! What Claude Code reports that a turn used (GXD-FR-FIUG, SPL-FR-MKSC). It
//! writes one `result` event per turn, with `usage` and `total_cost_usd`.

use serde_json::{Map, Value};

use crate::implementation_agents::TurnUsage;

fn number(object: &Map<String, Value>, key: &str) -> u64 {
    object.get(key).and_then(Value::as_u64).unwrap_or(0)
}

/// The input tokens are the uncached input, the cache writes, and the cache
/// reads together.
fn usage_of(event: &Map<String, Value>) -> Option<TurnUsage> {
    let usage = event.get("usage").and_then(Value::as_object);
    let money =
        event.get("total_cost_usd").and_then(Value::as_f64).filter(|m| m.is_finite() && *m >= 0.0);
    if usage.is_none() && money.is_none() {
        return None;
    }
    let (input, output) = usage
        .map(|u| {
            let input = number(u, "input_tokens")
                .saturating_add(number(u, "cache_creation_input_tokens"))
                .saturating_add(number(u, "cache_read_input_tokens"));
            (input, number(u, "output_tokens"))
        })
        .unwrap_or((0, 0));
    Some(TurnUsage { input, output, money })
}

/// The usage of the last `result` event that reports one.
pub fn reported_usage(stdout: &str) -> Option<TurnUsage> {
    stdout
        .lines()
        .rev()
        .filter_map(|line| serde_json::from_str::<Map<String, Value>>(line.trim()).ok())
        .filter(|event| event.get("type").and_then(Value::as_str) == Some("result"))
        .find_map(|event| usage_of(&event))
}
