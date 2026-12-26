//! The episodes of discussions that go with their owner (MEM-FR-LWOS).

use tauri::{AppHandle, Runtime};

use super::{authors_memory, owners_in_project, MemoryHost};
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
        let owners = match owners_in_project(&self.app, &self.roots) {
            Ok(owners) => owners,
            Err(reason) => return self.failed(None, "memory_unavailable", &reason),
        };
        for owner in &owners {
            let memory = authors_memory(&self.app, owner, Some(&self.roots));
            for id in &self.discussions {
                if let Err(error) = memory.forget_discussion(id) {
                    self.failed(Some(id), error.code(), error.reason());
                }
            }
        }
    }

    fn failed(&self, discussion_id: Option<&str>, code: &str, reason: &str) {
        log_warn(
            &self.app,
            &BUFFER,
            &[Domain::Backend],
            "the episodes of a deleted discussion could not be erased",
            crate::log_fields! { "discussionId" => discussion_id, "code" => code, "reason" => reason },
        );
    }
}
