//! The sentences for the causes that more than one adapter has
//! (GXD-FR-FAIZ, GBX-FR-BFVX).

use super::*;
use crate::implementation_agents::connected::ConnectedTurnError;
use crate::implementation_agents::{ExchangeFailure, FailureCause, TurnFailure};

fn launch_failure(code: &str, message: Option<&str>) -> TurnFailure {
    ConnectedTurnError::ProtocolLaunchFailed(ProtocolLaunchFailure {
        code: code.into(),
        message: message.map(str::to_string),
    })
    .into()
}

// GXD-FR-FAIZ, GBX-FR-BFVX, GXD-FR-UZHX: a turn that did not reach its first
// prompt is a launch that failed. Its detail names the cause and the
// correction, and offers Continue.
#[test]
fn each_launch_failure_names_its_cause() {
    let cases = [
        ("unreachable", "could not be reached"),
        ("rejected", "refused the credential"),
        ("tls_untrusted:unknown_issuer:agent.example", "does not trust"),
        ("protocol_version_unsupported", "unsupported protocol version"),
        ("image_unavailable", "cannot start"),
        (crate::git_exchange::ERR_NO_REMOTE, "GitHub"),
        (crate::git_exchange::ERR_NO_TOKEN, "token"),
        (crate::git_exchange::ERR_PUSH_REJECTED, "push"),
    ];
    for (code, cause) in cases {
        let failure = launch_failure(code, None);
        assert_eq!(failure.cause, FailureCause::NotStarted, "{code}");
        assert_eq!(failure.code, "protocol_launch_failed", "{code}");
        assert!(failure.detail.contains(cause), "{code}: {}", failure.detail);
        assert!(failure.detail.contains("Then use Continue."), "{code}: {}", failure.detail);
    }
    let image = launch_failure("image_unavailable", Some("pull access denied")).detail;
    assert!(image.ends_with("The container runtime reported: pull access denied"), "{image}");
}

// GBX-FR-BFVX: a failure after the turn names its own cause, the code, the
// correction, and the remote's own masked line.
#[test]
fn each_exchange_failure_after_the_turn_names_its_cause() {
    let cases = [
        (crate::git_exchange::ERR_DIVERGED, "rewrote the history"),
        (crate::git_exchange::ERR_FETCH_FAILED, "could not be fetched"),
        (crate::git_exchange::ERR_BRANCH_MISSING, "no longer on the project remote"),
        (crate::git_exchange::ERR_LOCAL_FAILED, "could not be written to the working copy"),
    ];
    for (code, cause) in cases {
        let failure =
            TurnFailure::work_not_delivered(&ExchangeFailure { code: code.into(), message: None });
        assert_eq!(failure.cause, FailureCause::WorkNotDelivered, "{code}");
        assert_eq!(failure.code, "exchange_failed", "{code}");
        assert!(failure.detail.contains(cause), "{code}: {}", failure.detail);
        assert!(failure.detail.contains(&format!("({code})")), "{code}: {}", failure.detail);
        assert!(failure.detail.ends_with("Then use Continue."), "{code}: {}", failure.detail);
    }
    let reported = TurnFailure::work_not_delivered(&ExchangeFailure {
        code: crate::git_exchange::ERR_DIVERGED.into(),
        message: Some("non-fast-forward".into()),
    });
    assert!(reported.detail.ends_with("The remote reported: non-fast-forward"));
}
