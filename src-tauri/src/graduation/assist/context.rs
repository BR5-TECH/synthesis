//! The context of an attempt (`AWK-assisted-work.md` AWK-FR-IOWZ). Other people
//! and tools wrote each text here, so each one is bounded and is data only
//! (AWK-FR-LHBF).

use serde_json::Value;

use super::super::*;

/// The characters of one log excerpt, taken from the end of the log.
const LOG_EXCERPT_CHARS: usize = 8_000;
/// The characters of one review text or comment.
const TEXT_CHARS: usize = 4_000;
/// The characters of all texts of one context.
const TOTAL_CHARS: usize = 60_000;
/// The entries of one list of the context.
const MAX_ITEMS: usize = 100;

/// The newest decision of one reviewer.
pub(super) struct Decision {
    pub(super) id: u64,
    pub(super) author: String,
    pub(super) state: String,
    pub(super) body: String,
}

fn text(value: &Value, key: &str) -> String {
    value.get(key).and_then(Value::as_str).unwrap_or_default().to_string()
}

fn login(value: &Value) -> String {
    let login = value.get("user").and_then(|u| u.get("login")).and_then(Value::as_str);
    login.unwrap_or("ghost").to_string()
}

/// AWK-FR-QZLN: each reviewer one time, with the newest approval or request for
/// changes. A dismissed review counts for none. GitHub gives the oldest first.
pub(super) fn newest_decisions(reviews: &[Value]) -> Vec<Decision> {
    let mut newest: Vec<Decision> = Vec::new();
    for review in reviews {
        let state = text(review, "state");
        if !matches!(state.as_str(), "APPROVED" | "CHANGES_REQUESTED" | "DISMISSED") {
            continue;
        }
        let author = login(review);
        newest.retain(|held| held.author != author);
        newest.push(Decision {
            id: review.get("id").and_then(Value::as_u64).unwrap_or_default(),
            author,
            state,
            body: text(review, "body"),
        });
    }
    newest.retain(|held| held.state != "DISMISSED");
    newest
}

/// The texts of the reviews that request changes.
pub(super) fn requested_reviews(reviews: &[Value]) -> Vec<MaintenanceReview> {
    newest_decisions(reviews)
        .into_iter()
        .filter(|d| d.state == "CHANGES_REQUESTED")
        .map(|d| MaintenanceReview { author: d.author, body: d.body })
        .collect()
}

/// The newest comments on the code.
pub(super) fn review_comments(comments: &[Value]) -> Vec<MaintenanceComment> {
    let skip = comments.len().saturating_sub(MAX_ITEMS);
    comments
        .iter()
        .skip(skip)
        .map(|comment| MaintenanceComment {
            author: login(comment),
            path: comment.get("path").and_then(Value::as_str).map(str::to_string),
            line: comment.get("line").and_then(Value::as_u64),
            body: text(comment, "body"),
        })
        .collect()
}

/// The end of a log, where its failure is.
fn tail(log: &str) -> (String, bool) {
    let total = log.chars().count();
    let skip = total.saturating_sub(LOG_EXCERPT_CHARS);
    (log.chars().skip(skip).collect(), skip > 0)
}

/// Cut `text` to what one entry and the rest of `room` allow.
fn cut(text: &mut String, room: &mut usize, truncated: &mut bool) {
    let limit = TEXT_CHARS.min(*room);
    if let Some((at, _)) = text.char_indices().nth(limit) {
        text.truncate(at);
        *truncated = true;
    }
    *room -= text.chars().count().min(*room);
}

/// AWK-FR-IOWZ: bound each log excerpt, then each text, and say what was cut.
pub(super) fn bound(input: &mut MaintenanceInput, logs: Vec<String>) {
    let mut room = TOTAL_CHARS;
    for (check, log) in input.failed_checks.iter_mut().zip(logs) {
        let (mut excerpt, cut_log) = tail(&log);
        input.truncated |= cut_log;
        if excerpt.chars().count() > room {
            excerpt = String::new();
            input.truncated = true;
        }
        room -= excerpt.chars().count();
        check.log_excerpt = excerpt;
    }
    for review in &mut input.reviews {
        cut(&mut review.body, &mut room, &mut input.truncated);
    }
    for comment in &mut input.review_comments {
        cut(&mut comment.body, &mut room, &mut input.truncated);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn review(id: u64, login: &str, state: &str, body: &str) -> Value {
        json!({ "id": id, "user": { "login": login }, "state": state, "body": body })
    }

    // AWK-FR-QZLN, AWK-FR-IOWZ: the newest decision of each reviewer counts,
    // and a dismissed or a comment review asks for nothing.
    #[test]
    fn the_newest_decision_of_each_reviewer_counts() {
        let reviews = [
            review(1, "a", "CHANGES_REQUESTED", "old"),
            review(2, "a", "APPROVED", ""),
            review(3, "b", "CHANGES_REQUESTED", "fix it"),
            review(4, "b", "COMMENTED", "also this"),
            review(5, "c", "CHANGES_REQUESTED", "no"),
            review(6, "c", "DISMISSED", ""),
        ];
        let found = requested_reviews(&reviews);
        assert_eq!(found, [MaintenanceReview { author: "b".into(), body: "fix it".into() }]);
        let approved = newest_decisions(&reviews).iter().filter(|d| d.state == "APPROVED").count();
        assert_eq!(approved, 1);
    }

    // AWK-FR-IOWZ: a long log keeps its end, long texts are cut, and the
    // context says so.
    #[test]
    fn a_long_context_is_bounded_and_says_so() {
        let mut input = MaintenanceInput {
            failed_checks: vec![MaintenanceCheck::default()],
            reviews: vec![MaintenanceReview { author: "r".into(), body: "b".repeat(5_000) }],
            ..Default::default()
        };
        let log = format!("{}the error", "x".repeat(20_000));
        bound(&mut input, vec![log]);
        assert_eq!(input.failed_checks[0].log_excerpt.chars().count(), LOG_EXCERPT_CHARS);
        assert!(input.failed_checks[0].log_excerpt.ends_with("the error"));
        assert_eq!(input.reviews[0].body.chars().count(), TEXT_CHARS);
        assert!(input.truncated);
    }
}
