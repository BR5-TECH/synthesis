//! The timeline of the Dashboard: its days, each with its marks (CTL-FR-XVQH to
//! CTL-FR-FJVM).

use std::collections::{BTreeMap, HashSet};

use serde::Serialize;

use super::decisions::{DecisionEntry, DecisionKind, DecisionOutcome};
use super::groups::{group_of, topic_key, OnlyTasks, TOPIC_KEY};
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

/// CTL-FR-IXTQ: one decision of a mark.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MarkDecision {
    pub entry_id: String,
    pub at: String,
    pub words: String,
    pub comment_id: Option<String>,
}

/// CTL-FR-WHEW, CTL-FR-IXTQ: one group on one day.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Mark {
    pub kind: MarkKind,
    pub title: String,
    pub detail: String,
    pub at: String,
    pub comment_id: Option<String>,
    /// The newest decision of the mark.
    pub entry_id: Option<String>,
    pub decisions: Vec<MarkDecision>,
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
    pub only_tasks: &'a OnlyTasks,
}

/// The local date of an instant.
pub fn local_date(at: &str) -> String {
    match chrono::DateTime::parse_from_rfc3339(at) {
        Ok(at) => at.with_timezone(&chrono::Local).format("%Y-%m-%d").to_string(),
        Err(_) => at.chars().take(10).collect(),
    }
}

/// What one group has on one day, before it is a mark.
#[derive(Default)]
struct Slot<'a> {
    title: String,
    decisions: Vec<MarkDecision>,
    /// The topic, on the day of its last comment.
    ends: Option<&'a Topic>,
    topic_id: Option<String>,
    /// Each instant, with its comment where the conversation still has it.
    places: Vec<(String, Option<String>)>,
    /// Where the talk about the decisions started on this day.
    started: Option<String>,
}

impl Slot<'_> {
    fn into_mark(mut self, floor: Option<&str>) -> Mark {
        // CTL-FR-MSRB.
        let decided = !self.decisions.is_empty();
        let kind = match self.ends.map(|t| t.state) {
            Some(TopicState::Open) => MarkKind::Open,
            Some(TopicState::Decided) => MarkKind::Decided,
            _ if decided => MarkKind::Decided,
            _ => MarkKind::Talk,
        };
        let detail = self.ends.and_then(|t| match kind {
            MarkKind::Open => t.waits_for.clone(),
            // The decisions say it already.
            _ if decided => None,
            _ => t.outcome.clone(),
        });
        self.places.sort();
        self.decisions.sort_by(|a, b| a.at.cmp(&b.at));
        let elsewhere = self.ends.filter(|t| !decided && Some(t.discussion_id.as_str()) != floor);
        Mark {
            kind,
            title: self.title,
            detail: detail.unwrap_or_default(),
            at: self.places.last().map(|(at, _)| at.clone()).unwrap_or_default(),
            comment_id: self.places.iter().rev().find_map(|(_, c)| c.clone()).or(self.started),
            entry_id: self.decisions.last().map(|d| d.entry_id.clone()),
            decisions: self.decisions,
            topic_id: self.topic_id,
            discussion_id: elsewhere.map(|t| t.discussion_id.clone()),
        }
    }
}

/// CTL-FR-WHEW: the marks, with no day yet and in order of time.
fn marks_of(
    inputs: &TimelineInputs<'_>,
    held: &HashSet<&str>,
    day_of: &dyn Fn(&str) -> String,
) -> Vec<Mark> {
    let floor = inputs.conversation.map(|d| d.id.as_str());
    let in_floor = |discussion: Option<&str>| discussion.is_some() && discussion == floor;
    // CTL-FR-FJVM: a comment that is gone is no place to go to.
    let place = |discussion: Option<&str>, comment: Option<&str>| {
        let here = comment.filter(|id| in_floor(discussion) && held.contains(id));
        here.map(str::to_string)
    };
    // CTL-FR-AXKT: a decision that was taken back and its undo have no mark. A
    // dropped topic is a talk, so its entry stands in none (CTL-FR-MSRB).
    let undone: HashSet<&str> = inputs.entries.iter().filter_map(|e| e.undoes.as_deref()).collect();
    let shown = inputs.entries.iter().filter(|e| {
        e.outcome != DecisionOutcome::Undone
            && e.kind != DecisionKind::Topic
            && !undone.contains(e.id.as_str())
    });
    let mut slots: BTreeMap<(String, String), Slot<'_>> = BTreeMap::new();
    let mut decided: HashSet<String> = HashSet::new();
    for entry in shown {
        let group = group_of(entry, inputs.topics, inputs.only_tasks);
        let slot = slots.entry((group.key.clone(), day_of(&entry.at))).or_default();
        let comment = place(entry.discussion_id.as_deref(), entry.comment_id.as_deref());
        slot.places.push((entry.at.clone(), comment.clone()));
        slot.decisions.push(MarkDecision {
            entry_id: entry.id.clone(),
            at: entry.at.clone(),
            words: entry.words.clone(),
            comment_id: comment,
        });
        slot.topic_id = group.key.strip_prefix(TOPIC_KEY).map(str::to_string);
        slot.title = group.title;
        decided.insert(group.key);
    }
    // Of another discussion, only what was decided there.
    let listed = |t: &&Topic| in_floor(Some(&t.discussion_id)) || t.state == TopicState::Decided;
    for topic in inputs.topics.iter().filter(listed) {
        let key = topic_key(&topic.id);
        if let Some(slot) = slots.get_mut(&(key.clone(), day_of(&topic.started_at))) {
            slot.started = place(Some(&topic.discussion_id), Some(&topic.first_comment_id));
        }
        // CTL-FR-IXTQ: the decisions of a topic that is not open give the instant.
        if !topic.is_open() && decided.contains(&key) {
            continue;
        }
        let at = (key, day_of(&topic.last_at));
        let slot = slots.entry(at).or_default();
        let comment = place(Some(&topic.discussion_id), Some(&topic.last_comment_id));
        slot.places.push((topic.last_at.clone(), comment));
        slot.title = topic.title.clone();
        slot.topic_id = Some(topic.id.clone());
        slot.ends = Some(topic);
    }
    let mut marks: Vec<Mark> = slots.into_values().map(|slot| slot.into_mark(floor)).collect();
    marks.sort_by(|a, b| a.at.cmp(&b.at));
    marks
}

/// CTL-FR-XVQH: the days, the oldest first. `day_of` gives the date of an instant.
pub fn days(inputs: &TimelineInputs<'_>, day_of: &dyn Fn(&str) -> String) -> Vec<TimelineDay> {
    let comments = inputs.conversation.map_or(&[][..], |d| d.comments.as_slice());
    // The conversation shows no opening line, so no day starts with it.
    let opening = comments.first().is_some_and(crate::factory::discussions::is_opening_line);
    let comments = &comments[usize::from(opening)..];
    let held: HashSet<&str> = comments.iter().map(|c| c.id.as_str()).collect();
    let mut marks = marks_of(inputs, &held, day_of);

    let mut days: BTreeMap<String, (Option<String>, Vec<Mark>)> = BTreeMap::new();
    for comment in comments {
        let first = &mut days.entry(day_of(&comment.created_at)).or_default().0;
        first.get_or_insert_with(|| comment.id.clone());
    }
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
            decisions: Vec::new(),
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
