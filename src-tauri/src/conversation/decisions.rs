//! The decision record: one entry for each decision of the author (CTL-FR-YFYC to
//! CTL-FR-AOWA).

use std::time::Instant;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Runtime};

use super::notices::{self, Notice};
use super::{labels, standing, topics};
use crate::actors::Actor;
use crate::agent_conversations::Roots;
use crate::comments::{self, one_line, Discussion, DiscussionTarget};
use crate::fs::RootFs;
use crate::logging::{log_info, log_warn, Domain, BUFFER};

/// CTL-FR-YFYC: the log, beside the comments and never committed.
const LOG: &str = "decisions.jsonl";
/// CTL-FR-WDIJ: the longest answer in the words of an entry.
pub const MAX_ANSWER_CHARS: usize = 120;
/// CTL-FR-YLZL: the longest reason of an entry.
const MAX_REASON_CHARS: usize = 1_000;

/// CTL-FR-JIAA.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecisionKind {
    Answer,
    Go,
    Start,
    Approve,
    Merge,
    SendBack,
    Restart,
    Discard,
    Edits,
    Plan,
    Queue,
    Focus,
    FollowUp,
    Limit,
    Resume,
    Topic,
    Drift,
}

impl DecisionKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Answer => "answer",
            Self::Go => "go",
            Self::Start => "start",
            Self::Approve => "approve",
            Self::Merge => "merge",
            Self::SendBack => "send_back",
            Self::Restart => "restart",
            Self::Discard => "discard",
            Self::Edits => "edits",
            Self::Plan => "plan",
            Self::Queue => "queue",
            Self::Focus => "focus",
            Self::FollowUp => "follow_up",
            Self::Limit => "limit",
            Self::Resume => "resume",
            Self::Topic => "topic",
            Self::Drift => "drift",
        }
    }
}

/// CTL contract surface: `refused` is a decision against a proposal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecisionOutcome {
    Done,
    Refused,
    Undone,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SubjectKind {
    Item,
    Run,
    File,
    Milestone,
    Topic,
    Project,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecisionSubject {
    pub kind: SubjectKind,
    #[serde(rename = "ref")]
    pub reference: Option<String>,
    pub name: String,
}

impl DecisionSubject {
    pub fn new(kind: SubjectKind, reference: &str, name: impl Into<String>) -> Self {
        DecisionSubject { kind, reference: Some(reference.to_string()), name: name.into() }
    }

    /// A decision about the project as a whole.
    pub fn project() -> Self {
        let kind = SubjectKind::Project;
        DecisionSubject { kind, reference: None, name: "the project".to_string() }
    }

    /// A file, named by the last part of its path.
    pub fn file(path: &str) -> Self {
        Self::new(SubjectKind::File, path, crate::project::basename(path))
    }
}

/// CTL contract surface: `DecisionEntry`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DecisionEntry {
    pub id: String,
    pub at: String,
    pub kind: DecisionKind,
    pub outcome: DecisionOutcome,
    pub subject: DecisionSubject,
    pub words: String,
    /// CTL-FR-YLZL: why the author refused, in their own words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// CTL-FR-TTEN: who decided. An entry of an earlier build has nobody.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<Actor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inbox_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub discussion_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comment_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub topic_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undoes: Option<String>,
}

/// CTL-FR-FCTC: the argument `decidedAt` of each decision command.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DecisionContext {
    #[serde(default)]
    pub discussion_id: Option<String>,
    #[serde(default)]
    pub comment_id: Option<String>,
    #[serde(default)]
    pub inbox_id: Option<String>,
    /// CTL-FR-YLZL.
    #[serde(default)]
    pub reason: Option<String>,
}

/// Where the author decided, and why. Empty for a decision on another surface.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Place {
    pub discussion_id: Option<String>,
    pub comment_id: Option<String>,
    pub inbox_id: Option<String>,
    /// CTL-FR-YLZL: the reason of a refusal. Another decision keeps none.
    pub reason: Option<String>,
}

impl Place {
    /// A decision in the inbox, with no conversation.
    pub fn inbox(id: &str) -> Self {
        Place { inbox_id: Some(id.to_string()), ..Place::default() }
    }

    pub fn comment(discussion_id: &str, comment_id: &str) -> Self {
        Place {
            discussion_id: Some(discussion_id.to_string()),
            comment_id: Some(comment_id.to_string()),
            ..Place::default()
        }
    }
}

impl From<Option<DecisionContext>> for Place {
    fn from(context: Option<DecisionContext>) -> Self {
        context.map_or_else(Place::default, |c| Place {
            discussion_id: c.discussion_id,
            comment_id: c.comment_id,
            inbox_id: c.inbox_id,
            reason: c.reason,
        })
    }
}

/// One decision, as the operation of its kind gives it.
#[derive(Clone, Debug)]
pub struct Decided {
    pub kind: DecisionKind,
    pub outcome: DecisionOutcome,
    pub subject: DecisionSubject,
    pub words: String,
    pub place: Place,
    /// The discussion and the comment that asked, where the author decided on
    /// another surface. They settle the topic, and the entry does not name them.
    pub asked_in: Option<(String, String)>,
}

impl Decided {
    pub fn new(
        kind: DecisionKind,
        subject: DecisionSubject,
        words: impl Into<String>,
        place: impl Into<Place>,
    ) -> Self {
        Decided {
            kind,
            outcome: DecisionOutcome::Done,
            subject,
            words: words.into(),
            place: place.into(),
            asked_in: None,
        }
    }

    /// The decision against a proposal, where `refused`.
    pub fn refused_if(mut self, refused: bool) -> Self {
        if refused {
            self.outcome = DecisionOutcome::Refused;
        }
        self
    }

    pub fn asked_in(mut self, discussion_id: &str, comment_id: &str) -> Self {
        self.asked_in = Some((discussion_id.to_string(), comment_id.to_string()));
        self
    }
}

/// CTL-FR-WDIJ: `You answered: 24 hours`.
pub fn answer_words(answers: &[&str]) -> String {
    format!("You answered: {}", one_line(&answers.join("; "), MAX_ANSWER_CHARS))
}

/// `1 edit`, `4 edits`.
pub fn counted(count: usize, one: &str) -> String {
    format!("{count} {one}{}", if count == 1 { "" } else { "s" })
}

/// CTL-FR-YLZL: the reason that an entry keeps.
fn reason_of(outcome: DecisionOutcome, given: Option<&str>) -> Option<String> {
    let text = given.map(str::trim).filter(|text| !text.is_empty())?;
    let refused = outcome == DecisionOutcome::Refused;
    refused.then(|| text.chars().take(MAX_REASON_CHARS).collect())
}

impl DecisionEntry {
    /// The reason as one line, for a text that an agent reads.
    pub fn reason_line(&self) -> Option<String> {
        let reason = self.reason.as_ref()?;
        Some(reason.split_whitespace().collect::<Vec<_>>().join(" "))
    }
}

/// CTL-FR-YFYC: each entry, the oldest first. A line that can not be read is
/// skipped.
pub fn read(root: &RootFs) -> Vec<DecisionEntry> {
    super::read_lines(root, LOG)
}

/// CTL-FR-EMMK: the entries between two instants, both included.
pub fn between(entries: Vec<DecisionEntry>, from: &str, to: Option<&str>) -> Vec<DecisionEntry> {
    // The clock of a surface gives milliseconds, and an entry has whole seconds.
    let second = |at: &str| at.get(..19).unwrap_or(at).to_string();
    let (from, to) = (second(from), to.map(second));
    let within = |e: &DecisionEntry| {
        let at = second(&e.at);
        at >= from && to.as_ref().is_none_or(|to| at <= *to)
    };
    entries.into_iter().filter(within).collect()
}

/// The discussion of a decision. The Dashboard conversation is the usual one, and
/// one log holds it.
pub(super) fn find_discussion(roots: Roots<'_>, id: &str) -> Option<Discussion> {
    comments::locate_discussion_of(roots.store, &DiscussionTarget::floor(), id)
        .or_else(|| comments::read_discussion_by_id(roots.store, roots.worktree, id))
}

/// What is wrong with an entry that could not be written.
fn not_written<R: Runtime>(app: &AppHandle<R>, kind: DecisionKind, reason: &str) {
    log_warn(
        app,
        &BUFFER,
        &[Domain::Backend],
        "a decision of the author was not recorded",
        crate::log_fields! { "kind" => kind.as_str(), "reason" => reason },
    );
}

/// CTL-FR-XMCN, CTL-FR-LZIM: `record_author_decision(entry)`. Called after the
/// operation of the author succeeded, with no lock of that operation held. A
/// failure is one log record and changes nothing of the decision.
pub fn record_author_decision<R: Runtime>(
    app: &AppHandle<R>,
    decided: Decided,
) -> Option<DecisionEntry> {
    write_entry(app, decided, None)
}

/// CTL-FR-AXKT: record that the author took back the newest decision of this kind
/// about this subject. `None` where the record holds no such decision.
pub fn record_undo<R: Runtime>(
    app: &AppHandle<R>,
    kind: DecisionKind,
    subject_ref: &str,
    words: &str,
    place: impl Into<Place>,
) -> Option<DecisionEntry> {
    let roots = notices::roots_of(app)?;
    let entries = read(&roots.store);
    let undone = |id: &str| entries.iter().any(|e| e.undoes.as_deref() == Some(id));
    let first = entries.iter().rev().find(|e| {
        e.kind == kind
            && e.outcome == DecisionOutcome::Done
            && e.subject.reference.as_deref() == Some(subject_ref)
            && !undone(&e.id)
    })?;
    let decided = Decided {
        outcome: DecisionOutcome::Undone,
        ..Decided::new(kind, first.subject.clone(), words, place)
    };
    write_entry(app, decided, Some(first.id.clone()))
}

fn write_entry<R: Runtime>(
    app: &AppHandle<R>,
    decided: Decided,
    undoes: Option<String>,
) -> Option<DecisionEntry> {
    let started = Instant::now();
    let kind = decided.kind;
    let Some(roots) = notices::roots_of(app) else {
        not_written(app, kind, super::commands::ERR_NO_PROJECT_OPEN);
        return None;
    };
    let roots = roots.borrowed();
    let Decided { outcome, subject, words, place, asked_in, .. } = decided;
    let named = place.discussion_id.clone().zip(place.comment_id.clone()).or(asked_in);
    let asked = named.and_then(|(discussion_id, comment_id)| {
        Some((find_discussion(roots, &discussion_id)?, comment_id))
    });
    let topic_id = match kind {
        DecisionKind::Topic => subject.reference.clone(),
        _ => asked.as_ref().and_then(|(d, comment_id)| labels::topic_of(d, comment_id)),
    };
    let entry = DecisionEntry {
        id: format!("dc-{}", crate::notes::new_note_id()),
        at: crate::notes::now_rfc3339(),
        kind,
        outcome,
        subject,
        words,
        reason: reason_of(outcome, place.reason.as_deref()),
        by: crate::actors::present_person(app),
        inbox_id: place.inbox_id,
        discussion_id: place.discussion_id,
        comment_id: place.comment_id,
        topic_id,
        undoes,
    };
    if super::append_line(roots.store, LOG, &entry).is_err() {
        not_written(app, kind, "write_failed");
        return None;
    }
    let settled = match (&asked, &entry.topic_id) {
        // CTL-FR-AOWA. A dropped topic and an undo settle nothing.
        (Some((discussion, comment_id)), Some(topic_id))
            if kind != DecisionKind::Topic && outcome != DecisionOutcome::Undone =>
        {
            settle_topic(app, roots, discussion, comment_id, topic_id, &entry.words)
        }
        _ => false,
    };
    log_info(
        app,
        &BUFFER,
        &[Domain::Backend],
        "decision of the author recorded",
        crate::log_fields! {
            "kind" => kind.as_str(),
            "inConversation" => entry.discussion_id.is_some(),
            "topicSettled" => settled,
            "elapsedMs" => started.elapsed().as_millis() as u64,
        },
    );
    notices::emit_timeline_changed(app);
    if let Some((discussion, _)) = &asked {
        super::answering::answer_later(app, &entry, discussion);
    }
    Some(entry)
}

/// TPL-FR-OWUG, TPL-FR-TLWQ: settle the topic of the comment, where no other
/// decision of it waits. Answers whether it was settled.
fn settle_topic<R: Runtime>(
    app: &AppHandle<R>,
    roots: Roots<'_>,
    discussion: &Discussion,
    comment_id: &str,
    topic_id: &str,
    outcome: &str,
) -> bool {
    let of_topic = labels::comments_of(discussion, topic_id);
    let from = of_topic.iter().position(|c| c.id == comment_id).unwrap_or(0);
    let asks = comments::read_question_set(roots.store, roots.worktree, &discussion.id)
        .is_some_and(|set| set.topic_id.as_deref() == Some(topic_id));
    let entries = read(roots.store);
    if asks || standing::any_waits(app, roots, discussion, &of_topic[from..], &entries) {
        return false;
    }
    let Some(before) = topics::settle(roots.store, topic_id, outcome) else { return false };
    notices::put(Notice {
        changed: true,
        on_floor: before.target.is_floor(),
        ..Notice::of(&discussion.id)
    });
    notices::pay(app, &discussion.id);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    // CTL-FR-YLZL.
    #[test]
    fn an_entry_keeps_the_reason_of_a_refusal_alone() {
        use DecisionOutcome::{Done, Refused, Undone};
        let (long, cut) = ("é".repeat(1_200), "é".repeat(MAX_REASON_CHARS));
        for (name, outcome, given, kept) in [
            ("space around it", Refused, Some("  Done\nalready. "), Some("Done\nalready.")),
            ("only space", Refused, Some(" \n "), None),
            ("none", Refused, None, None),
            ("too long", Refused, Some(long.as_str()), Some(cut.as_str())),
            ("done", Done, Some("Good."), None),
            ("undone", Undone, Some("Good."), None),
        ] {
            assert_eq!(reason_of(outcome, given).as_deref(), kept, "{name}");
        }
    }
}
