//! The fallback description of a pull request (`RPR-run-pull-request.md`
//! RPR-FR-VIKO), for a run whose review gave no run summary.

use crate::graduation::{BehaviorCheck, BehaviorState};

/// RPR-FR-VIKO: one sentence that names the work, then the behaviors of the
/// last review: the confirmed ones first, then the ones that are not clear.
///
/// It takes only the behavior texts. A note can name a finding or a file, and
/// the task text can hold what the author did not mean to publish.
pub(super) fn description(title: &str, behaviors: &[BehaviorCheck]) -> String {
    let list = |state: BehaviorState| {
        behaviors
            .iter()
            .filter(|check| check.state == state)
            .map(|check| {
                let words: Vec<&str> = check.behavior.split_whitespace().collect();
                format!("- {}", words.join(" "))
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    let mut parts = vec![format!("This pull request holds the work of \"{title}\".")];
    let (confirmed, not_clear) = (list(BehaviorState::Confirmed), list(BehaviorState::NotClear));
    if !confirmed.is_empty() {
        parts.push(confirmed);
    }
    if !not_clear.is_empty() {
        parts.push("Not confirmed by the review:".to_string());
        parts.push(not_clear);
    }
    parts.join("\n\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    // RPR-FR-VIKO: the sentence always stands, confirmed behaviors come first,
    // and no note is in the text.
    #[test]
    fn the_description_names_the_work_and_lists_its_behaviors() {
        let check = |behavior: &str, state: BehaviorState| BehaviorCheck {
            behavior: behavior.to_string(),
            state,
            note: Some("A private note.".to_string()),
        };
        let sentence = "This pull request holds the work of \"Empty state\".";
        for (case, behaviors, rest) in [
            ("no behavior", vec![], ""),
            (
                "confirmed alone",
                vec![check("It says\nnothing is queued", BehaviorState::Confirmed)],
                "\n\n- It says nothing is queued",
            ),
            (
                "not clear alone",
                vec![check("It is readable", BehaviorState::NotClear)],
                "\n\nNot confirmed by the review:\n\n- It is readable",
            ),
            (
                "both, in the order of the states",
                vec![
                    check("It is readable", BehaviorState::NotClear),
                    check("A", BehaviorState::Confirmed),
                    check("B", BehaviorState::Confirmed),
                ],
                "\n\n- A\n- B\n\nNot confirmed by the review:\n\n- It is readable",
            ),
        ] {
            assert_eq!(
                description("Empty state", &behaviors),
                format!("{sentence}{rest}"),
                "{case}"
            );
        }
    }
}
