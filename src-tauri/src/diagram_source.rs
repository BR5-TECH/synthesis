//! The check of a diagram source that an agent wrote: a proposal
//! (`PDM-propose-diagram-changes-tool.md` PDM-FR-HOQI, PDM-FR-KLQK,
//! PDM-FR-CEZB) and a `Diagram` of an agent surface
//! (`AUI-agent-ui-surfaces.md` AUI-FR-XOVH).
//!
//! A CALM source is valid when it passes the checks of a read of the frontend
//! before the layout (PDM-FR-KLQK, CLM-FR-IOJT, `calm`).
//!
//! A source is valid when `merman`, the Rust Mermaid parser of the backend,
//! reads it as a diagram. The Editor renders with the JavaScript `mermaid`
//! library, so the two parsers can disagree about one source. The Editor
//! render decides what the author sees (PDM-FR-HOQI, EDT-FR-XTEB). The parser
//! runs in the backend, works offline, and runs no script from the source. A
//! parse has a size bound and a deadline, so a call never holds the turn.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::time::Duration;

use merman::{OperationControl, Renderer};

mod calm;
mod reply;

pub use reply::{
    broken_diagrams, broken_file_lines, broken_in_file, broken_lines, new_broken_diagrams,
    BrokenDiagram, WrittenFile,
};

/// PDM-FR-HOQI: the largest source the tool parses, in bytes.
pub const MAX_SOURCE_BYTES: usize = 256 * 1024;

/// PDM-FR-HOQI: the time one parse may take.
pub const PARSE_DEADLINE: Duration = Duration::from_secs(5);

/// PDM-FR-HOQI: the most characters of a parse error the model reads.
pub const ERROR_CHARS: usize = 500;

/// Why a new source is refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceFault {
    /// PDM-FR-HOQI: the source does not parse as Mermaid. Carries the parse
    /// error, cut to `ERROR_CHARS`.
    NotMermaid(String),
    /// PDM-FR-KLQK: the source is not a CALM document. Carries the reason:
    /// the error of the step that failed, cut to `ERROR_CHARS`.
    NotCalm(String),
    /// PDM-FR-CEZB: a line of the source would end the code fence.
    FenceInSource,
}

/// PDM-FR-CEZB: whether a line starts with three or more backticks or tildes.
fn closes_a_fence(line: &str) -> bool {
    let trimmed = line.trim_start();
    ['`', '~'].iter().any(|mark| trimmed.chars().take_while(|c| c == mark).count() >= 3)
}

/// PDM-FR-HOQI, PDM-FR-CEZB: `Ok` for a source that is valid Mermaid and safe
/// to put in a fence, else the fault.
pub fn check_source(source: &str) -> Result<(), SourceFault> {
    check_source_within(source, PARSE_DEADLINE)
}

/// `check_source` with the deadline `limit`.
pub fn check_source_within(source: &str, limit: Duration) -> Result<(), SourceFault> {
    if source.trim().is_empty() {
        return Err(SourceFault::NotMermaid("The source is empty.".to_string()));
    }
    if source.len() > MAX_SOURCE_BYTES {
        return Err(SourceFault::NotMermaid("The source is too large.".to_string()));
    }
    if source.lines().any(closes_a_fence) {
        return Err(SourceFault::FenceInSource);
    }
    let control = OperationControl::new().with_deadline(limit);
    let outcome =
        catch_unwind(AssertUnwindSafe(|| Renderer::new().parse_semantic(source, control)));
    match outcome {
        Ok(Ok(Some(_))) => Ok(()),
        Ok(Ok(None)) => {
            Err(SourceFault::NotMermaid("The source does not hold a Mermaid diagram.".to_string()))
        }
        Ok(Err(error)) => Err(SourceFault::NotMermaid(bounded(&error.to_string()))),
        Err(_) => Err(SourceFault::NotMermaid("The parser stopped on this source.".to_string())),
    }
}

/// PDM-FR-KLQK: the reason of a top level that is not a CALM document. The CALM
/// schema takes a document with no `nodes`, which draws nothing.
pub const CALM_NOT_AN_OBJECT: &str = "The top level is not a JSON object with a `nodes` array.";

/// PDM-FR-KLQK, PDM-FR-CEZB: `Ok` for a source that is a CALM document, else
/// the fault. `fenced` is false for the whole file of an Architecture file,
/// which has no fence for a line to end.
pub fn check_calm(source: &str, fenced: bool) -> Result<(), SourceFault> {
    if source.trim().is_empty() {
        return Err(SourceFault::NotCalm("The source is empty.".to_string()));
    }
    // PDM NFR: a source over the bound is refused by its kind before it is read.
    if source.len() > MAX_SOURCE_BYTES {
        return Err(SourceFault::NotCalm("The source is too large.".to_string()));
    }
    if fenced && source.lines().any(closes_a_fence) {
        return Err(SourceFault::FenceInSource);
    }
    match serde_json::from_str::<serde_json::Value>(source) {
        Err(error) => Err(SourceFault::NotCalm(format!(
            "The JSON does not parse: {}",
            bounded(&error.to_string())
        ))),
        Ok(value) if !value.get("nodes").is_some_and(serde_json::Value::is_array) => {
            Err(SourceFault::NotCalm(CALM_NOT_AN_OBJECT.to_string()))
        }
        Ok(document) => calm::check_document(&document).map_err(|fault| {
            SourceFault::NotCalm(bounded(&format!("{} {}", fault.statement, fault.reason)))
        }),
    }
}

/// The parse error, on one line and cut to `ERROR_CHARS` by character.
fn bounded(text: &str) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= ERROR_CHARS {
        return flat;
    }
    let cut: String = flat.chars().take(ERROR_CHARS).collect();
    format!("{cut}…")
}

#[cfg(test)]
mod tests {
    use super::*;

    // PDM-FR-HOQI: a source that the parser reads is valid.
    #[test]
    fn a_valid_flowchart_passes() {
        assert_eq!(check_source("flowchart TD\n  A[Start] --> B[Done]"), Ok(()));
    }

    // PDM-FR-HOQI: sources that the Editor renders as diagrams are not refused.
    // They cover the chart types of the Editor hint sets, with labels, quoted
    // text, a comment line, and a front matter block.
    #[test]
    fn sources_that_the_editor_renders_are_not_refused() {
        let sources = [
            "flowchart LR\n  A[\"Quoted: text\"] -->|yes| B(Round)\n  B --> C{Choice}\n  %% comment\n  C -.-> D((End))",
            "---\ntitle: Flow\n---\nflowchart TD\n  subgraph one [Group]\n    A --> B\n  end",
            "sequenceDiagram\n  participant A as Alice\n  A->>B: Hello\n  B-->>A: Reply\n  Note over A,B: Done",
            "classDiagram\n  class Animal {\n    +String name\n    +eat()\n  }\n  Animal <|-- Dog",
            "stateDiagram-v2\n  [*] --> Idle\n  Idle --> Busy : start\n  Busy --> [*]",
            "erDiagram\n  CUSTOMER ||--o{ ORDER : places",
            "gantt\n  title Plan\n  dateFormat YYYY-MM-DD\n  section One\n  Task :a1, 2026-01-01, 3d",
            "pie title Share\n  \"A\" : 40\n  \"B\" : 60",
            "mindmap\n  root((Idea))\n    Branch\n      Leaf",
        ];
        for source in sources {
            assert_eq!(
                check_source(source),
                Ok(()),
                "refused a source that the Editor renders: {source}"
            );
        }
    }

    // PDM-FR-HOQI: an empty source and a source that is not a diagram are refused.
    #[test]
    fn an_empty_source_and_plain_text_are_refused() {
        assert!(matches!(check_source("  \n"), Err(SourceFault::NotMermaid(_))));
        assert!(matches!(check_source("this is not a diagram"), Err(SourceFault::NotMermaid(_))));
    }

    // PDM-FR-HOQI: a broken diagram is refused with a bounded parse error.
    #[test]
    fn a_broken_diagram_is_refused_with_a_bounded_error() {
        match check_source("sequenceDiagram\n  A->>: oops ->>") {
            Err(SourceFault::NotMermaid(message)) => {
                assert!(!message.is_empty());
                assert!(message.chars().count() <= ERROR_CHARS + 1);
            }
            other => panic!("expected a parse error, got {other:?}"),
        }
    }

    // PDM-FR-CEZB: a line that would end the fence is refused.
    #[test]
    fn a_fence_line_in_the_source_is_refused() {
        let source = "flowchart TD\n  A --> B\n```\n";
        assert_eq!(check_source(source), Err(SourceFault::FenceInSource));
        assert_eq!(check_source("flowchart TD\n~~~"), Err(SourceFault::FenceInSource));
    }

    // PDM-FR-HOQI: a source over the size bound is refused before it is parsed.
    #[test]
    fn a_source_over_the_bound_is_refused() {
        let big = format!("flowchart TD\n{}", "  A --> B\n".repeat(MAX_SOURCE_BYTES / 8));
        assert!(matches!(check_source(&big), Err(SourceFault::NotMermaid(_))));
    }

    fn calm_fault(source: &str, fenced: bool) -> String {
        match check_calm(source, fenced) {
            Err(SourceFault::NotCalm(message)) => message,
            other => panic!("expected a CALM fault for {source:?}, got {other:?}"),
        }
    }

    // PDM-FR-KLQK: a document that CALM 1.3 takes passes, and so does one with an
    // empty list of nodes. The checks themselves are tested in `calm`.
    #[test]
    fn a_json_object_with_a_nodes_array_passes() {
        for source in [
            "{\"nodes\": []}",
            "{\n  \"nodes\": [{\"unique-id\": \"api\", \"node-type\": \"service\", \"name\": \"api\", \"description\": \"D.\"}],\n  \"relationships\": []\n}",
        ] {
            assert_eq!(check_calm(source, true), Ok(()), "{source}");
            assert_eq!(check_calm(source, false), Ok(()), "{source}");
        }
    }

    // PDM-FR-KLQK: a source that is not JSON is refused with the parse error,
    // on one line and bounded.
    #[test]
    fn a_source_that_is_not_json_is_refused_with_the_parse_error() {
        let message = calm_fault("{\"nodes\": [", true);
        assert!(message.starts_with("The JSON does not parse: "), "{message}");
        assert!(!message.contains('\n'), "{message}");
        let message = calm_fault(&format!("{{\"{}\" 1}}", "k".repeat(2_000)), true);
        assert!(message.chars().count() <= "The JSON does not parse: ".len() + ERROR_CHARS + 1);
        assert!(calm_fault("flowchart TD\n  A --> B", true).starts_with("The JSON does not parse"));
    }

    // PDM-FR-KLQK: JSON that is not an object with a `nodes` array is refused, and
    // a document that fails a check carries its statement and its reason.
    #[test]
    fn json_with_no_nodes_array_is_refused() {
        for source in ["[1, 2]", "{\"edges\": []}", "{\"nodes\": {}}", "\"text\"", "null"] {
            assert_eq!(calm_fault(source, true), CALM_NOT_AN_OBJECT, "{source}");
        }
        let fault = calm_fault("{\"nodes\": [{\"unique-id\": \"api\"}]}", true);
        assert!(fault.starts_with("The CALM source does not match the CALM 1.3 schema. /nodes/0: "));
    }

    // PDM-FR-KLQK: an empty source and a source over the bound are refused.
    #[test]
    fn an_empty_or_too_large_calm_source_is_refused() {
        assert_eq!(calm_fault("", true), "The source is empty.");
        assert_eq!(calm_fault(" \n\t", false), "The source is empty.");
        let big = format!("{{\"nodes\": [], \"pad\": \"{}\"}}", "x".repeat(MAX_SOURCE_BYTES));
        assert_eq!(calm_fault(&big, true), "The source is too large.");
    }

    // PDM-FR-CEZB: a fenced CALM source must not hold a line that ends its
    // fence. The source of an Architecture file has no fence, so the check
    // does not apply to it.
    #[test]
    fn a_fence_line_is_refused_only_in_a_fenced_calm_source() {
        let source = "{\"nodes\": []}\n```";
        assert_eq!(check_calm(source, true), Err(SourceFault::FenceInSource));
        assert!(matches!(check_calm(source, false), Err(SourceFault::NotCalm(_))));
    }
}
