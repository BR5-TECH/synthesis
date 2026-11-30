//! The vendor of a session (EAC-FR-WLOC): every returned session names the
//! vendor that ran it, and a resume of another vendor's session runs nothing.

use super::*;

fn resumed(session_id: &str, vendor: Option<&str>) -> AgentTaskRequest {
    let mut request = task("continue");
    request.resume = Some(SessionRef {
        session_id: Some(session_id.into()),
        continuation_token: None,
        vendor: vendor.map(str::to_string),
    });
    request
}

/// EAC-FR-WLOC, EAC-FR-30 — a resume of a session another vendor ran reports
/// `resume_unavailable` with no container created, so the caller issues a
/// fresh turn.
#[test]
fn a_resume_of_another_vendors_session_is_refused_before_any_container() {
    let claude = harness_for("claude_code");
    let runtime = RecordingRuntime::replying(&valid_claude_stdout());
    let outcome =
        run(&claude, runtime.clone(), resumed(CODEX_THREAD_ID, Some("codex"))).expect("answers");
    assert!(outcome.resume_unavailable);
    assert!(outcome.resume_refused_before_launch());
    assert!(outcome.session.is_none());
    assert_eq!(runtime.launched(), 0, "no container is created");

    let codex = harness_for("codex");
    let runtime = RecordingRuntime::replying(&codex_stdout(&envelope_json("success")));
    let outcome = run(&codex, runtime.clone(), resumed("claude-session", Some("claude_code")))
        .expect("answers");
    assert!(outcome.resume_unavailable);
    assert!(outcome.resume_refused_before_launch());
    assert!(outcome.session.is_none());
    assert_eq!(runtime.launched(), 0);
}

/// EAC-FR-WLOC — a resume that names the resolved vendor, or no vendor at all
/// (a reference written before the field existed), is given to that vendor.
#[test]
fn a_resume_of_the_same_vendor_or_of_no_vendor_runs() {
    for vendor in [Some("codex"), None, Some("")] {
        let codex = harness_for("codex");
        let runtime = RecordingRuntime::replying(&codex_stdout(&envelope_json("success")));
        // An empty vendor reads as no vendor.
        let outcome = run(&codex, runtime.clone(), resumed(CODEX_THREAD_ID, vendor)).expect("runs");
        assert!(!outcome.resume_unavailable, "{vendor:?}");
        let argv = runtime.only_run().argv;
        assert_eq!(&argv[argv.len() - 2..], [CODEX_THREAD_ID, "-"], "{vendor:?}");
    }
}

/// EAC-FR-WLOC, EAC-FR-IGXZ — every returned session names the vendor that ran
/// the turn, whatever the envelope reported, and the Codex mode is still set.
#[test]
fn a_returned_session_names_the_vendor_that_ran_it() {
    let mut envelope: serde_json::Value = serde_json::from_str(&envelope_json("success")).unwrap();
    envelope["session"]["vendor"] = json!("agent-wrote-this");
    let codex = harness_for("codex");
    let runtime = RecordingRuntime::replying(&codex_stdout(&envelope.to_string()));
    let outcome = run(&codex, runtime, task("go")).expect("runs");
    let session = outcome.session.clone().expect("a session");
    assert_eq!(session.vendor.as_deref(), Some("codex"));
    assert_eq!(session.continuation_token.as_deref(), Some("login_folder"));
    if let Some(reported) = outcome.response.as_ref().and_then(|r| r.session.as_ref()) {
        assert_eq!(reported.vendor.as_deref(), Some("codex"));
    }

    let claude = harness_for("claude_code");
    let runtime = RecordingRuntime::replying(&valid_claude_stdout());
    let outcome = run(&claude, runtime, task("go")).expect("runs");
    assert_eq!(outcome.session.and_then(|s| s.vendor).as_deref(), Some("claude_code"));
}
