//! Mistral Vibe driven through the same boundary, with its own grammar.

use super::*;

/// A stream of one answer in `session`.
fn vibe_stdout(session: &str) -> String {
    let answer = json!({ "type": "message", "role": "assistant", "sessionId": session,
        "content": [{ "type": "text", "text": envelope_json("success") }],
        "outcome": { "type": "committed" } });
    format!("{answer}\n")
}

/// EAC-FR-MEEC, EAC-FR-30, MVC-FR-DGXC, MVC-FR-FDGQ, MVC-FR-XOTW — a fresh turn and a resumed one, each
/// with its own session element and the task on stdin, over a real process.
#[test]
fn a_fresh_and_a_resumed_vibe_turn_run_against_the_mock() {
    let harness = harness_verified_with(
        "mistral_vibe",
        Some(VerifyConfig {
            path: Some("/usr/bin/vibe".into()),
            api_key: Some("mistral-FAKE-TEST-KEY-0000".into()),
            ..Default::default()
        }),
    );
    let earlier = SessionRef {
        session_id: Some("sess-earlier".into()),
        continuation_token: None,
        vendor: None,
    };
    for (resume, session, extra) in [
        (None, SESSION_PLACEHOLDER, vec!["--session-id"]),
        (Some(earlier), "sess-earlier", vec!["--resume", "sess-earlier"]),
    ] {
        let mut request = task("run the suite");
        request.resume = resume;
        let stdin = stdin_for(&request);
        let scenario =
            scenario_for("mistral_vibe", &stdin, &vibe_stdout(session), "", 0, 0, &extra);
        let outcome = drive(&harness, &scenario, request, CancellationToken::new()).expect("ran");
        assert_eq!(outcome.process_outcome, ProcessOutcome::Completed, "{extra:?}");
        assert_eq!(outcome.response.expect("an envelope").outcome, AgentOutcome::Success);
        let kept = outcome.session.and_then(|s| s.session_id).expect("a session");
        assert!(session == SESSION_PLACEHOLDER || kept == session, "{kept}");
    }
}
