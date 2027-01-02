//! The digest of the talk that the history of a turn dropped (AGC-FR-NHKW). It is
//! made of the topics alone, with no model call.

use super::topics::{self, Topic};
use crate::agent_conversations::Roots;
use crate::comments::Discussion;

/// AGC-FR-NHKW: the most characters of a digest.
pub const DIGEST_CHARS: usize = 8_000;
const LEAD: &str = "[What the omitted comments settled, the oldest first:]\n";

fn line_of(topic: &Topic) -> String {
    let day: String = topic.last_at.chars().take(10).collect();
    let outcome = topic.outcome.as_deref().map(|o| format!(": {o}")).unwrap_or_default();
    format!("- {day} {} ({}){outcome}\n", topic.title, topic.state.as_str())
}

/// The newest lines that fit in [`DIGEST_CHARS`], the oldest first. Empty where
/// there is no line.
fn text_of(topics: &[&Topic]) -> String {
    let mut left = DIGEST_CHARS - LEAD.chars().count() - 1;
    let mut lines: Vec<String> = Vec::new();
    for line in topics.iter().rev().map(|topic| line_of(topic)) {
        let size = line.chars().count();
        if size > left {
            break;
        }
        left -= size;
        lines.push(line);
    }
    if lines.is_empty() {
        return String::new();
    }
    lines.reverse();
    format!("{LEAD}{}\n", lines.concat())
}

/// AGC-FR-NHKW: the digest of the topics of `discussion` whose last comment stands
/// before the comment at `start`. An open topic is in the `topics` section.
pub fn of_dropped(roots: Roots<'_>, discussion: &Discussion, start: usize) -> String {
    let dropped: std::collections::HashSet<&str> =
        discussion.comments[..start].iter().map(|c| c.id.as_str()).collect();
    let all = topics::read(roots.store);
    let mut ended: Vec<&Topic> = all
        .iter()
        .filter(|t| t.discussion_id == discussion.id && !t.is_open())
        .filter(|t| dropped.contains(t.last_comment_id.as_str()))
        .collect();
    ended.sort_by(|a, b| a.last_at.cmp(&b.last_at));
    text_of(&ended)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::conversation::topics::TopicState;

    fn topic(day: u32, outcome: &str) -> Topic {
        let at = format!("2026-12-{day:02}T10:00:00Z");
        Topic {
            id: format!("tp-{day}"),
            title: format!("Subject {day}"),
            state: TopicState::Decided,
            discussion_id: "d".into(),
            place: None,
            started_at: at.clone(),
            last_at: at,
            first_comment_id: "c".into(),
            last_comment_id: "c".into(),
            waits_for: None,
            outcome: (!outcome.is_empty()).then(|| outcome.into()),
            raised: Vec::new(),
            target: crate::comments::DiscussionTarget::Project,
            talks: Vec::new(),
        }
    }

    // AGC-FR-NHKW: one line for each topic, the oldest first, and the newest lines
    // where not each one fits.
    #[test]
    fn a_digest_keeps_the_newest_lines() {
        let (one, two) = (topic(1, "The buyer gets it"), topic(2, ""));
        assert_eq!(
            text_of(&[&one, &two]),
            format!("{LEAD}- 2026-12-01 Subject 1 (decided): The buyer gets it\n- 2026-12-02 Subject 2 (decided)\n\n")
        );
        assert_eq!(text_of(&[]), "");
        let long = "x".repeat(3_000);
        let many: Vec<Topic> = (1..=5).map(|day| topic(day, &long)).collect();
        let text = text_of(&many.iter().collect::<Vec<_>>());
        assert!(text.chars().count() <= DIGEST_CHARS);
        assert!(!text.contains("Subject 3") && text.contains("Subject 4"), "the newest stay");
    }
}
