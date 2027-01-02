//! The topics of a project: the log, its fold, and the changes that are not a
//! label (TPL-FR-TQOE, TPL-FR-FOUI, TPL-FR-APXU, TPL-FR-IBZE, TPL-FR-QHKG).

use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};

use crate::agent_conversations::Roots;
use crate::comments::{self, Discussion, DiscussionTarget};
use crate::fs::RootFs;

/// TPL-FR-APXU: the log, beside the comments and never committed.
const LOG: &str = "topics.jsonl";
const LINE_VERSION: u32 = 1;

pub const ERR_UNKNOWN_TOPIC: &str = "unknown_topic";
pub const ERR_TOPIC_NOT_OPEN: &str = "topic_not_open";
/// The log could not be written. The cause can name a path, so it stays here.
pub const ERR_TOPIC_NOT_WRITTEN: &str = "topic_not_written";

/// TPL-FR-FOUI.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TopicState {
    Open,
    Decided,
    NoDecision,
    Dropped,
}

impl TopicState {
    pub fn as_str(self) -> &'static str {
        match self {
            TopicState::Open => "open",
            TopicState::Decided => "decided",
            TopicState::NoDecision => "no_decision",
            TopicState::Dropped => "dropped",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        [Self::Open, Self::Decided, Self::NoDecision, Self::Dropped]
            .into_iter()
            .find(|state| state.as_str() == text.trim())
    }
}

/// TPL-FR-ENQO: one time that the agent raised the topic again.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Raised {
    pub at: String,
    pub reason: String,
}

/// CTL-FR-WHEW: one comment that the topic has, or that settles it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Talk {
    pub at: String,
    pub discussion_id: String,
    pub comment_id: String,
}

/// TPL contract surface: `Topic`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Topic {
    pub id: String,
    pub title: String,
    pub state: TopicState,
    pub discussion_id: String,
    /// `None` for the Dashboard conversation.
    pub place: Option<String>,
    pub started_at: String,
    pub last_at: String,
    pub first_comment_id: String,
    pub last_comment_id: String,
    pub waits_for: Option<String>,
    pub outcome: Option<String>,
    pub raised: Vec<Raised>,
    /// The owner of the discussion, which finds it with one read.
    #[serde(skip)]
    pub target: DiscussionTarget,
    /// In the order of the log.
    #[serde(skip)]
    pub talks: Vec<Talk>,
}

impl Topic {
    pub fn is_open(&self) -> bool {
        self.state == TopicState::Open
    }
}

/// One line of the log.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TopicLine {
    pub v: u32,
    pub at: String,
    pub topic_id: String,
    #[serde(flatten)]
    pub change: TopicChange,
}

impl TopicLine {
    pub fn new(topic_id: &str, at: &str, change: TopicChange) -> Self {
        TopicLine { v: LINE_VERSION, at: at.to_string(), topic_id: topic_id.to_string(), change }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "change", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum TopicChange {
    /// A comment with a tag. The first one of a topic opens it.
    Tagged {
        discussion_id: String,
        comment_id: String,
        target: DiscussionTarget,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
        state: TopicState,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        waits_for: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        outcome: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        raised_for: Option<String>,
    },
    /// TPL-FR-WILW: a comment with no tag that goes on with the topic.
    Carried { discussion_id: String, comment_id: String },
    /// TPL-FR-OWUG: a decision of the author.
    Settled { outcome: String },
    /// TPL-FR-QHKG.
    Dropped,
}

static WRITES: Mutex<()> = Mutex::new(());

/// Held by each change, which reads the topics before it writes. It guards no
/// state in memory, so a lock that a panic poisoned is taken again.
pub(crate) fn one_writer() -> MutexGuard<'static, ()> {
    WRITES.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn append(root: &RootFs, line: &TopicLine) -> Result<(), String> {
    super::append_line(root, LOG, line)
}

/// TPL-FR-APXU: the topics of the project, in the order in which they opened. A
/// line that can not be read is skipped, and so is a change of an unknown topic.
pub fn read(root: &RootFs) -> Vec<Topic> {
    fold(super::read_lines(root, LOG))
}

pub fn fold(lines: Vec<TopicLine>) -> Vec<Topic> {
    let mut topics: Vec<Topic> = Vec::new();
    let mut place = std::collections::HashMap::<String, usize>::new();
    for TopicLine { at, topic_id, change, .. } in lines {
        let known = place.get(&topic_id).copied();
        match change {
            TopicChange::Tagged {
                discussion_id,
                comment_id,
                target,
                title,
                state,
                waits_for,
                outcome,
                raised_for,
            } => {
                let raised = raised_for.map(|reason| Raised { at: at.clone(), reason });
                let Some(topic) = known.map(|i| &mut topics[i]) else {
                    let Some(title) = title else { continue };
                    place.insert(topic_id.clone(), topics.len());
                    let talk = Talk {
                        at: at.clone(),
                        discussion_id: discussion_id.clone(),
                        comment_id: comment_id.clone(),
                    };
                    topics.push(Topic {
                        talks: vec![talk],
                        id: topic_id,
                        title,
                        state,
                        discussion_id,
                        place: None,
                        started_at: at.clone(),
                        last_at: at,
                        first_comment_id: comment_id.clone(),
                        last_comment_id: comment_id,
                        waits_for,
                        outcome,
                        raised: raised.into_iter().collect(),
                        target,
                    });
                    continue;
                };
                // TPL-FR-IBZE: the newest tag replaces what the topic holds.
                topic.title = title.unwrap_or_else(|| std::mem::take(&mut topic.title));
                topic.state = state;
                topic.waits_for = waits_for;
                topic.outcome = outcome;
                topic.raised.extend(raised);
                went_on(topic, at, &discussion_id, comment_id);
            }
            TopicChange::Carried { discussion_id, comment_id } => {
                if let Some(i) = known {
                    went_on(&mut topics[i], at, &discussion_id, comment_id);
                }
            }
            TopicChange::Settled { outcome } => {
                if let Some(i) = known {
                    topics[i].state = TopicState::Decided;
                    topics[i].waits_for = None;
                    topics[i].outcome = Some(outcome);
                }
            }
            TopicChange::Dropped => {
                if let Some(i) = known {
                    topics[i].state = TopicState::Dropped;
                    topics[i].waits_for = None;
                }
            }
        }
    }
    topics
}

/// The last comment of a topic. A label in another discussion moves the instant
/// alone, because the last comment is one of the discussion of the topic.
fn went_on(topic: &mut Topic, at: String, discussion_id: &str, comment_id: String) {
    topic.last_at = at.clone();
    topic.talks.push(Talk {
        at,
        discussion_id: discussion_id.to_string(),
        comment_id: comment_id.clone(),
    });
    if topic.discussion_id == discussion_id {
        topic.last_comment_id = comment_id;
    }
}

/// TPL-FR-OWUG: the topic becomes `decided`, and its outcome is `outcome`. Answers
/// the topic as it was, or `None` where nothing changed.
pub(crate) fn settle(root: &RootFs, topic_id: &str, outcome: &str) -> Option<Topic> {
    let _one = one_writer();
    let before = read(root).into_iter().find(|t| t.id == topic_id)?;
    if before.state == TopicState::Decided && before.outcome.as_deref() == Some(outcome) {
        return None;
    }
    let change = TopicChange::Settled { outcome: outcome.to_string() };
    append(root, &TopicLine::new(topic_id, &crate::notes::now_rfc3339(), change)).ok()?;
    Some(before)
}

/// TPL-FR-QHKG: move an `open` topic to `dropped`.
pub(crate) fn drop_open(root: &RootFs, topic_id: &str) -> Result<Topic, String> {
    let _one = one_writer();
    let found = |root| read(root).into_iter().find(|t| t.id == topic_id);
    let before = found(root).ok_or(ERR_UNKNOWN_TOPIC)?;
    if !before.is_open() {
        return Err(ERR_TOPIC_NOT_OPEN.to_string());
    }
    append(root, &TopicLine::new(topic_id, &crate::notes::now_rfc3339(), TopicChange::Dropped))
        .map_err(|_| ERR_TOPIC_NOT_WRITTEN)?;
    found(root).ok_or_else(|| ERR_UNKNOWN_TOPIC.to_string())
}

/// The discussion of a topic, or `None` where it is gone. An artifact that got
/// another path since then is found by the id of the discussion.
pub fn discussion_of(roots: Roots<'_>, topic: &Topic) -> Option<Discussion> {
    comments::locate_discussion_of(roots.store, &topic.target, &topic.discussion_id).or_else(|| {
        let artifact = matches!(topic.target, DiscussionTarget::Artifact { .. });
        artifact
            .then(|| {
                comments::read_discussion_by_id(roots.store, roots.worktree, &topic.discussion_id)
            })
            .flatten()
    })
}

/// TPL-FR-TQOE: the words of the place of a discussion, or `None` for the
/// Dashboard conversation.
pub fn place_of(synthesis: &RootFs, target: &DiscussionTarget) -> Option<String> {
    Some(match target {
        DiscussionTarget::Artifact { artifact_id } => artifact_id.clone(),
        DiscussionTarget::Task { task_id } => crate::tasks::read_task_record(synthesis, task_id)
            .map(|record| record.name)
            .unwrap_or_else(|_| "a task".to_string()),
        DiscussionTarget::Change { change, .. } => change.clone(),
        DiscussionTarget::Note { .. } => "a note".to_string(),
        DiscussionTarget::Document { .. } => "a reference document".to_string(),
        DiscussionTarget::Map => "the Map".to_string(),
        DiscussionTarget::Project => "the project".to_string(),
        DiscussionTarget::Factory { surface: comments::FactorySurface::Floor, .. } => return None,
        DiscussionTarget::Factory { surface: comments::FactorySurface::Intake, .. } => {
            "a request".to_string()
        }
        DiscussionTarget::Factory { surface, subject } => {
            let words = surface.as_str().replace('_', " ");
            match subject {
                Some(subject) => format!("the {words} {subject}"),
                None => format!("the {words}"),
            }
        }
    })
}

/// Whether the target of a discussion still stands. A discussion about an artifact
/// or a change stays readable after its file is gone.
fn target_stands(roots: Roots<'_>, target: &DiscussionTarget) -> bool {
    match target {
        DiscussionTarget::Artifact { artifact_id } => {
            comments::artifact_stands(roots.worktree, artifact_id)
        }
        DiscussionTarget::Task { task_id } => {
            crate::tasks::read_task_record(roots.synthesis, task_id).is_ok()
        }
        DiscussionTarget::Note { note_id } => crate::notes::note_exists(roots.synthesis, note_id),
        DiscussionTarget::Change { stream_id, change } => {
            crate::change_proposals::change_site_now(stream_id, change).is_ok()
        }
        _ => true,
    }
}

/// TPL-FR-UYFW: the `open` topics with their place, the oldest first. A topic
/// whose discussion is resolved, or whose target is gone, is left out.
pub fn open_topics(roots: Roots<'_>) -> Vec<Topic> {
    let mut stands = std::collections::HashMap::<String, Option<DiscussionTarget>>::new();
    let mut out = Vec::new();
    for mut topic in read(roots.store).into_iter().filter(Topic::is_open) {
        let target = stands.entry(topic.discussion_id.clone()).or_insert_with(|| {
            discussion_of(roots, &topic)
                .filter(|d| !d.resolved && target_stands(roots, &d.target))
                .map(|d| d.target)
        });
        if let Some(target) = target {
            topic.place = place_of(roots.synthesis, target);
            out.push(topic);
        }
    }
    out
}
