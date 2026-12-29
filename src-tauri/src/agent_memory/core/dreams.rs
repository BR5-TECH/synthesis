//! What a dream may change (DRM-FR-RHLV to DRM-FR-EFKR), its records, and the
//! observations of the application (MEM-FR-TNXU, MEM-FR-POCI).

use super::*;

/// MEM-FR-TNXU.
const OBSERVATION_DAYS: i64 = 60;
/// MEM-FR-POCI.
const MAX_OBSERVATIONS: usize = 100;
/// DRM-FR-RHLV.
const REASON_CHARS: usize = 300;
/// DRM-FR-QRWE: the part of the words of a merged entry that must be old, of 100.
const OLD_WORDS: usize = 75;
/// DRM-FR-CCSJ.
const KEPT_DREAMS: usize = 200;

const NEEDS_A_BASIS: &str = "A change needs a `reason` and a `basis`.";
const FALSE_BASIS: &str = "The basis does not hold. For `author_words`, give the id of the discussion in `ref`, and in `words` a part of a comment of the author there, copied character for character. For `decision` and `outcome`, give an id that the material names.";
const NEEDS_THE_AUTHOR: &str = "A preference, a decision, and a practice rest on words of the author, on a decision, or on the result of an action. A document is not enough. Use one of these, or save a `fact`.";
const NEEDS_A_SOURCE: &str =
    "With the basis `source`, the entry must name that source, and the source must exist.";
const NO_REPLACED: &str =
    "The basis `entries` needs an entry in `replaces`: the new one rests on what those rest on.";
const WHOSE_WORDS: &str = "The entry that you replace rests on the words of another person, so say what the new one rests on. Use the basis `author_words` with the words that change it, or `entries` where the same words still carry it.";
const NO_MERGE: &str = "The basis `entries` is for a merge: `replaces` names two entries or more of one kind, and the new entry has that kind and says what they say, in their words.";

impl AgentMemory {
    /// MEM-FR-TNXU: the end date of an entry of this kind that is true now.
    pub(super) fn end_of_kind(&self, kind: Kind, given: Option<String>) -> Option<String> {
        match kind {
            Kind::Observation => Some(self.days_ago(-OBSERVATION_DAYS)),
            _ => given,
        }
    }

    /// The reason and the basis of a change of a dream, where both are there.
    fn why<'a>(&self, writer: &'a Writer) -> MemoryResult<&'a Basis> {
        let reason = writer.reason.as_deref().map(str::trim).unwrap_or_default();
        let Some(basis) = writer.basis.as_ref().filter(|_| !reason.is_empty()) else {
            return Err(MemoryError::NoEvidence(NEEDS_A_BASIS));
        };
        if reason.chars().count() > REASON_CHARS {
            return Err(MemoryError::Invalid("A reason has at most 300 characters."));
        }
        if [reason, &basis.words].into_iter().any(text::looks_like_credential) {
            return Err(MemoryError::Secret);
        }
        Ok(basis)
    }

    /// MEM-FR-SKXA: the words, the decision, or the result that a basis names.
    fn proves(&self, basis: &Basis) -> MemoryResult<()> {
        let evidence = self.parts()?.evidence.as_ref();
        let Some(said) = evidence.and_then(|evidence| evidence.said(basis)) else {
            return Err(MemoryError::NoEvidence(FALSE_BASIS));
        };
        // DRM-FR-ZHFK.
        let mut from = vec![basis.reference.trim()];
        from.extend(said.discussion_id.as_deref());
        match self.erased_at(&from)?.is_some_and(|erased| said.at <= erased) {
            true => Err(MemoryError::Kept),
            false => Ok(()),
        }
    }

    /// DRM-FR-EEUX: nobody can tell if a web page exists, so it is no evidence.
    fn exists(&self, source: &Source) -> bool {
        self.parts().is_ok_and(|parts| matches!(parts.sources.probe(source), Probe::Is(_)))
    }

    /// Whether this writer may write this new entry, on what it says that it rests on.
    pub(super) fn check_new(
        &self,
        scope: Scope,
        draft: &Draft,
        replaced: &[MemoryEntry],
        writer: &Writer,
    ) -> MemoryResult<()> {
        check_scope(draft.kind, scope)?;
        if writer.cause == Cause::Agent && draft.kind == Kind::Observation {
            // MRT-FR-ENXA.
            return Err(MemoryError::Invalid(
                "The application writes the observations. Save a `fact`, or save nothing.",
            ));
        }
        if writer.cause != Cause::Dream {
            // MEM-FR-WSUU: a turn needs no basis, and a false one is refused.
            if writer.cause != Cause::Agent {
                return Ok(());
            }
            return match &writer.basis {
                Some(basis) if basis.kind == BasisKind::Entries => match replaced.is_empty() {
                    true => Err(MemoryError::NoEvidence(NO_REPLACED)),
                    false => Ok(()),
                },
                Some(basis) => self.proves(basis),
                // MEM-FR-NRTW.
                None if draft.kind != Kind::Fact && has_others(replaced, &writer.people) => {
                    Err(MemoryError::NoEvidence(WHOSE_WORDS))
                }
                None => Ok(()),
            };
        }
        let basis = self.why(writer)?;
        let is_rule =
            |kind: Kind| matches!(kind, Kind::Preference | Kind::Decision | Kind::Practice);
        match basis.kind {
            BasisKind::AuthorWords | BasisKind::Decision | BasisKind::Outcome => self.proves(basis),
            BasisKind::Source => {
                let names = |s: &Source| s.reference == basis.reference;
                if is_rule(draft.kind) {
                    return Err(MemoryError::NoEvidence(NEEDS_THE_AUTHOR));
                }
                let Some(source) = draft.sources.iter().find(|s| names(s) && self.exists(s)) else {
                    return Err(MemoryError::NoEvidence(NEEDS_A_SOURCE));
                };
                // DRM-FR-ZHFK: such a talk can still tell what was erased.
                if source.kind == SourceKind::Discussion
                    && self.erased_at(&[&source.reference])?.is_some()
                {
                    return Err(MemoryError::Kept);
                }
                // A document ends a rule only where the rule rests on that document.
                let rests_on = |e: &MemoryEntry| e.sources.iter().any(|kept| names(&kept.source));
                match replaced.iter().all(|e| !is_rule(e.kind) || rests_on(e)) {
                    true => Ok(()),
                    false => Err(MemoryError::NoEvidence(NEEDS_THE_AUTHOR)),
                }
            }
            BasisKind::Entries => match is_merge(draft, replaced) {
                true => Ok(()),
                false => Err(MemoryError::NoEvidence(NO_MERGE)),
            },
        }
    }

    /// DRM-FR-EFKR: whether the author took back this entry, or an end of one that
    /// it replaces.
    pub(super) fn check_not_taken_back(
        &self,
        store: &Arc<dyn MemoryStore>,
        draft: &Draft,
        replaced: &[MemoryEntry],
    ) -> MemoryResult<()> {
        // The author took it back, in whichever scope it stood.
        let taken = self.taken_back()?;
        let similar =
            |t: &TakenBack| text::says_again((&draft.title, &draft.body), (&t.title, &t.body));
        if taken.iter().any(similar) {
            return Err(MemoryError::Kept);
        }
        replaced.iter().try_for_each(|entry| self.check_kept(store, entry))
    }

    /// DRM-FR-EFKR: whether a dream can end this entry.
    pub(super) fn check_kept(
        &self,
        store: &Arc<dyn MemoryStore>,
        entry: &MemoryEntry,
    ) -> MemoryResult<()> {
        if entry.pinned {
            return Err(MemoryError::Kept);
        }
        let of_entry = store.events(&self.owner, EventsOf::Entry(&entry.id)).map_err(failed)?;
        for undone in of_entry.iter().filter_map(|e| e.undoes.as_deref()) {
            let change = store.event(&self.owner, undone).map_err(failed)?.map(|e| e.change);
            if change != Some(ChangeKind::Revised) {
                return Err(MemoryError::Kept);
            }
        }
        Ok(())
    }

    /// DRM-FR-RNKW: the basis of the retirement or of the confirmation of `entry`.
    pub(super) fn check_known(&self, entry: &MemoryEntry, writer: &Writer) -> MemoryResult<()> {
        let basis = self.why(writer)?;
        match basis.kind {
            BasisKind::AuthorWords | BasisKind::Decision | BasisKind::Outcome => self.proves(basis),
            BasisKind::Source => {
                match entry.sources.iter().any(|kept| kept.source.reference == basis.reference) {
                    true => Ok(()),
                    false => Err(MemoryError::NoEvidence(NEEDS_A_SOURCE)),
                }
            }
            BasisKind::Entries => Err(MemoryError::NoEvidence(NO_MERGE)),
        }
    }

    /// MEM-FR-POCI: write one observation of the application.
    pub fn observe(&self, draft: Draft, basis: Basis) -> MemoryResult<MemoryEntry> {
        let writer = Writer {
            cause: Cause::Application,
            basis: Some(basis),
            ..Writer::turn(None, None, true)
        };
        let store = self.store(Scope::Project)?;
        let mut active = store.list(&self.owner, Some(Status::Active)).map_err(failed)?;
        active.retain(|e| e.kind == Kind::Observation);
        if active.len() >= MAX_OBSERVATIONS {
            if let Some(oldest) = active.iter().min_by(|a, b| a.confirmed_at.cmp(&b.confirmed_at)) {
                self.retire(&oldest.id, RetireReason::Outdated, &writer)?;
            }
        }
        // What happened two times is two observations.
        let mut keeps: Vec<String> = Vec::new();
        loop {
            match self.remember(Scope::Project, draft.clone(), &[], &keeps, &writer)? {
                Remembered::Added(entry) | Remembered::Already(entry) => return Ok(entry),
                Remembered::SimilarExists(similar) => {
                    keeps.extend(similar.into_iter().map(|e| e.id));
                }
            }
        }
    }

    // -- What the author took back -----------------------------------------

    /// DRM-FR-NUDI: of both scopes.
    pub fn taken_back(&self) -> MemoryResult<Vec<TakenBack>> {
        let mut all = Vec::new();
        for scope in [Scope::Author, Scope::Project] {
            if let Ok(store) = self.store(scope) {
                all.extend(store.taken_back(&self.owner).map_err(failed)?);
            }
        }
        Ok(all)
    }

    /// MEM-FR-YAFS: an erase reaches also what the author took back before, and the
    /// agenda, which can tell the same.
    pub(super) fn forget_taken_back(&self, gone: &[&MemoryEntry]) -> MemoryResult<()> {
        for scope in [Scope::Author, Scope::Project] {
            let Ok(store) = self.store(scope) else { continue };
            let tells = |t: &TakenBack| {
                gone.iter().any(|e| text::says_again((&t.title, &t.body), (&e.title, &e.body)))
            };
            let mut taken = store.taken_back(&self.owner).map_err(failed)?;
            taken.retain(tells);
            self.drop_taken_back(store, taken)?;
        }
        self.clear_agenda()
    }

    pub(super) fn forget_all_taken_back(&self, store: &Arc<dyn MemoryStore>) -> MemoryResult<()> {
        let taken = store.taken_back(&self.owner).map_err(failed)?;
        self.drop_taken_back(store, taken)?;
        self.clear_agenda()
    }

    /// MEM-FR-OJAL: the author wants this entry again.
    pub(super) fn end_taken_back(
        &self,
        store: &Arc<dyn MemoryStore>,
        entry: &MemoryEntry,
    ) -> MemoryResult<()> {
        let mut taken = store.taken_back(&self.owner).map_err(failed)?;
        taken.retain(|t| (&t.title, &t.body) == (&entry.title, &entry.body));
        self.drop_taken_back(store, taken)
    }

    fn drop_taken_back(
        &self,
        store: &Arc<dyn MemoryStore>,
        taken: Vec<TakenBack>,
    ) -> MemoryResult<()> {
        if taken.is_empty() {
            return Ok(());
        }
        let writes = taken.into_iter().map(Write::ForgetTakenBack).collect();
        store.apply(&self.owner, &Batch { writes, events: Vec::new() }).map_err(failed)
    }

    fn clear_agenda(&self) -> MemoryResult<()> {
        let Ok(store) = self.store(Scope::Project) else { return Ok(()) };
        let plan = store.dream_plan(&self.owner).map_err(failed)?;
        if plan.agenda.is_empty() {
            return Ok(());
        }
        let plan = DreamPlan { agenda: String::new(), ..plan };
        store.set_dream_plan(&self.owner, &plan).map_err(failed)
    }

    // -- The records of the dreams -----------------------------------------

    pub fn dream_plan(&self) -> MemoryResult<DreamPlan> {
        self.store(Scope::Project)?.dream_plan(&self.owner).map_err(failed)
    }

    /// DRM-FR-KAYU: up to where the agent went over the material `key`.
    pub fn read_mark(&self, key: &str) -> MemoryResult<Option<String>> {
        self.store(Scope::Project)?.read_mark(&self.owner, key).map_err(failed)
    }

    /// DRM-FR-KAYU, DRM-FR-CCSJ: the end of a dream. The marks come first, so a dream
    /// that ends here leaves no material that it went over.
    pub fn end_dream(
        &self,
        record: &DreamRecord,
        read: &[(String, String)],
        plan: &DreamPlan,
        stopped: &AtomicBool,
    ) -> MemoryResult<()> {
        let _one = self.one_writer()?;
        let store = self.store(Scope::Project)?;
        // MEM-FR-YAFS: the author can have erased the agenda after the dream read it.
        let mut plan = plan.clone();
        if record.outcome != DreamOutcome::Done || stopped.load(Ordering::SeqCst) {
            plan.agenda = store.dream_plan(&self.owner).map_err(failed)?.agenda;
        }
        if !read.is_empty() {
            store.set_read_marks(&self.owner, read).map_err(failed)?;
        }
        store.add_dream(&self.owner, record, KEPT_DREAMS).map_err(failed)?;
        store.set_dream_plan(&self.owner, &plan).map_err(failed)
    }

    /// DRM-FR-BNAN: the input tokens of the dreams that ended on the day of now.
    pub fn dreamed_today(&self) -> MemoryResult<u64> {
        let now = self.now();
        let dreams = self.store(Scope::Project)?.dreams(&self.owner).map_err(failed)?;
        let today = dreams.iter().filter(|d| d.ended_at.get(..10) == now.get(..10));
        Ok(today.map(|d| d.input_tokens).sum())
    }

    pub fn changes_of_dream(&self, dream_id: &str) -> MemoryResult<Vec<MemoryEvent>> {
        self.changes(EventsOf::Dream(dream_id))
    }

    /// DRM-FR-SMYA: the newest dreams that changed something.
    pub fn dreams(&self, limit: usize) -> MemoryResult<Vec<Dream>> {
        let mut out = Vec::new();
        if !self.is_on() {
            return Ok(out);
        }
        for record in self.store(Scope::Project)?.dreams(&self.owner).map_err(failed)? {
            if out.len() == limit {
                break;
            }
            let changes = self.changes_of_dream(&record.id)?;
            if !changes.is_empty() {
                out.push(Dream { record, changes });
            }
        }
        Ok(out)
    }
}

/// MEM-FR-NRTW: whether an entry that is replaced rests on somebody else than the people
/// who talk now.
fn has_others(replaced: &[MemoryEntry], heard: &[Person]) -> bool {
    let talks = |person: &Person| heard.iter().any(|now| now.actor.is_same(&person.actor));
    replaced.iter().flat_map(|entry| &entry.more.people).any(|person| !talks(person))
}

/// DRM-FR-QRWE.
fn is_merge(draft: &Draft, replaced: &[MemoryEntry]) -> bool {
    let words = |title: &str, body: &str| text::words(&format!("{title} {body}"));
    let new = words(&draft.title, &draft.body);
    let old: std::collections::BTreeSet<String> =
        replaced.iter().flat_map(|e| words(&e.title, &e.body)).collect();
    let kept = new.intersection(&old).count();
    replaced.len() >= 2
        && replaced.iter().all(|e| e.kind == draft.kind)
        && kept * 100 >= new.len() * OLD_WORDS
}
