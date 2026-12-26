//! `AgentMemory` (MEM-FR-IVWY): the rules of the memory, over the ports alone.
//! It knows no database, no path, no model, and no type of the application.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use super::model::*;
use super::ports::*;
use super::text;
use crate::notes::format_rfc3339_utc;

pub type MemoryResult<T> = Result<T, MemoryError>;

const DAY: i64 = 24 * 60 * 60;
/// MEM-FR-GGOB, MEM-FR-LLCU: how long an entry that is not active can come back.
const KEPT_DAYS: i64 = 90;
/// MEM-FR-HHEY: the size of the two parts of a recall, in characters.
const AUTHOR_CHARS: usize = 4_000;
const PROJECT_CHARS: usize = 6_000;
const PROJECT_ENTRIES: usize = 8;
/// MEM-FR-PLMB.
const MAX_RECALLED: usize = 10;
/// MEM-FR-BMZB: how many similar entries an answer names.
const MAX_SIMILAR: usize = 5;
/// MEM-FR-BMYZ, MEM-FR-LWOS, MEM-FR-HDVS.
const RECENT: usize = 8;
const RECENT_OF_ONE: usize = 2;
const RECENT_OF_MAIN: usize = 4;
const KEPT_EPISODES: usize = 2_000;
const REQUEST_CHARS: usize = 300;
/// MEM-FR-HHZI.
const MAX_REVIEW_CHANGES: usize = 5;
const MAX_REVIEW_RELATED: usize = 20;

/// Who writes, and where the change came from (MEM-FR-GNEB, MEM-FR-HKGQ).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Writer {
    pub cause: Cause,
    pub turn_id: Option<String>,
    pub discussion_id: Option<String>,
    /// MEM-FR-GNEB: whether this turn may change memory at all.
    pub allowed: bool,
    /// The event that this write reverses, for an undo.
    undoes: Option<String>,
}

impl Writer {
    /// The writer of one turn (MEM-FR-GNEB).
    pub fn turn(turn_id: Option<String>, discussion_id: Option<String>, allowed: bool) -> Writer {
        Writer { cause: Cause::Agent, turn_id, discussion_id, allowed, undoes: None }
    }

    pub fn author() -> Writer {
        Writer { cause: Cause::Author, ..Writer::turn(None, None, true) }
    }
}

/// What a `remember` did (MEM-FR-BMZB, MEM-FR-XSWB).
#[derive(Clone, Debug, PartialEq)]
pub enum Remembered {
    Added(MemoryEntry),
    /// An active entry has this text already, and is confirmed now.
    Already(MemoryEntry),
    /// Nothing was written.
    SimilarExists(Vec<MemoryEntry>),
}

/// MEM-FR-LMVB: the parts of an entry that a call changes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Revision {
    pub kind: Option<Kind>,
    pub title: Option<String>,
    pub body: Option<String>,
    pub sources: Option<Vec<Source>>,
    pub expires_at: Option<Option<String>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RetireReason {
    Outdated,
    Wrong,
}

/// MEM-FR-HHEY.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TurnMemory {
    pub author: Vec<Recalled>,
    pub project: Vec<Recalled>,
}

/// MEM-FR-BMYZ, MEM-FR-HYEC: the turn that asks for the recent work.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RecentOf<'a> {
    pub discussion_id: &'a str,
    /// The one conversation of the project that never ends, where it exists.
    pub main_id: Option<&'a str>,
    /// The instant of the oldest comment that the history of the turn holds, or
    /// `None` where the history dropped nothing.
    pub history_from: Option<&'a str>,
}

impl<'a> From<&'a str> for RecentOf<'a> {
    fn from(discussion_id: &'a str) -> Self {
        RecentOf { discussion_id, ..RecentOf::default() }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub entries: Vec<Recalled>,
    pub episodes: Vec<Episode>,
}

/// The adapters of one memory. A scope with no store has no memory: no project
/// is open, or its file can not be used.
#[derive(Clone)]
pub struct Adapters {
    pub author: Result<Arc<dyn MemoryStore>, String>,
    pub project: Result<Arc<dyn MemoryStore>, String>,
    pub sources: Arc<dyn SourceProbe>,
    pub reviewer: Option<Arc<dyn MemoryReviewer>>,
    pub clock: Clock,
    /// One change at a time: a change reads an entry and then writes it, and an
    /// erase between the two must not be lost.
    pub writes: Arc<Mutex<()>>,
}

/// MEM-FR-IVWY: the one way in which the application uses memory.
#[derive(Clone)]
pub struct AgentMemory {
    /// MEM-FR-YAMG: `None` while memory is off.
    adapters: Option<Adapters>,
}

fn failed(reason: String) -> MemoryError {
    MemoryError::Unavailable(reason)
}

impl AgentMemory {
    pub fn new(adapters: Adapters) -> AgentMemory {
        AgentMemory { adapters: Some(adapters) }
    }

    /// MEM-FR-YAMG.
    pub fn off() -> AgentMemory {
        AgentMemory { adapters: None }
    }

    pub fn is_on(&self) -> bool {
        self.adapters.is_some()
    }

    fn parts(&self) -> MemoryResult<&Adapters> {
        self.adapters.as_ref().ok_or(MemoryError::Off)
    }

    /// Held by each use case that reads before it writes.
    fn one_writer(&self) -> MemoryResult<MutexGuard<'_, ()>> {
        Ok(self.parts()?.writes.lock().unwrap_or_else(PoisonError::into_inner))
    }

    fn store(&self, scope: Scope) -> MemoryResult<&Arc<dyn MemoryStore>> {
        let parts = self.parts()?;
        let store = match scope {
            Scope::Author => &parts.author,
            Scope::Project => &parts.project,
        };
        store.as_ref().map_err(|reason| failed(reason.clone()))
    }

    fn seconds(&self) -> i64 {
        self.adapters.as_ref().map_or(0, |parts| (parts.clock)())
    }

    fn now(&self) -> String {
        format_rfc3339_utc(self.seconds())
    }

    fn days_ago(&self, days: i64) -> String {
        format_rfc3339_utc(self.seconds() - days * DAY)
    }

    /// The store and the entry of `id`, in whichever scope holds it.
    fn locate(&self, id: &str) -> MemoryResult<(&Arc<dyn MemoryStore>, MemoryEntry)> {
        self.parts()?;
        for scope in [Scope::Author, Scope::Project] {
            let Ok(store) = self.store(scope) else { continue };
            if let Some(entry) = store.get(id).map_err(failed)? {
                return Ok((store, entry));
            }
        }
        Err(MemoryError::NotFound)
    }

    fn active(&self, id: &str) -> MemoryResult<(&Arc<dyn MemoryStore>, MemoryEntry)> {
        self.locate(id).and_then(|(store, entry)| match entry.is_active() {
            true => Ok((store, entry)),
            false => Err(MemoryError::NotFound),
        })
    }

    fn may_write(&self, writer: &Writer) -> MemoryResult<()> {
        self.parts()?;
        writer.allowed.then_some(()).ok_or(MemoryError::NotAllowed)
    }

    fn event(&self, change: ChangeKind, entry: &MemoryEntry, writer: &Writer) -> Event {
        Event {
            id: crate::notes::new_note_id(),
            at: self.now(),
            change,
            entry_id: entry.id.clone(),
            title: entry.title.clone(),
            cause: writer.cause,
            turn_id: writer.turn_id.clone(),
            discussion_id: writer.discussion_id.clone(),
            before: Some(entry.clone()),
            undoes: writer.undoes.clone(),
        }
    }

    /// The sources with the fingerprint that each one has now. An entry about
    /// the author has none, because each project reads it, and a source is of
    /// one project (MEM-FR-JVIH).
    fn kept(&self, scope: Scope, sources: Vec<Source>) -> MemoryResult<Vec<KeptSource>> {
        let probe = &self.parts()?.sources;
        if scope == Scope::Author {
            return Ok(Vec::new());
        }
        let keep = |source: Source| {
            let fingerprint = match probe.probe(&source) {
                Probe::Is(print) => Some(print),
                Probe::Gone | Probe::Unknown => None,
            };
            KeptSource { source, fingerprint }
        };
        Ok(sources.into_iter().map(keep).collect())
    }

    /// [`Self::tidy_held`] for a read. A failure is no reason to know nothing
    /// (MEM-FR-YULJ).
    fn tidy(&self, store: &Arc<dyn MemoryStore>) {
        if let Ok(_one) = self.one_writer() {
            let _ = self.tidy_held(store);
        }
    }

    /// MEM-FR-SMEV, MEM-FR-GGOB: retire what ended, and erase what is old. The
    /// caller holds [`Self::one_writer`].
    fn tidy_held(&self, store: &Arc<dyn MemoryStore>) -> MemoryResult<()> {
        let (now, limit) = (self.now(), self.days_ago(KEPT_DAYS));
        let system = Writer { cause: Cause::Expired, ..Writer::turn(None, None, true) };
        let mut batch = Batch::default();
        for entry in store.list(None).map_err(failed)? {
            if entry.is_active() {
                if entry.expires_at.as_ref().is_some_and(|end| *end <= now) {
                    batch.events.push(self.event(ChangeKind::Retired, &entry, &system));
                    let status = Status::Retired;
                    batch.writes.push(Write::put(MemoryEntry {
                        status,
                        updated_at: now.clone(),
                        ..entry
                    }));
                }
            } else if entry.updated_at < limit {
                batch.writes.push(Write::Erase(entry.id));
            }
        }
        if batch.writes.is_empty() {
            return Ok(());
        }
        store.apply(&batch).map_err(failed)
    }

    // -- Recall ------------------------------------------------------------

    /// MEM-FR-JVIH.
    fn recalled(&self, entry: MemoryEntry) -> Recalled {
        let probe = self.adapters.as_ref().map(|parts| &parts.sources);
        let check = |kept: &KeptSource| {
            let state = match (probe?.probe(&kept.source), &kept.fingerprint) {
                (Probe::Gone, _) => SourceState::Gone,
                (Probe::Is(now), Some(then)) if now != *then => SourceState::Changed,
                _ => return None,
            };
            Some(NeedsCheck { source: kept.source.clone(), state })
        };
        Recalled { needs_check: entry.sources.iter().filter_map(check).collect(), entry }
    }

    /// The entries that fit in `chars`, each one whole (MEM-FR-HHEY).
    fn fitting(&self, entries: Vec<MemoryEntry>, chars: usize, most: usize) -> Vec<Recalled> {
        let mut left = chars;
        let mut out = Vec::new();
        for entry in entries {
            let size = entry.title.chars().count() + entry.body.chars().count();
            if out.len() == most {
                break;
            }
            if size <= left {
                left -= size;
                out.push(self.recalled(entry));
            }
        }
        out
    }

    /// MEM-FR-DFCS. What was read stays read where this fails.
    fn mark_used(&self, store: &Arc<dyn MemoryStore>, given: &[Recalled]) {
        let ids: Vec<String> = given.iter().map(|r| r.entry.id.clone()).collect();
        if !ids.is_empty() {
            let _ = store.mark_used(&ids, &self.now());
        }
    }

    /// MEM-FR-HHEY. A scope that can not be read is empty; the caller logs the
    /// first error (MEM-FR-YULJ).
    pub fn recall_for_turn(
        &self,
        comment: &str,
        subject: &str,
    ) -> (TurnMemory, Option<MemoryError>) {
        if !self.is_on() {
            return (TurnMemory::default(), None);
        }
        let author = self.store(Scope::Author).and_then(|store| {
            self.tidy(store);
            let mut entries = store.list(Some(Status::Active)).map_err(failed)?;
            entries.sort_by_key(|e| (e.kind != Kind::Preference, !e.pinned));
            let given = self.fitting(entries, AUTHOR_CHARS, usize::MAX);
            self.mark_used(store, &given);
            Ok(given)
        });
        let project = self.store(Scope::Project).and_then(|store| {
            self.tidy(store);
            let query = format!("{comment}\n{subject}");
            let entries = store.search(&query, 2 * PROJECT_ENTRIES).map_err(failed)?;
            let given = self.fitting(entries, PROJECT_CHARS, PROJECT_ENTRIES);
            self.mark_used(store, &given);
            Ok(given)
        });
        let error = author.as_ref().err().or(project.as_ref().err()).cloned();
        let memory =
            TurnMemory { author: author.unwrap_or_default(), project: project.unwrap_or_default() };
        (memory, error)
    }

    /// MEM-FR-PLMB.
    pub fn recall(&self, query: &str, scope: Option<Scope>) -> MemoryResult<Found> {
        if !self.is_on() {
            return Ok(Found::default());
        }
        let scopes: &[Scope] = match scope {
            Some(Scope::Author) => &[Scope::Author],
            Some(Scope::Project) => &[Scope::Project],
            None => &[Scope::Project, Scope::Author],
        };
        let mut lists = Vec::new();
        let mut found = Found::default();
        let mut error = None;
        for scope in scopes {
            let read = self.store(*scope).and_then(|store| {
                self.tidy(store);
                let entries = store.search(query, MAX_RECALLED).map_err(failed)?;
                let given: Vec<_> = entries.into_iter().map(|e| self.recalled(e)).collect();
                self.mark_used(store, &given);
                if *scope == Scope::Project {
                    found.episodes = store.search_episodes(query, MAX_RECALLED).map_err(failed)?;
                }
                Ok(given)
            });
            match read {
                Ok(given) => lists.push(given.into_iter()),
                Err(e) => error = Some(e),
            }
        }
        // The best of each scope first, in turn: ranks of two stores do not
        // compare in any other way.
        while found.entries.len() < MAX_RECALLED {
            let round: Vec<_> = lists.iter_mut().filter_map(Iterator::next).collect();
            if round.is_empty() {
                break;
            }
            found.entries.extend(round);
        }
        found.entries.truncate(MAX_RECALLED);
        match error {
            Some(error) if lists.is_empty() => Err(error),
            _ => Ok(found),
        }
    }

    /// MEM-FR-BMYZ, MEM-FR-HYEC: the newest work of other discussions, and then,
    /// for the main conversation, its own work that the history of the turn
    /// dropped.
    pub fn recent_work<'a>(&self, of: impl Into<RecentOf<'a>>) -> MemoryResult<Vec<Episode>> {
        let RecentOf { discussion_id, main_id, history_from } = of.into();
        if !self.is_on() {
            return Ok(Vec::new());
        }
        let mut out: Vec<Episode> = Vec::new();
        let mut own: Vec<Episode> = Vec::new();
        let newest = self.store(Scope::Project)?.recent_episodes(KEPT_EPISODES).map_err(failed)?;
        for episode in newest {
            let id = episode.discussion_id.as_str();
            if id == discussion_id {
                let dropped = history_from.is_some_and(|from| episode.at.as_str() < from);
                if main_id == Some(id) && dropped && own.len() < RECENT {
                    own.push(episode);
                }
                continue;
            }
            let most = if main_id == Some(id) { RECENT_OF_MAIN } else { RECENT_OF_ONE };
            let of_one = out.iter().filter(|e| e.discussion_id == id).count();
            if of_one < most && out.len() < RECENT {
                out.push(episode);
            }
        }
        out.extend(own);
        Ok(out)
    }

    /// The entries of one scope, for the author (MEM contract surface).
    pub fn list(
        &self,
        scope: Scope,
        status: Option<Status>,
        query: Option<&str>,
    ) -> MemoryResult<Vec<Recalled>> {
        if !self.is_on() {
            return Ok(Vec::new());
        }
        let store = self.store(scope)?;
        self.tidy(store);
        let mut entries = store.list(status).map_err(failed)?;
        if let Some(query) = query.map(str::trim).filter(|q| !q.is_empty()) {
            // The author looks for a text that he or she sees, so each word
            // counts as it stands.
            let wanted = query.to_lowercase();
            entries.retain(|e| {
                let text = format!("{} {}", e.title, e.body).to_lowercase();
                wanted.split_whitespace().all(|word| text.contains(word))
            });
        }
        Ok(entries.into_iter().map(|e| self.recalled(e)).collect())
    }

    // -- Adding ------------------------------------------------------------

    /// MEM-FR-ONYW, MEM-FR-ZSLS.
    fn checked(&self, mut draft: Draft) -> MemoryResult<Draft> {
        draft.title = draft.title.trim().to_string();
        draft.body = draft.body.trim().to_string();
        check_text(&draft.title, &draft.body)?;
        if draft.sources.len() > MAX_SOURCES {
            return Err(MemoryError::Invalid("An entry has at most 5 sources."));
        }
        if draft.sources.iter().any(|s| s.reference.trim().is_empty()) {
            return Err(MemoryError::Invalid("A source needs a `ref`."));
        }
        draft.expires_at = draft.expires_at.map(end_of).transpose()?;
        Ok(draft)
    }

    /// MEM-FR-BMZB, MEM-FR-ROWS, MEM-FR-XSWB, MEM-FR-ZZDG.
    pub fn remember(
        &self,
        scope: Scope,
        draft: Draft,
        replaces: &[String],
        keeps: &[String],
        writer: &Writer,
    ) -> MemoryResult<Remembered> {
        self.may_write(writer)?;
        let draft = self.checked(draft)?;
        let _one = self.one_writer()?;
        let store = self.store(scope)?;
        self.tidy_held(store)?;
        let active = store.list(Some(Status::Active)).map_err(failed)?;
        let mut replaced = Vec::new();
        for id in replaces {
            let entry = active.iter().find(|e| e.id == *id).ok_or(MemoryError::NotFound)?;
            if !replaced.contains(entry) {
                replaced.push(entry.clone());
            }
        }
        let equal = active.iter().find(|e| {
            text::same_text(&e.title, &draft.title) && text::same_text(&e.body, &draft.body)
        });
        if let Some(entry) = equal.filter(|e| !replaces.contains(&e.id)) {
            return self.confirm_held(&entry.id, writer).map(Remembered::Already);
        }
        let mut similar = store.similar(&draft.title, &draft.body, active.len()).map_err(failed)?;
        similar.retain(|e| !replaces.contains(&e.id) && !keeps.contains(&e.id));
        if !similar.is_empty() {
            similar.truncate(MAX_SIMILAR);
            return Ok(Remembered::SimilarExists(similar));
        }
        let now = self.now();
        let entry = MemoryEntry {
            id: crate::notes::new_note_id(),
            scope,
            kind: draft.kind,
            title: draft.title,
            body: draft.body,
            status: Status::Active,
            superseded_by: None,
            sources: self.kept(scope, draft.sources)?,
            discussion_id: writer.discussion_id.clone(),
            expires_at: draft.expires_at,
            pinned: false,
            created_at: now.clone(),
            updated_at: now.clone(),
            confirmed_at: now.clone(),
            used_at: now.clone(),
        };
        let mut batch = Batch::default();
        if active.len() - replaced.len() >= MAX_ACTIVE {
            let oldest = active
                .iter()
                .filter(|e| !e.pinned && e.kind != Kind::Preference && !replaced.contains(e))
                .min_by(|a, b| a.used_at.cmp(&b.used_at))
                .ok_or(MemoryError::Full)?;
            self.leave(&mut batch, oldest, Status::Retired, None, writer);
        }
        for old in &replaced {
            self.leave(&mut batch, old, Status::Superseded, Some(&entry.id), writer);
        }
        batch.events.push(Event { before: None, ..self.event(ChangeKind::Added, &entry, writer) });
        batch.writes.push(Write::put(entry.clone()));
        store.apply(&batch).map_err(failed)?;
        Ok(Remembered::Added(entry))
    }

    /// Put the end of an active entry in `batch`.
    fn leave(
        &self,
        batch: &mut Batch,
        entry: &MemoryEntry,
        status: Status,
        by: Option<&str>,
        writer: &Writer,
    ) {
        let change = match status {
            Status::Superseded => ChangeKind::Superseded,
            _ => ChangeKind::Retired,
        };
        batch.events.push(self.event(change, entry, writer));
        batch.writes.push(Write::put(MemoryEntry {
            status,
            superseded_by: by.map(str::to_string),
            updated_at: self.now(),
            ..entry.clone()
        }));
    }

    /// Write a changed entry with its event.
    fn put(
        &self,
        store: &Arc<dyn MemoryStore>,
        change: ChangeKind,
        before: &MemoryEntry,
        after: MemoryEntry,
        writer: &Writer,
    ) -> MemoryResult<MemoryEntry> {
        let event = Event { title: after.title.clone(), ..self.event(change, before, writer) };
        let batch = Batch { writes: vec![Write::put(after.clone())], events: vec![event] };
        store.apply(&batch).map_err(failed)?;
        Ok(after)
    }

    /// MEM-FR-LMVB.
    pub fn revise(&self, id: &str, change: Revision, writer: &Writer) -> MemoryResult<MemoryEntry> {
        self.may_write(writer)?;
        let _one = self.one_writer()?;
        let (store, before) = self.active(id)?;
        let keep = || before.sources.iter().map(|kept| kept.source.clone()).collect();
        let draft = self.checked(Draft {
            kind: change.kind.unwrap_or(before.kind),
            title: change.title.unwrap_or_else(|| before.title.clone()),
            body: change.body.unwrap_or_else(|| before.body.clone()),
            sources: change.sources.unwrap_or_else(keep),
            expires_at: change.expires_at.unwrap_or_else(|| before.expires_at.clone()),
        })?;
        let now = self.now();
        let after = MemoryEntry {
            kind: draft.kind,
            title: draft.title,
            body: draft.body,
            sources: self.kept(before.scope, draft.sources)?,
            expires_at: draft.expires_at,
            updated_at: now.clone(),
            confirmed_at: now,
            ..before.clone()
        };
        self.put(store, ChangeKind::Revised, &before, after, writer)
    }

    /// MEM-FR-PIPK.
    pub fn confirm(&self, id: &str, writer: &Writer) -> MemoryResult<MemoryEntry> {
        self.may_write(writer)?;
        let _one = self.one_writer()?;
        self.confirm_held(id, writer)
    }

    fn confirm_held(&self, id: &str, writer: &Writer) -> MemoryResult<MemoryEntry> {
        let (store, before) = self.active(id)?;
        let probe = &self.parts()?.sources;
        let sources = before
            .sources
            .iter()
            .filter_map(|kept| match probe.probe(&kept.source) {
                Probe::Gone => None,
                Probe::Unknown => Some(kept.clone()),
                Probe::Is(print) => {
                    Some(KeptSource { source: kept.source.clone(), fingerprint: Some(print) })
                }
            })
            .collect();
        let after = MemoryEntry { sources, confirmed_at: self.now(), ..before.clone() };
        self.put(store, ChangeKind::Confirmed, &before, after, writer)
    }

    /// The pin of the author (MEM-FR-FKIM). It changes no text, so it makes no
    /// event that a discussion shows.
    pub fn pin(&self, id: &str, pinned: bool) -> MemoryResult<MemoryEntry> {
        let _one = self.one_writer()?;
        let (store, before) = self.active(id)?;
        let after = MemoryEntry { pinned, ..before };
        let batch = Batch { writes: vec![Write::put(after.clone())], events: Vec::new() };
        store.apply(&batch).map_err(failed)?;
        Ok(after)
    }

    // -- Forgetting --------------------------------------------------------

    /// MEM-FR-RPDQ.
    pub fn retire(
        &self,
        id: &str,
        _reason: RetireReason,
        writer: &Writer,
    ) -> MemoryResult<MemoryEntry> {
        self.may_write(writer)?;
        let _one = self.one_writer()?;
        let (store, before) = self.active(id)?;
        let after =
            MemoryEntry { status: Status::Retired, updated_at: self.now(), ..before.clone() };
        self.put(store, ChangeKind::Retired, &before, after, writer)
    }

    /// MEM-FR-RDYM, MEM-FR-BVEE. Answers with the scope of the entry.
    pub fn erase(&self, id: &str, writer: &Writer) -> MemoryResult<Scope> {
        self.may_write(writer)?;
        let _one = self.one_writer()?;
        let (store, entry) = self.locate(id)?;
        let every = store.list(None).map_err(failed)?;
        let mut ids = vec![entry.id.clone()];
        let mut at = 0;
        while at < ids.len() {
            let older = every.iter().filter(|e| e.superseded_by.as_ref() == Some(&ids[at]));
            let older: Vec<String> = older.map(|e| e.id.clone()).collect();
            ids.extend(older.into_iter().filter(|id| !ids.contains(id)).collect::<Vec<_>>());
            at += 1;
        }
        let gone: Vec<&MemoryEntry> = every.iter().filter(|e| ids.contains(&e.id)).collect();
        self.erase_episodes_about(&gone)?;
        self.erase_all(store, ids, writer)?;
        Ok(entry.scope)
    }

    /// MEM-FR-RDYM: the record of recent work goes to later discussions too, so it
    /// loses what tells the same as an erased entry.
    fn erase_episodes_about(&self, gone: &[&MemoryEntry]) -> MemoryResult<()> {
        let Ok(project) = self.store(Scope::Project) else { return Ok(()) };
        for episode in project.recent_episodes(KEPT_EPISODES).map_err(failed)? {
            let tells = |entry: &&MemoryEntry| {
                text::same_subject((&entry.title, &entry.body), (&episode.request, &episode.answer))
            };
            if gone.iter().any(tells) {
                project.erase_episode(&episode).map_err(failed)?;
            }
        }
        Ok(())
    }

    fn erase_all(
        &self,
        store: &Arc<dyn MemoryStore>,
        ids: Vec<String>,
        writer: &Writer,
    ) -> MemoryResult<()> {
        let event = |id: &String| Event {
            id: crate::notes::new_note_id(),
            at: self.now(),
            change: ChangeKind::Erased,
            entry_id: id.clone(),
            title: String::new(),
            cause: writer.cause,
            turn_id: writer.turn_id.clone(),
            discussion_id: writer.discussion_id.clone(),
            before: None,
            undoes: writer.undoes.clone(),
        };
        let events = ids.iter().map(event).collect();
        let writes = ids.into_iter().map(Write::Erase).collect();
        store.apply(&Batch { writes, events }).map_err(failed)
    }

    /// The whole of a scope, and for a project its episodes too.
    pub fn erase_scope(&self, scope: Scope, writer: &Writer) -> MemoryResult<()> {
        self.may_write(writer)?;
        let _one = self.one_writer()?;
        let store = self.store(scope)?;
        let ids = store.list(None).map_err(failed)?.into_iter().map(|e| e.id).collect();
        self.erase_all(store, ids, writer)?;
        store.erase_episodes(None).map_err(failed)
    }

    /// MEM-FR-LLCU. Answers with the scope of the entry.
    pub fn undo(&self, event_id: &str) -> MemoryResult<Scope> {
        let _one = self.one_writer()?;
        for scope in [Scope::Author, Scope::Project] {
            let Ok(store) = self.store(scope) else { continue };
            let Some(event) = store.event(event_id).map_err(failed)? else { continue };
            if !self.undoable(store, &event)? {
                return Err(MemoryError::UndoNotPossible);
            }
            let writer = Writer {
                discussion_id: event.discussion_id.clone(),
                undoes: Some(event.id.clone()),
                ..Writer::author()
            };
            match event.before {
                Some(before) => {
                    let current = store.get(&event.entry_id).map_err(failed)?;
                    let current = current.ok_or(MemoryError::UndoNotPossible)?;
                    // A pin and a use since then are no part of the change.
                    let after = MemoryEntry {
                        updated_at: self.now(),
                        pinned: current.pinned,
                        used_at: current.used_at.clone(),
                        ..before
                    };
                    self.put(store, ChangeKind::Revised, &current, after, &writer)?;
                }
                None => self.take_back(store, &event.entry_id, &writer)?,
            }
            return Ok(scope);
        }
        Err(MemoryError::NotFound)
    }

    /// The undo of an added entry: it goes, and what it superseded comes back.
    fn take_back(
        &self,
        store: &Arc<dyn MemoryStore>,
        id: &str,
        writer: &Writer,
    ) -> MemoryResult<()> {
        let every = store.list(Some(Status::Superseded)).map_err(failed)?;
        let mut batch = Batch::default();
        for old in every.into_iter().filter(|e| e.superseded_by.as_deref() == Some(id)) {
            batch.events.push(self.event(ChangeKind::Revised, &old, writer));
            batch.writes.push(Write::put(MemoryEntry {
                status: Status::Active,
                superseded_by: None,
                updated_at: self.now(),
                ..old
            }));
        }
        store.apply(&batch).map_err(failed)?;
        self.erase_all(store, vec![id.to_string()], writer)
    }

    /// MEM-FR-LLCU: whether nothing touched the entry after this change.
    fn undoable(&self, store: &Arc<dyn MemoryStore>, event: &Event) -> MemoryResult<bool> {
        let can = match event.change {
            ChangeKind::Added => true,
            ChangeKind::Revised | ChangeKind::Superseded | ChangeKind::Retired => {
                event.before.is_some()
            }
            ChangeKind::Confirmed | ChangeKind::Erased => false,
        };
        if !can || event.at < self.days_ago(KEPT_DAYS) {
            return Ok(false);
        }
        let of_entry = store.events(EventsOf::Entry(&event.entry_id)).map_err(failed)?;
        let last = of_entry.iter().rev().find(|e| e.change != ChangeKind::Confirmed);
        Ok(last.is_some_and(|last| last.id == event.id))
    }

    /// The changes that the turns and the reviews of a discussion made, oldest
    /// first (MMU-FR-AXXS).
    pub fn events(&self, discussion_id: &str) -> MemoryResult<Vec<MemoryEvent>> {
        let mut out = Vec::new();
        if !self.is_on() {
            return Ok(out);
        }
        for scope in [Scope::Author, Scope::Project] {
            let Ok(store) = self.store(scope) else { continue };
            let events = store.events(EventsOf::Discussion(discussion_id)).map_err(failed)?;
            let undone: Vec<String> = events.iter().filter_map(|e| e.undoes.clone()).collect();
            // An undo is no change of its own to the author: it marks the one
            // that it reversed.
            for event in events.into_iter().filter(|e| e.undoes.is_none()) {
                let undoable = self.undoable(store, &event)?;
                out.push(MemoryEvent {
                    undoable,
                    undone: undone.contains(&event.id),
                    scope,
                    id: event.id,
                    at: event.at,
                    change: event.change,
                    entry_id: event.entry_id,
                    title: event.title,
                    cause: event.cause,
                    turn_id: event.turn_id,
                });
            }
        }
        out.sort_by(|a, b| a.at.cmp(&b.at));
        Ok(out)
    }

    // -- Episodes and review -----------------------------------------------

    /// MEM-FR-HDVS.
    pub fn note_turn(&self, episode: Episode) -> MemoryResult<()> {
        if !self.is_on() {
            return Ok(());
        }
        // MEM-FR-ZSLS: also a comment can hold a credential, and later discussions
        // read this record.
        if [&episode.request, &episode.answer].iter().any(|text| text::looks_like_credential(text))
        {
            return Ok(());
        }
        let request = episode.request.trim().chars().take(REQUEST_CHARS).collect();
        let episode = Episode { request, at: self.now(), ..episode };
        self.store(Scope::Project)?.add_episode(&episode, KEPT_EPISODES).map_err(failed)
    }

    /// MEM-FR-LWOS.
    pub fn forget_discussion(&self, discussion_id: &str) -> MemoryResult<()> {
        match self.is_on() {
            true => self.store(Scope::Project)?.erase_episodes(Some(discussion_id)).map_err(failed),
            false => Ok(()),
        }
    }

    /// MEM-FR-EJJB, MEM-FR-HHZI, MEM-FR-MCQZ: review one discussion. Answers
    /// with the count of applied changes, or `None` where no review ran.
    pub fn review(
        &self,
        discussion_id: &str,
        comments: &[ReviewComment],
    ) -> MemoryResult<Option<usize>> {
        self.review_marked(discussion_id, None, comments)
    }

    /// MEM-FR-DYDB: review the comments of one topic of a discussion, one time in
    /// one day.
    pub fn review_topic(
        &self,
        discussion_id: &str,
        topic_id: &str,
        comments: &[ReviewComment],
    ) -> MemoryResult<Option<usize>> {
        self.review_marked(discussion_id, Some(topic_id), comments)
    }

    fn review_marked(
        &self,
        discussion_id: &str,
        topic_id: Option<&str>,
        comments: &[ReviewComment],
    ) -> MemoryResult<Option<usize>> {
        let Some(parts) = &self.adapters else { return Ok(None) };
        let Some(reviewer) = &parts.reviewer else { return Ok(None) };
        let own = comments.iter().rev().find(|c| c.by_author);
        let Some(last) = own.map(|c| c.at.clone()) else { return Ok(None) };
        let project = self.store(Scope::Project)?;
        // The mark of a discussion is its last comment of the author that was
        // read, and the mark of a topic is the instant of its review.
        let (key, mark) = match topic_id {
            Some(topic_id) => (format!("topic:{topic_id}"), self.now()),
            None => (discussion_id.to_string(), last.clone()),
        };
        let read = project.review_mark(&key).map_err(failed)?;
        let same_day = |read: &str| topic_id.is_some() && read.get(..10) == mark.get(..10);
        if read.is_some_and(|read| read >= last || same_day(&read)) {
            return Ok(None);
        }
        // Before the call, so a failure is not repeated.
        project.set_review_mark(&key, &mark).map_err(failed)?;
        let said: Vec<&str> = comments.iter().map(|c| c.text.as_str()).collect();
        let mut related = Vec::new();
        for scope in [Scope::Author, Scope::Project] {
            let Ok(store) = self.store(scope) else { continue };
            self.tidy(store);
            let found = store.search(&said.join("\n"), MAX_REVIEW_RELATED / 2);
            related.extend(found.map_err(failed)?);
        }
        let changes = reviewer.review(comments, &related).map_err(failed)?;
        let writer = Writer {
            cause: Cause::Review,
            ..Writer::turn(None, Some(discussion_id.to_string()), true)
        };
        let mut applied = 0;
        for Reviewed { change, author_words } in changes {
            if applied == MAX_REVIEW_CHANGES {
                break;
            }
            // An agent can repeat the text of a document, and only the author
            // decides what is remembered.
            let mut own = comments.iter().filter(|c| c.by_author);
            if !own.any(|c| text::quotes(&c.text, &author_words)) {
                continue;
            }
            let done = match change {
                ReviewChange::Add { scope, draft, replaces } => {
                    let result = self.remember(scope, draft, &replaces, &[], &writer);
                    matches!(result, Ok(Remembered::Added(_)))
                }
                ReviewChange::Revise { id, title, body } => self
                    .revise(&id, Revision { title, body, ..Revision::default() }, &writer)
                    .is_ok(),
                ReviewChange::Retire { id } => {
                    self.retire(&id, RetireReason::Outdated, &writer).is_ok()
                }
            };
            applied += usize::from(done);
        }
        Ok(Some(applied))
    }
}

/// MEM-FR-ONYW, MEM-FR-ZSLS.
fn check_text(title: &str, body: &str) -> MemoryResult<()> {
    let fits = |text: &str, most: usize| (1..=most).contains(&text.chars().count());
    if !fits(title, MAX_TITLE_CHARS) {
        return Err(MemoryError::Invalid("A title has 1 to 120 characters."));
    }
    if !fits(body, MAX_BODY_CHARS) {
        return Err(MemoryError::Invalid("A body has 1 to 1000 characters."));
    }
    match text::looks_like_credential(title) || text::looks_like_credential(body) {
        true => Err(MemoryError::Secret),
        false => Ok(()),
    }
}

/// An end date: a day, which ends with that day, or an instant in UTC.
fn end_of(date: String) -> MemoryResult<String> {
    const BAD: MemoryError =
        MemoryError::Invalid("`expires_at` is a date such as `2027-01-31`, or an instant in UTC.");
    let date = date.trim();
    let digits =
        |part: &str, len: usize| part.len() == len && part.bytes().all(|b| b.is_ascii_digit());
    let day = date.get(..10).ok_or(BAD)?;
    let mut parts = day.split('-');
    let is_day = matches!(
        (parts.next(), parts.next(), parts.next(), parts.next()),
        (Some(y), Some(m), Some(d), None)
            if digits(y, 4) && digits(m, 2) && digits(d, 2)
                && ("01"..="12").contains(&m) && ("01"..="31").contains(&d)
    );
    match (is_day, &date[10..]) {
        (true, "") => Ok(format!("{day}T23:59:59Z")),
        (true, rest) if rest.starts_with('T') && rest.ends_with('Z') && rest.len() >= 10 => {
            Ok(date.to_string())
        }
        _ => Err(BAD),
    }
}
