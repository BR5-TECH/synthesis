//! The broken diagrams that a recording and an update refuse (CEP-FR-TKHR).

use super::*;
use crate::text_hunks::updates::UpdateEntry;

const GOOD: &str = "```mermaid\nsequenceDiagram\n  A->>B: hi\n  B->>A: bye\n```\n";
const BROKEN: &str = "```mermaid\nsequenceDiagram\n  A->>: hi ->>\n```\n";
const DESIGN: &str = "design.md";
const AT_DESIGN: &str = "In `design.md`:\n- Diagram 1 of 1 (`mermaid`, ";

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
    for (name, design, hunk, refused) in [
        ("a new file", None, new_file(DESIGN, BROKEN), true),
        ("a line in a diagram", Some(GOOD), replace(DESIGN, "A->>B: hi", "A->>: hi ->>"), true),
        ("text beside a broken one", Some(&own), replace(DESIGN, "The text.", "Some text."), false),
    ] {
        let f = design.map_or_else(Fixture::new, with_design);
        let comments = f.thread().comments.len();
        match (f.record(&[hunk]), refused) {
            (Ok(_), false) => {}
            (Err(RecordRefusal::BrokenDiagram { lines }), true) => {
                assert!(lines.starts_with(AT_DESIGN), "{name}: {lines}");
                assert!(list_proposals_impl(&f.store, STREAM, CHANGE).is_empty(), "{name}");
                assert_eq!(f.thread().comments.len(), comments, "{name}");
            }
            (other, _) => panic!("{name}: {other:?}"),
        }
    }
}

// CEP-FR-TKHR: an update is read with the undecided hunks that it keeps, and
// with a rejected hunk that it offers again. A refused one leaves the proposal
// as it was.
#[test]
fn an_update_is_refused_for_the_diagrams_that_it_breaks() {
    let f = with_design(GOOD);
    let record = f
        .record(&[
            replace(DESIGN, "A->>B: hi", "alt ok\n  A->>B: hi"),
            replace(DESIGN, "B->>A: bye", "B->>A: bye\n  end"),
        ])
        .expect("recorded");
    let second = record.ledger[1].id.clone();
    let refused = |after: &str| {
        let before = f.reread(&record.id);
        match update(&f, change(&second, "B->>A: bye", after)) {
            Err(UpdateRefusal::BrokenDiagram { lines }) => {
                assert!(lines.starts_with(AT_DESIGN), "{lines}")
            }
            other => panic!("{after}: {other:?}"),
        }
        assert_eq!(f.reread(&record.id), before);
    };
    // This line draws alone, and not with the `alt` of the first hunk.
    refused("B->>A: see you");
    update(&f, change(&second, "B->>A: bye", "B->>A: see you\n  end")).expect("updated");
    f.reject(&record.id, &second).expect("rejected");
    refused("B->>: no ->>\n  end");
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
