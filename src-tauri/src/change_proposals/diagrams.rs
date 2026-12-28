//! The broken diagrams that a proposal gives to the files of a change
//! (CEP-FR-TKHR).

use crate::diagram_source::{broken_file_lines, WrittenFile};
use crate::text_hunks::hunks::{apply_all, HunkDocument, ProposalHunk};

/// One file that a recording or an update changes.
pub(super) struct ChangedFile {
    path: String,
    /// The text of the file, and that text as the proposal left it before.
    before: [String; 2],
    after: String,
}

impl ChangedFile {
    /// `current` is the file in the working copy. `before` and `after` are the
    /// undecided hunks before and after the call.
    pub(super) fn new(
        path: &str,
        current: String,
        before: &[&ProposalHunk],
        after: &[&ProposalHunk],
    ) -> Self {
        let left = applied(&current, before);
        let next = applied(&current, after);
        ChangedFile { path: path.to_string(), before: [current, left], after: next }
    }
}

/// `current` with each hunk that still finds its place.
fn applied(current: &str, hunks: &[&ProposalHunk]) -> String {
    hunks.iter().fold(current.to_string(), |text, hunk| {
        apply_all(&text, &HunkDocument::new(vec![(*hunk).clone()])).unwrap_or(text)
    })
}

/// CEP-FR-TKHR: the lines that name the new broken diagrams of `files`, or `None`.
pub(super) fn broken_lines_of(files: &[ChangedFile]) -> Option<String> {
    let known: Vec<[&str; 2]> =
        files.iter().map(|f| [f.before[0].as_str(), f.before[1].as_str()]).collect();
    let written: Vec<WrittenFile<'_>> = files
        .iter()
        .zip(&known)
        .map(|(f, known)| WrittenFile { path: &f.path, content: &f.after, known })
        .collect();
    broken_file_lines(&written)
}
