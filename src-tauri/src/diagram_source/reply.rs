//! The broken diagrams of a text that an agent wrote: a comment
//! (`CVL-conversation-loop.md` CVL-FR-KGDP, CVL-FR-EFYJ) or a new document
//! (`CDT-create-document-tool.md` CDT-FR-WWNK).

use std::time::Instant;

use super::{check_calm, check_source_within, SourceFault, PARSE_DEADLINE};
use crate::text_hunks::fences::{find_fences, DiagramKind};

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
    let fences = find_fences(body);
    let of = fences.len();
    let started = Instant::now();
    fences
        .into_iter()
        .enumerate()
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
    let name = path.to_ascii_lowercase();
    if name.ends_with(".md") || name.ends_with(".markdown") {
        broken_diagrams(content)
    } else if name.ends_with(".calm.json") && !content.is_empty() {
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
}
