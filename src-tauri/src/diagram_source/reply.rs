//! The broken diagrams of a text that an agent wrote: a comment
//! (`CVL-conversation-loop.md` CVL-FR-KGDP, CVL-FR-EFYJ), a new document
//! (`CDT-create-document-tool.md` CDT-FR-WWNK), or a proposal of new or changed
//! files.

use std::time::Instant;

use super::{check_calm, check_source_within, SourceFault, PARSE_DEADLINE};
use crate::text_hunks::fences::{comparable, find_fences, DiagramKind, Fence};

/// The most characters of the first line of a source in a correction.
const FIRST_LINE_CHARS: usize = 80;

/// CVL-FR-EFYJ: one diagram of a comment that does not draw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrokenDiagram {
    /// The position among the diagrams of the comment, from 1.
    pub at: usize,
    /// The number of diagrams of the comment.
    pub of: usize,
    pub kind: DiagramKind,
    first_line: String,
    reason: String,
}

/// CVL-FR-KGDP: the diagrams of `body` that fail the check of their kind. The
/// checks of one comment share one deadline, and a diagram after it passes.
pub fn broken_diagrams(body: &str) -> Vec<BrokenDiagram> {
    new_broken_diagrams(body, &[])
}

/// The same, less the diagrams that one of the texts in `known` holds already.
pub fn new_broken_diagrams(body: &str, known: &[&str]) -> Vec<BrokenDiagram> {
    broken_fences(body, known, Instant::now())
}

fn broken_fences(body: &str, known: &[&str], started: Instant) -> Vec<BrokenDiagram> {
    let identity = |f: &Fence| (f.kind, f.closed, comparable(&f.source));
    let known: Vec<_> = known.iter().flat_map(|t| find_fences(t)).map(|f| identity(&f)).collect();
    let fences = find_fences(body);
    let of = fences.len();
    fences
        .into_iter()
        .enumerate()
        .filter(|(_, fence)| !known.contains(&identity(fence)))
        .filter_map(|(index, fence)| {
            let left = PARSE_DEADLINE.checked_sub(started.elapsed())?;
            let fault = match fence.kind {
                DiagramKind::Mermaid => check_source_within(&fence.source, left),
                DiagramKind::Calm => check_calm(&fence.source, true),
            }
            .err()?;
            let mut broken = broken(fence.kind, &fence.source, fault, (index + 1, of));
            // A fence that does not close takes the rest of the comment in.
            if !fence.closed {
                broken.reason = "The fenced code block has no closing line.".to_string();
            }
            Some(broken)
        })
        .collect()
}

fn broken(
    kind: DiagramKind,
    source: &str,
    fault: SourceFault,
    (at, of): (usize, usize),
) -> BrokenDiagram {
    let first = source.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    BrokenDiagram {
        at,
        of,
        kind,
        first_line: first.chars().take(FIRST_LINE_CHARS).collect(),
        reason: match fault {
            SourceFault::NotMermaid(reason) | SourceFault::NotCalm(reason) => reason,
            SourceFault::FenceInSource => {
                "A line of the source starts with a code fence.".to_string()
            }
        },
    }
}

/// CDT-FR-WWNK: the broken diagrams of a new file with the text `content`: the
/// fences of a Markdown file, and the whole text of an architecture file.
pub fn broken_in_file(path: &str, content: &str) -> Vec<BrokenDiagram> {
    new_broken_in_file(&WrittenFile { path, content, known: &[] }, Instant::now())
}

/// One file of a proposal, as the proposal leaves it.
pub struct WrittenFile<'a> {
    pub path: &'a str,
    pub content: &'a str,
    /// The texts whose diagrams are not new in `content`.
    pub known: &'a [&'a str],
}

/// The lines that name the new broken diagrams of `files`, under the path of
/// each file, or `None` where each new diagram draws. The checks of one
/// proposal share one deadline.
pub fn broken_file_lines(files: &[WrittenFile<'_>]) -> Option<String> {
    let started = Instant::now();
    let blocks: Vec<String> = files
        .iter()
        .map(|file| (file.path, new_broken_in_file(file, started)))
        .filter(|(_, broken)| !broken.is_empty())
        .map(|(path, broken)| format!("In `{path}`:\n{}", broken_lines(&broken)))
        .collect();
    (!blocks.is_empty()).then(|| blocks.join("\n"))
}

fn new_broken_in_file(file: &WrittenFile<'_>, started: Instant) -> Vec<BrokenDiagram> {
    let WrittenFile { path, content, known } = *file;
    let name = path.to_ascii_lowercase();
    if name.ends_with(".md") || name.ends_with(".markdown") {
        broken_fences(content, known, started)
    } else if name.ends_with(".calm.json") && !content.is_empty() {
        if known.iter().any(|text| comparable(text) == comparable(content)) {
            return Vec::new();
        }
        let fault = check_calm(content, false).err();
        fault.map(|fault| broken(DiagramKind::Calm, content, fault, (1, 1))).into_iter().collect()
    } else {
        Vec::new()
    }
}

/// CVL-FR-EFYJ: one line for each broken diagram.
pub fn broken_lines(broken: &[BrokenDiagram]) -> String {
    let line = |b: &BrokenDiagram| {
        let (at, of, kind) = (b.at, b.of, b.kind.as_str());
        format!("- Diagram {at} of {of} (`{kind}`, first line `{}`): {}", b.first_line, b.reason)
    };
    broken.iter().map(line).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    // CVL-FR-KGDP, CVL-FR-EFYJ: the diagrams that do not draw are named by
    // their place, and the good ones and other code are not.
    #[test]
    fn the_broken_diagrams_of_a_comment_are_named() {
        let good = "```mermaid\nflowchart TD\n  A --> B\n```";
        let body = format!(
            "One:\n\n{good}\n\nTwo:\n\n```mermaid\nsequenceDiagram\n  A->>: oops ->>\n```\n\n```rust\nfn main( {{\n```\n\n```calm\n{{\"nodes\": [{{}}]}}\n```\n"
        );
        let broken = broken_diagrams(&body);
        let places: Vec<_> = broken.iter().map(|b| (b.at, b.of, b.kind)).collect();
        assert_eq!(places, [(2, 3, DiagramKind::Mermaid), (3, 3, DiagramKind::Calm)]);
        let lines = broken_lines(&broken);
        assert!(lines.starts_with("- Diagram 2 of 3 (`mermaid`, first line `sequenceDiagram`): "));
        assert!(lines.contains("CALM 1.3 schema"), "{lines}");

        assert_eq!(broken_diagrams(good), []);
        assert_eq!(broken_diagrams("No diagram, and `mermaid` inline."), []);
        let open = broken_diagrams("```mermaid\nflowchart TD\n  A --> B\n\nAnd so it goes on.");
        assert!(broken_lines(&open).contains("no closing line"), "{open:?}");
    }

    // CEP-FR-TKHR: a diagram that a known text holds is not new, and each other
    // broken one is named under its file.
    #[test]
    fn only_the_new_broken_diagrams_of_the_files_are_named() {
        let own = "```mermaid\nsequenceDiagram\n  A->>: hi ->>\n```\n";
        let new = "```mermaid\nsequenceDiagram\n  B->>: no ->>\n```\n";
        let (both, crlf) = (format!("{own}\n{new}"), own.replace('\n', "\r\n"));
        let (calm, other) = ("{\"nodes\": [{}]}", "{\"nodes\": [{}, {}]}");
        for (name, path, known, content, place) in [
            ("the same", "a.md", own, own, None),
            ("other line ends", "a.md", crlf.as_str(), own, None),
            ("a new one", "a.md", own, both.as_str(), Some("- Diagram 2 of 2 (`mermaid`")),
            ("the same file", "a.calm.json", calm, calm, None),
            ("a changed file", "a.calm.json", calm, other, Some("- Diagram 1 of 1 (`calm`")),
        ] {
            let lines = broken_file_lines(&[WrittenFile { path, content, known: &[known] }]);
            match (&lines, place) {
                (None, None) => {}
                (Some(lines), Some(place)) => {
                    assert!(
                        lines.starts_with(&format!("In `{path}`:\n{place}")),
                        "{name}: {lines}"
                    );
                    assert_eq!(lines.matches("- Diagram").count(), 1, "{name}: {lines}");
                }
                _ => panic!("{name}: {lines:?}"),
            }
        }
        let file = |path| WrittenFile { path, content: own, known: &[] };
        let lines = broken_file_lines(&[file("a.md"), file("b.md")]).expect("broken");
        assert!(
            lines.starts_with("In `a.md`:\n- ") && lines.contains("\nIn `b.md`:\n- "),
            "{lines}"
        );
    }
}
