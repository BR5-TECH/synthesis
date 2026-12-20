//! GXD-FR-FIUG, GXD-FR-GXIA, SPL-FR-MKSC: the tokens and the money that the
//! backend of a turn reported, read from what the turn wrote on stdout. Pure:
//! nothing is estimated, and a value that the backend did not report is
//! absent.
//!
//! - Claude Code writes one `result` event per turn. It holds `usage`, with
//!   the input tokens split by the cache, and `total_cost_usd`.
//! - Codex writes a `turn.completed` event with `usage` for each turn of the
//!   session. It reports no cost.
//! - An ACP or A2A backend reports no token count per turn here.

use serde_json::{Map, Value};

/// What the backend reported for one turn.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TurnUsage {
    pub input: u64,
    pub output: u64,
    /// SPL-FR-MKSC: US dollars, where the backend reported a cost.
    pub money: Option<f64>,
}

fn number(object: &Map<String, Value>, key: &str) -> u64 {
    object.get(key).and_then(Value::as_u64).unwrap_or(0)
}

/// Claude Code: the input tokens are the uncached input, the cache writes,
/// and the cache reads together.
fn claude_usage(event: &Map<String, Value>) -> Option<TurnUsage> {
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

/// Codex: the input tokens include the cached input.
fn codex_usage(event: &Map<String, Value>) -> Option<TurnUsage> {
    let usage = event.get("usage").and_then(Value::as_object)?;
    Some(TurnUsage {
        input: number(usage, "input_tokens"),
        output: number(usage, "output_tokens"),
        money: None,
    })
}

/// GXD-FR-FIUG: the usage of one turn from its stdout. The last Claude Code
/// `result` event counts; each Codex `turn.completed` event adds up. Where
/// the stream reports nothing, the answer is `None`.
pub fn usage_of_stdout(stdout: &str) -> Option<TurnUsage> {
    let mut claude: Option<TurnUsage> = None;
    let mut codex: Option<TurnUsage> = None;
    for line in stdout.lines() {
        let line = line.trim();
        if !line.starts_with('{') {
            continue;
        }
        let Ok(Value::Object(event)) = serde_json::from_str::<Value>(line) else { continue };
        match event.get("type").and_then(Value::as_str) {
            Some("result") => {
                if let Some(u) = claude_usage(&event) {
                    claude = Some(u);
                }
            }
            Some("turn.completed") => {
                if let Some(u) = codex_usage(&event) {
                    let sum = codex.get_or_insert_with(TurnUsage::default);
                    sum.input = sum.input.saturating_add(u.input);
                    sum.output = sum.output.saturating_add(u.output);
                }
            }
            _ => {}
        }
    }
    claude.or(codex)
}
