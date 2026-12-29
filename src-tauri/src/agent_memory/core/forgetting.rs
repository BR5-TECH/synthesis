//! How an entry ends: it is retired, or it is erased for good (MEM-FR-RPDQ, MEM-FR-RDYM,
//! MEM-FR-BVEE), and what no dream can bring back after that (DRM-FR-ZHFK).

use super::*;

/// The talks of an erase of a whole scope.
const EVERY_TALK: &str = "*";

/// DRM-FR-ZHFK: the key of the instant of an erase. It holds an id and no text.
fn erased_key(reference: &str) -> String {
    format!("erased:{}", reference.trim())
}

impl AgentMemory {
    /// MEM-FR-RPDQ.
    pub fn retire(
        &self,
        id: &str,
        _reason: RetireReason,
        writer: &Writer,
    ) -> MemoryResult<MemoryEntry> {
        let _one = self.writes(writer)?;
        let (store, before) = self.active(id)?;
        if writer.cause == Cause::Dream {
            self.check_kept(store, &before)?;
            self.check_known(&before, writer)?;
        }
        let after =
            MemoryEntry { status: Status::Retired, updated_at: self.now(), ..before.clone() };
        let after = self.put(store, ChangeKind::Retired, &before, after, writer)?;
        // MEM-FR-OJAL: a dream reads the same talk later, and must not save it again.
        if writer.cause == Cause::Author {
            let (title, body) = (before.title, before.body);
            let taken = Write::TakeBack(TakenBack { at: self.now(), title, body });
            let batch = Batch { writes: vec![taken], events: Vec::new() };
            store.apply(&self.owner, &batch).map_err(failed)?;
        }
        Ok(after)
    }

    /// MEM-FR-RDYM, MEM-FR-BVEE. Answers with the scope of the entry.
    pub fn erase(&self, id: &str, writer: &Writer) -> MemoryResult<Scope> {
        let _one = self.writes(writer)?;
        let (store, entry) = self.locate(id)?;
        let every = store.list(&self.owner, None).map_err(failed)?;
        let mut ids = vec![entry.id.clone()];
        let mut at = 0;
        while at < ids.len() {
            let older = every.iter().filter(|e| e.superseded_by.as_ref() == Some(&ids[at]));
            let older: Vec<String> = older.map(|e| e.id.clone()).collect();
            ids.extend(older.into_iter().filter(|id| !ids.contains(id)).collect::<Vec<_>>());
            at += 1;
        }
        let gone: Vec<&MemoryEntry> = every.iter().filter(|e| ids.contains(&e.id)).collect();
        self.close_talks_of(store, &gone, writer)?;
        self.erase_episodes_about(&gone)?;
        self.forget_taken_back(&gone)?;
        self.erase_all(store, ids, writer)?;
        Ok(entry.scope)
    }

    /// MEM-FR-RDYM: the record of recent work goes to later discussions too, so it
    /// loses what tells the same as an erased entry.
    fn erase_episodes_about(&self, gone: &[&MemoryEntry]) -> MemoryResult<()> {
        let Ok(project) = self.store(Scope::Project) else { return Ok(()) };
        for episode in project.recent_episodes(&self.owner, KEPT_EPISODES).map_err(failed)? {
            let tells = |entry: &&MemoryEntry| {
                text::same_subject((&entry.title, &entry.body), (&episode.request, &episode.answer))
            };
            if gone.iter().any(tells) {
                project.erase_episode(&self.owner, &episode).map_err(failed)?;
            }
        }
        Ok(())
    }

    pub(super) fn erase_all(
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
            actor: self.actor_of(writer),
            import_id: writer.import_id.clone(),
            undoes: writer.undoes.clone(),
            dream_id: writer.dream_id.clone(),
            reason: None,
            basis: None,
            kind: None,
        };
        let events = ids.iter().map(event).collect();
        let writes = ids.into_iter().map(Write::Erase).collect();
        store.apply(&self.owner, &Batch { writes, events }).map_err(failed)
    }

    /// The whole of a scope, and for a project its episodes too.
    pub fn erase_scope(&self, scope: Scope, writer: &Writer) -> MemoryResult<()> {
        let _one = self.writes(writer)?;
        let store = self.store(scope)?;
        let ids =
            store.list(&self.owner, None).map_err(failed)?.into_iter().map(|e| e.id).collect();
        let every_talk = [(erased_key(EVERY_TALK), self.now())];
        store.set_read_marks(&self.owner, &every_talk).map_err(failed)?;
        self.erase_all(store, ids, writer)?;
        self.forget_all_taken_back(store)?;
        store.erase_episodes(&self.owner, None).map_err(failed)
    }

    /// DRM-FR-ZHFK: from now on, no dream uses what was said or decided before in the
    /// places that these entries came from, and in the one that asked for the erase.
    fn close_talks_of(
        &self,
        store: &Arc<dyn MemoryStore>,
        gone: &[&MemoryEntry],
        writer: &Writer,
    ) -> MemoryResult<()> {
        let mut from: Vec<String> = writer.discussion_id.iter().cloned().collect();
        for entry in gone {
            from.extend(entry.discussion_id.clone());
            let of_entry = store.events(&self.owner, EventsOf::Entry(&entry.id)).map_err(failed)?;
            for event in of_entry {
                from.extend(event.discussion_id);
                let basis = event.basis.filter(|b| {
                    matches!(
                        b.kind,
                        BasisKind::AuthorWords | BasisKind::Decision | BasisKind::Outcome
                    )
                });
                from.extend(basis.map(|b| b.reference.trim().to_string()));
            }
        }
        from.sort();
        from.dedup();
        let marks: Vec<_> = from.iter().map(|id| (erased_key(id), self.now())).collect();
        if marks.is_empty() {
            return Ok(());
        }
        store.set_read_marks(&self.owner, &marks).map_err(failed)
    }

    /// DRM-FR-ZHFK: the last erase of an entry that came from one of these discussions or
    /// decisions. What stands there up to this instant is not for a dream.
    pub fn erased_at(&self, references: &[&str]) -> MemoryResult<Option<String>> {
        let mut last = None;
        for scope in [Scope::Author, Scope::Project] {
            let Ok(store) = self.store(scope) else { continue };
            for reference in references.iter().chain(&[EVERY_TALK]) {
                let at = store.read_mark(&self.owner, &erased_key(reference)).map_err(failed)?;
                last = last.max(at);
            }
        }
        Ok(last)
    }
}
