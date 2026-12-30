//! DRF-FR-FGMR, DRF-FR-KNXC: the HLD edits of the answers of one call, written
//! into the active worktree as one accepted proposal for each file.
//!
//! [`compose`] and [`compose_undo`] are pure: they say which text each file gets,
//! and which entries do not fit. [`write`] writes the texts.

use std::collections::BTreeMap;

use tauri::{AppHandle, Runtime};

use super::model::{HldEdit, WrittenEdit};
use super::text::{applied_already, take_back, write_edit};
use super::{ERR_PROPOSAL_PENDING, ERR_TEXT_CHANGED};
use crate::conversation::answering::DECIDED_LEAD;
use crate::diagram_source::{broken_file_lines, WrittenFile};
use crate::factory::error::ERR_HLD_NOT_WRITTEN;
use crate::factory::settings::read_record;
use crate::factory::FactoryError;
use crate::fs::RootFs;
use crate::logging::{LogSink, BUFFER};
use crate::prompt_proposals::{self as proposals, PromptChangeProposal};

/// The files of one call: the text on disk, and the text after the entries that
/// fit so far.
#[derive(Default)]
pub struct Texts {
    held: BTreeMap<String, (String, String)>,
}

impl Texts {
    /// The files that change, each with its new text.
    fn changed(&self) -> Vec<(String, String)> {
        let changed = self.held.iter().filter(|(_, (before, after))| before != after);
        changed.map(|(path, (_, after))| (path.clone(), after.clone())).collect()
    }
}

/// The HLD files of the active worktree, as a call reads them.
pub struct HldFiles<'a> {
    root: &'a RootFs,
    /// PCP-FR-01: the store that holds the proposals, for a call that writes.
    store: Option<&'a RootFs>,
    paths: Vec<String>,
}

impl<'a> HldFiles<'a> {
    pub fn of(root: &'a RootFs) -> Self {
        let paths = read_record(root)
            .map(|record| crate::factory::hld::index::hld_paths(root, &record))
            .unwrap_or_default();
        Self { root, store: None, paths }
    }

    /// The files for an act that writes them.
    pub fn to_write(root: &'a RootFs, store: &'a RootFs) -> Self {
        Self { store: Some(store), ..Self::of(root) }
    }

    /// The text of an HLD file. `None` for each other path.
    pub fn text(&self, path: &str) -> Option<String> {
        self.paths.iter().any(|held| held == path).then(|| self.root.read_text(path).ok())?
    }

    /// DRF-FR-FGMR: why a file takes no edit now.
    fn refusal(&self, path: &str) -> Option<FactoryError> {
        proposals::pending_for(self.store?, path).map(|_| proposal_pending())
    }
}

fn proposal_pending() -> FactoryError {
    FactoryError::new(
        ERR_PROPOSAL_PENDING,
        "Edits of this HLD file wait for your decision. Decide them first.",
    )
}

pub(super) fn text_changed() -> FactoryError {
    FactoryError::new(ERR_TEXT_CHANGED, "The text of the HLD changed since then.")
}

/// Do `steps` of one entry on `texts`. An entry that does not fit whole changes
/// nothing.
fn try_all<T, W>(
    texts: &mut Texts,
    steps: impl Iterator<Item = T>,
    path_of: impl Fn(&T) -> String,
    read: &dyn Fn(&str) -> Result<String, FactoryError>,
    step: impl Fn(&str, &T) -> Option<(String, W)>,
) -> Result<Vec<W>, FactoryError> {
    let mut mine: BTreeMap<String, (String, String)> = BTreeMap::new();
    let mut out = Vec::new();
    for one in steps {
        let path = path_of(&one);
        if !mine.contains_key(&path) {
            let held = match texts.held.get(&path) {
                Some(held) => held.clone(),
                None => read(&path).map(|text| (text.clone(), text))?,
            };
            mine.insert(path.clone(), held);
        }
        let Some((_, now)) = mine.get_mut(&path) else { return Err(text_changed()) };
        let (next, done) = step(now, &one).ok_or_else(text_changed)?;
        *now = next;
        out.push(done);
    }
    texts.held.extend(mine);
    Ok(out)
}

fn reader<'a>(files: &'a HldFiles<'_>) -> impl Fn(&str) -> Result<String, FactoryError> + 'a {
    |path| match files.refusal(path) {
        Some(refusal) => Err(refusal),
        None => files.text(path).ok_or_else(text_changed),
    }
}

/// DRF-FR-FGMR: put the edits of one answer into `texts`. An edit that is applied
/// already changes no text (DRF-FR-WKPN). It is in the answer, so that an undo takes it
/// back, except where another difference has it in `held`.
pub fn compose(
    texts: &mut Texts,
    files: &HldFiles<'_>,
    edits: &[HldEdit],
    held: &[&WrittenEdit],
) -> Result<Vec<WrittenEdit>, FactoryError> {
    let has = |found: &WrittenEdit| {
        held.iter().any(|one| one.path == found.path && one.after.contains(&found.after))
    };
    let step = |text: &str, edit: &&HldEdit| match applied_already(text, edit) {
        Some(found) => Some((text.to_string(), Some(found).filter(|found| !has(found)))),
        None => write_edit(text, edit).ok().map(|(text, written)| (text, Some(written))),
    };
    let before = texts.held.clone();
    let done = try_all(texts, edits.iter(), |edit| edit.path.clone(), &reader(files), step)?;
    // DRF-FR-MHQC: another change of the file can have moved a diagram under the edit.
    let written = texts.held.iter().filter(|(path, _)| edits.iter().any(|e| e.path == **path));
    let known: Vec<_> = written.map(|(path, (first, after))| (path, [&**first], after)).collect();
    let changed: Vec<WrittenFile<'_>> = known
        .iter()
        .map(|(path, first, after)| WrittenFile { path, content: after, known: first })
        .collect();
    if broken_file_lines(&changed).is_some() {
        texts.held = before;
        return Err(text_changed());
    }
    Ok(done.into_iter().flatten().collect())
}

/// DRF-FR-BXQE: whether `edits` fit where the edits in `written` are taken back, the last
/// one first: then one of these took their text.
pub fn fits_without(
    texts: &Texts,
    files: &HldFiles<'_>,
    edits: &[HldEdit],
    written: &[&WrittenEdit],
) -> bool {
    let before = |path: &str| {
        let now = match texts.held.get(path) {
            Some((_, now)) => now.clone(),
            None => files.text(path)?,
        };
        let of_file = written.iter().rev().filter(|edit| edit.path == path);
        let text = of_file.fold(now, |text, edit| take_back(&text, edit).unwrap_or(text));
        Some((path.to_string(), text))
    };
    that_do_not_fit(&mut edits.to_vec(), before).is_empty()
}

/// DRF-FR-KNXC: take the edits of one difference out of `texts`, the last one
/// first.
pub fn compose_undo(
    texts: &mut Texts,
    files: &HldFiles<'_>,
    written: &[WrittenEdit],
) -> Result<(), FactoryError> {
    let step = |text: &str, edit: &&WrittenEdit| Some((take_back(text, edit)?, ()));
    try_all(texts, written.iter().rev(), |edit| edit.path.clone(), &reader(files), step).map(|_| ())
}

/// `1 place`, `5 places`.
pub(super) fn places(count: usize) -> String {
    crate::conversation::decisions::counted(count, "place")
}

/// DRF-FR-FGMR: write each changed file as one accepted proposal in the Dashboard
/// conversation. `words` say what the author did, for the agent. Nothing is written
/// where no file changes.
pub fn write<R: Runtime>(
    app: &AppHandle<R>,
    operation: &'static str,
    texts: &Texts,
    words: &str,
) -> Result<Vec<PromptChangeProposal>, FactoryError>
where
    AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let files = texts.changed();
    if files.is_empty() {
        return Ok(Vec::new());
    }
    let floor = crate::comments::DiscussionTarget::floor();
    let thread = crate::factory::discussions::open_impl(app, &BUFFER, &floor)?;
    let body = format!("{DECIDED_LEAD}\n\n- {words}");
    let act =
        proposals::AuthorTexts { operation, body: &body, discussion_id: &thread.id, files: &files };
    proposals::write_author_texts(app, &act).map_err(|reason| {
        let known = |code: &str| {
            [ERR_PROPOSAL_PENDING, crate::factory::error::ERR_MAIN_BRANCH_WRITE_UNCONFIRMED]
                .contains(&code)
        };
        let error = FactoryError::passed_on(&reason);
        match error.code.as_str() {
            ERR_PROPOSAL_PENDING => proposal_pending(),
            code if known(code) => error,
            _ => FactoryError::new(ERR_HLD_NOT_WRITTEN, "The HLD file could not be written."),
        }
    })
}

/// DRF-FR-YBXV, DRF-FR-MHQC: the edits of one answer that do not fit, each by its
/// position and with the reason. The edits are applied one after the other, as an
/// answer of the author applies them. `known` gives the project path and the text of an
/// HLD file, and each edit gets that path.
pub fn that_do_not_fit(
    edits: &mut [HldEdit],
    known: impl Fn(&str) -> Option<(String, String)>,
) -> Vec<(usize, String)> {
    let mut texts: BTreeMap<String, (String, String, usize)> = BTreeMap::new();
    let mut out = Vec::new();
    for (at, edit) in edits.iter_mut().enumerate() {
        let Some((path, text)) = known(&edit.path) else {
            out.push((at, "its `path` is no HLD file of the project".to_string()));
            continue;
        };
        edit.path = path.clone();
        let (_, now, last) = texts.entry(path).or_insert_with(|| (text.clone(), text, at));
        match write_edit(now, edit) {
            Ok((next, _)) => (*now, *last) = (next, at),
            Err(refusal) => out.push((at, refusal.sentence().to_string())),
        }
    }
    for (path, (before, after, last)) in &texts {
        let file = WrittenFile { path, content: after, known: &[before] };
        if let Some(lines) = broken_file_lines(&[file]) {
            out.push((
                *last,
                format!("with the edits up to this one, a diagram does not draw. {lines}"),
            ));
        }
    }
    out
}

/// [`that_do_not_fit`] against the HLD of the active worktree (DRT-FR-NVXD), for the
/// first one.
pub fn first_that_does_not_fit(root: &RootFs, edits: &mut [HldEdit]) -> Option<(usize, String)> {
    let files = HldFiles::of(root);
    let known = |path: &str| {
        let path = super::sources::clean_path(path)?;
        let text = files.text(&path)?;
        Some((path, text))
    };
    that_do_not_fit(edits, known).into_iter().next()
}
