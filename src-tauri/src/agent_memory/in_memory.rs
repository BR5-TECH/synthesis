//! The `in_memory` adapter of `MemoryStore` (MEM-FR-EGJH): for the tests of the
//! rules, and for a trial that must leave nothing behind.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use super::model::*;
use super::ports::*;
use super::text;

/// The records of one owner.
#[derive(Default)]
struct Kept {
    entries: Vec<MemoryEntry>,
    events: Vec<Event>,
    /// Oldest first.
    episodes: Vec<Episode>,
    marks: HashMap<String, String>,
    /// Oldest first, and so are the dreams.
    taken_back: Vec<TakenBack>,
    dreams: Vec<DreamRecord>,
    plan: DreamPlan,
}

#[derive(Default)]
struct Owners {
    kept: HashMap<AgentIdentity, Kept>,
    default: Option<AgentIdentity>,
}

#[derive(Default)]
pub struct InMemoryStore(Mutex<Owners>);

impl InMemoryStore {
    fn held(&self) -> MutexGuard<'_, Owners> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Work on the records of one owner (MEM-FR-WEAE).
    fn of<T>(&self, owner: &AgentIdentity, work: impl FnOnce(&mut Kept) -> T) -> T {
        work(self.held().kept.entry(owner.clone()).or_default())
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
    fn owners(&self) -> StoreResult<Vec<AgentIdentity>> {
        let held = self.held();
        let has_records = |kept: &Kept| {
            !(kept.entries.is_empty()
                && kept.events.is_empty()
                && kept.episodes.is_empty()
                && kept.marks.is_empty())
        };
        let owners = held.kept.iter().filter(|(_, kept)| has_records(kept));
        let mut all: Vec<_> = owners.map(|(owner, _)| owner.clone()).collect();
        all.sort();
        Ok(all)
    }

    fn claim_default(&self, owner: &AgentIdentity) -> StoreResult<bool> {
        let mut owners = self.held();
        if owners.default.as_ref() == Some(owner) {
            return Ok(false);
        }
        let old = owners.default.replace(owner.clone());
        if let Some(moved) = old.and_then(|old| owners.kept.remove(&old)) {
            let own = owners.kept.entry(owner.clone()).or_default();
            own.entries.extend(moved.entries);
            own.events.extend(moved.events);
            own.episodes.extend(moved.episodes);
            own.marks.extend(moved.marks);
            own.taken_back.extend(moved.taken_back);
            own.dreams.extend(moved.dreams);
            own.plan = moved.plan;
        }
        Ok(true)
    }

    fn apply(&self, owner: &AgentIdentity, batch: &Batch) -> StoreResult<()> {
        let is_foreign = |id: &String| {
            let owners = self.held();
            let mut others = owners.kept.iter().filter(|(of, _)| *of != owner);
            others.any(|(_, kept)| kept.entries.iter().any(|e| e.id == *id))
        };
        if batch.writes.iter().any(|w| matches!(w, Write::Put(entry) if is_foreign(&entry.id))) {
            return Err(FOREIGN.into());
        }
        self.of(owner, |kept| {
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
                            event.reason = None;
                            event.basis = None;
                        }
                    }
                    Write::TakeBack(entry) => {
                        kept.taken_back.push(entry.clone());
                        let over = kept.taken_back.len().saturating_sub(KEPT_TAKEN_BACK);
                        kept.taken_back.drain(..over);
                    }
                    Write::ForgetTakenBack(entry) => kept
                        .taken_back
                        .retain(|t| (&t.title, &t.body) != (&entry.title, &entry.body)),
                }
            }
            kept.events.extend(batch.events.iter().cloned());
        });
        Ok(())
    }

    fn get(&self, owner: &AgentIdentity, id: &str) -> StoreResult<Option<MemoryEntry>> {
        Ok(self.of(owner, |kept| kept.entries.iter().find(|e| e.id == id).cloned()))
    }

    fn list(&self, owner: &AgentIdentity, status: Option<Status>) -> StoreResult<Vec<MemoryEntry>> {
        let wanted = |e: &&MemoryEntry| status.is_none_or(|status| e.status == status);
        let mut out: Vec<_> =
            self.of(owner, |kept| kept.entries.iter().rev().filter(wanted).cloned().collect());
        out.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        Ok(out)
    }

    fn search(
        &self,
        owner: &AgentIdentity,
        query: &str,
        limit: usize,
        how: Match,
    ) -> StoreResult<Vec<MemoryEntry>> {
        let active = self.list(owner, Some(Status::Active))?;
        let mut found = ranked(&active, query, |e| format!("{} {}", e.title, e.body));
        if how == Match::Sure {
            let about = text::About::new(query, active.iter().map(|e| (&*e.title, &*e.body)));
            found.retain(|e| about.holds(&e.title, &e.body));
        }
        found.truncate(limit);
        Ok(found)
    }

    fn similar(
        &self,
        owner: &AgentIdentity,
        title: &str,
        body: &str,
        limit: usize,
    ) -> StoreResult<Vec<MemoryEntry>> {
        let mut active = self.list(owner, Some(Status::Active))?;
        active.retain(|e| text::same_subject((title, body), (&e.title, &e.body)));
        active.truncate(limit);
        Ok(active)
    }

    fn mark_used(&self, owner: &AgentIdentity, ids: &[String], at: &str) -> StoreResult<()> {
        self.of(owner, |kept| {
            for entry in kept.entries.iter_mut().filter(|e| ids.contains(&e.id)) {
                entry.used_at = at.to_string();
            }
        });
        Ok(())
    }

    fn add_episode(
        &self,
        owner: &AgentIdentity,
        episode: &Episode,
        keep: usize,
    ) -> StoreResult<()> {
        self.of(owner, |kept| {
            kept.episodes.push(episode.clone());
            let over = kept.episodes.len().saturating_sub(keep);
            kept.episodes.drain(..over);
        });
        Ok(())
    }

    fn recent_episodes(&self, owner: &AgentIdentity, limit: usize) -> StoreResult<Vec<Episode>> {
        Ok(self.of(owner, |kept| kept.episodes.iter().rev().take(limit).cloned().collect()))
    }

    fn search_episodes(
        &self,
        owner: &AgentIdentity,
        query: &str,
        limit: usize,
    ) -> StoreResult<Vec<Episode>> {
        let newest = self.recent_episodes(owner, usize::MAX)?;
        let mut found =
            ranked(&newest, query, |e| format!("{} {} {}", e.subject, e.request, e.answer));
        found.truncate(limit);
        Ok(found)
    }

    fn erase_episode(&self, owner: &AgentIdentity, episode: &Episode) -> StoreResult<()> {
        self.of(owner, |kept| kept.episodes.retain(|e| e != episode));
        Ok(())
    }

    fn erase_episodes(
        &self,
        owner: &AgentIdentity,
        discussion_id: Option<&str>,
    ) -> StoreResult<()> {
        let stays = |e: &Episode| discussion_id.is_some_and(|id| e.discussion_id != id);
        self.of(owner, |kept| kept.episodes.retain(stays));
        Ok(())
    }

    fn event(&self, owner: &AgentIdentity, id: &str) -> StoreResult<Option<Event>> {
        Ok(self.of(owner, |kept| kept.events.iter().find(|e| e.id == id).cloned()))
    }

    fn events(&self, owner: &AgentIdentity, of: EventsOf<'_>) -> StoreResult<Vec<Event>> {
        let wanted = |e: &&Event| match of {
            EventsOf::Entry(id) => e.entry_id == id,
            EventsOf::Discussion(id) => e.discussion_id.as_deref() == Some(id),
            EventsOf::Dream(id) => e.dream_id.as_deref() == Some(id),
            EventsOf::Import(id) => e.import_id.as_deref() == Some(id),
        };
        Ok(self.of(owner, |kept| kept.events.iter().filter(wanted).cloned().collect()))
    }

    fn taken_back(&self, owner: &AgentIdentity) -> StoreResult<Vec<TakenBack>> {
        Ok(self.of(owner, |kept| kept.taken_back.iter().rev().cloned().collect()))
    }

    fn read_mark(&self, owner: &AgentIdentity, key: &str) -> StoreResult<Option<String>> {
        Ok(self.of(owner, |kept| kept.marks.get(key).cloned()))
    }

    fn set_read_marks(&self, owner: &AgentIdentity, marks: &[(String, String)]) -> StoreResult<()> {
        self.of(owner, |kept| kept.marks.extend(marks.iter().cloned()));
        Ok(())
    }

    fn dream_plan(&self, owner: &AgentIdentity) -> StoreResult<DreamPlan> {
        Ok(self.of(owner, |kept| kept.plan.clone()))
    }

    fn set_dream_plan(&self, owner: &AgentIdentity, plan: &DreamPlan) -> StoreResult<()> {
        self.of(owner, |kept| kept.plan = plan.clone());
        Ok(())
    }

    fn add_dream(
        &self,
        owner: &AgentIdentity,
        dream: &DreamRecord,
        keep: usize,
    ) -> StoreResult<()> {
        self.of(owner, |kept| {
            kept.dreams.push(dream.clone());
            let over = kept.dreams.len().saturating_sub(keep);
            kept.dreams.drain(..over);
        });
        Ok(())
    }

    fn dreams(&self, owner: &AgentIdentity) -> StoreResult<Vec<DreamRecord>> {
        Ok(self.of(owner, |kept| kept.dreams.iter().rev().cloned().collect()))
    }
}
