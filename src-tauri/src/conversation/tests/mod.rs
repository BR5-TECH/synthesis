//! The tests of the topics and of the decision record, on an open project with a
//! Flow plan and with the fake seam of the Factory.

mod decided;
mod decisions;
mod parts;
mod topics;

use std::sync::{Arc, Mutex};

use tauri::Listener as _;

use super::topics::{Topic, TopicState};
use crate::agent_conversations::Roots;
use crate::comments::{
    self, Attachment, Discussion, DiscussionTarget, Opening, Participant, Stamp, ThreadRef,
};
use crate::delivery::github::tests::fake::Harness;

/// The Dashboard conversation of an open project.
struct World {
    h: Harness,
    id: String,
}

fn agent(id: &str) -> Participant {
    Participant::Agent {
        agent_id: id.into(),
        handle: id.into(),
        model: None,
        title: Some(String::new()),
    }
}

fn gerald() -> Participant {
    agent(crate::agents::DEFAULT_AGENT_ID)
}

fn author() -> Participant {
    Participant::local_human()
}

impl World {
    fn new(h: Harness) -> World {
        let opening =
            Opening { body: "Hello.".into(), attachments: Vec::new(), spoken_original: None };
        let stamp = Stamp { by: &author(), at: "2026-01-01T08:00:00Z" };
        let store = h.machine_store();
        let (opened, _) = comments::open_factory_thread_in(
            &store,
            &DiscussionTarget::floor(),
            opening,
            None,
            stamp,
        )
        .expect("the conversation");
        World { id: opened.id, h }
    }

    fn store(&self) -> crate::fs::RootFs {
        self.h.machine_store()
    }

    fn roots<T>(&self, read: impl FnOnce(Roots<'_>) -> T) -> T {
        read(Roots::new(&self.h.root(), &self.store()))
    }

    fn conversation(&self) -> Discussion {
        comments::locate_discussion_of(&self.store(), &DiscussionTarget::floor(), &self.id)
            .expect("the conversation")
    }

    /// One comment of `by` at `at`, under the id `id`.
    fn say(&self, id: &str, by: &Participant, at: &str, body: &str) -> Discussion {
        self.show(id, by, at, body, Vec::new())
    }

    fn show(
        &self,
        id: &str,
        by: &Participant,
        at: &str,
        body: &str,
        attachments: Vec<Attachment>,
    ) -> Discussion {
        let (store, log) =
            (self.store(), ThreadRef::factory_discussion(comments::FactorySurface::Floor, None));
        let stamp = Stamp { by, at };
        match by {
            Participant::Human { .. } => {
                comments::add_comment_with_id(&store, log, &self.id, id.into(), body.into(), by, at)
            }
            _ => comments::append_agent_comment_with(
                &store,
                log,
                &self.id,
                id.into(),
                body.into(),
                attachments,
                stamp,
            ),
        }
        .expect("a comment")
    }

    fn topics(&self) -> Vec<Topic> {
        super::topics::read(&self.store())
    }

    /// The events of one name that the application emits from now on.
    fn heard(&self, event: &str) -> Arc<Mutex<usize>> {
        let count = Arc::new(Mutex::new(0));
        let into = count.clone();
        self.h.app.listen_any(event, move |_| *into.lock().unwrap() += 1);
        count
    }
}

/// A body with a topic tag.
fn tagged(json: &str) -> String {
    format!("Words. <spoken>Short.</spoken> <topic>{json}</topic>")
}

fn states(topics: &[Topic]) -> Vec<(&str, TopicState)> {
    topics.iter().map(|t| (t.title.as_str(), t.state)).collect()
}
