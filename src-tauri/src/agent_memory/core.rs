//! `AgentMemory` (MEM-FR-IVWY): the rules of the memory, over the ports alone.
//! It knows no database, no path, no model, and no type of the application but the
//! identity of an agent.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use super::model::*;
use super::ports::*;
use super::text;
use crate::agents::default_agent::DEFAULT_AGENT_NICKNAME;
use crate::notes::format_rfc3339_utc;

mod adding;
mod dreams;
mod episodes;
mod forgetting;
mod importing;

use adding::{check_address, check_scope, check_text, checked_tags};
pub use importing::{Assessed, Chosen, Imports, Incoming, Outcome, SimilarImport, Undone};

pub type MemoryResult<T> = Result<T, MemoryError>;

const DAY: i64 = 24 * 60 * 60;
/// MEM-FR-GGOB, MEM-FR-LLCU: how long an entry that is not active can come back.
const KEPT_DAYS: i64 = 90;
/// MEM-FR-HHEY: the size of the two parts of a recall, in characters.
const AUTHOR_CHARS: usize = 4_000;
const PROJECT_CHARS: usize = 6_000;
const PROJECT_ENTRIES: usize = 8;
/// MEM-FR-KXZN.
const PRACTICE_CHARS: usize = 2_000;
const OBSERVATIONS: usize = 3;
/// MEM-FR-PLMB.
const MAX_RECALLED: usize = 10;
/// MEM-FR-BMZB: how many similar entries an answer names.
const MAX_SIMILAR: usize = 5;
/// MEM-FR-LWOS.
const KEPT_EPISODES: usize = 2_000;

/// Who writes, and where the change came from (MEM-FR-GNEB, MEM-FR-HKGQ).
#[derive(Clone, Debug)]
pub struct Writer {
    pub cause: Cause,
    pub turn_id: Option<String>,
    pub discussion_id: Option<String>,
    /// MEM-FR-GNEB: whether this turn may change memory at all.
    pub allowed: bool,
    /// MEM-FR-HKGQ: who writes, where the cause alone does not say it.
    actor: Option<Actor>,
    /// MEM-FR-WSUU: the persons whose comments the turn received.
    people: Vec<Person>,
    /// MEM-FR-RNVR.
    import_id: Option<String>,
    /// The event that this write reverses, for an undo.
    undoes: Option<String>,
    /// MEM-FR-AVKD.
    dream_id: Option<String>,
    reason: Option<String>,
    basis: Option<Basis>,
    /// DRM-FR-HJKT: set when the dream must change nothing more.
    stopped: Option<Arc<AtomicBool>>,
}

impl Writer {
    /// The writer of one turn (MEM-FR-GNEB).
    pub fn turn(turn_id: Option<String>, discussion_id: Option<String>, allowed: bool) -> Writer {
        Writer {
            cause: Cause::Agent,
            turn_id,
            discussion_id,
            allowed,
            actor: None,
            people: Vec::new(),
            import_id: None,
            undoes: None,
            dream_id: None,
            reason: None,
            basis: None,
            stopped: None,
        }
    }

    /// This writer, in a turn that may change memory now, or may not.
    pub fn allowed(self, allowed: bool) -> Writer {
        Writer { allowed, ..self }
    }

    /// The writer of a dream that `stopped` ends. Each of its changes also needs
    /// [`Self::because`].
    pub fn dream(dream_id: &str, stopped: Arc<AtomicBool>) -> Writer {
        Writer {
            cause: Cause::Dream,
            stopped: Some(stopped),
            dream_id: Some(dream_id.to_string()),
            ..Writer::turn(None, None, true)
        }
    }

    /// DRM-FR-RHLV: why this writer makes one change, and on what basis.
    pub fn because(self, reason: Option<String>, basis: Option<Basis>) -> Writer {
        Writer { reason, basis, ..self }
    }

    /// This writer, with its identity (ACI-FR-GRYU). The core of the application alone
    /// knows it.
    pub fn by(self, actor: Option<Actor>) -> Writer {
        Writer { actor, ..self }
    }

    /// MEM-FR-WSUU.
    pub fn heard(self, people: Vec<Person>) -> Writer {
        Writer { people, ..self }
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
    pub tags: Option<Vec<String>>,
    pub check_at: Option<Option<String>>,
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
    /// MEM-FR-KXZN.
    pub practices: Vec<Recalled>,
    pub observations: Vec<Recalled>,
    /// MEM-FR-RTAC: how many author entries and practices did not fit.
    pub left_out: usize,
}

/// MEM-FR-HFNG: what a turn asks its memory.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Question<'a> {
    pub comment: &'a str,
    pub subject: &'a str,
    /// The title and the wait of the current topic.
    pub topic: &'a str,
    /// The last comments of the author before this one.
    pub before: &'a [String],
}

impl<'a> From<&'a str> for Question<'a> {
    fn from(comment: &'a str) -> Self {
        Question { comment, ..Question::default() }
    }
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
    /// MEM-FR-SKXA: `None` where nothing can be looked up, and then no basis holds.
    pub evidence: Option<Arc<dyn Evidence>>,
    /// ACI-FR-BKOI: who works in the project now. It says how a person is shown, and
    /// changes no record.
    pub present: Option<Actor>,
    pub clock: Clock,
    /// One change at a time: a change reads an entry and then writes it, and an
    /// erase between the two must not be lost.
    pub writes: Arc<Mutex<()>>,
}

/// MEM-FR-IVWY: the one way in which the application uses memory.
#[derive(Clone)]
pub struct AgentMemory {
    /// MEM-FR-WEAE: whose memory this is. Each call of a store carries it.
    owner: AgentIdentity,
    /// MEM-FR-YAMG: `None` while memory is off.
    adapters: Option<Adapters>,
}

fn failed(reason: String) -> MemoryError {
    MemoryError::Unavailable(reason)
}

impl AgentMemory {
    pub fn new(owner: AgentIdentity, adapters: Adapters) -> AgentMemory {
        AgentMemory { owner, adapters: Some(adapters) }
    }

    /// MEM-FR-YAMG.
    pub fn off(owner: AgentIdentity) -> AgentMemory {
        AgentMemory { owner, adapters: None }
    }

    pub fn owner(&self) -> &AgentIdentity {
        &self.owner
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
            if let Some(entry) = store.get(&self.owner, id).map_err(failed)? {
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

    /// [`Self::one_writer`] for `writer`. A dream can be stopped while it waits here,
    /// and the author then changes the memory first.
    fn writes(&self, writer: &Writer) -> MemoryResult<MutexGuard<'_, ()>> {
        self.may_write(writer)?;
        let one = self.one_writer()?;
        match writer.stopped.as_ref().is_some_and(|stopped| stopped.load(Ordering::SeqCst)) {
            true => Err(MemoryError::NotAllowed),
            false => Ok(one),
        }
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
            actor: self.actor_of(writer),
            import_id: writer.import_id.clone(),
            undoes: writer.undoes.clone(),
            dream_id: writer.dream_id.clone(),
            reason: writer.reason.clone(),
            basis: writer.basis.clone(),
            kind: Some(entry.kind),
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
        for entry in store.list(&self.owner, None).map_err(failed)? {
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
        store.apply(&self.owner, &batch).map_err(failed)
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
        let needs_check = entry.sources.iter().filter_map(check).collect();
        let (trust, check_due) = (entry.more.trust(), entry.is_due(&self.now()));
        let present = self.adapters.as_ref().and_then(|parts| parts.present.as_ref());
        let more = entry.more.clone().shown_to(present);
        let checked = more.trusted().cloned();
        let entry = MemoryEntry { more, ..entry };
        Recalled { entry, trust, checked, needs_check, check_due }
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

    /// MEM-FR-DFCS: the entries that a delivered answer rests on. An id that names none
    /// changes nothing.
    pub fn mark_used(&self, ids: &[String]) -> MemoryResult<()> {
        if !self.is_on() || ids.is_empty() {
            return Ok(());
        }
        let now = self.now();
        for scope in [Scope::Author, Scope::Project] {
            if let Ok(store) = self.store(scope) {
                store.mark_used(&self.owner, ids, &now).map_err(failed)?;
            }
        }
        Ok(())
    }

    /// MEM-FR-HHEY. A scope that can not be read is empty; the caller logs the
    /// first error (MEM-FR-YULJ).
    pub fn recall_for_turn<'a>(
        &self,
        question: impl Into<Question<'a>>,
    ) -> (TurnMemory, Option<MemoryError>) {
        let Question { comment, subject, topic, before } = question.into();
        if !self.is_on() {
            return (TurnMemory::default(), None);
        }
        let author = self.store(Scope::Author).and_then(|store| {
            self.tidy(store);
            let mut entries = store.list(&self.owner, Some(Status::Active)).map_err(failed)?;
            let practices = take_kind(&mut entries, Kind::Practice);
            entries.sort_by_key(|e| (!e.pinned, e.kind != Kind::Preference));
            let count = entries.len();
            let given = self.fitting(entries, AUTHOR_CHARS, usize::MAX);
            Ok((count - given.len(), given, practices))
        });
        let project = self.store(Scope::Project).and_then(|store| {
            self.tidy(store);
            let query = format!("{comment}\n{subject}\n{topic}\n{}", before.join("\n"));
            let limit = 4 * PROJECT_ENTRIES;
            let mut entries =
                store.search(&self.owner, &query, limit, Match::Sure).map_err(failed)?;
            take_kind(&mut entries, Kind::Practice);
            let seen = take_kind(&mut entries, Kind::Observation);
            let mut active = store.list(&self.owner, Some(Status::Active)).map_err(failed)?;
            let practices = take_kind(&mut active, Kind::Practice);
            let given = self.fitting(entries, PROJECT_CHARS, PROJECT_ENTRIES);
            Ok((given, self.fitting(seen, PROJECT_CHARS, OBSERVATIONS), practices))
        });
        let error = author.as_ref().err().or(project.as_ref().err()).cloned();
        let (author_left, author, mut practices) = author.unwrap_or_default();
        let (project, observations, of_project) = project.unwrap_or_default();
        practices.extend(of_project);
        practices
            .sort_by(|a, b| b.pinned.cmp(&a.pinned).then_with(|| b.updated_at.cmp(&a.updated_at)));
        let count = practices.len();
        let practices = self.fitting(practices, PRACTICE_CHARS, usize::MAX);
        let left_out = author_left + count - practices.len();
        let memory = TurnMemory { author, project, practices, observations, left_out };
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
                let entries =
                    store.search(&self.owner, query, MAX_RECALLED, Match::Any).map_err(failed)?;
                let given: Vec<_> = entries.into_iter().map(|e| self.recalled(e)).collect();
                if *scope == Scope::Project {
                    found.episodes =
                        store.search_episodes(&self.owner, query, MAX_RECALLED).map_err(failed)?;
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
        let mut entries = store.list(&self.owner, status).map_err(failed)?;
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

    // -- Undo --------------------------------------------------------------

    /// MEM-FR-LLCU. Answers with the scope of the entry. `by` is the person who undoes.
    pub fn undo(&self, event_id: &str, by: Option<Actor>) -> MemoryResult<Scope> {
        let _one = self.one_writer()?;
        for scope in [Scope::Author, Scope::Project] {
            let Ok(store) = self.store(scope) else { continue };
            let Some(event) = store.event(&self.owner, event_id).map_err(failed)? else { continue };
            if !self.undoable(store, &event)? {
                return Err(MemoryError::UndoNotPossible);
            }
            let writer = Writer {
                discussion_id: event.discussion_id.clone(),
                undoes: Some(event.id.clone()),
                dream_id: event.dream_id.clone(),
                ..Writer::author().by(by)
            };
            self.reverse(store, event, &writer, true)?;
            return Ok(scope);
        }
        Err(MemoryError::NotFound)
    }

    /// Take one change back. `keeps` says whether an added entry stays known as taken
    /// back (MEM-FR-YAFS, MEM-FR-IQFF).
    fn reverse(
        &self,
        store: &Arc<dyn MemoryStore>,
        event: Event,
        writer: &Writer,
        keeps: bool,
    ) -> MemoryResult<()> {
        match event.before {
            Some(before) => {
                let current = store.get(&self.owner, &event.entry_id).map_err(failed)?;
                let current = current.ok_or(MemoryError::UndoNotPossible)?;
                if event.change == ChangeKind::Retired {
                    self.end_taken_back(store, &current)?;
                }
                // A pin and a use since then are no part of the change.
                let after = MemoryEntry {
                    updated_at: self.now(),
                    pinned: current.pinned,
                    used_at: current.used_at.clone(),
                    ..before
                };
                self.put(store, ChangeKind::Revised, &current, after, writer)?;
            }
            None if keeps => self.take_back(store, &event.entry_id, writer)?,
            None => self.erase_all(store, vec![event.entry_id], writer)?,
        }
        Ok(())
    }

    /// The undo of an added entry: it goes, and what it superseded comes back.
    fn take_back(
        &self,
        store: &Arc<dyn MemoryStore>,
        id: &str,
        writer: &Writer,
    ) -> MemoryResult<()> {
        let every = store.list(&self.owner, Some(Status::Superseded)).map_err(failed)?;
        let mut batch = Batch::default();
        // MEM-FR-YAFS.
        if let Some(entry) = store.get(&self.owner, id).map_err(failed)? {
            let (title, body) = (entry.title, entry.body);
            batch.writes.push(Write::TakeBack(TakenBack { at: self.now(), title, body }));
        }
        for old in every.into_iter().filter(|e| e.superseded_by.as_deref() == Some(id)) {
            batch.events.push(self.event(ChangeKind::Revised, &old, writer));
            batch.writes.push(Write::put(MemoryEntry {
                status: Status::Active,
                superseded_by: None,
                updated_at: self.now(),
                ..old
            }));
        }
        store.apply(&self.owner, &batch).map_err(failed)?;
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
        let of_entry =
            store.events(&self.owner, EventsOf::Entry(&event.entry_id)).map_err(failed)?;
        let last = of_entry.iter().rev().find(|e| e.change != ChangeKind::Confirmed);
        Ok(last.is_some_and(|last| last.id == event.id))
    }

    /// The changes that the turns of a discussion made, oldest first (MMU-FR-AXXS).
    pub fn events(&self, discussion_id: &str) -> MemoryResult<Vec<MemoryEvent>> {
        self.changes(EventsOf::Discussion(discussion_id))
    }

    fn changes(&self, of: EventsOf<'_>) -> MemoryResult<Vec<MemoryEvent>> {
        let mut out = Vec::new();
        if !self.is_on() {
            return Ok(out);
        }
        for scope in [Scope::Author, Scope::Project] {
            let Ok(store) = self.store(scope) else { continue };
            let events = store.events(&self.owner, of).map_err(failed)?;
            let undone: Vec<String> = events.iter().filter_map(|e| e.undoes.clone()).collect();
            // An undo is no change of its own to the author: it marks the one
            // that it reversed.
            for event in events.into_iter().filter(|e| e.undoes.is_none()) {
                let undoable = self.undoable(store, &event)?;
                out.push(MemoryEvent {
                    undoable,
                    undone: undone.contains(&event.id),
                    owner: self.owner.clone(),
                    scope,
                    id: event.id,
                    at: event.at,
                    change: event.change,
                    entry_id: event.entry_id,
                    title: event.title,
                    actor: event.actor.map(|actor| {
                        let present = self.adapters.as_ref().and_then(|p| p.present.as_ref());
                        actor.shown_as(present)
                    }),
                    import_id: event.import_id,
                    cause: event.cause,
                    turn_id: event.turn_id,
                    dream_id: event.dream_id,
                    reason: event.reason,
                    kind: event.kind,
                    merged: event.change == ChangeKind::Added
                        && event.basis.is_some_and(|basis| basis.kind == BasisKind::Entries),
                });
            }
        }
        out.sort_by(|a, b| a.at.cmp(&b.at));
        Ok(out)
    }
}

/// The entries of one kind, taken out of `entries`.
fn take_kind(entries: &mut Vec<MemoryEntry>, kind: Kind) -> Vec<MemoryEntry> {
    let (of_kind, others) = std::mem::take(entries).into_iter().partition(|e| e.kind == kind);
    *entries = others;
    of_kind
}
