//! MEM-FR-SKXA: the evidence of the open project.

use super::super::*;
use crate::agent_memory::model::{Basis, BasisKind};
use crate::agent_memory::ports::{Evidence, Said};
use crate::agent_memory::text;

pub(super) struct ProjectEvidence<R: tauri::Runtime> {
    pub app: tauri::AppHandle<R>,
    pub roots: OwnedRoots,
}

impl<R: tauri::Runtime> Evidence for ProjectEvidence<R> {
    fn said(&self, basis: &Basis) -> Option<Said> {
        let id = basis.reference.trim();
        match basis.kind {
            BasisKind::AuthorWords => {
                let discussion =
                    comments::read_discussion_by_id(&self.roots.store, &self.roots.worktree, id)?;
                let own = |c: &&comments::Comment| {
                    matches!(c.author, Participant::Human { .. })
                        && text::quotes(&c.body, &basis.words)
                };
                let said = discussion.comments.iter().rev().find(own)?;
                Some(Said { at: said.created_at.clone(), discussion_id: Some(discussion.id) })
            }
            BasisKind::Decision => crate::conversation::decisions::read(&self.roots.store)
                .into_iter()
                .find(|entry| entry.id == id)
                .map(|entry| Said { at: entry.at, discussion_id: entry.discussion_id }),
            BasisKind::Outcome => {
                let mut results = super::material::results(&self.app).into_iter();
                if let Some(action) = results.find(|action| action.id == id) {
                    return action.result.map(|r| Said { at: r.at, discussion_id: None });
                }
                // LWK-FR-VNRM.
                let mut work =
                    crate::conversation::work::work_records(&self.roots.store).into_iter();
                let work = work.find(|record| record.id == id)?;
                Some(Said { at: work.at, discussion_id: Some(work.discussion_id) })
            }
            BasisKind::Source | BasisKind::Entries => None,
        }
    }
}
