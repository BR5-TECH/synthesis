//! The group of a decision (CTL-FR-GRPW to CTL-FR-CYOA): the subject that it
//! belongs to. The conversation shows its decisions in these groups, and the
//! timeline counts a decision on the mark of its group.

use std::collections::HashMap;

use serde::Serialize;
use tauri::{AppHandle, Runtime};

use super::decisions::{DecisionEntry, DecisionSubject, SubjectKind};
use super::labels::same_title;
use super::topics::Topic;
use crate::agent_conversations::OwnedRoots;
use crate::flow_validation::model::{FlowDocument, Item, Kind};
use crate::logging::{log_debug, Domain, BUFFER};

/// The start of the key of a group that is a topic.
pub(super) const TOPIC_KEY: &str = "topic:";

pub(super) fn topic_key(topic_id: &str) -> String {
    format!("{TOPIC_KEY}{topic_id}")
}

/// CTL contract surface: `group`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Group {
    pub key: String,
    pub title: String,
}

/// CTL-FR-NUFE: the name of the one task of each feature that has exactly one, by
/// the id of the feature and by its name. The Go of a package names a feature that
/// had no id yet.
#[derive(Default)]
pub struct OnlyTasks(HashMap<String, String>);

impl OnlyTasks {
    pub fn of(document: &FlowDocument) -> Self {
        let mut only = HashMap::new();
        for feature in document.items.iter().filter(|i| i.kind == Kind::Feature) {
            let is_part = |i: &&Item| {
                i.kind == Kind::Task && i.parent_id.as_deref() == Some(feature.id.as_str())
            };
            let mut tasks = document.items.iter().filter(is_part);
            if let (Some(task), None) = (tasks.next(), tasks.next()) {
                only.insert(feature.id.clone(), task.name.clone());
                only.insert(feature.name.to_lowercase(), task.name.clone());
            }
        }
        OnlyTasks(only)
    }

    fn task_of(&self, subject: &DecisionSubject) -> Option<&String> {
        if subject.kind != SubjectKind::Item {
            return None;
        }
        match &subject.reference {
            Some(id) => self.0.get(id),
            None => self.0.get(&subject.name.to_lowercase()),
        }
    }

    /// CTL-FR-CYOA: from the plan on this machine. It is read only where an entry
    /// about an item needs it.
    pub fn read<R: Runtime>(
        app: &AppHandle<R>,
        roots: &OwnedRoots,
        entries: &[DecisionEntry],
    ) -> Self {
        let needs = |e: &DecisionEntry| e.topic_id.is_none() && e.subject.kind == SubjectKind::Item;
        if !entries.iter().any(needs) {
            return Self::default();
        }
        let Some(document) = crate::delivery::source::local_plan_document(app, &roots.worktree)
        else {
            log_debug(
                app,
                &BUFFER,
                &[Domain::Backend],
                "decisions grouped with no plan",
                crate::log_fields! { "entries" => entries.len() },
            );
            return Self::default();
        };
        Self::of(&document)
    }
}

/// CTL-FR-GRPW: the topic of the entry, else the topic with the title of its
/// subject, else its work.
pub fn group_of(entry: &DecisionEntry, topics: &[Topic], only_tasks: &OnlyTasks) -> Group {
    let of_topic = |t: &Topic| Group { key: topic_key(&t.id), title: t.title.clone() };
    let subject = &entry.subject;
    let own = entry.topic_id.as_deref().and_then(|id| topics.iter().find(|t| t.id == id));
    if let Some(topic) = own {
        return of_topic(topic);
    }
    if subject.kind == SubjectKind::Project {
        return Group { key: format!("entry:{}", entry.id), title: entry.words.clone() };
    }
    let reference = subject.reference.as_deref().unwrap_or(&subject.name);
    let task = only_tasks.task_of(subject);
    let named = |name: &str| topics.iter().rev().find(|t| same_title(&t.title, name));
    if let Some(topic) = named(&subject.name).or_else(|| named(task?)) {
        return of_topic(topic);
    }
    let name = task.unwrap_or(&subject.name);
    let key = match subject.kind {
        SubjectKind::Item | SubjectKind::Run => format!("work:{}", name.to_lowercase()),
        SubjectKind::File => format!("file:{reference}"),
        _ => format!("subject:{reference}"),
    };
    Group { key, title: name.clone() }
}

/// CTL-FR-EMMK: an entry with its group, as a surface gets it.
#[derive(Clone, Debug, Serialize)]
pub struct GroupedEntry {
    #[serde(flatten)]
    pub entry: DecisionEntry,
    pub group: Group,
}
