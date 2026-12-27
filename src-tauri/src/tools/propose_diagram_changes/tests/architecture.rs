//! An Architecture file (`*.calm.json`): one CALM diagram with no fence, which
//! a change proposes in whole (PDM-FR-NSGU, PDM-FR-KLQK). The text tool of an
//! artifact origin refuses such a file (PPC-FR-RSDW).

use super::refusals::{assert_correctable, refused};
use super::*;
use crate::diagram_source::CALM_NOT_AN_OBJECT;
use crate::draft_proposals::anchors::HunkKind;

/// The text of the Architecture file.
const ARCH: &str = "{\n  \"nodes\": [\n    {\"unique-id\": \"api\", \"node-type\": \"service\", \"name\": \"api\", \"description\": \"D.\"}\n  ]\n}\n";
/// A new whole text for it, with no line break at the end.
const ARCH_B: &str =
    "{\n  \"nodes\": [\n    {\"unique-id\": \"api\", \"node-type\": \"service\", \"name\": \"api\", \"description\": \"D.\"},\n    {\"unique-id\": \"db\", \"node-type\": \"service\", \"name\": \"db\", \"description\": \"D.\"}\n  ]\n}";

// PDM-FR-NSGU: a change of an Architecture file is one diagram hunk whose
// `before` is the whole file and whose `after` is the whole new file, with no
// fence. The readable sides are the texts themselves.
#[test]
fn a_change_of_an_architecture_file_is_one_whole_file_hunk() {
    let f = Fixture::architecture(ARCH);
    f.propose(vec![change(ARCH, ARCH_B)]).expect("recorded");

    let standing = f.one();
    assert_eq!(standing.hunks.len(), 1);
    let hunk = &standing.hunks[0];
    assert!(hunk.diagram, "a diagram hunk");
    assert_eq!(hunk.kind, HunkKind::Replace);
    assert_eq!(hunk.before_text(), ARCH, "the whole file");
    assert_eq!(hunk.after_text(), format!("{ARCH_B}\n"), "the whole new file keeps the end line");
    assert!(!hunk.after_text().contains("```"), "no fence");
    assert_eq!(hunk.readable_before(), ARCH);
    assert_eq!(hunk.readable_after(), format!("{ARCH_B}\n"));
    assert!(standing.rows[0].2, "the ledger row carries the diagram flag");
    assert_eq!(f.last_attachment().0, "prompt_proposal");
    assert_eq!(f.body(), ARCH, "the file is not rewritten");
}

// PDM-FR-NSGU: the `before` of the change may differ from the file in trailing
// white space at line ends and at the end, as the model often copies it.
#[test]
fn the_before_of_an_architecture_change_may_lose_its_trailing_white_space() {
    let f = Fixture::architecture(ARCH);
    f.propose(vec![change(ARCH.trim_end(), ARCH_B)]).expect("recorded");
    assert_eq!(f.one().hunks[0].before_text(), ARCH);
}

// PDM-FR-NSGU: an Architecture file holds one diagram, so an addition and a
// removal are refused with the place. A `before` that is a part of the file, not
// the whole file, is a diagram that is not found. Nothing is recorded.
#[test]
fn a_change_of_less_than_the_whole_architecture_file_is_refused() {
    let f = Fixture::architecture(ARCH);
    let partial = change("{\"unique-id\": \"api\", \"node-type\": \"service\", \"name\": \"api\", \"description\": \"D.\"}", ARCH_B);
    for (name, item, message) in [
        ("an addition", addition(ARCH_B, "\"nodes\": ["), ARCHITECTURE_ONE_DIAGRAM),
        ("a removal", removal(ARCH), ARCHITECTURE_ONE_DIAGRAM),
        ("a partial before", partial, DIAGRAM_NOT_FOUND),
    ] {
        let refusal = refused(&f, f.args(vec![item]));
        assert_correctable(&refusal);
        assert_eq!(refusal, ToolRefusal::InvalidDiagramAt { message, at: 1, of: 1 }, "{name}");
    }
}

// PDM-FR-KLQK, PDM-FR-NSGU: the new text of an Architecture file is checked
// as CALM. A fence line is not a fault of its own here, because the file has
// no fence: the text is then not JSON.
#[test]
fn the_new_text_of_an_architecture_file_is_checked_as_calm() {
    let f = Fixture::architecture(ARCH);
    for (source, start) in [
        ("{\"nodes\": [", "The JSON does not parse: "),
        ("{\"edges\": []}", CALM_NOT_AN_OBJECT),
        ("[]", CALM_NOT_AN_OBJECT),
        ("{\"nodes\": []}\n```", "The JSON does not parse: "),
    ] {
        let refusal = refused(&f, f.args(vec![change(ARCH, source)]));
        assert_correctable(&refusal);
        let ToolRefusal::NotValidCalm { error, at: 1, of: 1, update: false } = &refusal else {
            panic!("expected a CALM refusal for {source:?}, got {refusal:?}");
        };
        assert!(error.starts_with(start), "{source:?}: {error}");
    }
}

// PDM-FR-NSGU: an update changes the whole-file hunk to another whole text,
// and an `add` entry is refused with its place.
#[test]
fn an_update_of_an_architecture_hunk_stays_a_whole_file_hunk() {
    let f = Fixture::architecture(ARCH);
    f.propose(vec![change(ARCH, ARCH_B)]).expect("recorded");
    let id = f.one().hunks[0].id.clone();
    // A new turn: the flag of the first call is cleared.
    f.proposed.store(false, Ordering::SeqCst);

    let add = entry("add", None, None, Some(ARCH_B), Some("\"nodes\": ["));
    let refusal = refused(&f, f.updating(vec![add]));
    assert_eq!(
        refusal,
        ToolRefusal::InvalidUpdateAt { message: ARCHITECTURE_ONE_DIAGRAM, at: 1, of: 1 }
    );

    let newer = "{\"nodes\": []}";
    f.call(f.updating(vec![entry("change", Some(&id), Some(ARCH), Some(newer), None)]))
        .expect("updated");
    let standing = f.one();
    let live: Vec<_> =
        standing.hunks.iter().filter(|h| h.after_text() == "{\"nodes\": []}\n").collect();
    assert_eq!(live.len(), 1, "the changed hunk holds the new whole text");
    assert_eq!(live[0].before_text(), ARCH);
}

// PPC-FR-RSDW: the text tool refuses an Architecture file and names the
// diagram tool, for new changes and for updates, and records nothing.
#[test]
fn the_text_tool_refuses_an_architecture_file() {
    let f = Fixture::architecture(ARCH);
    let before = f.world();
    for refusal in [
        f.offer_text("\"api\"", "\"web\"").expect_err("refused"),
        f.text_updates(serde_json::json!([{ "action": "withdraw", "id": "h1" }]))
            .expect_err("refused"),
    ] {
        assert_correctable(&refusal);
        assert_eq!(refusal, ToolRefusal::ArchitectureFile(ARCHITECTURE.to_string()));
        let text = refusal.to_string();
        assert!(text.contains(ARCHITECTURE), "{text}");
        assert!(text.contains("propose_diagram_changes"), "{text}");
    }
    assert_eq!(f.world(), before, "a refused call writes nothing");
}
