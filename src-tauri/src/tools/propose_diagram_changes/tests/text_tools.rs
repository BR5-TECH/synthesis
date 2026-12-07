//! The text tools refuse a text change that touches a Mermaid or CALM diagram,
//! with the place of the change, and record nothing (PDC-FR-JJTZ,
//! PPC-FR-NHUB). The diagram tool is the one way to change a diagram
//! (PDM-FR-IGRM). Both text tools are reached through the fixture of this
//! tool, so each scenario runs for a draft origin and for an artifact origin.

use serde_json::json;

use super::calm::{CALM_A, MIXED};
use super::refusals::assert_correctable;
use super::*;

/// The refusal text of the text tool of `subject`.
fn inside(subject: Subject) -> &'static str {
    match subject {
        Subject::Draft => crate::tools::propose_draft_changes::PROPOSAL_INSIDE_DIAGRAM,
        Subject::Artifact => crate::tools::propose_prompt_changes::PROPOSAL_INSIDE_DIAGRAM,
    }
}

/// The refusal of a text call, with the proof that it wrote nothing.
fn refused_text(f: &Fixture, call: impl FnOnce() -> Result<(), ToolRefusal>) -> ToolRefusal {
    let before = f.world();
    let refusal = call().expect_err("refused");
    assert_eq!(f.world(), before, "a refused call writes nothing");
    assert_correctable(&refusal);
    refusal
}

// PDC-FR-JJTZ, PPC-FR-NHUB: a text change whose range is in a Mermaid fence or
// in a CALM fence, or that takes a marker line of a fence, is refused with its
// place in the list.
#[test]
fn a_text_change_inside_a_diagram_is_refused_with_its_place() {
    for subject in SUBJECTS {
        let f = Fixture::with_body(subject, MIXED);
        let message = inside(subject);
        for (hunks, at, of) in [
            (json!([{ "before": "  A --> B", "after": "  A --> Q" }]), 1, 1),
            (
                json!([
                    { "before": "Intro line.", "after": "Intro text." },
                    { "before": "\"unique-id\": \"api\"", "after": "\"unique-id\": \"web\"" },
                ]),
                2,
                2,
            ),
            (json!([{ "before": "Middle line.\n\n```calm", "after": "Middle line." }]), 1, 1),
        ] {
            let refusal = refused_text(&f, || f.offer_text_hunks(hunks.clone()));
            assert_eq!(
                refusal,
                ToolRefusal::InvalidArgumentsAt { message, at, of },
                "{subject:?}: {hunks}",
            );
        }
    }
}

// PDC-FR-JJTZ, PPC-FR-NHUB: an insertion anchored inside a fence, and a change
// whose `after` holds a diagram fence, are refused too.
#[test]
fn an_insertion_inside_a_fence_or_a_new_fence_is_refused() {
    for subject in SUBJECTS {
        let f = Fixture::with_body(subject, MIXED);
        let message = inside(subject);
        for hunks in [
            json!([{ "after_text": "flowchart TD", "after": "\n  B --> C" }]),
            json!([{ "before": "End line.", "after": "End line.\n\n```mermaid\ngraph LR\n  X --> Y\n```" }]),
            json!([{ "after_text": "End line.", "after": "\n\n```calm\n{\"nodes\": []}\n```" }]),
        ] {
            let refusal = refused_text(&f, || f.offer_text_hunks(hunks.clone()));
            assert_eq!(
                refusal,
                ToolRefusal::InvalidArgumentsAt { message, at: 1, of: 1 },
                "{subject:?}: {hunks}",
            );
        }
        let text = refused_text(&f, || f.offer_text("  A --> B", "  A --> Q")).to_string();
        assert!(text.contains("propose_diagram_changes"), "{text}");
    }
}

// PDC-FR-JJTZ, PPC-FR-NHUB: a change just next to a fence, which keeps the
// marker lines whole, is recorded.
#[test]
fn a_text_change_next_to_a_diagram_is_recorded() {
    for subject in SUBJECTS {
        let f = Fixture::with_body(subject, MIXED);
        f.offer_text_hunks(json!([
            { "before": "Middle line.", "after": "Centre line." },
            { "after_text": "End line.", "after": "\n\nA new closing line." },
        ]))
        .expect("recorded");
        let standing = f.one();
        assert_eq!(standing.hunks.len(), 2, "{subject:?}");
        assert!(standing.hunks.iter().all(|h| !h.diagram));
    }
}

// PDC-FR-JJTZ, PPC-FR-NHUB: the `change` and `add` entries of an update are
// held to the same rule, each with the place of the update.
#[test]
fn an_update_that_touches_a_diagram_is_refused_with_its_place() {
    for subject in SUBJECTS {
        let f = Fixture::with_body(subject, MIXED);
        f.offer_text("Middle line.", "Centre line.").expect("recorded");
        let id = f.one().hunks[0].id.clone();
        let message = inside(subject);

        let refusal = refused_text(&f, || {
            f.text_updates(json!([
                { "action": "change", "id": id, "before": "Middle line.", "after": "Centre." },
                { "action": "add", "before": CALM_A, "after": "{\"nodes\": []}" },
            ]))
        });
        assert_eq!(refusal, ToolRefusal::InvalidUpdateAt { message, at: 2, of: 2 }, "{subject:?}");

        let refusal = refused_text(&f, || {
            f.text_updates(json!([
                { "action": "change", "id": id, "after_text": "flowchart TD", "after": "\n  B --> C" },
            ]))
        });
        assert_eq!(refusal, ToolRefusal::InvalidUpdateAt { message, at: 1, of: 1 }, "{subject:?}");

        f.text_updates(json!([
            { "action": "change", "id": id, "before": "Middle line.", "after": "Centre." },
        ]))
        .expect("an update next to the diagram is recorded");
    }
}

// PPC-FR-NHUB: a `content` call whose new text changes a diagram is refused,
// and one that changes only the text around it is recorded.
#[test]
fn a_content_call_that_changes_a_diagram_is_refused() {
    let f = Fixture::with_body(Subject::Artifact, MIXED);
    let changed = MIXED.replace("\"api\"", "\"web\"");
    let refusal = refused_text(&f, || f.text_content(&changed));
    assert!(
        matches!(
            refusal,
            ToolRefusal::InvalidArgumentsAt { message, .. }
                if message == crate::tools::propose_prompt_changes::PROPOSAL_INSIDE_DIAGRAM
        ),
        "{refusal:?}",
    );

    f.text_content(&MIXED.replace("Middle line.", "Centre line.")).expect("recorded");
    assert!(f.one().hunks.iter().all(|h| !h.diagram));
}
