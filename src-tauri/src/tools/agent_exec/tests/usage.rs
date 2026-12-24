//! IMA-FR-GEXQ: what each CLI reports that a turn used.

use serde_json::json;

use super::*;
use crate::implementation_agents::TurnUsage;
use cli_agents::{CLAUDE_CODE, CODEX};

// GXD-FR-FIUG, SPL-FR-MKSC: Claude Code reports the tokens with the cache
// and the cost in US dollars; the last result event counts.
#[test]
fn claude_code_reports_tokens_and_money() {
    let stdout = [
        json!({ "type": "assistant", "message": {} }).to_string(),
        json!({ "type": "result", "usage": { "input_tokens": 1 }, "total_cost_usd": 0.5 })
            .to_string(),
        json!({ "type": "result", "subtype": "success", "total_cost_usd": 0.25,
            "usage": { "input_tokens": 10, "cache_creation_input_tokens": 5,
                       "cache_read_input_tokens": 100, "output_tokens": 7 } })
        .to_string(),
    ]
    .join("\n");
    assert_eq!(
        CLAUDE_CODE.reported_usage(&stdout),
        Some(TurnUsage { input: 115, output: 7, money: Some(0.25) })
    );
}

// GXD-FR-FIUG, SPL-FR-MKSC: Codex reports tokens alone, summed over its
// turns, and no money is estimated.
#[test]
fn codex_reports_tokens_alone() {
    let stdout = [
        "not json",
        &json!({ "type": "turn.completed", "usage": { "input_tokens": 20, "cached_input_tokens": 5, "output_tokens": 3 } }).to_string(),
        &json!({ "type": "turn.completed", "usage": { "input_tokens": 2, "output_tokens": 1 } }).to_string(),
    ]
    .join("\n");
    assert_eq!(
        CODEX.reported_usage(&stdout),
        Some(TurnUsage { input: 22, output: 4, money: None })
    );
    assert_eq!(CODEX.reported_usage("plain text\n"), None);
}
