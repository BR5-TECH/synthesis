//! The label of a comment: which topic an answer of the default agent belongs to
//! (TPL-FR-WSFI, TPL-FR-MQGE, TPL-FR-WILW), and the topic of any comment
//! (TPL-FR-FACI).

use super::notices::{self, Notice};
use super::topics::{self, Topic, TopicChange, TopicLine};
use crate::comments::{Comment, Discussion, Participant, TagFault, TopicRead, TopicTag};
use crate::fs::RootFs;

/// TPL-FR-WILW: how long an answer with no tag goes on with the last topic.
const CARRY_SECONDS: i64 = 4 * 60 * 60;

/// TPL-FR-MQGE: whether the tag of this participant counts.
pub fn labels_comments(by: &Participant) -> bool {
    matches!(by, Participant::Agent { agent_id, .. } if agent_id == crate::agents::DEFAULT_AGENT_ID)
}

/// The comment that gets a label.
pub struct Labelled<'a> {
    pub discussion: &'a Discussion,
    pub comment_id: &'a str,
    pub by: &'a Participant,
    pub at: &'a str,
}

fn same_title(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// TPL-FR-WSFI: the topic that a valid tag names: a known id, else the open topic
/// of the discussion with the title, else a new one.
fn topic_of_tag(topics: &[Topic], discussion_id: &str, tag: &TopicTag) -> Option<String> {
    let known = tag.id.as_deref().filter(|id| topics.iter().any(|t| t.id == *id));
    if let Some(id) = known {
        return Some(id.to_string());
    }
    let title = tag.title.as_deref()?;
    let open = topics
        .iter()
        .rev()
        .find(|t| t.is_open() && t.discussion_id == discussion_id && same_title(&t.title, title));
    Some(open.map_or_else(|| format!("tp-{}", crate::notes::new_note_id()), |t| t.id.clone()))
}

fn seconds(at: &str) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(at).ok().map(|t| t.timestamp())
}

/// TPL-FR-WILW: the topic of the last labelled comment, while it is young.
fn carried_topic(discussion: &Discussion, at: &str) -> Option<String> {
    let last = discussion.comments.iter().rev().find(|c| c.topic_id.is_some())?;
    let age = seconds(at)? - seconds(&last.created_at)?;
    (age < CARRY_SECONDS).then(|| last.topic_id.clone()).flatten()
}

/// Append a comment through `append`, with the topic that `read` gives it, and
/// write the change of the topic. A topic that can not be written costs the
/// comment nothing. The answer of `append` is the answer of this function.
///
/// The lock of the topics is free while `append` runs: `append` can take the lock
/// of the question set, and `ask_user_comment` holds that one when it comes here.
pub fn with_label<T>(
    root: &RootFs,
    comment: Labelled<'_>,
    read: TopicRead,
    append: impl FnOnce(Option<String>) -> Result<T, String>,
) -> Result<T, String> {
    if !labels_comments(comment.by) {
        return append(None);
    }
    let Labelled { discussion, comment_id, at, .. } = comment;
    let known = topics::read(root);
    let mut fault = None;
    let tagged = match read {
        TopicRead::Tag(tag) => match topic_of_tag(&known, &discussion.id, &tag) {
            Some(id) => Some((id, tag)),
            None => {
                fault = Some(TagFault::UnknownId);
                None
            }
        },
        TopicRead::Fault(kind) => {
            fault = Some(kind);
            None
        }
        TopicRead::None => None,
    };
    let (discussion_id, comment_id) = (discussion.id.clone(), comment_id.to_string());
    let mut settles = Vec::new();
    let deciding = comment_id.clone();
    let label = match tagged {
        Some((id, tag)) => {
            let state = tag.state;
            settles = tag.settles;
            settles.retain(|(other, _)| *other != id);
            let change = TopicChange::Tagged {
                discussion_id,
                comment_id,
                target: discussion.target.clone(),
                title: tag.title,
                state,
                waits_for: tag.waits_for,
                outcome: tag.outcome,
                raised_for: tag.raised_for,
            };
            Some((id, change, Some(state)))
        }
        None => carried_topic(discussion, at)
            .map(|id| (id, TopicChange::Carried { discussion_id, comment_id }, None)),
    };
    let done = append(label.as_ref().map(|(id, ..)| id.clone()))?;
    let mut notice = Notice { fault, ..Notice::of(&discussion.id) };
    if let Some((id, change, state)) = label {
        let before = known.iter().find(|t| t.id == id);
        let written = {
            let _one = topics::one_writer();
            topics::append(root, &TopicLine::new(&id, at, change))
        };
        notice.unwritten = written.is_err();
        notice.changed = written.is_ok();
        // TPL-FR-POYV.
        let closes = before.is_some_and(Topic::is_open)
            && state.is_some_and(|state| state != topics::TopicState::Open);
        notice.closed = (written.is_ok() && closes).then_some(id);
        notice.on_floor = before.map_or(&discussion.target, |t| &t.target).is_floor();
    }
    notices::put(notice);
    for (id, outcome) in settles {
        settle_other(root, discussion, (&id, outcome), &deciding, at);
    }
    Ok(done)
}

/// TPL-FR-KSGE: an open topic that the author decided in words, while the comment
/// that says so belongs to another one. An id that is not an open topic changes
/// nothing.
fn settle_other(
    root: &RootFs,
    discussion: &Discussion,
    (id, outcome): (&str, String),
    comment_id: &str,
    at: &str,
) {
    let _one = topics::one_writer();
    let Some(topic) = topics::read(root).into_iter().find(|t| t.id == id && t.is_open()) else {
        return;
    };
    // The comment that holds the decision is the last one of the topic, so its
    // mark of the timeline goes there.
    let change = TopicChange::Tagged {
        discussion_id: discussion.id.clone(),
        comment_id: comment_id.to_string(),
        target: discussion.target.clone(),
        title: None,
        state: topics::TopicState::Decided,
        waits_for: None,
        outcome: Some(outcome),
        raised_for: None,
    };
    let written = topics::append(root, &TopicLine::new(id, at, change)).is_ok();
    notices::put(Notice {
        changed: written,
        unwritten: !written,
        on_floor: topic.target.is_floor(),
        closed: written.then(|| id.to_string()),
        ..Notice::of(&discussion.id)
    });
}

/// TPL-FR-WSFI: the question comments of a submitted set stand in the
/// conversation now, so the last one is the last comment of their topic.
pub fn questions_posted(root: &RootFs, discussion: &Discussion, topic_id: &str, at: &str) {
    let last = discussion.comments.iter().rev().find(|c| c.topic_id.as_deref() == Some(topic_id));
    let Some(last) = last else { return };
    let change =
        TopicChange::Carried { discussion_id: discussion.id.clone(), comment_id: last.id.clone() };
    let _one = topics::one_writer();
    let written = topics::append(root, &TopicLine::new(topic_id, at, change));
    notices::put(Notice {
        changed: written.is_ok(),
        unwritten: written.is_err(),
        on_floor: discussion.is_floor(),
        ..Notice::of(&discussion.id)
    });
}

/// TPL-FR-FACI: each comment with its topic, the newest first. A comment of the
/// author has the topic of the answer that follows it.
fn newest_with_topics(
    discussion: &Discussion,
) -> impl Iterator<Item = (&Comment, Option<&str>)> + '_ {
    let mut following: Option<&str> = None;
    discussion.comments.iter().rev().map(move |comment| match &comment.author {
        Participant::Human { .. } => (comment, following),
        by => {
            let own = comment.topic_id.as_deref();
            if labels_comments(by) {
                following = own;
            }
            (comment, own)
        }
    })
}

/// TPL-FR-FACI: the topic of one comment.
pub fn topic_of(discussion: &Discussion, comment_id: &str) -> Option<String> {
    newest_with_topics(discussion)
        .find(|(comment, _)| comment.id == comment_id)
        .and_then(|(_, topic)| topic.map(str::to_string))
}

/// The comments of one topic, the oldest first.
pub fn comments_of<'a>(discussion: &'a Discussion, topic_id: &str) -> Vec<&'a Comment> {
    let mut of: Vec<&Comment> = newest_with_topics(discussion)
        .filter(|(_, topic)| *topic == Some(topic_id))
        .map(|(comment, _)| comment)
        .collect();
    of.reverse();
    of
}
