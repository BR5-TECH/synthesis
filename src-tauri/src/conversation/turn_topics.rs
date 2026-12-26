//! The `topics` section of the input of a turn (TPL-FR-PIBR, TPL-FR-IHPI).

use super::topics::{self, Topic, TopicState};
use crate::agent_conversations::Roots;
use crate::comments::Discussion;

/// TPL-FR-PIBR.
const MAX_OPEN: usize = 20;
const MAX_SETTLED: usize = 8;

fn topic_text(topic: &Topic) -> String {
    let day = |at: &str| at.chars().take(10).collect::<String>();
    let mut text = format!(
        "- [{}] {} - {}, from {} to {}",
        topic.id,
        topic.title,
        topic.state.as_str(),
        day(&topic.started_at),
        day(&topic.last_at),
    );
    if let Some(place) = &topic.place {
        text.push_str(&format!(", in {place} (discussion {})", topic.discussion_id));
    }
    for (label, line) in [("Waits for", &topic.waits_for), ("Outcome", &topic.outcome)] {
        if let Some(line) = line {
            text.push_str(&format!("\n  {label}: {line}"));
        }
    }
    for raised in &topic.raised {
        text.push_str(&format!("\n  Raised again on {}: {}", day(&raised.at), raised.reason));
    }
    text
}

fn listed(title: &str, topics: Vec<Topic>) -> Option<String> {
    let lines: Vec<String> = topics.iter().map(topic_text).collect();
    (!lines.is_empty()).then(|| format!("{title}\n{}", lines.join("\n")))
}

/// TPL-FR-PIBR: `topics_for_turn(discussion_id)`: the text of the section, or an
/// empty text where there is nothing to say.
pub fn topics_for_turn(roots: Roots<'_>, discussion: &Discussion) -> String {
    let newest = |mut of: Vec<Topic>, most: usize| {
        of.sort_by(|a, b| b.last_at.cmp(&a.last_at));
        of.truncate(most);
        of
    };
    let here = topics::read(roots.store).into_iter().filter(|t| t.discussion_id == discussion.id);
    let parts = if discussion.is_floor() {
        let settled = here.filter(|t| matches!(t.state, TopicState::Decided | TopicState::Dropped));
        [
            listed("Open topics of the project:", newest(topics::open_topics(roots), MAX_OPEN)),
            listed("Settled in this conversation:", newest(settled.collect(), MAX_SETTLED)),
        ]
    } else {
        [listed("Topics of this discussion:", newest(here.collect(), MAX_OPEN)), None]
    };
    parts.into_iter().flatten().collect::<Vec<_>>().join("\n\n")
}
