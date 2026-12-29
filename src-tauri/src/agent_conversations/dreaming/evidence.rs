//! MEM-FR-SKXA: the evidence of the open project.

use super::super::*;
use crate::agent_memory::model::{Basis, BasisKind};
use crate::agent_memory::ports::{Evidence, Said};
use crate::agent_memory::text;

pub(in crate::agent_conversations) struct ProjectEvidence<R: tauri::Runtime> {
    pub app: tauri::AppHandle<R>,
    pub roots: OwnedRoots,
}

/// A result is what happened, and no person said it.
fn of_nobody(at: String, discussion_id: Option<String>) -> Said {
    Said { at, discussion_id, person: None, comment_id: None }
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
                // MEM-FR-HCLY: who said it first said it, and who repeats it can quote. The
                // newest comment of that person counts, because an erase hides the older ones.
                let first = &discussion.comments.iter().find(own)?.author;
                let first = crate::actors::person_of(first)?;
                let by_first = |c: &&comments::Comment| {
                    crate::actors::person_of(&c.author).is_some_and(|by| by.is_same(&first))
                };
                let said = discussion.comments.iter().rev().filter(own).find(by_first)?;
                Some(Said {
                    at: said.created_at.clone(),
                    discussion_id: Some(discussion.id.clone()),
                    person: crate::actors::person_of(&said.author),
                    comment_id: Some(said.id.clone()),
                })
            }
            BasisKind::Decision => crate::conversation::decisions::read(&self.roots.store)
                .into_iter()
                .find(|entry| entry.id == id)
                .map(|entry| Said {
                    at: entry.at,
                    discussion_id: entry.discussion_id,
                    person: entry.by,
                    comment_id: entry.comment_id,
                }),
            BasisKind::Outcome => {
                let mut results = super::material::results(&self.app).into_iter();
                if let Some(action) = results.find(|action| action.id == id) {
                    return action.result.map(|r| of_nobody(r.at, None));
                }
                // LWK-FR-VNRM.
                let mut work =
                    crate::conversation::work::work_records(&self.roots.store).into_iter();
                let work = work.find(|record| record.id == id)?;
                Some(of_nobody(work.at, Some(work.discussion_id)))
            }
            BasisKind::Source | BasisKind::Entries => None,
        }
    }
}
