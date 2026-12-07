//! The text hunks that touch a diagram (`PDC-propose-draft-changes-tool.md`
//! PDC-FR-JJTZ, `PPC-propose-prompt-changes-tool.md` PPC-FR-NHUB).
//!
//! A change to a diagram goes to the diagram tool and never in a text hunk
//! (PDM-FR-IGRM). A text hunk touches a diagram when its range overlaps a
//! diagram fence of the file, when it is an insertion inside one, or when its
//! `after` holds a diagram fence. A text hunk that ends where a fence starts,
//! or that starts where a fence ends, touches it too when it leaves the marker
//! line of the fence without its line break, because that changes the marker
//! line.
//!
//! Pure over `&str`. It reads no source as a diagram and judges none.

use super::anchors::{self, HunkKind};
use super::fences::{find_fences, Fence};
use super::hunks::{HunkDocument, ProposalHunk};
use super::updates::{UpdateEntry, UpdatePlan};

/// True when the text hunk `hunk`, placed against `prompt`, touches one of
/// `fences`. `prompt` is normalised and the fences are its own. A diagram hunk
/// never touches a diagram in this sense: it is the change of one.
fn touches(prompt: &str, fences: &[Fence], hunk: &ProposalHunk) -> bool {
    if hunk.diagram {
        return false;
    }
    let after = anchors::normalise_newlines(hunk.after_text());
    // PDC-FR-JJTZ: a text hunk that adds a diagram.
    if !find_fences(&after).is_empty() {
        return true;
    }
    let (start, end) = (hunk.anchor.hint_start, hunk.anchor.hint_end);
    let insertion = hunk.kind == HunkKind::Add || start == end;
    fences.iter().any(|fence| {
        let inside = if insertion {
            fence.start < start && start < fence.end
        } else {
            start < fence.end && fence.start < end
        };
        if inside {
            return true;
        }
        // The text just before the opening line must still end with a line
        // break, and the text just after the closing line must still start
        // with one.
        let joins_opening = end == fence.start && {
            let text = format!("{}{after}", &prompt[..start.min(prompt.len())]);
            !text.is_empty() && !text.ends_with('\n')
        };
        let joins_closing = start == fence.end && {
            let text = format!("{after}{}", &prompt[end.min(prompt.len())..]);
            !text.is_empty() && !text.starts_with('\n')
        };
        joins_opening || joins_closing
    })
}

/// The one-based place of the first text hunk of `hunks` that touches a
/// diagram fence of `prompt`, or `None` when none does.
pub fn first_touching<'a>(
    prompt: &str,
    hunks: impl IntoIterator<Item = &'a ProposalHunk>,
) -> Option<usize> {
    let prompt = anchors::normalise_newlines(prompt);
    let fences = find_fences(&prompt);
    hunks.into_iter().position(|hunk| touches(&prompt, &fences, hunk)).map(|index| index + 1)
}

/// PDC-FR-JJTZ: the place of the first hunk of a planned document that touches
/// a diagram. `plan` keeps the order of the list the caller sent, so the place
/// is the place of the change as the caller counted it.
pub fn first_in_document(prompt: &str, document: &HunkDocument) -> Option<usize> {
    first_touching(prompt, &document.hunks)
}

/// PDC-FR-JJTZ: the one-based place of the first `change` or `add` entry of an
/// update whose planned hunk touches a diagram of `prompt`.
pub fn first_in_update(prompt: &str, plan: &UpdatePlan, entries: &[UpdateEntry]) -> Option<usize> {
    let prompt = anchors::normalise_newlines(prompt);
    let fences = find_fences(&prompt);
    let mut added = plan.added.iter();
    for (index, entry) in entries.iter().enumerate() {
        let id = match entry {
            UpdateEntry::Change { id, .. } => Some(id),
            UpdateEntry::Add(_) => added.next(),
            UpdateEntry::Withdraw { .. } => None,
        };
        let Some(hunk) = id.and_then(|id| plan.doc.find(id)) else {
            continue;
        };
        if touches(&prompt, &fences, hunk) {
            return Some(index + 1);
        }
    }
    None
}
