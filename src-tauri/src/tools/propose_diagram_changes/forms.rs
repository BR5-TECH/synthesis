//! The form and the check of each diagram change (PDM-FR-GOEY, PDM-FR-HOQI,
//! PDM-FR-KLQK, PDM-FR-NSGU, PDM-FR-CEZB).
//!
//! A new source is checked by the kind of its diagram before anything is
//! recorded. A change takes the kind of the fence its `before` names, an
//! addition takes the kind its `kind` names, and the change of an Architecture
//! file is a CALM diagram with no fence. Where the `before` of a change names
//! no one fence, the source is not checked here: the record then refuses the
//! change as **diagram not found** or **diagram is not unique**.

use super::*;
use crate::text_hunks::fences::{named_fences, DiagramKind};
use crate::text_hunks::hunks::DiagramForm;

/// The file of the call, as this tool reads it before it records.
pub(super) struct FileView {
    /// The text of the file, or `None` where it can not be read now. The
    /// record then gives its own refusal.
    pub text: Option<String>,
    /// PDM-FR-NSGU: true for an Architecture file, one CALM diagram with no
    /// fence.
    pub architecture: bool,
}

/// The fields of one diagram change that decide its form.
struct Fields<'a> {
    before: Option<&'a str>,
    after: Option<&'a str>,
    lead: Option<&'a str>,
    trail: Option<&'a str>,
    kind: Option<&'a str>,
}

/// Text that is present and not empty.
fn given(text: Option<&str>) -> Option<&str> {
    text.filter(|s| !s.is_empty())
}

/// The refusal for a new source that does not pass, with its place.
pub(super) fn source_refusal(
    fault: SourceFault,
    at: usize,
    of: usize,
    update: bool,
) -> ToolRefusal {
    match fault {
        SourceFault::NotMermaid(error) => ToolRefusal::NotValidMermaid { error, at, of, update },
        SourceFault::NotCalm(error) => ToolRefusal::NotValidCalm { error, at, of, update },
        SourceFault::FenceInSource => place_refusal(FENCE_IN_SOURCE, at, of, update),
    }
}

/// A fixed refusal at the place of a diagram change or of an update.
fn place_refusal(message: &'static str, at: usize, of: usize, update: bool) -> ToolRefusal {
    if update {
        ToolRefusal::InvalidUpdateAt { message, at, of }
    } else {
        ToolRefusal::InvalidDiagramAt { message, at, of }
    }
}

/// PDM-FR-HOQI, PDM-FR-KLQK: the check of a new source by its kind.
fn check_by_kind(kind: DiagramKind, source: &str, fenced: bool) -> Result<(), SourceFault> {
    match kind {
        DiagramKind::Mermaid => check_source(source),
        DiagramKind::Calm => check_calm(source, fenced),
    }
}

/// The form of one diagram change, with its new source checked.
///
/// `at` and `of` are the place of the change, and `update` says whether the
/// place is an entry of `updates`.
fn shape(
    file: &FileView,
    fields: &Fields<'_>,
    at: usize,
    of: usize,
    update: bool,
) -> Result<DiagramForm, ToolRefusal> {
    let before = given(fields.before);
    let after = given(fields.after);
    let check = |kind: DiagramKind, source: &str, fenced: bool| {
        check_by_kind(kind, source, fenced).map_err(|fault| source_refusal(fault, at, of, update))
    };
    // PDM-FR-NSGU: an Architecture file is one diagram, changed in whole.
    if file.architecture {
        let Some(after) = after.filter(|_| before.is_some()) else {
            return Err(place_refusal(ARCHITECTURE_ONE_DIAGRAM, at, of, update));
        };
        check(DiagramKind::Calm, after, false)?;
        return Ok(DiagramForm::WholeFile);
    }
    match (before, after) {
        // PDM-FR-GOEY: an addition has the kind its `kind` names, and a
        // Mermaid kind where `kind` is absent.
        (None, Some(after)) => {
            let kind = match fields.kind.map(str::trim).filter(|k| !k.is_empty()) {
                None => DiagramKind::Mermaid,
                Some(word) => DiagramKind::parse(word)
                    .ok_or_else(|| place_refusal(UNKNOWN_DIAGRAM_KIND, at, of, update))?,
            };
            check(kind, after, true)?;
            Ok(DiagramForm::Fence(kind))
        }
        // PDM-FR-GOEY: a new diagram has the kind of the diagram it changes.
        (Some(before), Some(after)) => {
            if let Some(kind) = named_kind(file, before, fields) {
                check(kind, after, true)?;
            }
            Ok(DiagramForm::default())
        }
        _ => Ok(DiagramForm::default()),
    }
}

/// The kind of the fences that `before` names, where they are all of one
/// kind, or `None` where no fence of the file holds it.
fn named_kind(file: &FileView, before: &str, fields: &Fields<'_>) -> Option<DiagramKind> {
    let text = file.text.as_deref()?;
    let fences = named_fences(
        text,
        before,
        fields.lead.unwrap_or_default(),
        fields.trail.unwrap_or_default(),
    );
    let kind = fences.first()?.kind;
    fences.iter().all(|fence| fence.kind == kind).then_some(kind)
}

/// PDM-FR-DWAF: a change that carries neither source is a diagram that is not
/// found, whatever else it carries.
fn carries_a_source(before: &Option<String>, after: &Option<String>) -> bool {
    [before, after].iter().any(|s| s.as_deref().is_some_and(|s| !s.trim().is_empty()))
}

/// The hunks of a call with `diagrams`, each in its form, in the order the
/// model sent them. The first change that does not pass is refused with its
/// place, and nothing is recorded.
pub(super) fn shape_diagrams(
    file: &FileView,
    diagrams: &[DiagramArg],
) -> Result<Vec<ProposedHunk>, ToolRefusal> {
    let of = diagrams.len();
    diagrams
        .iter()
        .enumerate()
        .map(|(index, diagram)| {
            let at = index + 1;
            if !carries_a_source(&diagram.before, &diagram.after) {
                return Err(ToolRefusal::InvalidDiagramAt { message: DIAGRAM_NOT_FOUND, at, of });
            }
            let fields = Fields {
                before: diagram.before.as_deref(),
                after: diagram.after.as_deref(),
                lead: diagram.lead.as_deref(),
                trail: diagram.trail.as_deref(),
                kind: diagram.kind.as_deref(),
            };
            let diagram_form = shape(file, &fields, at, of, false)?;
            Ok(ProposedHunk { diagram_form, ..diagram.to_proposed() })
        })
        .collect()
}

/// The form of each `change` and `add` entry of `updates`, by place, with its
/// new source checked. A `withdraw` entry and a malformed entry have none.
pub(super) fn shape_updates(
    file: &FileView,
    updates: &[UpdateArg],
) -> Result<Vec<Option<DiagramForm>>, ToolRefusal> {
    let of = updates.len();
    updates
        .iter()
        .enumerate()
        .map(|(index, update)| {
            let action = update.action.as_deref().map(str::trim).map(str::to_ascii_lowercase);
            if !matches!(action.as_deref(), Some("change" | "add")) {
                return Ok(None);
            }
            let fields = Fields {
                before: update.before.as_deref(),
                after: update.after.as_deref(),
                lead: update.lead.as_deref(),
                trail: update.trail.as_deref(),
                kind: update.kind.as_deref(),
            };
            shape(file, &fields, index + 1, of, true).map(Some)
        })
        .collect()
}

/// The entries of `updates` with the form of each `change` and `add` set. The
/// entries are in the order of `updates`, one for each.
pub(super) fn with_forms(
    mut entries: Vec<UpdateEntry>,
    forms: &[Option<DiagramForm>],
) -> Vec<UpdateEntry> {
    for (entry, form) in entries.iter_mut().zip(forms) {
        if let (UpdateEntry::Change { hunk, .. } | UpdateEntry::Add(hunk), Some(form)) =
            (entry, form)
        {
            hunk.diagram_form = *form;
        }
    }
    entries
}
