//! How an entry comes and changes (MEM-FR-BMZB to MEM-FR-ZZDG, MEM-FR-PIPK), and who
//! stands behind it (MEM-FR-VPLM to MEM-FR-LXRF).

use super::*;

impl AgentMemory {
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
        for source in draft.sources.iter().filter(|s| s.kind == SourceKind::Url) {
            check_address(&source.reference)?;
        }
        draft.tags = checked_tags(draft.tags)?;
        draft.expires_at = draft.expires_at.map(end_of).transpose()?;
        draft.check_at = draft.check_at.map(start_of).transpose()?;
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
        let _one = self.writes(writer)?;
        let store = self.store(scope)?;
        self.tidy_held(store)?;
        let active = store.list(&self.owner, Some(Status::Active)).map_err(failed)?;
        let mut replaced = Vec::new();
        for id in replaces {
            let entry = active.iter().find(|e| e.id == *id).ok_or(MemoryError::NotFound)?;
            if !replaced.contains(entry) {
                replaced.push(entry.clone());
            }
        }
        self.check_new(scope, &draft, &replaced, writer)?;
        if writer.cause == Cause::Dream {
            self.check_not_taken_back(store, &draft, &replaced)?;
        }
        let equal = active.iter().find(|e| {
            text::same_text(&e.title, &draft.title) && text::same_text(&e.body, &draft.body)
        });
        if let Some(entry) = equal.filter(|e| !replaces.contains(&e.id)) {
            let check_at = draft.check_at.clone().or(entry.more.check_at.clone());
            // MEM-FR-WSUU: a person who says it again is one of its people.
            let people = self.people_of(&draft, &replaced, writer)?;
            return self.confirm_held(&entry.id, check_at, people, writer).map(Remembered::Already);
        }
        let mut similar =
            store.similar(&self.owner, &draft.title, &draft.body, active.len()).map_err(failed)?;
        similar.retain(|e| !replaces.contains(&e.id) && !keeps.contains(&e.id));
        if !similar.is_empty() {
            similar.truncate(MAX_SIMILAR);
            return Ok(Remembered::SimilarExists(similar));
        }
        let now = self.now();
        let people = self.people_of(&draft, &replaced, writer)?;
        let mut more = More {
            tags: draft.tags,
            check_at: draft.check_at,
            people,
            writer: Some(Written { actor: self.actor_of(writer), at: now.clone() }),
            ..More::default()
        };
        if writer.cause == Cause::Author {
            // MEM-FR-UNID.
            more.add_check(self.actor_of(writer), &now);
        }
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
            expires_at: self.end_of_kind(draft.kind, draft.expires_at),
            pinned: false,
            created_at: now.clone(),
            updated_at: now.clone(),
            confirmed_at: now.clone(),
            used_at: now.clone(),
            more,
        };
        let mut batch = Batch::default();
        if active.len() - replaced.len() >= MAX_ACTIVE {
            let oldest = active
                .iter()
                .filter(|e| {
                    let stays = matches!(e.kind, Kind::Preference | Kind::Practice);
                    !e.pinned && !stays && !replaced.contains(e)
                })
                .min_by(|a, b| a.used_at.cmp(&b.used_at))
                .ok_or(MemoryError::Full)?;
            self.leave(&mut batch, oldest, Status::Retired, None, writer);
        }
        for old in &replaced {
            self.leave(&mut batch, old, Status::Superseded, Some(&entry.id), writer);
        }
        batch.events.push(Event { before: None, ..self.event(ChangeKind::Added, &entry, writer) });
        batch.writes.push(Write::put(entry.clone()));
        store.apply(&self.owner, &batch).map_err(failed)?;
        Ok(Remembered::Added(entry))
    }

    /// Put the end of an active entry in `batch`.
    pub(super) fn leave(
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
    pub(super) fn put(
        &self,
        store: &Arc<dyn MemoryStore>,
        change: ChangeKind,
        before: &MemoryEntry,
        after: MemoryEntry,
        writer: &Writer,
    ) -> MemoryResult<MemoryEntry> {
        let event = Event { title: after.title.clone(), ..self.event(change, before, writer) };
        let batch = Batch { writes: vec![Write::put(after.clone())], events: vec![event] };
        store.apply(&self.owner, &batch).map_err(failed)?;
        Ok(after)
    }

    /// MEM-FR-LMVB.
    pub fn revise(&self, id: &str, change: Revision, writer: &Writer) -> MemoryResult<MemoryEntry> {
        let _one = self.writes(writer)?;
        let (store, before) = self.active(id)?;
        let keep = || before.sources.iter().map(|kept| kept.source.clone()).collect();
        let draft = self.checked(Draft {
            kind: change.kind.unwrap_or(before.kind),
            title: change.title.unwrap_or_else(|| before.title.clone()),
            body: change.body.unwrap_or_else(|| before.body.clone()),
            sources: change.sources.unwrap_or_else(keep),
            expires_at: change.expires_at.unwrap_or_else(|| before.expires_at.clone()),
            tags: change.tags.unwrap_or_else(|| before.more.tags.clone()),
            check_at: change.check_at.unwrap_or_else(|| before.more.check_at.clone()),
        })?;
        check_scope(draft.kind, before.scope)?;
        let now = self.now();
        let mut more = More { tags: draft.tags, check_at: draft.check_at, ..before.more.clone() };
        // MEM-FR-DIZR.
        let says = |e: &MemoryEntry| (e.kind, e.title.clone(), e.body.clone());
        if says(&before) != (draft.kind, draft.title.clone(), draft.body.clone()) {
            more.writer = Some(Written { actor: self.actor_of(writer), at: now.clone() });
        }
        if writer.cause == Cause::Author {
            more.add_check(self.actor_of(writer), &now);
        }
        let after = MemoryEntry {
            kind: draft.kind,
            title: draft.title,
            body: draft.body,
            sources: self.kept(before.scope, draft.sources)?,
            expires_at: draft.expires_at,
            updated_at: now,
            more,
            ..before.clone()
        }
        .settled();
        self.put(store, ChangeKind::Revised, &before, after, writer)
    }

    /// MEM-FR-PIPK. A confirmation with no new check date ends the present one.
    pub fn confirm(
        &self,
        id: &str,
        check_at: Option<String>,
        writer: &Writer,
    ) -> MemoryResult<MemoryEntry> {
        let check_at = check_at.map(start_of).transpose()?;
        let _one = self.writes(writer)?;
        if writer.cause == Cause::Dream {
            self.check_known(&self.active(id)?.1, writer)?;
        }
        self.confirm_held(id, check_at, Vec::new(), writer)
    }

    fn confirm_held(
        &self,
        id: &str,
        check_at: Option<String>,
        people: Vec<Person>,
        writer: &Writer,
    ) -> MemoryResult<MemoryEntry> {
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
        let expires_at = self.end_of_kind(before.kind, before.expires_at.clone());
        let mut more = More { check_at, ..before.more.clone() };
        more.add_people(people);
        more.add_check(self.actor_of(writer), &self.now());
        let after = MemoryEntry { sources, expires_at, more, ..before.clone() }.settled();
        self.put(store, ChangeKind::Confirmed, &before, after, writer)
    }

    /// MEM-FR-HKGQ: who makes the change.
    pub(super) fn actor_of(&self, writer: &Writer) -> Option<Actor> {
        writer.actor.clone().or_else(|| match writer.cause {
            Cause::Agent | Cause::Dream | Cause::Review => {
                Some(Actor::agent(&self.owner, DEFAULT_AGENT_NICKNAME, None))
            }
            Cause::Application | Cause::Expired => Some(Actor::application()),
            // ACI-FR-HRKN.
            Cause::Author | Cause::Import => None,
        })
    }

    /// MEM-FR-WSUU, MEM-FR-NEAS: the persons whose words or decision a new entry
    /// rests on.
    fn people_of(
        &self,
        draft: &Draft,
        replaced: &[MemoryEntry],
        writer: &Writer,
    ) -> MemoryResult<Vec<Person>> {
        let mut found = More::default();
        match &writer.basis {
            Some(basis) if basis.kind == BasisKind::Entries => {
                found.add_people(replaced.iter().flat_map(|e| e.more.people.clone()));
            }
            Some(basis) => {
                let evidence = self.parts()?.evidence.as_ref();
                let said = evidence.and_then(|evidence| evidence.said(basis));
                found.add_people(said.and_then(|said| {
                    let decided = basis.kind == BasisKind::Decision;
                    let decision_id = decided.then(|| basis.reference.trim().to_string());
                    let (at, comment_id) = (said.at, said.comment_id);
                    Some(Person { actor: said.person?, at, comment_id, decision_id })
                }));
            }
            // The person who asked did not say what the agent found out.
            None if draft.kind == Kind::Fact => {}
            None => found.add_people(writer.people.clone()),
        }
        Ok(found.people)
    }

    /// The pin of the author (MEM-FR-FKIM). It changes no text, so it makes no
    /// event that a discussion shows.
    pub fn pin(&self, id: &str, pinned: bool) -> MemoryResult<MemoryEntry> {
        let _one = self.one_writer()?;
        let (store, before) = self.active(id)?;
        let after = MemoryEntry { pinned, ..before };
        let batch = Batch { writes: vec![Write::put(after.clone())], events: Vec::new() };
        store.apply(&self.owner, &batch).map_err(failed)?;
        Ok(after)
    }
}

/// MEM-FR-TNXU.
pub(super) fn check_scope(kind: Kind, scope: Scope) -> MemoryResult<()> {
    match kind == Kind::Observation && scope == Scope::Author {
        true => Err(MemoryError::Invalid("An observation has the scope `project`.")),
        false => Ok(()),
    }
}

/// MEM-FR-ONYW, MEM-FR-ZSLS.
pub(super) fn check_text(title: &str, body: &str) -> MemoryResult<()> {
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

/// MEM-FR-ZHQI: a page of the web, with no name and no password in its address.
pub(super) fn check_address(address: &str) -> MemoryResult<()> {
    const BAD: MemoryError = MemoryError::Invalid(
        "The `ref` of a `url` is the whole address of a web page, such as `https://example.com/a`, with no user name and no password.",
    );
    let known = url::Url::parse(address.trim()).map_err(|_| BAD)?;
    let is_page = matches!(known.scheme(), "http" | "https") && known.has_host();
    let is_open = known.username().is_empty() && known.password().is_none();
    match is_page && is_open && address.chars().count() <= MAX_ADDRESS_CHARS {
        true if text::looks_like_credential(address) => Err(MemoryError::Secret),
        true => Ok(()),
        false => Err(BAD),
    }
}

/// MEM-FR-ONYW: each tag one time.
pub(super) fn checked_tags(tags: Vec<String>) -> MemoryResult<Vec<String>> {
    let mut kept: Vec<String> = Vec::new();
    for tag in tags {
        let tag = tag.trim().to_string();
        if !(1..=MAX_TAG_CHARS).contains(&tag.chars().count()) {
            return Err(MemoryError::Invalid("A tag has 1 to 40 characters."));
        }
        if text::looks_like_credential(&tag) {
            return Err(MemoryError::Secret);
        }
        if !kept.iter().any(|known| known.eq_ignore_ascii_case(&tag)) {
            kept.push(tag);
        }
    }
    match kept.len() > MAX_TAGS {
        true => Err(MemoryError::Invalid("An entry has at most 5 tags.")),
        false => Ok(kept),
    }
}

/// An end date: a day, which ends with that day, or an instant in UTC.
fn end_of(date: String) -> MemoryResult<String> {
    instant_of(date, "T23:59:59Z")
}

/// MEM-FR-WZXS: a check date, from the start of its day on.
fn start_of(date: String) -> MemoryResult<String> {
    instant_of(date, "T00:00:00Z")
}

fn instant_of(date: String, time: &str) -> MemoryResult<String> {
    const BAD: MemoryError = MemoryError::Invalid(
        "`expires_at` and `check_at` are a date such as `2027-01-31`, or an instant in UTC.",
    );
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
        (true, "") => Ok(format!("{day}{time}")),
        (true, rest) if rest.starts_with('T') && rest.ends_with('Z') && rest.len() >= 10 => {
            Ok(date.to_string())
        }
        _ => Err(BAD),
    }
}
