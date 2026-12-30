//! The pure rules of a drift check: the comparison of a quote and of an edit,
//! the next step of a run, and what a part adds to its check.

use super::model::*;
use super::progress::{parts_left, Next, PartOutcome};
use super::text::{applied_already, take_back, write_edit, EditRefusal, Normalized};
use crate::graduation::GraduationRunState;

const HLD: &str = "\
# Design

### Runs

- **RUN-1 A run ends.** <!-- id: RUN-9 --> After a review,
  the run   merges its branch.
- **RUN-2 A run waits.** It waits. It waits.

### Teams

Text.
";

// DRF-FR-ZHQV, DRF-FR-OOVH, HLI-FR-PRNP: a quote stands in its file with white
// space normalized and without an ID marker. The application finds its line.
#[test]
fn a_quote_is_found_with_its_line_and_nothing_else_is() {
    let file = Normalized::of(HLD);
    for (name, quote, line) in [
        ("word for word", "It waits. It waits.", Some(7)),
        ("over a line end", "After a review, the run merges its branch.", Some(5)),
        ("without the marker", "A run ends.** After a review,", Some(5)),
        ("with the marker", "A run ends.** <!-- id: RUN-9 --> After", Some(5)),
        ("in the second line", "merges its branch.", Some(6)),
        ("other letter case", "it waits.", None),
        ("cut inside a word", "erges its branch.", None),
        ("cut at the end inside a word", "the run merg", None),
        ("without the last mark", "It waits. It waits", Some(7)),
        ("a changed word", "the run merges the branch.", None),
        ("no word", " \n ", None),
    ] {
        assert_eq!(file.line_of(quote), line, "{name}");
    }
}

// DRF-FR-YBXV, DRF-FR-KNXC, DRF-FR-WKPN: the old text stands exactly once. The empty old text adds
// the new text after one named heading. Each edit can be taken back while its new text
// stands in the file, also where the same words stand in another place. An edit that is
// written is applied already, and one that does not match is not.
#[test]
fn an_edit_applies_only_where_it_matches_one_place() {
    let edit = |heading: Option<&str>, old: &str, new: &str| HldEdit {
        path: "docs/HLD.md".into(),
        heading: heading.map(str::to_string),
        old: old.into(),
        new: new.into(),
    };
    for (name, given, expected) in [
        ("a replacement", edit(None, "merges its branch.", "ends."), Ok("the run   ends.\n")),
        (
            "a deletion",
            edit(None, "  the run   merges its branch.\n", ""),
            Ok("review,\n- **RUN-2"),
        ),
        (
            "an addition",
            edit(Some("Teams"), "", "New text.\n"),
            Ok("### Teams\n\nNew text.\n\nText.\n"),
        ),
        (
            "a heading with its marks",
            edit(Some("### Teams"), "", "N"),
            Ok("### Teams\n\nN\n\nText"),
        ),
        (
            "a text that keeps the old one",
            edit(None, "merges its branch.", "merges its branch. Then it ends."),
            Ok("the run   merges its branch. Then it ends.\n"),
        ),
        ("a shorter text", edit(None, "After a review,", "a review"), Ok("--> a review\n")),
        ("words of another place", edit(None, "Text.", "It waits."), Ok("Teams\n\nIt waits.\n")),
        ("other white space", edit(None, "the run merges", "x"), Err(EditRefusal::OldTextGone)),
        ("two places", edit(None, "It waits.", "x"), Err(EditRefusal::OldTextRepeated)),
        ("no heading", edit(None, "", "x"), Err(EditRefusal::HeadingUnknown)),
        ("an unknown heading", edit(Some("Tools"), "", "x"), Err(EditRefusal::HeadingUnknown)),
        ("no change", edit(None, "It", "It"), Err(EditRefusal::NoChange)),
        ("nothing to add", edit(Some("Teams"), "", " "), Err(EditRefusal::NoChange)),
    ] {
        assert_eq!(applied_already(HLD, &given), None, "{name}");
        match (write_edit(HLD, &given), expected) {
            (Ok((text, written)), Ok(part)) => {
                // Nothing shows that a text was removed, or which of two places it is.
                let shows =
                    !["a replacement", "a deletion", "words of another place"].contains(&name);
                let applied = applied_already(&text, &given);
                assert_eq!(applied.is_some(), shows, "{name}");
                if let Some(applied) = applied {
                    assert_eq!(take_back(&text, &applied).as_deref(), Some(HLD), "{name}");
                    assert_eq!(write_edit(&text, &given).err(), Some(EditRefusal::NoChange));
                }
                assert!(text.contains(part), "{name}: {text}");
                assert_eq!(take_back(&text, &written).as_deref(), Some(HLD), "{name}");
                assert_eq!(take_back(HLD, &written), None, "{name}: it does not stand there");
            }
            (Err(refusal), Err(wanted)) => assert_eq!(refusal, wanted, "{name}"),
            (got, wanted) => panic!("{name}: {got:?}, and not {wanted:?}"),
        }
    }
}

fn part(state: PartState) -> Part {
    let cause = (state == PartState::NotChecked).then(|| "agent_exited".to_string());
    Part { title: "P".into(), state, cause, ..Part::default() }
}

fn check(states: &[PartState], differences: usize) -> StoredCheck {
    StoredCheck {
        id: "dc1".into(),
        area: Area::Built,
        run_id: Some("g1".into()),
        commit: Some("c".into()),
        parts: states.iter().map(|s| part(*s)).collect(),
        differences: (0..differences).map(|n| difference(&format!("S{n}"), None, "e")).collect(),
        ended_at: Some("t".into()),
        ..StoredCheck::of_design("Is it true?".into(), Cause::Author)
    }
}

fn difference(statement: &str, commit: Option<&str>, edit: &str) -> Difference {
    let answer = |edits: Vec<HldEdit>, work: Option<&str>| Answer {
        label: "L".into(),
        consequence: "C.".into(),
        edits,
        work: work.map(str::to_string),
    };
    Difference {
        id: String::new(),
        kind: if commit.is_some() { Kind::OldText } else { Kind::YourCall },
        question: "Q?".into(),
        statement: statement.into(),
        feature_ids: vec![format!("F-{edit}")],
        sides: Vec::new(),
        behaviors: Vec::new(),
        gap: None,
        decision: commit.map(|c| Decision { name: "D".into(), commit: c.into(), at: "t".into() }),
        answers: Answers {
            design: answer(Vec::new(), Some("W")),
            built: answer(
                vec![HldEdit {
                    path: "docs/HLD.md".into(),
                    heading: None,
                    old: edit.into(),
                    new: "n".into(),
                }],
                None,
            ),
        },
        recommended: None,
        state: DifferenceState::Open,
        answer: None,
        reason: None,
        decided_at: None,
        basis: String::new(),
        rewriting: false,
        written: Vec::new(),
        act: None,
    }
}

// DRF-FR-NYEK, DRF-FR-SNGH, DRF-FR-LMSC, DRF-FR-QDRM: what the run does next, and
// what the end of its time means.
#[test]
fn the_parts_and_the_limits_say_what_comes_next() {
    use EndReason::{AllChecked, PageFull, TimeLimit};
    use PartState::{Checked as C, NotChecked as N, PartlyChecked as P, Waiting as W};
    for (name, states, found, next, time) in [
        ("nothing done", &[W, W][..], 0, Next::Part(0), None),
        ("one done", &[C, W], 3, Next::Part(1), Some(TimeLimit)),
        ("after a pause", &[C, N, W], 0, Next::Part(2), Some(TimeLimit)),
        ("all done", &[C, C], 0, Next::End(AllChecked), Some(TimeLimit)),
        ("one failed", &[C, N], 0, Next::End(AllChecked), Some(TimeLimit)),
        ("one has more", &[P, C], 5, Next::End(AllChecked), Some(TimeLimit)),
        ("full", &[C, W], 100, Next::End(PageFull), Some(TimeLimit)),
        ("full in the last part", &[C, P], 100, Next::End(PageFull), Some(TimeLimit)),
        ("full, and all done", &[C, C], 100, Next::End(AllChecked), Some(TimeLimit)),
        ("two failures in a row", &[C, N, N, W], 0, Next::Part(3), Some(TimeLimit)),
        ("three failures in a row", &[C, N, N, N, W], 0, Next::Fail, Some(TimeLimit)),
        ("three failures, not in a row", &[N, N, C, N, W], 0, Next::Part(4), Some(TimeLimit)),
        ("no part checked", &[N], 0, Next::Fail, None),
    ] {
        let check = check(states, found);
        assert_eq!(check.next(), next, "{name}");
        assert_eq!(check.time_is_up(), time, "{name}");
    }
    let unscoped = StoredCheck { scoped: false, ..check(&[], 0) };
    assert_eq!(unscoped.next(), Next::Scope);
}

// DRF-FR-CDVO, DRF-FR-QDRM, DRF-FR-QBZE, DRF-FR-ODFD: a part adds its differences
// with an id and a basis. The one over the limit is cut, and two with the same
// decision and statement are one with the edits of both.
#[test]
fn a_part_adds_its_differences_up_to_the_limit_and_joins_equal_ones() {
    let mut page = check(&[PartState::Waiting, PartState::Waiting], 98);
    let outcome = |differences| PartOutcome { differences, dropped: 2, ..PartOutcome::default() };
    let added = page.finish_part(
        0,
        outcome(vec![
            difference("It  moved.", Some("c1"), "one"),
            difference("It moved.", Some("c1"), "two"),
            difference("It moved.", Some("c2"), "three"),
        ]),
    );
    assert_eq!((added, page.room()), (2, 0));
    // DIB-FR-UZID: the instant of the newest difference.
    assert!(page.found_at.replace("then".into()).is_some());
    let joined = &page.differences[98];
    assert_eq!(joined.id, "dc1-99");
    let old =
        |d: &Difference| d.answers.built.edits.iter().map(|e| e.old.clone()).collect::<Vec<_>>();
    assert_eq!(old(joined), ["one", "two"]);
    assert_eq!(joined.feature_ids, ["F-one", "F-two"]);
    let alone = {
        let mut alone = difference("It  moved.", Some("c1"), "one");
        alone.refresh_basis();
        alone.basis
    };
    assert!(!joined.basis.is_empty() && joined.basis != alone, "the basis holds the edits");
    assert_eq!((page.parts[0].state, page.parts[0].dropped), (PartState::Checked, 2));

    // The check is full. An equal difference still joins, and a new one is cut.
    let added = page.finish_part(
        1,
        outcome(vec![
            difference("It moved.", Some("c2"), "four"),
            difference("New.", None, "five"),
        ]),
    );
    assert_eq!((added, page.differences.len()), (0, 100));
    assert_eq!(page.found_at.as_deref(), Some("then"), "nothing is new");
    assert_eq!(old(&page.differences[99]), ["three", "four"]);
    assert_eq!(page.parts[1].state, PartState::PartlyChecked, "the part has more");

    // DRF-FR-QBZE: a decided difference takes no edit any more.
    let mut decided = check(&[PartState::Waiting], 0);
    decided.finish_part(0, outcome(vec![difference("S", Some("c"), "a")]));
    decided.differences[0].state = DifferenceState::Decided;
    assert_eq!(decided.finish_part(0, outcome(vec![difference("S", Some("c"), "b")])), 1);
}

// DRF-FR-BVEA, DRF-FR-VTMV: the parts add up what they found again and what is planned. A
// difference of the same check is no earlier one, and a settled one waits for nobody.
#[test]
fn the_parts_add_up_what_is_known_and_planned() {
    use DifferenceState::{Decided, Kept, Open, Planned, ToPlan};
    let mut earlier = StoredCheck { id: "dc0".into(), ..check(&[], 5) };
    for (at, state) in [Open, ToPlan, Kept, Decided, Planned].into_iter().enumerate() {
        (earlier.differences[at].id, earlier.differences[at].state) = (format!("dc0-{at}"), state);
    }
    let mut page = check(&[PartState::Waiting, PartState::Waiting], 0);
    let part = |planned, known: &[&str], differences| PartOutcome {
        planned,
        known: known.iter().map(|id| id.to_string()).collect(),
        differences,
        ..PartOutcome::default()
    };
    page.finish_part(0, part(1, &["dc0-0", "dc0-2", "dc0-3"], vec![difference("New.", None, "e")]));
    page.finish_part(1, part(2, &["dc0-0", "dc0-1", "dc0-4", "dc1-1"], Vec::new()));
    assert_eq!((page.planned, page.known.len()), (3, 5), "{:?}", page.known);
    let file = DriftFile { checks: vec![earlier, page.clone()], ..DriftFile::default() };
    let known = file.known_open(&page);
    assert_eq!((known.count, known.held_by.as_deref()), (2, Some("dc0")));
}

// DRF-FR-IPTN, DRF-FR-LMSC: a follow-up takes each part that is not checked, in
// the same order and as a new one. A part whose files all are gone is left out,
// and a gone file is not named again.
#[test]
fn a_follow_up_takes_the_parts_that_are_left() {
    let with = |title: &str, state, files: &[&str]| Part {
        title: title.into(),
        specifications: files.iter().map(|f| f.to_string()).collect(),
        dropped: 1,
        ..part(state)
    };
    let mut earlier = check(&[], 0);
    earlier.parts = vec![
        with("done", PartState::Checked, &["a.md"]),
        with("has more", PartState::PartlyChecked, &["a.md", "gone.md"]),
        with("failed", PartState::NotChecked, &[]),
        with("gone", PartState::Waiting, &["gone.md"]),
        with("not reached", PartState::Waiting, &["a.md"]),
    ];
    let left = parts_left(&earlier, |path| path != "gone.md");
    let named: Vec<_> = left.iter().map(|p| (p.title.as_str(), p.specifications.len())).collect();
    assert_eq!(named, [("has more", 1), ("failed", 0), ("not reached", 1)]);
    assert!(left
        .iter()
        .all(|p| p.state == PartState::Waiting && p.cause.is_none() && p.dropped == 0));
}

// DRF contract surface, DRF-FR-JDDW: the state of a check is that of its run, and the run
// is the one truth of it. A check with no run works until its end is stored. A check of an
// older version compared with the code.
#[test]
fn the_state_of_a_check_is_that_of_its_run() {
    use CheckState::{Ended, Failed, Running, Stopped, Waiting};
    use GraduationRunState as S;
    for (run, ended, expected) in [
        (Some(S::Queued), false, Waiting),
        (Some(S::Working), false, Running),
        (Some(S::Completed), true, Ended),
        (Some(S::Failed), false, Failed),
        (Some(S::Interrupted), false, Stopped),
        (Some(S::Blocked), false, Stopped),
        (Some(S::Discarded), false, Stopped),
        (None, true, Ended),
        (None, false, Stopped),
    ] {
        assert_eq!(CheckState::of(run, ended), expected, "{run:?} {ended}");
    }
    let mut design = StoredCheck { run_id: None, ..check(&[], 0) };
    assert_eq!(design.state(|_| None), Running);
    design.end = Some(EndReason::TurnEnd);
    assert_eq!(design.state(|_| None), Ended);
    let old = serde_json::json!({ "id": "dc0", "request": "Q", "cause": "author", "runId": "g0",
        "createdAt": "" });
    let old: StoredCheck = serde_json::from_value(old).expect("a check of an older version");
    assert_eq!((old.area, old.run_id.as_deref()), (Area::Built, Some("g0")));
}

// DRF-FR-XTBT, DRF-FR-GPXI: the author reads the kinds in one order, and a closed feature
// with missing work first in its kind.
#[test]
fn the_differences_stand_in_the_order_of_what_they_need() {
    let mut page = check(&[], 6);
    let kinds = [
        (Kind::Small, None),
        (Kind::YourCall, None),
        (Kind::MissingTest, None),
        (Kind::MissingWork, None),
        (Kind::MissingWork, Some(Gap::NoTask)),
        (Kind::MissingWork, Some(Gap::Closed)),
    ];
    for (found, (kind, gap)) in page.differences.iter_mut().zip(kinds) {
        (found.kind, found.gap) = (kind, gap);
    }
    let shown = page.view(CheckState::Ended, Default::default());
    let order: Vec<_> = shown.differences.iter().map(|d| (d.kind, d.gap)).collect();
    assert_eq!(order, kinds.into_iter().rev().collect::<Vec<_>>());
    let open = page.open_counts();
    assert_eq!((open.missing_work, open.missing_test, open.small, open.total()), (3, 1, 1, 6));
}

// DRF-FR-YIMS: the newest 50 checks are kept, and each older one with something
// that the author still needs, or whose run did not end.
#[test]
fn old_checks_go_unless_the_author_needs_them() {
    let mut file = DriftFile::default();
    for (n, state) in [
        DifferenceState::Open,
        DifferenceState::Decided,
        DifferenceState::Kept,
        DifferenceState::ToPlan,
        DifferenceState::Planned,
    ]
    .into_iter()
    .enumerate()
    {
        let mut old = StoredCheck { id: format!("old{n}"), ..check(&[], 1) };
        old.differences[0].state = state;
        file.checks.push(old);
    }
    file.checks.push(StoredCheck { id: "old-paused".into(), ended_at: None, ..check(&[], 0) });
    for n in 0..50 {
        file.checks.push(StoredCheck { id: format!("new{n}"), ..check(&[], 0) });
    }
    super::prune(&mut file);
    let old: Vec<&str> =
        file.checks.iter().map(|c| c.id.as_str()).filter(|id| id.starts_with("old")).collect();
    assert_eq!(old, ["old0", "old2", "old3", "old-paused"]);
    assert_eq!(file.checks.len(), 50 + 4);
}
