//! The stops of the git branch exchange (`GBX-git-branch-exchange.md`
//! GBX-FR-BFVX, `GRD-graduation.md` GRD-FR-PUXO).

use super::*;
use crate::tools::agent_exec::{ExchangeFailure, ProtocolLaunchFailure};

// GBX-FR-BFVX, GRD-FR-PUXO: an exchange failure after the turn rests the run
// with `exchange_failed`, and the detail names the outcome code, its
// correction, and the remote's own masked line.
#[test]
fn an_exchange_failure_after_the_turn_is_its_own_reason() {
    let stop = stop_of_launch_error(
        &AgentExecutionError::ExchangeFailed(ExchangeFailure {
            code: crate::git_exchange::ERR_DIVERGED.into(),
            message: Some("non-fast-forward".into()),
        }),
        1_000,
    );
    assert_eq!(stop.reason, GraduationInterruptionReason::ExchangeFailed);
    assert_eq!(stop.reason.as_str(), "exchange_failed");
    assert!(stop.detail.contains("rewrote the history"), "{}", stop.detail);
    assert!(stop.detail.contains("(exchange_diverged)"), "{}", stop.detail);
    assert!(stop.detail.contains("Then use Continue."), "{}", stop.detail);
    assert!(stop.detail.ends_with("The remote reported: non-fast-forward"), "{}", stop.detail);
    assert_eq!(
        launch_error_kind(&AgentExecutionError::ExchangeFailed(ExchangeFailure {
            code: "x".into(),
            message: None,
        })),
        "exchange_failed"
    );
}

// GBX-FR-BFVX: each code after the turn names its own cause.
#[test]
fn each_exchange_failure_names_its_cause() {
    let cases = [
        (crate::git_exchange::ERR_FETCH_FAILED, "could not be fetched"),
        (crate::git_exchange::ERR_BRANCH_MISSING, "no longer on the project remote"),
        (crate::git_exchange::ERR_LOCAL_FAILED, "could not be written to the working copy"),
    ];
    for (code, cause) in cases {
        let text = exchange_detail(code, None);
        assert!(text.contains(cause), "{code}: {text}");
        assert!(text.ends_with("Then use Continue."), "{code}: {text}");
    }
}

// GBX-FR-BFVX, GXD-FR-UZHX: an exchange refusal before the turn is a launch
// failure, and its detail names the correction.
#[test]
fn an_exchange_refusal_before_the_turn_is_a_launch_failure() {
    let cases = [
        (crate::git_exchange::ERR_NO_REMOTE, "GitHub"),
        (crate::git_exchange::ERR_NO_TOKEN, "token"),
        (crate::git_exchange::ERR_PUSH_REJECTED, "push"),
    ];
    for (code, word) in cases {
        let stop = stop_of_launch_error(
            &AgentExecutionError::ProtocolLaunchFailed(ProtocolLaunchFailure {
                code: code.into(),
                message: None,
            }),
            1_000,
        );
        assert_eq!(stop.reason, GraduationInterruptionReason::LaunchFailed, "{code}");
        assert!(stop.detail.contains(word), "{code}: {}", stop.detail);
        assert!(stop.detail.contains("Then use Continue."), "{code}: {}", stop.detail);
    }
}
