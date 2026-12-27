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
        CLAUDE_CODE.reported_usage(&stdout, None),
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
        CODEX.reported_usage(&stdout, None),
        Some(TurnUsage { input: 22, output: 4, money: None })
    );
    assert_eq!(CODEX.reported_usage("plain text\n", None), None);
}

// IMA-FR-GEXQ, IMA-FR-OSUH, IMA-FR-ZNKT: the report of a turn carries the usage
// that its own CLI reads from the output, and says that the agent may still run
// where its container was not removed.
#[test]
fn the_report_of_a_turn_carries_its_usage_and_what_may_still_run() {
    let claude = json!({ "type": "result", "total_cost_usd": 0.5,
        "usage": { "input_tokens": 3, "output_tokens": 2 } })
    .to_string();
    let codex = codex_stdout(&envelope_json("success"));
    for (vendor, stdout, removed, usage) in [
        ("claude_code", claude, true, Some(TurnUsage { input: 3, output: 2, money: Some(0.5) })),
        ("codex", codex.clone(), true, Some(TurnUsage { input: 2, output: 4, money: None })),
        ("claude_code", codex, false, None),
    ] {
        let ended = runtime::RuntimeOutcome {
            stdout: runtime::CapturedStream { bytes: stdout.into_bytes(), truncated: false },
            ..sandbox::cancelled_outcome()
        };
        let cli = cli_agents::cli_agent(vendor).expect("a CLI that runs");
        let started = std::time::Instant::now();
        let mut execution =
            AgentCliExecutor::default().interpret(cli, ended, started, removed, None, None);
        super::super::launch_outcome::read_usage(cli, &mut execution, None);
        let report = adapter::report_of(execution);
        assert_eq!((report.usage, report.may_still_run), (usage, !removed), "{vendor}");
    }
}
