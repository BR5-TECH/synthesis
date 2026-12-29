//! The entries of a file that the author imports (MEM-FR-ZVCV to MEM-FR-IQFF). This
//! module knows no format: `crate::agent_memory::okf` reads the file.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use super::*;

/// One entry of a file. Its actors are claimed (MEM-FR-RNVR).
#[derive(Clone, Debug, PartialEq)]
pub struct Incoming {
    /// What names it in the file.
    pub key: String,
    pub id: Option<String>,
    pub kind: Kind,
    pub title: String,
    pub body: String,
    pub sources: Vec<KeptSource>,
    pub discussion_id: Option<String>,
    pub expires_at: Option<String>,
    pub pinned: bool,
    pub created_at: Option<String>,
    pub written: Written,
    /// The tags, the check date, the people, the checks, and the foreign keys. The
    /// writer and the import are set here.
    pub more: More,
}

/// MEM-FR-GPIU, MEM-FR-MCII, MEM-FR-OLNR.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    New,
    Similar,
    Newer,
    Older,
    Unchanged,
    Skipped,
}

impl Outcome {
    /// Whether an import writes such an entry.
    pub fn writes(self) -> bool {
        matches!(self, Outcome::New | Outcome::Similar | Outcome::Newer)
    }
}

/// What an import would do with one entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Assessed {
    pub outcome: Outcome,
    /// MEM-FR-OLNR: why it is skipped.
    pub reason: Option<&'static str>,
    /// The titles of the entries that it is similar to, or of the one that it updates.
    pub related: Vec<String>,
}

/// One entry that the person selected, with the outcome that the person saw.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Chosen {
    #[serde(rename = "path")]
    pub key: String,
    pub outcome: Outcome,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Imports {
    pub import_id: String,
    pub added: usize,
    pub updated: usize,
    pub left_out: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Undone {
    pub undone: usize,
    pub stayed: usize,
}

/// What an import does with one entry, and the present entry with its id.
struct Judged {
    assessed: Assessed,
    present: Option<MemoryEntry>,
}

fn skipped(reason: &'static str) -> Judged {
    let assessed = Assessed { outcome: Outcome::Skipped, reason: Some(reason), related: vec![] };
    Judged { assessed, present: None }
}

fn says_the_same(entry: &MemoryEntry, incoming: &Incoming) -> bool {
    text::same_text(&entry.title, &incoming.title) && text::same_text(&entry.body, &incoming.body)
}

impl AgentMemory {
    /// MEM-FR-OLNR: why this entry can not come into `scope` at all.
    fn unfit(&self, scope: Scope, incoming: &Incoming) -> Option<&'static str> {
        if incoming.body.chars().count() > MAX_BODY_CHARS {
            return Some("too_long");
        }
        if check_scope(incoming.kind, scope).is_err() {
            return Some("wrong_scope");
        }
        let checked = check_text(&incoming.title, &incoming.body)
            .and_then(|()| checked_tags(incoming.more.tags.clone()).map(|_| ()));
        let of_url = |s: &&KeptSource| s.source.kind == SourceKind::Url;
        let mut addresses = incoming.sources.iter().filter(of_url);
        let checked =
            checked.and_then(|()| addresses.try_for_each(|s| check_address(&s.source.reference)));
        if let Err(error) = checked {
            return Some(error.code());
        }
        let ended = incoming.expires_at.as_ref().is_some_and(|end| *end <= self.now());
        ended.then_some("not_current")
    }

    /// MEM-FR-GPIU, MEM-FR-MCII. `places` counts down the free places of the scope.
    fn judge(
        &self,
        scope: Scope,
        incoming: &Incoming,
        active: &[MemoryEntry],
        places: &mut usize,
    ) -> MemoryResult<Judged> {
        if let Some(reason) = self.unfit(scope, incoming) {
            return Ok(skipped(reason));
        }
        let store = self.store(scope)?;
        let assessed = |outcome, related: Vec<String>| Assessed { outcome, reason: None, related };
        let own = match &incoming.id {
            Some(id) => store.get(&self.owner, id).map_err(failed)?,
            None => None,
        };
        if let Some(own) = own {
            if !own.is_active() {
                return Ok(skipped("not_active"));
            }
            let written = own.more.writer.as_ref().map_or(&own.updated_at, |writer| &writer.at);
            let outcome = match (says_the_same(&own, incoming), incoming.written.at > *written) {
                (true, _) => Outcome::Unchanged,
                (_, true) => Outcome::Newer,
                _ => Outcome::Older,
            };
            let assessed = assessed(outcome, vec![own.title.clone()]);
            return Ok(Judged { assessed, present: Some(own) });
        }
        if active.iter().any(|entry| says_the_same(entry, incoming)) {
            return Ok(Judged { assessed: assessed(Outcome::Unchanged, vec![]), present: None });
        }
        if *places == 0 {
            return Ok(skipped(MemoryError::Full.code()));
        }
        *places -= 1;
        let similar = store
            .similar(&self.owner, &incoming.title, &incoming.body, MAX_SIMILAR)
            .map_err(failed)?;
        let outcome = if similar.is_empty() { Outcome::New } else { Outcome::Similar };
        let related = similar.into_iter().map(|entry| entry.title).collect();
        Ok(Judged { assessed: assessed(outcome, related), present: None })
    }

    fn active_of(&self, scope: Scope) -> MemoryResult<Vec<MemoryEntry>> {
        self.store(scope)?.list(&self.owner, Some(Status::Active)).map_err(failed)
    }

    /// MEM-FR-ZVCV: what an import would do. It changes nothing.
    pub fn check_import(&self, scope: Scope, entries: &[Incoming]) -> MemoryResult<Vec<Assessed>> {
        self.tidy(self.store(scope)?);
        let active = self.active_of(scope)?;
        let mut places = MAX_ACTIVE.saturating_sub(active.len());
        let judged = |incoming| self.judge(scope, incoming, &active, &mut places);
        let judged: MemoryResult<Vec<Judged>> = entries.iter().map(judged).collect();
        Ok(judged?.into_iter().map(|judged| judged.assessed).collect())
    }

    /// MEM-FR-ZVCV: write the selected entries, all in one transaction. `person` is the
    /// one who imports.
    pub fn import(
        &self,
        scope: Scope,
        entries: &[Incoming],
        selected: &[Chosen],
        person: Option<Actor>,
    ) -> MemoryResult<Imports> {
        let _one = self.one_writer()?;
        let store = self.store(scope)?;
        self.tidy_held(store)?;
        let mut active = self.active_of(scope)?;
        let mut places = MAX_ACTIVE.saturating_sub(active.len());
        let wanted: HashMap<&str, Outcome> =
            selected.iter().map(|chosen| (chosen.key.as_str(), chosen.outcome)).collect();
        let import_id = crate::notes::new_note_id();
        let writer = Writer {
            cause: Cause::Import,
            import_id: Some(import_id.clone()),
            ..Writer::turn(None, None, true).by(person.clone())
        };
        let imported = Imported { by: person, at: self.now(), import_id: import_id.clone() };
        let mut done = Imports { import_id, added: 0, updated: 0, left_out: 0 };
        let mut batch = Batch::default();
        let mut ids = HashSet::new();
        for incoming in entries {
            let Some(seen) = wanted.get(incoming.key.as_str()) else { continue };
            let Judged { assessed, present } = self.judge(scope, incoming, &active, &mut places)?;
            // Two files with one id are two entries of which the first is written.
            let twice = incoming.id.as_ref().is_some_and(|id| !ids.insert(id.clone()));
            if assessed.outcome != *seen || !assessed.outcome.writes() || twice {
                done.left_out += 1;
                continue;
            }
            let entry = self.entry_of(scope, incoming, present.as_ref(), &imported);
            let (change, before) = match &present {
                Some(before) => (ChangeKind::Revised, before),
                None => (ChangeKind::Added, &entry),
            };
            let event = Event {
                title: entry.title.clone(),
                before: present.clone(),
                ..self.event(change, before, &writer)
            };
            batch.events.push(event);
            batch.writes.push(Write::put(entry.clone()));
            match present {
                Some(_) => done.updated += 1,
                None => done.added += 1,
            }
            active.retain(|known| known.id != entry.id);
            active.push(entry);
        }
        if !batch.writes.is_empty() {
            store.apply(&self.owner, &batch).map_err(failed)?;
        }
        Ok(done)
    }

    /// The entry that an import writes.
    fn entry_of(
        &self,
        scope: Scope,
        incoming: &Incoming,
        present: Option<&MemoryEntry>,
        imported: &Imported,
    ) -> MemoryEntry {
        let now = self.now();
        let exists = |source: &Source| {
            let probe = self.adapters.as_ref().map(|parts| parts.sources.probe(source));
            source.kind != SourceKind::Discussion || !matches!(probe, Some(Probe::Gone) | None)
        };
        // MEM-FR-ZFNQ.
        let sources = match scope {
            Scope::Author => Vec::new(),
            Scope::Project => {
                incoming.sources.iter().filter(|kept| exists(&kept.source)).cloned().collect()
            }
        };
        let talk = incoming
            .discussion_id
            .clone()
            .filter(|id| exists(&Source { kind: SourceKind::Discussion, reference: id.clone() }));
        let mut more = More {
            writer: Some(incoming.written.clone()),
            imported: Some(imported.clone()),
            ..incoming.more.clone()
        };
        // MEM-FR-RNVR: whatever the reader of the file did.
        let people = more.people.iter_mut().map(|person| &mut person.actor);
        let checks = more.checks.iter_mut().map(|check| &mut check.actor);
        let writer = more.writer.iter_mut().filter_map(|writer| writer.actor.as_mut());
        people.chain(checks).chain(writer).for_each(|actor| actor.claimed = true);
        // An id of the other scope names another entry.
        let id = incoming.id.clone().filter(|id| self.locate(id).is_err() || present.is_some());
        MemoryEntry {
            id: id.unwrap_or_else(crate::notes::new_note_id),
            scope,
            kind: incoming.kind,
            title: incoming.title.clone(),
            body: incoming.body.clone(),
            status: Status::Active,
            superseded_by: None,
            sources,
            discussion_id: talk,
            expires_at: match &incoming.expires_at {
                Some(end) => Some(end.clone()),
                None => self.end_of_kind(incoming.kind, None),
            },
            // MEM-FR-MCII: the pin of the present entry stays.
            pinned: present.map_or(incoming.pinned, |present| present.pinned),
            created_at: match present {
                Some(present) => present.created_at.clone(),
                None => incoming.created_at.clone().unwrap_or_else(|| now.clone()),
            },
            updated_at: now.clone(),
            confirmed_at: now.clone(),
            used_at: now,
            more,
        }
        .settled()
    }

    /// MEM-FR-IQFF. `by` is the person who undoes.
    pub fn undo_import(&self, import_id: &str, by: Option<Actor>) -> MemoryResult<Undone> {
        let _one = self.one_writer()?;
        let mut done = Undone::default();
        for scope in [Scope::Author, Scope::Project] {
            let Ok(store) = self.store(scope) else { continue };
            let events = store.events(&self.owner, EventsOf::Import(import_id)).map_err(failed)?;
            for event in events.into_iter().filter(|event| event.undoes.is_none()) {
                // A person who confirmed the entry later wants to keep it.
                let of_entry =
                    store.events(&self.owner, EventsOf::Entry(&event.entry_id)).map_err(failed)?;
                let is_last = of_entry.last().is_some_and(|last| last.id == event.id);
                if !is_last || !self.undoable(store, &event)? {
                    done.stayed += 1;
                    continue;
                }
                let writer = Writer {
                    undoes: Some(event.id.clone()),
                    import_id: event.import_id.clone(),
                    ..Writer::author().by(by.clone())
                };
                self.reverse(store, event, &writer, false)?;
                done.undone += 1;
            }
        }
        match done == Undone::default() {
            true => Err(MemoryError::NotFound),
            false => Ok(done),
        }
    }

    /// DRM-FR-XQGS: the active entries of each import with the ones that they are similar
    /// to, where there is one. The key is the id of the import, with its instant.
    pub fn similar_imports(&self) -> MemoryResult<Vec<SimilarImport>> {
        let mut found: Vec<SimilarImport> = Vec::new();
        for scope in [Scope::Author, Scope::Project] {
            let Ok(store) = self.store(scope) else { continue };
            for entry in store.list(&self.owner, Some(Status::Active)).map_err(failed)? {
                let Some(imported) = entry.more.imported.clone() else { continue };
                if self.read_mark(&format!("import:{}", imported.import_id))?.is_some() {
                    continue;
                }
                let mut near = store
                    .similar(&self.owner, &entry.title, &entry.body, MAX_SIMILAR + 1)
                    .map_err(failed)?;
                near.retain(|other| other.id != entry.id);
                if near.is_empty() {
                    continue;
                }
                let pair = (entry, near);
                match found.iter_mut().find(|known| known.import_id == imported.import_id) {
                    Some(known) => known.pairs.push(pair),
                    None => found.push(SimilarImport {
                        import_id: imported.import_id,
                        at: imported.at,
                        pairs: vec![pair],
                    }),
                }
            }
        }
        Ok(found)
    }
}

/// DRM-FR-XQGS.
#[derive(Clone, Debug, PartialEq)]
pub struct SimilarImport {
    pub import_id: String,
    pub at: String,
    pub pairs: Vec<(MemoryEntry, Vec<MemoryEntry>)>,
}
