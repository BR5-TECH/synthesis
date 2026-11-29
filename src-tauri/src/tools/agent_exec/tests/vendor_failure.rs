//! EAC-FR-KBVA, CCP-FR-NJKA, CDX-FR-16, CDX-FR-PEPH — a failed run carries
//! the failure message the vendor reported, masked, on one line, and cut.

use super::super::descriptor::{claude_code, codex};
use super::*;

fn claude_result(event: serde_json::Value) -> String {
    format!("{}\n", event)
}

// CCP-FR-NJKA: the `result` text where `is_error` is true and the text is not
// blank; otherwise the `subtype`.
#[test]
fn claude_codes_failure_message_is_the_error_result_or_else_the_subtype() {
    let error_text = claude_result(json!({
        "type": "result", "subtype": "success", "is_error": true,
        "result": "Credit balance is too low", "session_id": "s"
    }));
    assert_eq!(
        claude_code::reported_failure(&error_text).as_deref(),
        Some("Credit balance is too low")
    );

    let blank_text = claude_result(json!({
        "type": "result", "subtype": "error_during_execution", "is_error": true,
        "result": "  ", "session_id": "s"
    }));
    assert_eq!(
        claude_code::reported_failure(&blank_text).as_deref(),
        Some("error_during_execution")
    );

    let not_an_error = claude_result(json!({
        "type": "result", "subtype": "error_max_turns", "is_error": false,
        "result": "some text", "session_id": "s"
    }));
    assert_eq!(claude_code::reported_failure(&not_an_error).as_deref(), Some("error_max_turns"));

    assert_eq!(claude_code::reported_failure("not json\n"), None);

    // A result event that reports no failure gives no message.
    let succeeded = claude_result(json!({
        "type": "result", "subtype": "success", "is_error": false,
        "result": "done", "session_id": "s"
    }));
    assert_eq!(claude_code::reported_failure(&succeeded), None);
}

// CDX-FR-16: the `error.message` of the `turn.failed` event.
#[test]
fn codexs_failure_message_is_the_turn_failed_error_message() {
    let failed = format!(
        "{}\n{}\n",
        json!({"type":"thread.started","thread_id":"t"}),
        json!({"type":"turn.failed","error":{"message":"model unavailable"}})
    );
    assert_eq!(codex::reported_failure(&failed).as_deref(), Some("model unavailable"));

    let no_message = format!("{}\n", json!({"type":"turn.failed","error":{}}));
    assert_eq!(codex::reported_failure(&no_message), None);
    assert_eq!(codex::reported_failure(""), None);
}

// CDX-FR-PEPH: with no `turn.failed` event, the message of the last top-level
// `error` event. A `turn.failed` event wins over a later `error` event.
#[test]
fn codexs_failure_message_falls_back_to_the_last_top_level_error() {
    let errors = format!(
        "{}\n{}\n{}\n",
        json!({"type":"thread.started","thread_id":"t"}),
        json!({"type":"error","message":"reconnecting 1/5"}),
        json!({"type":"error","message":"stream disconnected before completion"})
    );
    assert_eq!(
        codex::reported_failure(&errors).as_deref(),
        Some("stream disconnected before completion")
    );

    let both = format!(
        "{}\n{}\n",
        json!({"type":"turn.failed","error":{"message":"model unavailable"}}),
        json!({"type":"error","message":"later notice"})
    );
    assert_eq!(codex::reported_failure(&both).as_deref(), Some("model unavailable"));
}

// EAC-FR-KBVA, CDX-FR-PEPH, CCP-FR-NJKA: a run that exited non-zero carries the
// vendor's failure message, masked, whatever the exit status.
#[test]
fn a_non_zero_exit_carries_the_vendor_failure() {
    let harness = harness_for("codex");
    let stdout = format!(
        "{}\n{}\n",
        json!({"type":"thread.started","thread_id":CODEX_THREAD_ID}),
        json!({"type":"error","message":"quota exceeded"})
    );
    let outcome =
        run(&harness, RecordingRuntime::refused(&stdout, "", 1), task("go")).expect("ran");
    assert_eq!(outcome.process_outcome, ProcessOutcome::NonZeroExit);
    assert_eq!(outcome.vendor_failure.as_deref(), Some("quota exceeded"));

    let harness = harness_for("claude_code");
    let stdout = claude_result(json!({
        "type": "result", "subtype": "error_during_execution", "is_error": true,
        "result": format!("Invalid token {SAMPLE_TOKEN}"),
        "session_id": SESSION_PLACEHOLDER
    }));
    let outcome =
        run(&harness, RecordingRuntime::refused(&stdout, "", 1), task("go")).expect("ran");
    assert_eq!(outcome.process_outcome, ProcessOutcome::NonZeroExit);
    let failure = outcome.vendor_failure.expect("a vendor failure");
    assert!(failure.starts_with("Invalid token "), "{failure}");
    assert!(!failure.contains(SAMPLE_TOKEN), "the token is masked");

    // A non-zero exit whose stream reports nothing carries no message.
    let silent =
        run(&harness, RecordingRuntime::refused("partial\n", "", 1), task("go")).expect("ran");
    assert_eq!(silent.process_outcome, ProcessOutcome::NonZeroExit);
    assert_eq!(silent.vendor_failure, None);
}

// EAC-FR-KBVA (EAC-FR-29): masked over the whole message before the cut, put on
// one line with no control character, and cut to 300 characters.
#[test]
fn a_vendor_failure_is_masked_put_on_one_line_and_cut() {
    let secret = "abcdefghijklmnopqrstuvwxyz";
    let line = vendor_failure_line(&format!("first\n\tsecond {secret}\u{1b}[0m"), &[secret])
        .expect("a line");
    assert_eq!(line, format!("first second {}[0m", masked_form(secret)));
    assert!(!line.contains(secret));

    // A secret that lies across the cut is masked before the text is cut.
    let long = format!("{}{secret}", "x ".repeat(149));
    let cut = vendor_failure_line(&long, &[secret]).expect("a line");
    assert_eq!(cut.chars().count(), VENDOR_FAILURE_LIMIT);
    assert!(!cut.contains("abcdefgh"), "{cut}");

    assert_eq!(vendor_failure_line(" \n\t ", &[]), None);
}

// EAC-FR-KBVA: a launch whose vendor reported a failed run carries the message,
// masked against what the launch handed the container.
#[test]
fn a_failed_run_carries_the_vendor_failure_and_others_carry_none() {
    let harness = harness_for("claude_code");
    let stdout = claude_result(json!({
        "type": "result", "subtype": "success", "is_error": true,
        "result": format!("Invalid token\n{SAMPLE_TOKEN}"),
        "session_id": SESSION_PLACEHOLDER
    }));
    let outcome = run(&harness, RecordingRuntime::replying(&stdout), task("go")).expect("ran");
    assert_eq!(outcome.refusal, Some(EnvelopeInvalid::VendorRunFailed));
    let failure = outcome.vendor_failure.expect("a vendor failure");
    assert!(failure.starts_with("Invalid token "), "{failure}");
    assert!(!failure.contains(SAMPLE_TOKEN), "the token is masked");
    assert!(!failure.contains('\n'));

    let harness = harness_for("codex");
    let failed = format!(
        "{}\n{}\n",
        json!({"type":"thread.started","thread_id":CODEX_THREAD_ID}),
        json!({"type":"turn.failed","error":{"message":"model unavailable"}})
    );
    let outcome = run(&harness, RecordingRuntime::replying(&failed), task("go")).expect("ran");
    assert_eq!(outcome.refusal, Some(EnvelopeInvalid::VendorRunFailed));
    assert_eq!(outcome.vendor_failure.as_deref(), Some("model unavailable"));

    // Every other result carries a null `vendor_failure`.
    let harness = harness_for("claude_code");
    let completed =
        run(&harness, RecordingRuntime::replying(&valid_claude_stdout()), task("go")).expect("ran");
    assert_eq!(completed.process_outcome, ProcessOutcome::Completed);
    assert_eq!(completed.vendor_failure, None);

    let prose = run(&harness, RecordingRuntime::replying("just prose\n"), task("go")).expect("ran");
    assert_eq!(prose.refusal, Some(EnvelopeInvalid::NotFound));
    assert_eq!(prose.vendor_failure, None);
}

// EAC-FR-KBVA, EAC-FR-42: a semantic-rebase execution gives no stream excerpt
// anywhere, so a failed run of one carries no vendor failure.
#[test]
fn a_semantic_rebase_run_carries_no_vendor_failure() {
    let harness = harness_for("claude_code");
    let bundle = rebase_bundle(&harness.sessions_root(), "vendor-failure-bundle");
    let stdout = claude_result(json!({
        "type": "result", "subtype": "success", "is_error": true,
        "result": "THE-REBASE-FAILURE-TEXT",
        "session_id": SESSION_PLACEHOLDER
    }));
    let outcome = run_with_mount(
        &harness,
        RecordingRuntime::replying(&stdout),
        Some(SupplementaryMount::SemanticRebaseArtifact { host_path: bundle }),
        None,
    )
    .expect("ran");
    assert_eq!(outcome.refusal, Some(EnvelopeInvalid::VendorRunFailed));
    assert_eq!(outcome.vendor_failure, None);
}

// CDX-FR-PEPH, EAC-FR-KBVA: a Codex run that exits 0 with a valid answer is
// completed, also where its stream holds a top-level `error` notice. Only a
// failed run or a non-zero exit carries a vendor failure.
#[test]
fn a_completed_codex_run_with_an_error_notice_carries_no_vendor_failure() {
    let harness = harness_for("codex");
    let mut stdout = codex_stdout(&envelope_json("success"));
    stdout.insert_str(
        stdout.find('\n').expect("a first line") + 1,
        &format!("{}\n", json!({"type":"error","message":"Reconnecting 1/5"})),
    );
    let outcome = run(&harness, RecordingRuntime::replying(&stdout), task("go")).expect("ran");
    assert_eq!(outcome.process_outcome, ProcessOutcome::Completed);
    assert_eq!(outcome.refusal, None);
    assert_eq!(outcome.vendor_failure, None);
}

// CCP-FR-NJKA, EAC-FR-KBVA: a Claude Code run that exits non-zero with a
// result of subtype `success` and `is_error` false reports no failure, so it
// carries no vendor failure.
#[test]
fn a_non_zero_claude_exit_with_a_success_result_carries_no_vendor_failure() {
    let harness = harness_for("claude_code");
    let stdout = claude_result(json!({
        "type": "result", "subtype": "success", "is_error": false,
        "result": "done", "session_id": SESSION_PLACEHOLDER
    }));
    let outcome =
        run(&harness, RecordingRuntime::refused(&stdout, "", 1), task("go")).expect("ran");
    assert_eq!(outcome.process_outcome, ProcessOutcome::NonZeroExit);
    assert_eq!(outcome.vendor_failure, None);
}
