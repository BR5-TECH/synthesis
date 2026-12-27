//! MEM-FR-SKXA: the evidence of the open project.

use super::super::*;
use crate::agent_memory::model::{Basis, BasisKind};
use crate::agent_memory::ports::Evidence;
use crate::agent_memory::text;

pub(super) struct ProjectEvidence<R: tauri::Runtime> {
    pub app: tauri::AppHandle<R>,
    pub roots: OwnedRoots,
}

impl<R: tauri::Runtime> Evidence for ProjectEvidence<R> {
    fn holds(&self, basis: &Basis) -> bool {
        let id = basis.reference.trim();
        match basis.kind {
            BasisKind::AuthorWords => {
                let found =
                    comments::read_discussion_by_id(&self.roots.store, &self.roots.worktree, id);
                found.is_some_and(|discussion| {
                    let own =
                        |c: &&comments::Comment| matches!(c.author, Participant::Human { .. });
                    let mut said = discussion.comments.iter().filter(own);
                    said.any(|c| text::quotes(&c.body, &basis.words))
                })
            }
            BasisKind::Decision => crate::conversation::decisions::read(&self.roots.store)
                .iter()
                .any(|entry| entry.id == id),
            BasisKind::Outcome => {
                super::material::results(&self.app).iter().any(|action| action.id == id)
            }
            BasisKind::Source | BasisKind::Entries => false,
        }
    }
}
