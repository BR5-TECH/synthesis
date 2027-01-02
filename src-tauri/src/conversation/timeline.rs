//! The timeline of the Dashboard: its days, each with its marks (CTL-FR-XVQH to
//! CTL-FR-FJVM).

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::Serialize;

use super::decisions::{DecisionEntry, DecisionKind, DecisionOutcome};
use super::groups::{group_of, Group, OnlyTasks, TOPIC_KEY};
use super::labels::{newest_with_topics, same_title};
use super::subjects::{Subject, Subjects};
use super::topics::{Topic, TopicState};
use crate::comments::{Comment, Discussion, Participant};

/// CTL-FR-AOVV.
pub const STARTED: &str = "The project started";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MarkKind {
    Decided,
    Open,
    Talk,
}

/// CTL-FR-IXTQ: one topic of a mark.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct MarkTopic {
    pub id: String,
    pub title: String,
}

/// CTL-FR-WHEW, CTL-FR-IXTQ: one subject on one day.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Mark {
    /// The subject, the same on each day.
    pub key: String,
    pub kind: MarkKind,
    pub title: String,
    pub detail: String,
    pub at: String,
    /// CTL-FR-FJVM: the first of `comment_ids`.
    pub comment_id: Option<String>,
    /// The comments of the Dashboard conversation, the oldest first.
    pub comment_ids: Vec<String>,
    /// Where the Dashboard conversation has none of its comments.
    pub discussion_id: Option<String>,
    pub topics: Vec<MarkTopic>,
    pub decision_count: usize,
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
    /// The ids of the topics that still wait (TPL-FR-UYFW).
    pub open: &'a HashSet<String>,
    /// The name of each task that stands, by its id.
    pub task_names: &'a HashMap<String, String>,
    pub entries: &'a [DecisionEntry],
    pub only_tasks: &'a OnlyTasks,
}

impl TimelineInputs<'_> {
    fn floor(&self) -> Option<&str> {
        self.conversation.map(|d| d.id.as_str())
    }
}

/// The local date of an instant.
pub fn local_date(at: &str) -> String {
    match chrono::DateTime::parse_from_rfc3339(at) {
        Ok(at) => at.with_timezone(&chrono::Local).format("%Y-%m-%d").to_string(),
        Err(_) => at.chars().take(10).collect(),
    }
}

/// One comment of a topic.
struct Said<'a> {
    at: &'a str,
    topic: &'a Topic,
    discussion_id: &'a str,
    comment_id: &'a str,
}

/// What one subject has on one day, before it is a mark.
struct Slot<'a> {
    subject: &'a Subject,
    /// In order of time.
    said: Vec<Said<'a>>,
    decisions: usize,
}

impl Slot<'_> {
    fn title(&self) -> &str {
        let newest = || self.said.last().map_or("", |s| s.topic.title.as_str());
        self.subject.title.as_deref().unwrap_or_else(newest)
    }

    /// `ends_here` says whether the last comment of a topic stands on this day.
    fn into_mark(
        self,
        inputs: &TimelineInputs<'_>,
        held: &HashSet<&str>,
        ends_here: impl Fn(&Topic) -> bool,
    ) -> Mark {
        let mut topics: Vec<&Topic> = Vec::new();
        for said in &self.said {
            if !topics.iter().any(|t| t.id == said.topic.id) {
                topics.push(said.topic);
            }
        }
        let mut ended: Vec<&Topic> = topics.iter().copied().filter(|t| ends_here(t)).collect();
        ended.sort_by(|a, b| b.last_at.cmp(&a.last_at));
        // CTL-FR-MSRB.
        let waits = ended.iter().find(|t| t.is_open() && inputs.open.contains(&t.id));
        let decided = self.decisions > 0 || ended.iter().any(|t| t.state == TopicState::Decided);
        let (kind, detail) = match waits {
            Some(topic) => (MarkKind::Open, topic.waits_for.clone()),
            None => (
                if decided { MarkKind::Decided } else { MarkKind::Talk },
                ended.first().and_then(|t| t.outcome.clone()),
            ),
        };
        let mut comment_ids: Vec<String> = Vec::new();
        for id in self.said.iter().map(|s| s.comment_id).filter(|id| held.contains(id)) {
            if !comment_ids.iter().any(|known| known == id) {
                comment_ids.push(id.to_string());
            }
        }
        // CTL-FR-FJVM: a comment that is gone is no place to go to.
        let elsewhere = self.said.iter().find(|s| Some(s.discussion_id) != inputs.floor());
        Mark {
            key: self.subject.key.clone(),
            kind,
            title: self.title().to_string(),
            detail: detail.unwrap_or_default(),
            at: self.said.first().map(|s| s.at.to_string()).unwrap_or_default(),
            comment_id: comment_ids.first().cloned(),
            discussion_id: elsewhere
                .filter(|_| comment_ids.is_empty())
                .map(|s| s.discussion_id.to_string()),
            comment_ids,
            topics: topics
                .iter()
                .map(|t| MarkTopic { id: t.id.clone(), title: t.title.clone() })
                .collect(),
            decision_count: self.decisions,
        }
    }
}

/// CTL-FR-WHEW: each comment that has a topic, or that settles one, in order of
/// time. CTL-FR-SRAM: with no topic that the agent alone wrote about.
fn all_said<'a>(inputs: &TimelineInputs<'a>, held: &HashSet<&str>) -> Vec<Said<'a>> {
    let by_id: HashMap<&str, &Topic> = inputs.topics.iter().map(|t| (t.id.as_str(), t)).collect();
    let mut said: Vec<Said<'a>> = Vec::new();
    let mut labelled: HashSet<(&str, &str)> = HashSet::new();
    let mut of_author: HashSet<&str> = HashSet::new();
    if let Some(floor) = inputs.conversation {
        let with_topic = newest_with_topics(floor)
            .filter_map(|(comment, topic)| Some((comment, *by_id.get(topic?)?)));
        for (comment, topic) in with_topic {
            labelled.insert((&topic.id, &comment.id));
            if matches!(comment.author, Participant::Human { .. }) {
                of_author.insert(&topic.id);
            }
            said.push(Said {
                at: &comment.created_at,
                topic,
                discussion_id: &floor.id,
                comment_id: &comment.id,
            });
        }
        // The newest stands first until here, and comments can share an instant.
        said.reverse();
    }
    for topic in inputs.topics {
        for talk in &topic.talks {
            if labelled.contains(&(topic.id.as_str(), talk.comment_id.as_str())) {
                continue;
            }
            // A comment with the label of another topic settles this one, because the
            // author decided it in words (TPL-FR-KSGE). A comment of another
            // discussion answers the author there.
            let elsewhere = Some(talk.discussion_id.as_str()) != inputs.floor();
            if elsewhere || held.contains(talk.comment_id.as_str()) {
                of_author.insert(&topic.id);
            }
            said.push(Said {
                at: &talk.at,
                topic,
                discussion_id: &talk.discussion_id,
                comment_id: &talk.comment_id,
            });
        }
    }
    said.retain(|s| {
        Some(s.topic.discussion_id.as_str()) != inputs.floor()
            || of_author.contains(s.topic.id.as_str())
            || inputs.open.contains(&s.topic.id)
    });
    said.sort_by(|a, b| a.at.cmp(b.at));
    said
}

/// CTL-FR-ERCZ: the entries that a mark can count.
fn counted<'a>(entries: &'a [DecisionEntry]) -> impl Iterator<Item = &'a DecisionEntry> {
    let undone: HashSet<&'a str> = entries.iter().filter_map(|e| e.undoes.as_deref()).collect();
    entries.iter().filter(move |e| {
        e.outcome != DecisionOutcome::Undone
            && e.kind != DecisionKind::Topic
            && !undone.contains(e.id.as_str())
    })
}

/// CTL-FR-ERCZ: the subject of a decision among those of its day.
fn slot_of<'s, 'a>(
    slots: &'s mut BTreeMap<&'a str, Slot<'a>>,
    group: &Group,
    subjects: &Subjects<'_>,
) -> Option<&'s mut Slot<'a>> {
    let of_topic = group.key.strip_prefix(TOPIC_KEY).and_then(|id| subjects.of_topic(id));
    // The key of a file is the same for a group and for a subject.
    let key = of_topic.map_or(group.key.as_str(), |subject| subject.key.as_str());
    let named = || slots.iter().find(|(_, s)| same_title(s.title(), &group.title)).map(|(k, _)| *k);
    let own = slots.keys().copied().find(|known| *known == key);
    slots.get_mut(own.or_else(named)?)
}

/// CTL-FR-WHEW: the marks of each day, in order of time.
fn marks_of(
    inputs: &TimelineInputs<'_>,
    held: &HashSet<&str>,
    day_of: &dyn Fn(&str) -> String,
) -> BTreeMap<String, Vec<Mark>> {
    let subjects = Subjects::of(inputs.topics, inputs.task_names);
    let mut days: BTreeMap<String, BTreeMap<&str, Slot<'_>>> = BTreeMap::new();
    for said in all_said(inputs, held) {
        let Some(subject) = subjects.of_topic(&said.topic.id) else { continue };
        let slots = days.entry(day_of(said.at)).or_default();
        let slot =
            slots.entry(&subject.key).or_insert(Slot { subject, said: Vec::new(), decisions: 0 });
        slot.said.push(said);
    }
    for entry in counted(inputs.entries) {
        // A decision alone makes no mark.
        let Some(slots) = days.get_mut(&day_of(&entry.at)) else { continue };
        let group = group_of(entry, inputs.topics, inputs.only_tasks);
        if let Some(slot) = slot_of(slots, &group, &subjects) {
            slot.decisions += 1;
        }
    }
    days.into_iter()
        .map(|(date, slots)| {
            let ends_here = |topic: &Topic| day_of(&topic.last_at) == date;
            let mut marks: Vec<Mark> =
                slots.into_values().map(|slot| slot.into_mark(inputs, held, ends_here)).collect();
            marks.sort_by(|a, b| a.at.cmp(&b.at));
            (date, marks)
        })
        .collect()
}

/// CTL-FR-XVQH: the days, the oldest first. `day_of` gives the date of an instant.
pub fn days(inputs: &TimelineInputs<'_>, day_of: &dyn Fn(&str) -> String) -> Vec<TimelineDay> {
    let comments = inputs.conversation.map_or(&[][..], |d| d.comments.as_slice());
    // The conversation shows no opening line, so no day starts with it.
    let opening = comments.first().is_some_and(crate::factory::discussions::is_opening_line);
    let comments: &[Comment] = &comments[usize::from(opening)..];
    let held: HashSet<&str> = comments.iter().map(|c| c.id.as_str()).collect();

    let mut days: BTreeMap<String, (Option<String>, Vec<Mark>)> = marks_of(inputs, &held, day_of)
        .into_iter()
        .map(|(date, marks)| (date, (None, marks)))
        .collect();
    let first_mark = days.values().next().and_then(|(_, marks)| marks.first());
    let first_at = [comments.first().map(|c| &c.created_at), first_mark.map(|m| &m.at)]
        .into_iter()
        .flatten()
        .min()
        .cloned();
    for comment in comments {
        let first = &mut days.entry(day_of(&comment.created_at)).or_default().0;
        first.get_or_insert_with(|| comment.id.clone());
    }
    // CTL-FR-AOVV.
    if let Some(at) = first_at.filter(|_| !inputs.older_conversation) {
        let first = comments.first().filter(|c| c.created_at == at).map(|c| c.id.clone());
        let started = Mark {
            key: "started".to_string(),
            kind: MarkKind::Talk,
            title: STARTED.to_string(),
            detail: String::new(),
            comment_ids: first.iter().cloned().collect(),
            comment_id: first,
            discussion_id: None,
            topics: Vec::new(),
            decision_count: 0,
            at,
        };
        days.entry(day_of(&started.at)).or_default().1.insert(0, started);
    }
    days.into_iter()
        .map(|(date, (first_comment_id, marks))| TimelineDay { date, first_comment_id, marks })
        .collect()
}
