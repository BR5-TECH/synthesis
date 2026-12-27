//! Mistral Vibe driven through the same boundary, with its own grammar.

use super::*;

/// EAC-FR-MEEC, EAC-FR-30, MVC-FR-FDGQ, MVC-FR-XOTW — a resumed turn has its own session element, and
/// the task on stdin, over a real process.
#[test]
fn a_resumed_vibe_turn_runs_against_the_mock() {
    let harness = harness_for("mistral_vibe");
    let mut request = task("continue");
    request.resume = Some(SessionRef {
        session_id: Some("sess-earlier".into()),
        continuation_token: None,
        vendor: None,
    });
    let answer = json!({ "type": "message", "role": "assistant", "sessionId": "sess-earlier",
        "content": [{ "type": "text", "text": envelope_json("success") }],
        "outcome": { "type": "committed" } });
    // The turn attaches the served tools, so its task says how to call them.
    let text = cli_agents::MISTRAL_VIBE.served_tools_text().expect("a text");
    let mut told = request.clone();
    told.instruction = format!("{}\n\n{text}", request.instruction);
    let stdin = stdin_for(&told);
    let extra = ["--resume", "sess-earlier"];
    let scenario = scenario_for("mistral_vibe", &stdin, &answer.to_string(), "", 0, 0, &extra);
    let outcome = drive(&harness, &scenario, request, CancellationToken::new()).expect("ran");
    assert_eq!(outcome.process_outcome, ProcessOutcome::Completed);
    let session = outcome.session.and_then(|session| session.session_id);
    assert_eq!(session.as_deref(), Some("sess-earlier"));
}
