//! CALM diagrams in a Markdown file: a change, an addition, and a removal of a
//! ```` ```calm ```` fence, and the check of a new CALM source (PDM-FR-GOEY,
//! PDM-FR-KLQK, PDM-FR-HOQI, PDM-FR-PEWN).

use super::refusals::{assert_correctable, refused};
use super::*;
use crate::diagram_source::CALM_NOT_AN_OBJECT;
use crate::draft_proposals::anchors::HunkKind;

/// A file with one Mermaid diagram and one CALM diagram.
pub(super) const MIXED: &str = "# Spec\n\nIntro line.\n\n```mermaid\nflowchart TD\n  A --> B\n```\n\nMiddle line.\n\n```calm\n{\"nodes\": [{\"unique-id\": \"api\", \"node-type\": \"service\", \"name\": \"api\", \"description\": \"D.\"}]}\n```\n\nEnd line.\n";
/// The source of the CALM diagram in `MIXED`.
pub(super) const CALM_A: &str = "{\"nodes\": [{\"unique-id\": \"api\", \"node-type\": \"service\", \"name\": \"api\", \"description\": \"D.\"}]}";
/// A valid new CALM source.
const CALM_B: &str = "{\"nodes\": [{\"unique-id\": \"api\", \"node-type\": \"service\", \"name\": \"api\", \"description\": \"D.\"}, {\"unique-id\": \"db\", \"node-type\": \"service\", \"name\": \"db\", \"description\": \"D.\"}]}";
/// Another valid CALM source.
const CALM_C: &str = "{\"nodes\": [], \"relationships\": []}";

fn with_kind(mut item: DiagramArg, kind: &str) -> DiagramArg {
    item.kind = Some(kind.to_string());
    item
}

/// The CALM refusal of `args`, with its place and its error. The text of the
/// refusal names the place, says that the source is not CALM, and carries the
/// error (PDM-FR-KLQK).
fn not_calm(f: &Fixture, args: ProposeDiagramChangesArgs) -> (String, usize, usize, bool) {
    let refusal = refused(f, args);
    assert_correctable(&refusal);
    let text = refusal.to_string();
    match refusal {
        ToolRefusal::NotValidCalm { error, at, of, update } => {
            let place = if update { "Update" } else { "Diagram edit" };
            assert!(text.starts_with(&format!("{place} {at} of {of}: ")), "{text}");
            assert!(text.contains("not a CALM document"), "{text}");
            assert!(text.contains(&error), "{text}");
            (error, at, of, update)
        }
        other => panic!("expected a CALM refusal, got {other:?}"),
    }
}

// PDM-FR-GOEY, PDM-FR-UITL: a change of a CALM fence is a diagram hunk whose
// fence stays a CALM fence, and the readable sides are the sources.
#[test]
fn a_change_of_a_calm_diagram_keeps_its_calm_fence() {
    for subject in SUBJECTS {
        let f = Fixture::with_body(subject, MIXED);
        f.propose(vec![change(CALM_A, CALM_B)]).expect("recorded");

        let standing = f.one();
        let hunk = &standing.hunks[0];
        assert!(hunk.diagram, "{subject:?}: a diagram hunk");
        assert_eq!(hunk.kind, HunkKind::Replace);
        assert_eq!(hunk.before_text(), format!("```calm\n{CALM_A}\n```"));
        assert_eq!(hunk.after_text(), format!("```calm\n{CALM_B}\n```"));
        assert_eq!(hunk.readable_before(), CALM_A);
        assert_eq!(hunk.readable_after(), CALM_B);
        assert!(standing.rows[0].2, "the ledger row carries the diagram flag");
        assert_eq!(f.body(), MIXED, "the file is not rewritten");
    }
}

// PDM-FR-UITL: the removal of a CALM fence is a deletion hunk.
#[test]
fn a_removal_of_a_calm_diagram_records_a_deletion_hunk() {
    for subject in SUBJECTS {
        let f = Fixture::with_body(subject, MIXED);
        f.propose(vec![removal(CALM_A)]).expect("recorded");

        let hunk = &f.one().hunks[0];
        assert!(hunk.diagram);
        assert_eq!(hunk.kind, HunkKind::Del);
        assert!(hunk.before_text().contains(&format!("```calm\n{CALM_A}\n```")), "{subject:?}");
    }
}

// PDM-FR-GOEY: an addition with `kind` set to `calm`, in any case, opens a
// ```` ```calm ```` fence. An addition with no `kind`, or with `mermaid`,
// opens a Mermaid fence.
#[test]
fn an_addition_opens_the_fence_of_its_kind() {
    for subject in SUBJECTS {
        for (word, opening, source) in [
            (Some("calm"), "```calm", CALM_C),
            (Some(" CALM "), "```calm", CALM_C),
            (Some("mermaid"), "```mermaid", SRC_B),
            (Some(""), "```mermaid", SRC_B),
            (None, "```mermaid", SRC_B),
        ] {
            let f = Fixture::new(subject);
            let mut item = addition(source, "End line.");
            item.kind = word.map(str::to_string);
            f.propose(vec![item]).expect("recorded");

            let hunk = &f.one().hunks[0];
            assert!(hunk.diagram);
            assert_eq!(hunk.kind, HunkKind::Add);
            assert_eq!(hunk.after_text(), format!("\n\n{opening}\n{source}\n```"), "{word:?}");
            assert_eq!(hunk.readable_after(), source);
            assert_eq!(f.body(), BODY);
        }
    }
}

// PDM-FR-GOEY: a `kind` that is not `mermaid` or `calm` is refused with the
// place of the addition, and nothing is recorded.
#[test]
fn an_unknown_kind_is_refused_with_its_place() {
    for subject in SUBJECTS {
        let f = Fixture::new(subject);
        for word in ["plantuml", "json", "calm.json"] {
            let refusal = refused(
                &f,
                f.args(vec![change(SRC_A, SRC_A2), with_kind(addition(CALM_C, "End line."), word)]),
            );
            assert_correctable(&refusal);
            assert_eq!(
                refusal,
                ToolRefusal::InvalidDiagramAt { message: UNKNOWN_DIAGRAM_KIND, at: 2, of: 2 },
                "{word}",
            );
        }
    }
}

// PDM-FR-GOEY: a change keeps the kind of the diagram it changes, and its
// `kind` is not read.
#[test]
fn a_change_keeps_the_kind_of_its_diagram_whatever_kind_it_names() {
    for subject in SUBJECTS {
        let f = Fixture::with_body(subject, MIXED);
        f.propose(vec![with_kind(change(CALM_A, CALM_B), "mermaid")]).expect("recorded");
        assert_eq!(f.one().hunks[0].after_text(), format!("```calm\n{CALM_B}\n```"));

        let f = Fixture::with_body(subject, MIXED);
        f.propose(vec![with_kind(change(SRC_A, SRC_A2), "plantuml")]).expect("recorded");
        assert!(f.one().hunks[0].after_text().starts_with("```mermaid\n"));
    }
}

// PDM-FR-KLQK: a new CALM source that is not JSON, that has no `nodes` array,
// that is a top-level array, or that is empty is refused with the error and
// the place, and nothing is recorded.
#[test]
fn an_invalid_calm_source_is_refused_with_its_place() {
    for subject in SUBJECTS {
        let f = Fixture::with_body(subject, MIXED);
        for (source, error) in [
            ("{\"nodes\": [", "The JSON does not parse: "),
            ("{\"edges\": []}", CALM_NOT_AN_OBJECT),
            ("[{\"nodes\": []}]", CALM_NOT_AN_OBJECT),
            ("  \n", "The source is empty."),
        ] {
            let (message, at, of, update) =
                not_calm(&f, f.args(vec![change(SRC_A, SRC_A2), change(CALM_A, source)]));
            assert!(message.starts_with(error), "{source:?}: {message}");
            assert_eq!((at, of, update), (2, 2, false));
        }

        // An addition of kind `calm` is checked as CALM.
        let (message, at, ..) =
            not_calm(&f, f.args(vec![with_kind(addition(SRC_B, "End line."), "calm")]));
        assert!(message.starts_with("The JSON does not parse: "), "{message}");
        assert_eq!(at, 1);
    }
}

// PDM-FR-HOQI, PDM-FR-KLQK: the new source is checked by the kind of the fence
// it changes. A Mermaid source on a CALM fence and a CALM source on a Mermaid
// fence are both refused.
#[test]
fn a_source_of_the_other_kind_is_refused() {
    for subject in SUBJECTS {
        let f = Fixture::with_body(subject, MIXED);
        let (message, ..) = not_calm(&f, f.args(vec![change(CALM_A, SRC_A2)]));
        assert!(message.starts_with("The JSON does not parse: "), "{message}");

        let refusal = refused(&f, f.args(vec![change(SRC_A, CALM_B)]));
        assert!(
            matches!(refusal, ToolRefusal::NotValidMermaid { at: 1, of: 1, .. }),
            "{refusal:?}"
        );
    }
}

// PDM-FR-CEZB, PDM NFR: a fence line in a CALM source and a CALM source over
// the size bound are refused.
#[test]
fn a_fence_line_or_an_oversized_calm_source_is_refused() {
    let f = Fixture::with_body(Subject::Draft, MIXED);
    let refusal = refused(&f, f.args(vec![change(CALM_A, "{\"nodes\": []}\n```")]));
    assert_eq!(refusal, ToolRefusal::InvalidDiagramAt { message: FENCE_IN_SOURCE, at: 1, of: 1 });

    let big = format!("{{\"nodes\": [], \"pad\": \"{}\"}}", "x".repeat(256 * 1024));
    let (message, ..) = not_calm(&f, f.args(vec![change(CALM_A, &big)]));
    assert_eq!(message, "The source is too large.");
}

// PDM-FR-GOEY, PDM-FR-KLQK: an update adds a CALM diagram with `kind`, and a
// `change` of a CALM diagram hunk is checked as CALM, with the place of the
// update.
#[test]
fn an_update_adds_and_checks_calm_diagrams() {
    for subject in SUBJECTS {
        let f = Fixture::with_body(subject, MIXED);
        f.propose(vec![change(CALM_A, CALM_B)]).expect("recorded");
        let id = f.one().hunks[0].id.clone();
        // A new turn: the flag of the first call is cleared.
        f.proposed.store(false, Ordering::SeqCst);

        let mut add = entry("add", None, None, Some(CALM_C), Some("Intro line."));
        add.kind = Some("calm".into());
        let bad = entry("change", Some(&id), Some(CALM_A), Some("not json"), None);
        let (_, at, of, update) = not_calm(&f, f.updating(vec![add.clone(), bad]));
        assert_eq!((at, of, update), (2, 2, true));

        let mut unknown = add.clone();
        unknown.kind = Some("svg".into());
        let refusal = refused(&f, f.updating(vec![unknown]));
        assert_eq!(
            refusal,
            ToolRefusal::InvalidUpdateAt { message: UNKNOWN_DIAGRAM_KIND, at: 1, of: 1 }
        );

        f.call(f.updating(vec![add])).expect("updated");
        let standing = f.one();
        let added = standing.hunks.iter().find(|h| h.kind == HunkKind::Add).expect("added");
        assert!(added.diagram);
        assert_eq!(added.after_text(), format!("\n\n```calm\n{CALM_C}\n```"));
    }
}

static CALM_LOG: LogBuffer = LogBuffer::new();

// PDM-FR-PEWN: a CALM refusal logs its code and its place, and neither the
// source nor the parse error.
#[test]
fn a_calm_refusal_logs_its_code_and_no_source() {
    for subject in SUBJECTS {
        let f = Fixture::with_body(subject, MIXED);
        CALM_LOG.clear();
        let bad = "{\"nodes\": [\"Zanzibarnode\"";
        let refusal =
            block_on(f.tool().with_buffer(&CALM_LOG).call(f.args(vec![change(CALM_A, bad)])))
                .expect_err("refused");
        let ToolRefusal::NotValidCalm { error, .. } = &refusal else {
            panic!("expected a CALM refusal, got {refusal:?}");
        };

        for domain in [Domain::Ai, Domain::Backend] {
            let records = records(&CALM_LOG, domain);
            let warn = records.iter().find(|r| r.level == LogLevel::Warn).expect("the refusal");
            let fields = serde_json::to_value(&warn.fields).expect("fields");
            assert_eq!(fields["refusal"], "not_valid_calm");
            assert_eq!(fields["reason"], "invalid_arguments");
            assert_eq!(fields["refusalAt"], 1);
            let whole = format!("{} {}", warn.message, fields);
            assert!(!whole.contains(error.as_str()), "no parse error: {whole}");
            for text in ["Zanzibar", "unique-id", "nodes"] {
                assert!(!whole.contains(text), "the record carries {text:?}: {whole}");
            }
        }
    }
}
