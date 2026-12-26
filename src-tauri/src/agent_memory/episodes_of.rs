//! The episodes of discussions that go with their owner (MEM-FR-LWOS).

use tauri::{AppHandle, Runtime};

use super::{authors_memory, MemoryHost};
use crate::agent_conversations::OwnedRoots;
use crate::comments::{self, DiscussionTarget};
use crate::fs::RootFs;
use crate::logging::{log_warn, Domain, LogSink, BUFFER};

/// The discussions about one owner, read before the owner is deleted.
pub struct EpisodesOf<R: Runtime> {
    app: AppHandle<R>,
    roots: OwnedRoots,
    discussions: Vec<String>,
}

impl<R: Runtime> EpisodesOf<R>
where
    AppHandle<R>: LogSink + Clone + Send + Sync + 'static,
{
    pub fn read(
        app: &AppHandle<R>,
        worktree: &RootFs,
        store: &RootFs,
        owner: &DiscussionTarget,
    ) -> EpisodesOf<R> {
        // Also while Gerald does not use them: the file still holds the episodes.
        let has_memory = tauri::Manager::try_state::<MemoryHost>(app).is_some();
        let discussions = match has_memory {
            true => comments::list_all_discussions_in(store, worktree)
                .into_iter()
                .filter(|item| item.discussion.target == *owner)
                .map(|item| item.discussion.id)
                .collect(),
            false => Vec::new(),
        };
        let roots = OwnedRoots::new(worktree.clone(), store.clone());
        EpisodesOf { app: app.clone(), roots, discussions }
    }

    /// Erase them, after the owner is deleted.
    pub fn erase(self) {
        if self.discussions.is_empty() {
            return;
        }
        let memory = authors_memory(&self.app, Some(&self.roots));
        for id in &self.discussions {
            if let Err(error) = memory.forget_discussion(id) {
                log_warn(
                    &self.app,
                    &BUFFER,
                    &[Domain::Backend],
                    "the episodes of a deleted discussion could not be erased",
                    crate::log_fields! {
                        "discussionId" => id, "code" => error.code(), "reason" => error.reason(),
                    },
                );
            }
        }
    }
}
