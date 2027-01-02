//! The subject of a topic (CTL-FR-KKAR, CTL-FR-JHAU): what one mark of the
//! timeline stands for.

use std::collections::HashMap;

use super::topics::Topic;
use crate::comments::DiscussionTarget;

/// The subject that a topic belongs to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Subject {
    pub key: String,
    /// `None` where the title is that of the newest topic of the day
    /// (CTL-FR-JHAU).
    pub title: Option<String>,
}

/// The subject of each topic, by the id of the topic.
pub(super) struct Subjects<'a>(HashMap<&'a str, Subject>);

impl<'a> Subjects<'a> {
    /// `task_names` holds the name of each task that stands, by its id.
    pub fn of(topics: &'a [Topic], task_names: &HashMap<String, String>) -> Self {
        let task_of = |topic: &Topic| match &topic.target {
            DiscussionTarget::Task { task_id } => {
                task_names.get_key_value(task_id).map(|(id, name)| (id.clone(), name.clone()))
            }
            _ => None,
        };
        // A topic of the Dashboard conversation with the title of a task that was
        // discussed is that task.
        let mut by_title = HashMap::<String, (String, String)>::new();
        for (id, name) in topics.iter().filter_map(task_of) {
            by_title.entry(name.to_lowercase()).or_insert((id, name));
        }
        let of_task =
            |(id, name): (String, String)| Subject { key: format!("task:{id}"), title: Some(name) };
        let subject = |topic: &Topic| match &topic.target {
            target if target.is_floor() => {
                let title = topic.title.to_lowercase();
                by_title.get(&title).cloned().map_or_else(
                    || Subject { key: format!("title:{title}"), title: Some(topic.title.clone()) },
                    of_task,
                )
            }
            DiscussionTarget::Artifact { artifact_id } => Subject {
                key: format!("file:{artifact_id}"),
                title: Some(crate::project::basename(artifact_id)),
            },
            DiscussionTarget::Change { stream_id, change } => {
                Subject { key: format!("change:{stream_id}:{change}"), title: Some(change.clone()) }
            }
            _ => task_of(topic).map_or_else(
                || Subject { key: format!("discussion:{}", topic.discussion_id), title: None },
                of_task,
            ),
        };
        Subjects(topics.iter().map(|topic| (topic.id.as_str(), subject(topic))).collect())
    }

    pub fn of_topic(&self, topic_id: &str) -> Option<&Subject> {
        self.0.get(topic_id)
    }
}
