//! The context of an attempt (`AWK-assisted-work.md` AWK-FR-IOWZ). A tool that
//! runs the code of the branch wrote each text here, so each one is bounded and
//! is data only (AWK-FR-LHBF). No text of a comment or a review is here
//! (AWK-FR-QRUZ).

use super::super::*;

/// AWK-FR-IOWZ: the logs that are read for one attempt.
pub(super) const MAX_LOGS: usize = 5;
/// The characters of one log excerpt.
const LOG_EXCERPT_CHARS: usize = 8_000;
/// The characters of an excerpt that follow the error it stands around.
const AFTER_ERROR_CHARS: usize = 1_000;
/// What GitHub Actions writes before each error in a log.
const ERROR_MARK: &str = "##[error]";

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
            (
                "an earlier mark",
                format!("##[error]first\n{noise}\n##[error]last"),
                "##[error]last",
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
