//! The broken diagrams that a recording and an update refuse (CEP-FR-TKHR).

use super::*;
use crate::text_hunks::updates::UpdateEntry;

const GOOD: &str = "```mermaid\nsequenceDiagram\n  A->>B: hi\n  B->>A: bye\n```\n";
const BROKEN: &str = "```mermaid\nsequenceDiagram\n  A->>: hi ->>\n```\n";
const DESIGN: &str = "design.md";

/// A fixture whose change holds `design.md` with `text`.
fn with_design(text: &str) -> Fixture {
    let f = Fixture::new();
    let path = f.wc.path().join(format!("openspec/changes/{CHANGE}/{DESIGN}"));
    std::fs::write(path, text).expect("design");
    f
}

fn change(id: &str, before: &str, after: &str) -> ChangeUpdateEntry {
    let hunk = replace(DESIGN, before, after).hunk;
    ChangeUpdateEntry { entry: UpdateEntry::Change { id: id.into(), hunk }, path: None }
}

fn update(f: &Fixture, entry: ChangeUpdateEntry) -> Result<ChangeEditProposal, UpdateRefusal> {
    update_change_proposal(
        &f.handle(),
        &f.store,
        &f.sites,
        ChangeProposalUpdate {
            stream_id: STREAM,
            change: CHANGE,
            updates: &[entry],
            rationale: "Clearer. <spoken>Clearer.</spoken>",
            agent: &agent(),
            thread_id: &f.thread_id,
        },
    )
}

// CEP-FR-TKHR: a recording is refused for a diagram that it breaks, also where
// the hunk holds no fence, and not for one that the author wrote.
#[test]
fn a_recording_is_refused_for_the_diagrams_that_it_breaks() {
    let own = format!("{BROKEN}\nThe text.\n");
    for (name, design, hunk, place) in [
        ("a new file", None, new_file(DESIGN, BROKEN), Some("1 of 1")),
        (
            "a line in a diagram",
            Some(GOOD),
            replace(DESIGN, "A->>B: hi", "A->>: hi ->>"),
            Some("1 of 1"),
        ),
        ("a second diagram", Some(&own), replace(DESIGN, "The text.\n", BROKEN), None),
        (
            "another broken diagram",
            Some(&own),
            replace(DESIGN, "The text.\n", "```mermaid\nsequenceDiagram\n  B->>: no ->>\n```\n"),
            Some("2 of 2"),
        ),
        ("text beside a broken one", Some(&own), replace(DESIGN, "The text.", "Some text."), None),
        ("a good diagram", None, new_file(DESIGN, GOOD), None),
        ("another kind of file", None, new_file("notes.txt", BROKEN), None),
    ] {
        let f = design.map_or_else(Fixture::new, with_design);
        let comments = f.thread().comments.len();
        match (f.record(&[hunk]), place) {
            (Ok(_), None) => {}
            (Err(RecordRefusal::BrokenDiagram { lines }), Some(place)) => {
                let start = format!("In `{DESIGN}`:\n- Diagram {place} (`mermaid`, ");
                assert!(lines.starts_with(&start), "{name}: {lines}");
                assert!(list_proposals_impl(&f.store, STREAM, CHANGE).is_empty(), "{name}");
                assert_eq!(f.thread().comments.len(), comments, "{name}");
            }
            (other, _) => panic!("{name}: {other:?}"),
        }
    }
}

// CEP-FR-TKHR: an update is read with the undecided hunks that it keeps, and a
// refused one leaves the proposal as it was.
#[test]
fn an_update_is_refused_for_the_diagrams_that_it_breaks() {
    let f = with_design(GOOD);
    let record = f
        .record(&[
            replace(DESIGN, "A->>B: hi", "A->>C: hi"),
            replace(DESIGN, "B->>A: bye", "C->>A: bye"),
        ])
        .expect("recorded");
    let second = record.ledger[1].id.clone();
    let refused = update(&f, change(&second, "B->>A: bye", "C->>: bye ->>")).unwrap_err();
    assert_eq!(refused.code(), "broken_diagram");
    assert!(matches!(refused, UpdateRefusal::BrokenDiagram { .. }));
    assert_eq!(f.reread(&record.id), record);
    update(&f, change(&second, "B->>A: bye", "C->>A: see you")).expect("updated");
}

// CEP-FR-TKHR: the recording of a run is not refused, and an update beside its
// broken diagram is not refused for it.
#[test]
fn a_broken_diagram_of_a_run_is_recorded_and_stops_no_update() {
    let f = with_design("One.\n\nTwo.\n");
    *f.sites.rework.lock().unwrap() = Some("g-rework".into());
    let new = NewChangeProposal {
        stream_id: STREAM,
        change: CHANGE,
        hunks: &[replace(DESIGN, "One.\n", BROKEN), replace(DESIGN, "Two.", "Three.")],
        rationale: "Drawn.",
        agent: &agent(),
        thread_id: &f.thread_id,
    };
    let record = record_rework_proposal(&f.handle(), &f.store, &f.sites, new, "g-rework")
        .expect("the recording of a run");
    *f.sites.rework.lock().unwrap() = None;
    update(&f, change(&record.ledger[1].id, "Two.", "Four.")).expect("updated");
}
