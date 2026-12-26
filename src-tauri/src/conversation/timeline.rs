//! The timeline of the Dashboard: its days, each with its marks (CTL-FR-XVQH to
//! CTL-FR-FJVM).

use std::collections::{BTreeMap, HashSet};

use serde::Serialize;

use super::decisions::{DecisionEntry, DecisionKind, DecisionOutcome};
use super::topics::{Topic, TopicState};
use crate::comments::Discussion;

/// CTL-FR-AOVV.
pub const STARTED: &str = "The project started";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MarkKind {
    Decided,
    Open,
    Talk,
}

/// CTL-FR-WHEW.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Mark {
    pub kind: MarkKind,
    pub title: String,
    pub detail: String,
    pub at: String,
    pub comment_id: Option<String>,
    pub entry_id: Option<String>,
    pub topic_id: Option<String>,
    /// The discussion of a topic that another surface decided.
    pub discussion_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TimelineDay {
    pub date: String,
    /// The first comment of the Dashboard conversation on this day, or `None`.
    pub first_comment_id: Option<String>,
    pub marks: Vec<Mark>,
}

/// What the timeline is made of.
pub struct TimelineInputs<'a> {
    /// The Dashboard conversation, where it exists.
    pub conversation: Option<&'a Discussion>,
    /// Whether an older conversation of this surface stands on this machine.
    pub older_conversation: bool,
    pub topics: &'a [Topic],
    pub entries: &'a [DecisionEntry],
}

/// The local date of an instant.
pub fn local_date(at: &str) -> String {
    match chrono::DateTime::parse_from_rfc3339(at) {
        Ok(at) => at.with_timezone(&chrono::Local).format("%Y-%m-%d").to_string(),
        Err(_) => at.chars().take(10).collect(),
    }
}

fn entry_mark(
    entry: &DecisionEntry,
    topic: Option<&Topic>,
    conversation: Option<&Discussion>,
    held: &HashSet<&str>,
) -> Mark {
    let here = entry.discussion_id.is_some()
        && entry.discussion_id.as_deref() == conversation.map(|d| d.id.as_str());
    Mark {
        kind: MarkKind::Decided,
        title: entry.words.clone(),
        detail: topic.map(|t| t.title.clone()).unwrap_or_default(),
        at: entry.at.clone(),
        // CTL-FR-FJVM: a comment that is gone is no place to go to.
        comment_id: entry.comment_id.clone().filter(|id| here && held.contains(id.as_str())),
        entry_id: Some(entry.id.clone()),
        topic_id: entry.topic_id.clone(),
        discussion_id: None,
    }
}

fn topic_mark(topic: &Topic, here: bool, held: &HashSet<&str>) -> Mark {
    let (kind, detail) = match topic.state {
        TopicState::Open => (MarkKind::Open, &topic.waits_for),
        TopicState::Decided => (MarkKind::Decided, &topic.outcome),
        TopicState::NoDecision | TopicState::Dropped => (MarkKind::Talk, &topic.outcome),
    };
    Mark {
        kind,
        title: topic.title.clone(),
        detail: detail.clone().unwrap_or_default(),
        at: topic.last_at.clone(),
        comment_id: Some(topic.last_comment_id.clone())
            .filter(|id| here && held.contains(id.as_str())),
        entry_id: None,
        topic_id: Some(topic.id.clone()),
        discussion_id: (!here).then(|| topic.discussion_id.clone()),
    }
}

/// CTL-FR-XVQH: the days, the oldest first. `day_of` gives the date of an instant.
pub fn days(inputs: &TimelineInputs<'_>, day_of: &dyn Fn(&str) -> String) -> Vec<TimelineDay> {
    let comments = inputs.conversation.map_or(&[][..], |d| d.comments.as_slice());
    // The conversation shows no opening line, so no day starts with it.
    let opening = comments.first().is_some_and(crate::factory::discussions::is_opening_line);
    let comments = &comments[usize::from(opening)..];
    let held: HashSet<&str> = comments.iter().map(|c| c.id.as_str()).collect();
    // CTL-FR-AXKT: a decision that was taken back and its undo have no mark. A
    // dropped topic is a talk, so its entry has none either (CTL-FR-WHEW).
    let undone: HashSet<&str> = inputs.entries.iter().filter_map(|e| e.undoes.as_deref()).collect();
    let shown: Vec<&DecisionEntry> = inputs
        .entries
        .iter()
        .filter(|e| {
            e.outcome != DecisionOutcome::Undone
                && e.kind != DecisionKind::Topic
                && !undone.contains(e.id.as_str())
        })
        .collect();
    let topic = |id: Option<&str>| inputs.topics.iter().find(|t| Some(t.id.as_str()) == id);
    let decided: HashSet<&str> = shown.iter().filter_map(|e| e.topic_id.as_deref()).collect();
    let mut marks: Vec<Mark> = shown
        .iter()
        .map(|e| entry_mark(e, topic(e.topic_id.as_deref()), inputs.conversation, &held))
        .collect();
    let here = |t: &Topic| inputs.conversation.is_some_and(|d| d.id == t.discussion_id);
    marks.extend(
        inputs
            .topics
            .iter()
            // CTL-FR-WHEW: of another discussion, only what was decided there.
            .filter(|t| here(t) || t.state == TopicState::Decided)
            .filter(|t| !decided.contains(t.id.as_str()))
            .map(|t| topic_mark(t, here(t), &held)),
    );

    let mut days: BTreeMap<String, (Option<String>, Vec<Mark>)> = BTreeMap::new();
    for comment in comments {
        let first = &mut days.entry(day_of(&comment.created_at)).or_default().0;
        first.get_or_insert_with(|| comment.id.clone());
    }
    marks.sort_by(|a, b| a.at.cmp(&b.at));
    let first_at = [comments.first().map(|c| &c.created_at), marks.first().map(|m| &m.at)]
        .into_iter()
        .flatten()
        .min()
        .cloned();
    // CTL-FR-AOVV.
    if let Some(at) = first_at.filter(|_| !inputs.older_conversation) {
        let first = comments.first().filter(|c| c.created_at == at);
        let started = Mark {
            kind: MarkKind::Talk,
            title: STARTED.to_string(),
            detail: String::new(),
            comment_id: first.map(|c| c.id.clone()),
            at,
            entry_id: None,
            topic_id: None,
            discussion_id: None,
        };
        marks.insert(0, started);
    }
    for mark in marks {
        days.entry(day_of(&mark.at)).or_default().1.push(mark);
    }
    days.into_iter()
        .map(|(date, (first_comment_id, marks))| TimelineDay { date, first_comment_id, marks })
        .collect()
}
