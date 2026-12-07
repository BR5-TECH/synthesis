//! Tests for the text hunks that touch a diagram
//! (`PDC-propose-draft-changes-tool.md` PDC-FR-JJTZ,
//! `PPC-propose-prompt-changes-tool.md` PPC-FR-NHUB).

use super::guard::{first_in_document, first_in_update};
use super::hunks::{plan, ProposedHunk};
use super::updates::{plan_update, Standing, UpdateEntry};

fn ids() -> impl FnMut() -> String {
    let mut n = 0;
    move || {
        n += 1;
        format!("h{n}")
    }
}

fn some(text: &str) -> Option<String> {
    Some(text.to_string())
}

fn replace(before: &str, after: &str) -> ProposedHunk {
    ProposedHunk::from_fields(some(before), some(after), None, None, None, None)
}

fn delete(before: &str) -> ProposedHunk {
    ProposedHunk::from_fields(some(before), None, None, None, None, None)
}

fn insert(after_text: &str, after: &str) -> ProposedHunk {
    ProposedHunk::from_fields(None, some(after), some(after_text), None, None, None)
}

/// A prompt with one Mermaid fence and one CALM fence.
const PROMPT: &str =
    "Intro.\n\n```mermaid\nA-->B\n```\n\nMiddle.\n\n```calm\n{\"nodes\": []}\n```\n\nEnd.\n";

/// The place of the first hunk of `hunks` that touches a diagram, once they are
/// planned against `PROMPT`.
fn touching(hunks: &[ProposedHunk]) -> Option<usize> {
    let doc = plan(PROMPT, hunks, ids()).expect("the hunks are placed");
    first_in_document(PROMPT, &doc)
}

// PDC-FR-JJTZ: a hunk whose range overlaps a Mermaid fence or a CALM fence
// touches a diagram, with the place of the hunk.
#[test]
fn a_hunk_over_a_fence_of_either_kind_touches_a_diagram() {
    assert_eq!(touching(&[replace("A-->B", "A-->C")]), Some(1));
    assert_eq!(touching(&[replace("Middle.", "Centre."), replace("[]", "[1]")]), Some(2));
    assert_eq!(touching(&[replace("Intro.\n\n```mermaid", "Intro.\n\n```text")]), Some(1));
    assert_eq!(touching(&[delete("```\n\nEnd.")]), Some(1));
    assert_eq!(touching(&[replace("Middle.\n\n```calm", "Middle.")]), Some(1));
}

// PDC-FR-JJTZ: an insertion anchored inside a fence touches it, and so does an
// insertion that joins a marker line.
#[test]
fn an_insertion_inside_a_fence_touches_a_diagram() {
    assert_eq!(touching(&[insert("A-->B", "\nB-->C")]), Some(1));
    assert_eq!(touching(&[insert("{\"nodes\": []}\n```", " trailing")]), Some(1));
    assert_eq!(touching(&[insert("Middle.\n\n", "Lead in ")]), Some(1));
}

// PDC-FR-JJTZ: a hunk whose `after` holds a diagram fence adds a diagram, so it
// is refused too, of either kind, closed or not.
#[test]
fn a_hunk_that_adds_a_fence_touches_a_diagram() {
    assert_eq!(touching(&[replace("Middle.", "Middle.\n\n```mermaid\nX-->Y\n```")]), Some(1));
    assert_eq!(touching(&[insert("End.", "\n\n~~~CALM\n{}\n~~~")]), Some(1));
    assert_eq!(touching(&[insert("End.", "\n\n```calm\n{}")]), Some(1));
    // A code block of another language is not a diagram.
    assert_eq!(touching(&[insert("End.", "\n\n```rust\nfn x() {}\n```")]), None);
}

// PDC-FR-JJTZ: a change just next to a fence keeps the marker lines whole and
// is not refused.
#[test]
fn a_change_next_to_a_fence_does_not_touch_it() {
    assert_eq!(touching(&[replace("Intro.", "Opening.")]), None);
    assert_eq!(touching(&[replace("Middle.", "Centre.")]), None);
    assert_eq!(touching(&[insert("A-->B\n```\n", "\nAfter the diagram.\n")]), None);
    assert_eq!(touching(&[insert("{\"nodes\": []}\n```", "\n\nNote.")]), None);
    assert_eq!(touching(&[delete("\n\nEnd.")]), None);
    assert_eq!(touching(&[replace("Intro.\n\n", "Opening.\n\n")]), None);
}

// PDC-FR-JJTZ: a prompt with no diagram has nothing to touch, and an unclosed
// diagram fence runs to the end of the text.
#[test]
fn an_unclosed_fence_runs_to_the_end_and_no_fence_touches_nothing() {
    let plain = "One.\n\n```rust\nlet x = 1;\n```\n";
    let doc = plan(plain, &[replace("let x = 1;", "let x = 2;")], ids()).unwrap();
    assert_eq!(first_in_document(plain, &doc), None);
    let open = "One.\n\n```calm\n{}\n\nTwo.\n";
    let doc = plan(open, &[replace("Two.", "Three.")], ids()).unwrap();
    assert_eq!(first_in_document(open, &doc), Some(1));
}

// PDC-FR-JJTZ: the `change` and `add` entries of an update are held to the
// same rule, each with its own place. A `withdraw` is never refused.
#[test]
fn an_update_change_or_add_inside_a_fence_is_named_by_its_place() {
    let doc = plan(PROMPT, &[replace("Intro.", "Opening."), replace("End.", "Fin.")], ids())
        .expect("two text hunks");
    let live = |_: &str| Some(Standing::Live);
    let mut n = 10;
    let mint = || {
        n += 1;
        format!("h{n}")
    };
    let entries = [
        UpdateEntry::Withdraw { id: "h2".into(), diagram: false },
        UpdateEntry::Change { id: "h1".into(), hunk: replace("Intro.", "Start.") },
        UpdateEntry::Add(replace("A-->B", "A-->Z")),
    ];
    let planned = plan_update(PROMPT, &doc, live, &entries, mint).expect("the entries place");
    assert_eq!(first_in_update(PROMPT, &planned, &entries), Some(3));

    let entries = [UpdateEntry::Change { id: "h1".into(), hunk: insert("A-->B", "\nB-->C") }];
    let planned = plan_update(PROMPT, &doc, live, &entries, ids()).expect("the entry places");
    assert_eq!(first_in_update(PROMPT, &planned, &entries), Some(1));

    let entries = [UpdateEntry::Add(replace("Middle.", "Centre."))];
    let planned = plan_update(PROMPT, &doc, live, &entries, ids()).expect("the entry places");
    assert_eq!(first_in_update(PROMPT, &planned, &entries), None);
}

// PDC-FR-JJTZ: a diagram hunk is the change of a diagram, so the guard never
// refuses it.
#[test]
fn a_diagram_hunk_is_never_refused_by_the_guard() {
    let hunk = ProposedHunk::diagram_fields(some("A-->B"), some("A-->C"), None, None, None, None);
    let doc = plan(PROMPT, &[hunk], ids()).unwrap();
    assert_eq!(first_in_document(PROMPT, &doc), None);
}

// PDC-FR-JJTZ: the guard reads a prompt with CRLF line ends and with
// multi-byte text before a fence as it reads the same prompt with LF ends.
#[test]
fn crlf_line_ends_and_multi_byte_text_do_not_move_the_fences() {
    let prompt = "Überblick — Ünïcode.\r\n\r\n```calm\r\n{\"nodes\": []}\r\n```\r\n\r\nEnde ✓.\r\n";
    let check = |hunks: &[ProposedHunk]| {
        let doc = plan(prompt, hunks, ids()).expect("the hunks are placed");
        first_in_document(prompt, &doc)
    };
    assert_eq!(check(&[replace("[]", "[1]")]), Some(1));
    assert_eq!(check(&[replace("Ünïcode.", "Text.")]), None);
    assert_eq!(check(&[replace("Ende ✓.", "Schluss.")]), None);
    assert_eq!(check(&[insert("Ünïcode.", " Mehr ✓")]), None);
}
