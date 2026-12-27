//! What Mistral Vibe says about its own turn in `export.json` (MVC-FR-KVLG,
//! GXD-FR-FIUG, SPL-FR-MKSC).

use serde_json::Value;

use crate::implementation_agents::TurnUsage;

fn parsed(report: &str) -> Option<Value> {
    serde_json::from_str(report).ok()
}

/// MVC-FR-VPPY.
pub(super) fn failure(report: &str) -> Option<String> {
    parsed(report)?.pointer("/error/message")?.as_str().map(str::to_string)
}

/// MVC-FR-PKER / MVC-FR-CIRT: the main agent and each subagent, added up. The CLI writes
/// a cost of zero for a model whose price it does not know, so zero is no cost.
pub(super) fn usage(report: &str) -> Option<TurnUsage> {
    let report = parsed(report)?;
    report.get("usage")?.as_object()?;
    let subagents = report.get("subagents").and_then(Value::as_array).into_iter().flatten();
    let (mut sum, mut money) = (TurnUsage::default(), 0.0);
    for agent in std::iter::once(&report).chain(subagents) {
        let tokens = |key: &str| agent.pointer(key).and_then(Value::as_u64).unwrap_or(0);
        sum.input = sum.input.saturating_add(tokens("/usage/input_tokens"));
        sum.output = sum.output.saturating_add(tokens("/usage/output_tokens"));
        money += agent.get("cost_usd").and_then(Value::as_f64).filter(|m| *m > 0.0).unwrap_or(0.0);
    }
    sum.money = (money > 0.0 && money.is_finite()).then_some(money);
    Some(sum)
}
