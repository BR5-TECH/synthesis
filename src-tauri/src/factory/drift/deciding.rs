//! The answers of the author: `decide_drift` (DRF-FR-OKNP to DRF-FR-JBVR),
//! `question_drift` (DRF-FR-AQZK), and `undo_drift` (DRF-FR-KNXC). Only the surface of
//! the author calls them (DRF-FR-ULOI).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Runtime};

use super::hld_edits::{self, compose, compose_undo, fits_without, places, HldFiles, Texts};
use super::model::{
    Act, Answer, Difference, DifferenceState as State, DriftCheck, DriftFile, Kind, StoredCheck,
    WrittenEdit,
};
use super::{
    emit_changed, load, run_states, unknown_check, unknown_difference, update, ERR_ALREADY_PLANNED,
    ERR_DIFFERENCE_CHANGED, ERR_TEXT_CHANGED,
};
use crate::conversation::{
    record_author_decision, record_undo, Decided, DecisionKind, DecisionSubject, Place, SubjectKind,
};
use crate::factory::inbox::accept::AcceptResult;
use crate::factory::orchestrator::oplog::Op;
use crate::factory::orchestrator::store::{home, lock_for, FactoryHome};
use crate::factory::settings::project_root;
use crate::factory::FactoryError;
use crate::logging::{LogBuffer, LogSink};

/// CTL-FR-YLZL: the longest reason that a kept difference holds.
const MAX_REASON: usize = 1_000;

/// DRF-FR-OKNP: the answer of the author to one difference.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GivenAnswer {
    Design,
    Built,
    Keep,
    Later,
}

impl GivenAnswer {
    fn as_str(self) -> &'static str {
        match self {
            Self::Design => "design",
            Self::Built => "built",
            Self::Keep => "keep",
            Self::Later => "later",
        }
    }
}

/// DRF contract surface: one entry of `answers`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DriftAnswer {
    pub id: String,
    pub answer: GivenAnswer,
    pub basis: String,
    #[serde(default)]
    pub reason: Option<String>,
}

/// DRF-FR-OKNP, DRF-FR-KNXC: the result of one entry.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DriftResult {
    pub id: String,
    pub result: AcceptResult,
    pub error: Option<FactoryError>,
}

type Outcomes = Vec<(String, Result<(), FactoryError>)>;

fn results(outcomes: Outcomes) -> Vec<DriftResult> {
    let result = |done: &Result<(), _>| match done {
        Ok(()) => AcceptResult::Applied,
        Err(_) => AcceptResult::Refused,
    };
    let one = |(id, done): (String, Result<(), _>)| DriftResult {
        id,
        result: result(&done),
        error: done.err(),
    };
    outcomes.into_iter().map(one).collect()
}

/// One act on the differences of a project at a time: it reads the check, writes the
/// HLD, and then writes the check.
pub(super) fn act_lock(home: &FactoryHome) -> Arc<Mutex<()>> {
    lock_for(&format!("{}\0drift-act", home.project_key))
}

fn difference_changed() -> FactoryError {
    FactoryError::new(ERR_DIFFERENCE_CHANGED, "This difference changed. Read it again.")
}

fn already_planned() -> FactoryError {
    FactoryError::new(ERR_ALREADY_PLANNED, "The work of this difference is planned already.")
}

/// DRF-FR-ODFD: the open difference that an entry names, as the author saw it.
pub(super) fn open_difference<'a>(
    check: &'a StoredCheck,
    id: &str,
    basis: Option<&str>,
) -> Result<&'a Difference, FactoryError> {
    let found = check.difference(id).ok_or_else(unknown_difference)?;
    match found.state {
        State::Open if basis.is_none_or(|basis| basis == found.basis) => Ok(found),
        State::Planned => Err(already_planned()),
        _ => Err(difference_changed()),
    }
}

/// DRF-FR-OBXQ: the answer that no test is needed keeps the difference, so that it does
/// not come back.
fn settled_as(found: &Difference, answer: GivenAnswer) -> GivenAnswer {
    match answer {
        GivenAnswer::Built if !found.behaviors.is_empty() => GivenAnswer::Keep,
        other => other,
    }
}

fn effect_of(found: &Difference, answer: GivenAnswer) -> Option<&Answer> {
    match answer {
        GivenAnswer::Design => Some(&found.answers.design),
        GivenAnswer::Built => Some(&found.answers.built),
        GivenAnswer::Keep | GivenAnswer::Later => None,
    }
}

/// What one entry that fits does.
struct Taken<'a> {
    entry: &'a DriftAnswer,
    answer: GivenAnswer,
    state: State,
    /// Whether the answer changes the HLD, also where another entry wrote its text.
    edits: bool,
    written: Vec<WrittenEdit>,
}

/// CTL-FR-YXNG: what one call decided, in counts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub decided: usize,
    pub places: usize,
    pub to_plan: usize,
    pub kept: usize,
}

impl Counts {
    fn of(taken: &[Taken<'_>]) -> Self {
        let count = |state| taken.iter().filter(|one| one.state == state).count();
        Counts {
            decided: taken.iter().filter(|one| one.state != State::Open).count(),
            places: taken.iter().map(|one| one.written.len()).sum(),
            to_plan: count(State::ToPlan),
            kept: count(State::Kept),
        }
    }

    /// CTL-FR-WDIJ: the words of the entry. They hold no text of a difference.
    pub fn words(self) -> String {
        let differences = crate::conversation::decisions::counted(self.decided, "difference");
        let part = |count: usize, words: String| (count > 0).then_some(words);
        let parts: Vec<String> = [
            part(self.places, format!("the HLD changed in {}", places(self.places))),
            part(self.to_plan, format!("{} to build", self.to_plan)),
            part(self.kept, format!("{} can stay", self.kept)),
        ]
        .into_iter()
        .flatten()
        .collect();
        format!("You decided {differences} of a drift check: {}", parts.join(", "))
    }
}

/// The words of an entry as the agent reads them: they speak about the author.
fn about_the_author(words: &str) -> String {
    format!("The author {}.", words.strip_prefix("You ").unwrap_or(words))
}

/// CTL-FR-YXNG: the subject of the entry of one call. Its reference is the call, so
/// that an undo finds the entry.
fn subject_of(check_id: &str, call: u64) -> DecisionSubject {
    let reference = format!("{check_id}:{call:x}");
    DecisionSubject::new(SubjectKind::Project, &reference, DecisionSubject::project().name)
}

/// The edits of all answers, in the order in which they were written.
fn written_in_order(file: &DriftFile) -> Vec<&WrittenEdit> {
    let mut decided: Vec<&Difference> = file.checks.iter().flat_map(|c| &c.differences).collect();
    decided.sort_by(|a, b| a.act.cmp(&b.act));
    decided.into_iter().flat_map(|d| &d.written).collect()
}

/// DRF-FR-BXQE: `text_changed`, with what changed the text.
fn text_changed_by(answer: bool) -> FactoryError {
    match answer {
        true => FactoryError::new(ERR_TEXT_CHANGED, "Another answer of yours changed this text.")
            .changed_by("answer"),
        false => hld_edits::text_changed().changed_by("other"),
    }
}

/// Sort the entries into the ones that fit and the refusals. An entry that names a
/// difference again is refused, because the first one decided it.
fn take<'a>(
    file: &DriftFile,
    check: &StoredCheck,
    answers: &'a [DriftAnswer],
    files: &HldFiles<'_>,
    texts: &mut Texts,
) -> (Vec<Taken<'a>>, Outcomes) {
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    let mut taken: Vec<Taken<'a>> = Vec::new();
    let mut outcomes = Vec::new();
    let earlier = written_in_order(file);
    for entry in answers {
        let mut one = || {
            let found = open_difference(check, &entry.id, Some(&entry.basis))?;
            if !seen.insert(&entry.id) {
                return Err(difference_changed());
            }
            let answer = settled_as(found, entry.answer);
            let Some(effect) = effect_of(found, answer) else {
                let keeps = answer == GivenAnswer::Keep;
                let state = if keeps { State::Kept } else { State::Open };
                return Ok(Taken { entry, answer, state, edits: false, written: Vec::new() });
            };
            let mine = taken.iter().flat_map(|one| &one.written);
            let held: Vec<&WrittenEdit> = earlier.iter().copied().chain(mine).collect();
            let written = compose(texts, files, &effect.edits, &held).map_err(|error| {
                match error.code == ERR_TEXT_CHANGED {
                    true => text_changed_by(fits_without(texts, files, &effect.edits, &held)),
                    false => error,
                }
            })?;
            let state = if effect.work.is_some() { State::ToPlan } else { State::Decided };
            Ok(Taken { entry, answer, state, edits: !effect.edits.is_empty(), written })
        };
        let done = one().map(|one| taken.push(one));
        outcomes.push((entry.id.clone(), done));
    }
    (taken, outcomes)
}

/// Write the decision of one entry into its difference.
fn settle(found: &mut Difference, one: &Taken<'_>, act: Act, now: &str) {
    if one.state == State::Open {
        return;
    }
    found.state = one.state;
    found.answer = Some(one.answer.as_str().to_string());
    // DRF-FR-JFGW: only a kept difference has a reason of the author.
    let reason = one.entry.reason.as_deref().map(str::trim).filter(|text| !text.is_empty());
    found.reason = reason
        .filter(|_| one.state == State::Kept)
        .map(|text| text.chars().take(MAX_REASON).collect());
    found.decided_at = Some(now.to_string());
    found.written = one.written.clone();
    found.act = Some(act);
}

/// DRF-FR-OKNP: `decide_drift(check_id, answers)` on the calling thread.
pub fn decide_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    check_id: &str,
    answers: &[DriftAnswer],
) -> Result<Vec<DriftResult>, FactoryError>
where
    AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let op = Op::start(app, buffer, "decide_drift");
    let run = || {
        let root = project_root(app)?;
        let store = crate::factory::reconcile::proposal_store(app)
            .ok_or_else(FactoryError::state_unavailable)?;
        let home = home(app)?;
        let lock = act_lock(&home);
        let _held = lock.lock().unwrap_or_else(|p| p.into_inner());
        let file = load(&home)?;
        let check = file.check(check_id).ok_or_else(unknown_check)?;
        let mut texts = Texts::default();
        let (mut taken, mut outcomes) =
            take(&file, check, answers, &HldFiles::to_write(&root, &store), &mut texts);
        let words = about_the_author(&Counts::of(&taken).words());
        let proposals = match hld_edits::write(app, "decide_drift", &texts, &words) {
            Ok(proposals) => proposals,
            Err(error) => {
                // DRF-FR-FGMR: no file is written, so each entry with an edit is
                // refused. The others stand.
                let lost: BTreeSet<String> =
                    taken.extract_if(.., |one| one.edits).map(|one| one.entry.id.clone()).collect();
                for (id, done) in &mut outcomes {
                    if done.is_ok() && lost.contains(id) {
                        *done = Err(error.clone());
                    }
                }
                Vec::new()
            }
        };
        let counts = Counts::of(&taken);
        let call = crate::stamp::unique_nanos();
        let now = crate::notes::now_rfc3339();
        let stored = update(&home, |file| {
            let check = file.check_mut(check_id).ok_or_else(unknown_check)?;
            for (at, one) in taken.iter().enumerate() {
                let found = check.difference_mut(&one.entry.id).ok_or_else(unknown_difference)?;
                settle(found, one, Act { call, at }, &now);
            }
            Ok(())
        });
        if let Err(error) = stored {
            crate::prompt_proposals::take_author_texts_back(app, &proposals);
            return Err(error);
        }
        Ok((outcomes, counts, call))
    };
    let (outcomes, counts, call) = run().map_err(|e| op.refuse(e))?;
    let refused = outcomes.iter().filter(|(_, done)| done.is_err()).count();
    op.done(crate::log_fields! {
        "check_id" => check_id,
        "applied" => outcomes.len() - refused,
        "refused" => refused,
        "places" => counts.places,
        "to_plan" => counts.to_plan,
        "kept" => counts.kept,
    });
    if counts.decided > 0 {
        emit_changed(app, check_id);
        // CTL-FR-YXNG, CTL-FR-BIEO: one entry for the call, and none where nothing
        // was decided.
        let subject = subject_of(check_id, call);
        let decided = Decided::new(DecisionKind::Drift, subject, counts.words(), Place::default());
        record_author_decision(app, decided);
    }
    Ok(results(outcomes))
}

/// DRF-FR-AQZK: `question_drift(check_id, id)`.
pub fn question_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    check_id: &str,
    id: &str,
) -> Result<DriftCheck, FactoryError> {
    let op = Op::start(app, buffer, "question_drift");
    let run = || {
        let home = home(app)?;
        let lock = act_lock(&home);
        let _held = lock.lock().unwrap_or_else(|p| p.into_inner());
        update(&home, |file| {
            let check = file.check_mut(check_id).ok_or_else(unknown_check)?;
            open_difference(check, id, None)?;
            let found = check.difference_mut(id).ok_or_else(unknown_difference)?;
            found.kind = Kind::YourCall;
            let check = check.clone();
            Ok((file.known_open(&check), check))
        })
    };
    let (known_open, check) = run().map_err(|e| op.refuse(e))?;
    op.done(crate::log_fields! { "check_id" => check_id });
    emit_changed(app, check_id);
    Ok(check.view(check.state(run_states(app)), known_open))
}

/// Whether a later edit that still stands was written over the text of `found`. The
/// text then stands in the file as a part of the later one alone.
fn is_built_on(file: &DriftFile, found: &Difference, opened: &[&str]) -> bool {
    let stands = |later: &&Difference| later.act > found.act && !opened.contains(&&*later.id);
    let later = file.checks.iter().flat_map(|check| &check.differences).filter(stands);
    let over = |later: &WrittenEdit, own: &WrittenEdit| {
        later.path == own.path && later.before.contains(&own.after)
    };
    later.flat_map(|d| &d.written).any(|later| found.written.iter().any(|own| over(later, own)))
}

/// DRF-FR-KNXC: which of `ids` can open again, with their edits taken out of
/// `texts`. The edits go in the reverse of the order in which they were written.
fn take_out(
    file: &DriftFile,
    check: &StoredCheck,
    ids: &[String],
    files: &HldFiles<'_>,
    texts: &mut Texts,
) -> BTreeMap<String, Result<(), FactoryError>> {
    let mut out = BTreeMap::new();
    let mut waiting: Vec<&Difference> = Vec::new();
    for id in ids {
        match check.difference(id) {
            None => drop(out.insert(id.clone(), Err(unknown_difference()))),
            Some(found) if found.state == State::Planned => {
                out.insert(id.clone(), Err(already_planned()));
            }
            Some(found) if !waiting.iter().any(|held| held.id == *id) => waiting.push(found),
            Some(_) => {}
        }
    }
    waiting.sort_by(|a, b| b.act.cmp(&a.act));
    let mut opened: Vec<&str> = Vec::new();
    for found in waiting {
        let done = match is_built_on(file, found, &opened) {
            true => Err(text_changed_by(true)),
            false => compose_undo(texts, files, &found.written).map_err(|error| {
                match error.code == ERR_TEXT_CHANGED {
                    true => text_changed_by(false),
                    false => error,
                }
            }),
        };
        if done.is_ok() {
            opened.push(&found.id);
        }
        out.insert(found.id.clone(), done);
    }
    out
}

/// DRF-FR-KNXC: `undo_drift(check_id, ids)`.
pub fn undo_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    check_id: &str,
    ids: &[String],
) -> Result<Vec<DriftResult>, FactoryError>
where
    AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let op = Op::start(app, buffer, "undo_drift");
    let run = || {
        let root = project_root(app)?;
        let store = crate::factory::reconcile::proposal_store(app)
            .ok_or_else(FactoryError::state_unavailable)?;
        let home = home(app)?;
        let lock = act_lock(&home);
        let _held = lock.lock().unwrap_or_else(|p| p.into_inner());
        let file = load(&home)?;
        let check = file.check(check_id).ok_or_else(unknown_check)?;
        let mut texts = Texts::default();
        let mut done = take_out(&file, check, ids, &HldFiles::to_write(&root, &store), &mut texts);
        let with_edits = |id: &str| check.difference(id).is_some_and(|d| !d.written.is_empty());
        let words = "The author took back answers to a drift check, with their changes of the HLD.";
        let proposals = match hld_edits::write(app, "undo_drift", &texts, words) {
            Ok(proposals) => proposals,
            Err(error) => {
                for (_, one) in done.iter_mut().filter(|(id, one)| one.is_ok() && with_edits(id)) {
                    *one = Err(error.clone());
                }
                Vec::new()
            }
        };
        let opened: Vec<&String> =
            done.iter().filter(|(_, d)| d.is_ok()).map(|(id, _)| id).collect();
        let acts = update(&home, |file| {
            let check = file.check_mut(check_id).ok_or_else(unknown_check)?;
            let mut acts: BTreeMap<u64, usize> = BTreeMap::new();
            for id in &opened {
                let found = check.difference_mut(id).ok_or_else(unknown_difference)?;
                if let Some(act) = &found.act {
                    *acts.entry(act.call).or_default() += 1;
                }
                found.reopen();
            }
            // CTL-FR-AXKT: an act is undone when nothing of it stands any more.
            let stands = |call: &u64| {
                check.differences.iter().any(|d| d.act.as_ref().is_some_and(|a| a.call == *call))
            };
            acts.retain(|call, _| !stands(call));
            Ok(acts)
        });
        let acts = acts.inspect_err(|_| {
            crate::prompt_proposals::take_author_texts_back(app, &proposals);
        })?;
        let mut named = BTreeSet::new();
        let outcomes: Outcomes = ids
            .iter()
            .filter(|id| named.insert(id.as_str()))
            .filter_map(|id| Some((id.clone(), done.get(id)?.clone())))
            .collect();
        Ok((outcomes, acts))
    };
    let (outcomes, acts) = run().map_err(|e| op.refuse(e))?;
    let refused = outcomes.iter().filter(|(_, done)| done.is_err()).count();
    op.done(crate::log_fields! {
        "check_id" => check_id,
        "applied" => outcomes.len() - refused,
        "refused" => refused,
    });
    if outcomes.len() > refused {
        emit_changed(app, check_id);
    }
    for (call, count) in acts {
        let differences = crate::conversation::decisions::counted(count, "answer");
        let words = format!("You took back {differences} to a drift check");
        let subject = subject_of(check_id, call).reference.unwrap_or_default();
        record_undo(app, DecisionKind::Drift, &subject, &words, Place::default());
    }
    Ok(results(outcomes))
}
