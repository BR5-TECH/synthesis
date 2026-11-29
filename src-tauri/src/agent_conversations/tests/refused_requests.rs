//! A request the provider refused with a 4xx status
//! (`CVL-conversation-loop.md` CVL-FR-ACWU, CVL-FR-18;
//! `AGC-agent-conversations.md` AGC-FR-15, AGC-FR-MPWR).
//!
//! One part of `../tests/mod.rs`, which holds the harness these all run
//! against and the rule they are all written under.

use super::*;
use rig::test_utils::MockTurn;

/// The statuses that refuse this request, and those that are repeated.
const REFUSING: [u16; 6] = [400, 402, 404, 409, 413, 422];
const REPEATED: [u16; 5] = [408, 429, 500, 502, 503];

/// One failed round through the production extraction of the framework.
fn rig_failure(status: u16, message: &str) -> CallFailure {
    let request = wire_request();
    let built =
        build_completion_request(&request, &opening_exchange(&request, false), &any_endpoint());
    let body = serde_json::json!({ "error": { "message": message } }).to_string();
    let turn = MockTurn::provider_response_error(
        http::StatusCode::from_u16(status).unwrap(),
        body,
        "req_refused",
    );
    let model = rig::test_utils::MockCompletionModel::from_turns([turn]);
    block_on_with_timeout(
        async move { rig_seam::run_model(model, built).await },
        Duration::from_secs(5),
    )
    .expect_err("the provider refused")
}

fn openrouter_api_failure(status: u16, message: &str) -> CallFailure {
    use openrouter_rs::error::{ApiErrorContext, ApiErrorKind, OpenRouterError};
    openrouter_failure(&OpenRouterError::Api(Box::new(ApiErrorContext {
        status: http::StatusCode::from_u16(status).unwrap(),
        api_code: Some(status as i64),
        message: message.to_string(),
        request_id: Some("req_refused".to_string()),
        metadata: None,
        kind: ApiErrorKind::Generic,
        retry_after: None,
    })))
}

// CVL-FR-ACWU: 401 and 403 are `rejected`; 408, 429, and 5xx are
// `unreachable`; every other 4xx is `refused_request`. A status outside 4xx
// and 5xx is never `refused_request`.
#[test]
fn the_status_decides_the_failure() {
    assert_eq!(failure_for_status(401), (FAIL_REJECTED, class::AUTH));
    assert_eq!(failure_for_status(403), (FAIL_REJECTED, class::AUTH));
    for status in REPEATED.into_iter().chain([599]) {
        assert_eq!(failure_for_status(status), (FAIL_UNREACHABLE, class::HTTP_STATUS), "{status}");
    }
    for status in REFUSING.into_iter().chain([499]) {
        assert_eq!(
            failure_for_status(status),
            (FAIL_REFUSED_REQUEST, class::HTTP_STATUS),
            "{status}"
        );
    }
    for status in [399, 600] {
        assert_ne!(failure_for_status(status).0, FAIL_REFUSED_REQUEST, "{status}");
    }
}

// CVL-FR-ACWU, CVL-FR-18, CVL-FR-35, AGC-FR-15: through both carriers, a refusing status
// is `refused_request` with the provider's message, recoverable and never
// repeated; a status that repeating can help stays `unreachable`.
#[test]
fn both_carriers_report_a_refused_request_and_repeat_only_the_others() {
    for failure in REFUSING.into_iter().flat_map(|status| {
        [rig_failure(status, "model not found"), openrouter_api_failure(status, "model not found")]
    }) {
        assert_eq!(failure.failure, FAIL_REFUSED_REQUEST, "{:?}", failure.status);
        assert_eq!(failure.provider_message.as_deref(), Some("model not found"));
        assert!(failure.recoverable());
        assert!(!failure.repeatable(), "a refused request is not repeated");
    }
    for failure in REPEATED
        .into_iter()
        .flat_map(|status| [rig_failure(status, "busy"), openrouter_api_failure(status, "busy")])
    {
        assert_eq!(failure.failure, FAIL_UNREACHABLE, "{:?}", failure.status);
        assert!(failure.repeatable(), "{:?} is repeated", failure.status);
    }
}

// CVL-FR-35: through both carriers, a provider message above the bound is
// cut to its first PROVIDER_MESSAGE_LIMIT characters and marked; one at the
// bound stands whole.
#[test]
fn an_overlong_provider_message_is_cut_to_the_bound() {
    let at = "a".repeat(PROVIDER_MESSAGE_LIMIT);
    // A character of more than one byte, so the cut is by character.
    let above = format!("{}{}", "é".repeat(PROVIDER_MESSAGE_LIMIT), "TAIL");
    let bounded = format!("{}…", "é".repeat(PROVIDER_MESSAGE_LIMIT));
    for status in [400, 413] {
        for failure in [rig_failure(status, &at), openrouter_api_failure(status, &at)] {
            assert_eq!(failure.provider_message.as_deref(), Some(at.as_str()), "{status}");
        }
        for failure in [rig_failure(status, &above), openrouter_api_failure(status, &above)] {
            assert_eq!(failure.provider_message.as_deref(), Some(bounded.as_str()), "{status}");
        }
    }
}

fn refusal(status: u16, message: Option<&str>) -> CallFailure {
    CallFailure {
        status: Some(status),
        provider_message: message.map(str::to_string),
        ..CallFailure::new(FAIL_REFUSED_REQUEST, class::HTTP_STATUS)
    }
}

// AGC-FR-MPWR, AGC-FR-15, AGC-FR-31, CVL-FR-18: a turn whose request the
// provider refused fails after one attempt with the provider's message, is
// offered again, and its registry entry carries the message.
#[test]
fn a_refused_turn_carries_the_provider_message_and_is_not_repeated() {
    let h = Harness::new(vec![Err(SCRIPTED_STRUCTURED); MAX_ATTEMPTS]);
    h.seam.push_structured(refusal(404, Some("No endpoints found for this model.")));
    h.create_agent("arch", "");
    let (terminal, thread) = run_one(&h, "arch");

    assert_eq!(terminal.state, AgentTurnState::Failed);
    assert_eq!(terminal.failure.as_deref(), Some(FAIL_REFUSED_REQUEST));
    assert_eq!(terminal.provider_message.as_deref(), Some("No endpoints found for this model."));
    assert_eq!(terminal.tls_failure, None);
    assert!(terminal.retry_permitted, "a refused request is recoverable");
    assert_eq!(h.seam.call_count(), 1, "the same request is not sent again");
    assert_eq!(h.threads("spec.md")[0].comments.len(), 1, "the thread gained no line");
    let entries = h.turns().recoverable_failures(None);
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].id, terminal.id);
    assert_eq!(entries[0].provider_message, terminal.provider_message);
    assert_eq!(entries[0].trigger_comment_id.as_deref(), Some(thread.comments[0].id.as_str()));

    let failed = wait_for_record(&terminal.id, "model call failed");
    assert_eq!(require(&failed, "failure"), FAIL_REFUSED_REQUEST);
    assert_eq!(require(&failed, "retrying"), "false");
}

// AGC-FR-MPWR: a refusal with no message gives a null `provider_message`, and
// a turn that fails for another reason carries none.
#[test]
fn a_provider_message_is_null_where_there_is_none() {
    let h = Harness::new(vec![Err(SCRIPTED_STRUCTURED); MAX_ATTEMPTS]);
    h.seam.push_structured(refusal(422, None));
    h.create_agent("arch", "");
    let (terminal, _) = run_one(&h, "arch");
    assert_eq!(terminal.failure.as_deref(), Some(FAIL_REFUSED_REQUEST));
    assert_eq!(terminal.provider_message, None);

    let h = Harness::new(vec![Err(FAIL_UNREACHABLE); MAX_ATTEMPTS]);
    h.create_agent("arch", "");
    let (terminal, _) = run_one(&h, "arch");
    assert_eq!(terminal.failure.as_deref(), Some(FAIL_UNREACHABLE));
    assert_eq!(terminal.provider_message, None);
}

use super::context_limits::{big_file, reads, records_of, RECOVERY, TOO_LONG};

// CVL-FR-ACWU, CVL-FR-PFNV, CVL-FR-QJLU, CVL-FR-18: a context overflow that a
// carrier reports as `refused_request` (a 400 or a 413 with a marker in a
// message above the bound) is not repeated, and the loop still recovers from
// it once: the turn is delivered.
#[test]
fn an_overflow_refused_as_a_refused_request_still_recovers() {
    let long = format!("{TOO_LONG} {}", "x".repeat(2 * PROVIDER_MESSAGE_LIMIT));
    for status in [400, 413] {
        let h = super::compaction::sized_harness(
            vec![
                Ok(reads("big.md")),
                Ok(reads("big.md")),
                Err(SCRIPTED_STRUCTURED),
                Ok(ScriptedReply::unspoken("SUMMARY-ACWU")),
                Ok(ScriptedReply::answer("Final.")),
            ],
            Some(200_000),
            None,
        );
        let failure = rig_failure(status, &long);
        assert_eq!(failure.failure, FAIL_REFUSED_REQUEST, "{status}");
        h.seam.push_structured(failure);
        big_file(&h, "big.md", 100_000, "MARK-ACWU");
        let (terminal, _) = run_one(&h, "arch");

        assert_eq!(terminal.state, AgentTurnState::Delivered, "{status}");
        assert_eq!(terminal.failure, None);
        assert_eq!(terminal.provider_message, None, "a delivered turn carries no message");
        // Two rounds, the refused call once, the compaction call, the recovery.
        assert_eq!(h.seam.call_count(), 5, "{status}");
        assert_eq!(records_of(&terminal.id, RECOVERY).len(), 1, "{status}");
    }
}

// CVL-FR-ACWU, CVL-FR-LQDM, CVL-FR-18, CVL-FR-35, AGC-FR-MPWR: when the one
// recovery is spent, a second overflow refused as `refused_request` fails the
// turn as `refused_request` with the bounded provider message. The loop does
// not repeat the call, and the author can send the turn again.
#[test]
fn an_overflow_refused_after_the_recovery_fails_as_a_refused_request() {
    let long = format!("{TOO_LONG} {}", "x".repeat(2 * PROVIDER_MESSAGE_LIMIT));
    let h = super::compaction::sized_harness(
        vec![
            Ok(reads("big.md")),
            Ok(reads("big.md")),
            Err(SCRIPTED_STRUCTURED),
            Ok(ScriptedReply::unspoken("SUMMARY")),
            Err(SCRIPTED_STRUCTURED),
            Ok(ScriptedReply::answer("never")),
        ],
        Some(200_000),
        None,
    );
    h.seam.push_structured(rig_failure(400, &long));
    let second = rig_failure(413, &long);
    let bounded = second.provider_message.clone().expect("the carrier keeps the message");
    assert_eq!(bounded.chars().count(), PROVIDER_MESSAGE_LIMIT + 1, "cut and marked");
    h.seam.push_structured(second);
    big_file(&h, "big.md", 100_000, "MARK-ACWU-TWICE");
    let (terminal, _) = run_one(&h, "arch");

    assert_eq!(terminal.state, AgentTurnState::Failed);
    assert_eq!(terminal.failure.as_deref(), Some(FAIL_REFUSED_REQUEST));
    assert_eq!(terminal.provider_message.as_deref(), Some(bounded.as_str()));
    assert!(terminal.retry_permitted, "a refused request is recoverable");
    assert_eq!(h.seam.call_count(), 5, "no automatic repeat: the spare reply is never used");
    assert_eq!(records_of(&terminal.id, RECOVERY).len(), 1);
}
