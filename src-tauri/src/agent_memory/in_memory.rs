//! The `in_memory` adapter of `MemoryStore` (MEM-FR-EGJH): for the tests of the
//! rules, and for a trial that must leave nothing behind.

use std::sync::{Mutex, MutexGuard, PoisonError};

use super::model::*;
use super::ports::*;
use super::text;

#[derive(Default)]
struct Kept {
    entries: Vec<MemoryEntry>,
    events: Vec<Event>,
    /// Oldest first.
    episodes: Vec<Episode>,
    marks: std::collections::HashMap<String, String>,
}

#[derive(Default)]
pub struct InMemoryStore(Mutex<Kept>);

impl InMemoryStore {
    fn kept(&self) -> MutexGuard<'_, Kept> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// `items` that share a word with `query`, the most shared words first.
fn ranked<T: Clone>(items: &[T], query: &str, text_of: impl Fn(&T) -> String) -> Vec<T> {
    let wanted = text::words(query);
    let mut scored: Vec<(usize, &T)> = items
        .iter()
        .map(|item| (text::words(&text_of(item)).intersection(&wanted).count(), item))
        .filter(|(score, _)| *score > 0)
        .collect();
    scored.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
    scored.into_iter().map(|(_, item)| item.clone()).collect()
}

impl MemoryStore for InMemoryStore {
    fn apply(&self, batch: &Batch) -> StoreResult<()> {
        let mut kept = self.kept();
        for write in &batch.writes {
            match write {
                Write::Put(entry) => {
                    match kept.entries.iter_mut().find(|e| e.id == entry.id) {
                        Some(old) => *old = (**entry).clone(),
                        None => kept.entries.push((**entry).clone()),
                    };
                }
                Write::Erase(id) => {
                    kept.entries.retain(|e| e.id != *id);
                    for event in kept.events.iter_mut().filter(|e| e.entry_id == *id) {
                        event.title.clear();
                        event.before = None;
                    }
                }
            }
        }
        kept.events.extend(batch.events.iter().cloned());
        Ok(())
    }

    fn get(&self, id: &str) -> StoreResult<Option<MemoryEntry>> {
        Ok(self.kept().entries.iter().find(|e| e.id == id).cloned())
    }

    fn list(&self, status: Option<Status>) -> StoreResult<Vec<MemoryEntry>> {
        let kept = self.kept();
        let mut out: Vec<_> = kept
            .entries
            .iter()
            .rev()
            .filter(|e| status.is_none_or(|status| e.status == status))
            .cloned()
            .collect();
        out.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        Ok(out)
    }

    fn search(&self, query: &str, limit: usize) -> StoreResult<Vec<MemoryEntry>> {
        let active = self.list(Some(Status::Active))?;
        let mut found = ranked(&active, query, |e| format!("{} {}", e.title, e.body));
        found.truncate(limit);
        Ok(found)
    }

    fn similar(&self, title: &str, body: &str, limit: usize) -> StoreResult<Vec<MemoryEntry>> {
        let mut active = self.list(Some(Status::Active))?;
        active.retain(|e| text::same_subject((title, body), (&e.title, &e.body)));
        active.truncate(limit);
        Ok(active)
    }

    fn mark_used(&self, ids: &[String], at: &str) -> StoreResult<()> {
        for entry in self.kept().entries.iter_mut().filter(|e| ids.contains(&e.id)) {
            entry.used_at = at.to_string();
        }
        Ok(())
    }

    fn add_episode(&self, episode: &Episode, keep: usize) -> StoreResult<()> {
        let mut kept = self.kept();
        kept.episodes.push(episode.clone());
        let over = kept.episodes.len().saturating_sub(keep);
        kept.episodes.drain(..over);
        Ok(())
    }

    fn recent_episodes(&self, limit: usize) -> StoreResult<Vec<Episode>> {
        Ok(self.kept().episodes.iter().rev().take(limit).cloned().collect())
    }

    fn search_episodes(&self, query: &str, limit: usize) -> StoreResult<Vec<Episode>> {
        let newest = self.recent_episodes(usize::MAX)?;
        let mut found =
            ranked(&newest, query, |e| format!("{} {} {}", e.subject, e.request, e.answer));
        found.truncate(limit);
        Ok(found)
    }

    fn erase_episode(&self, episode: &Episode) -> StoreResult<()> {
        self.kept().episodes.retain(|e| e != episode);
        Ok(())
    }

    fn erase_episodes(&self, discussion_id: Option<&str>) -> StoreResult<()> {
        self.kept().episodes.retain(|e| discussion_id.is_some_and(|id| e.discussion_id != id));
        Ok(())
    }

    fn event(&self, id: &str) -> StoreResult<Option<Event>> {
        Ok(self.kept().events.iter().find(|e| e.id == id).cloned())
    }

    fn events(&self, of: EventsOf<'_>) -> StoreResult<Vec<Event>> {
        let kept = self.kept();
        let wanted = |e: &&Event| match of {
            EventsOf::Entry(id) => e.entry_id == id,
            EventsOf::Discussion(id) => e.discussion_id.as_deref() == Some(id),
        };
        Ok(kept.events.iter().filter(wanted).cloned().collect())
    }

    fn review_mark(&self, discussion_id: &str) -> StoreResult<Option<String>> {
        Ok(self.kept().marks.get(discussion_id).cloned())
    }

    fn set_review_mark(&self, discussion_id: &str, mark: &str) -> StoreResult<()> {
        self.kept().marks.insert(discussion_id.to_string(), mark.to_string());
        Ok(())
    }
}
