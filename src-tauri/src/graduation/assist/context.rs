//! The context of an attempt (`AWK-assisted-work.md` AWK-FR-IOWZ). A tool that
//! runs the code of the branch wrote each text here, so each one is bounded and
//! is data only (AWK-FR-LHBF). No text of a comment or a review is here
//! (AWK-FR-QRUZ).

use serde_json::Value;

use super::super::*;

/// AWK-FR-IOWZ: the logs that are read for one attempt.
pub(super) const MAX_LOGS: usize = 5;
/// The characters of one log excerpt.
const LOG_EXCERPT_CHARS: usize = 8_000;
/// The characters of an excerpt that follow the error it stands around.
const AFTER_ERROR_CHARS: usize = 1_000;
/// What GitHub Actions writes before each error in a log.
const ERROR_MARK: &str = "##[error]";

/// AWK-FR-QZLN: what the newest decisions of the reviewers say. They are shown,
/// and they start nothing.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Decisions {
    pub(super) approvals: u32,
    pub(super) changes_requested: bool,
}

/// The newest approval or request for changes of each reviewer counts. A
/// dismissed review counts for none. GitHub gives the oldest first.
pub(super) fn decisions(reviews: &[Value]) -> Decisions {
    let text = |value: &Value, key: &str| -> String {
        value.get(key).and_then(Value::as_str).unwrap_or_default().to_string()
    };
    let mut newest: std::collections::BTreeMap<String, String> = Default::default();
    for review in reviews {
        let state = text(review, "state");
        if matches!(state.as_str(), "APPROVED" | "CHANGES_REQUESTED" | "DISMISSED") {
            newest.insert(review.get("user").map(|u| text(u, "login")).unwrap_or_default(), state);
        }
    }
    let count = |state: &str| newest.values().filter(|held| *held == state).count();
    Decisions {
        approvals: count("APPROVED") as u32,
        changes_requested: count("CHANGES_REQUESTED") > 0,
    }
}

/// AWK-FR-IOWZ: the text around the last error that the log marks, else the end
/// of the log, and whether something was cut.
fn excerpt(log: &str) -> (String, bool) {
    let total = log.chars().count();
    let end = match log.rfind(ERROR_MARK) {
        Some(at) => (log[..at].chars().count() + AFTER_ERROR_CHARS).min(total),
        None => total,
    };
    let start = end.saturating_sub(LOG_EXCERPT_CHARS);
    (log.chars().skip(start).take(end - start).collect(), start > 0 || end < total)
}

/// AWK-FR-IOWZ: give each failed check the excerpt of its log, and say what was
/// left out. `logs` are those of the first checks, in the same order.
pub(super) fn add_logs(input: &mut MaintenanceInput, logs: &[String]) {
    input.truncated |= input.failed_checks.len() > logs.len();
    for (check, log) in input.failed_checks.iter_mut().zip(logs) {
        let (text, cut) = excerpt(log);
        check.log_excerpt = text;
        input.truncated |= cut;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // AWK-FR-QZLN: the newest decision of each reviewer counts, and a dismissed
    // or a comment review counts for none.
    #[test]
    fn the_newest_decision_of_each_reviewer_counts() {
        let review =
            |login: &str, state: &str| json!({ "user": { "login": login }, "state": state });
        let found = decisions(&[
            review("a", "CHANGES_REQUESTED"),
            review("a", "APPROVED"),
            review("c", "CHANGES_REQUESTED"),
            review("c", "DISMISSED"),
        ]);
        assert_eq!(found, Decisions { approvals: 1, changes_requested: false });
        let found = decisions(&[review("b", "CHANGES_REQUESTED"), review("b", "COMMENTED")]);
        assert_eq!(found, Decisions { approvals: 0, changes_requested: true });
    }

    // AWK-FR-IOWZ: an excerpt stands around the last marked error, else it is the
    // end of the log. What was cut or not read is said.
    #[test]
    fn an_excerpt_holds_the_error_and_says_what_was_cut() {
        let noise = "x".repeat(20_000);
        let read = |logs: &[String], checks: usize| {
            let mut input = MaintenanceInput {
                failed_checks: vec![MaintenanceCheck::default(); checks],
                ..Default::default()
            };
            add_logs(&mut input, logs);
            (input.failed_checks[0].log_excerpt.clone(), input.truncated)
        };
        for (name, log, part, cut) in [
            ("short", "all of it".to_string(), "all of it", false),
            ("no mark", format!("{noise}the end"), "the end", true),
            (
                "a mark before the clean-up",
                format!("{noise}the cause\n##[error]exit code 1\n{noise}"),
                "the cause\n##[error]exit code 1",
                true,
            ),
        ] {
            let (excerpt, truncated) = read(&[log], 1);
            assert!(excerpt.contains(part), "{name}");
            assert!(excerpt.chars().count() <= LOG_EXCERPT_CHARS, "{name}");
            assert_eq!(truncated, cut, "{name}");
        }
        assert!(read(&["short".to_string()], 2).1, "a check whose log was not read");
    }
}
