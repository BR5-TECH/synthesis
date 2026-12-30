//! The area `design` on an open project: what the default agent reports, the gap that the
//! plan gives, the end of its turn, and the follow-up check of the author.

use serde_json::{json, Value};

use super::model::StoredCheck;
use super::model::{
    Area, Cause, CheckState, DriftCheck, EndReason, Gap, Kind, Level, PartState, Side,
};
use super::plan_items::PlanItems;
use super::read::read_impl;
use super::report::{
    known_now, on_project_opened, on_turn_ended, report_impl, start_next, Report, Reported,
    ReportedPart, Reporter,
};
use super::start::start_impl;
use super::tests_deciding::{floor_turn, FakeTurns, World};
use crate::delivery::github::tests::fake::Harness;
use crate::factory::maintainer::model::ActionCause;
use crate::factory::orchestrator::effects::LiveEffects;
use crate::factory::orchestrator::snapshot::Snapshot;
use crate::factory::orchestrator::store::home;
use crate::factory::orchestrator::tests_fake::FLOW;
use crate::logging::BUFFER;

const SPEC: &str = "specifications/refund.md";
const OLD: &str = "A refund needs the yes of the author.";
const NEW: &str = "A refund below 50 euros needs no yes.";
const PROMISE: &str = "WHEN a refund ends, the system SHALL send a letter.";

/// The project of [`World::new`] with an HLD that a later specification made old, a
/// feature that promises more than is specified, and a task that holds one promise.
fn world() -> World {
    let w = World::new(Vec::new());
    let item = |id: &str, kind: &str, parent: Option<&str>, text: &str| {
        let mut out = json!({ "id": id, "kind": kind, "name": id, "description": text });
        if let Some(parent) = parent {
            out["parentId"] = json!(parent);
        }
        out
    };
    let plan = json!({ "version": 3, "name": "Plan", "items": [
        item("f1", "feature", None, &format!("- {PROMISE}\n- {NEW}")),
        item("t1", "task", Some("f1"), "It waits.\nSend a letter."),
    ], "edges": [] });
    w.h.write(FLOW, &plan.to_string());
    let repo = git2::Repository::open(w.h.dir.path()).unwrap();
    let commit = |spec: &str| {
        w.h.write("docs/HLD.md", &format!("# HLD\n\n- **A-1 Refund.** {OLD}\n"));
        w.h.write(SPEC, &format!("# Refund\n\n**HLD:** A-1\n\n{spec}\n"));
        let mut index = repo.index().unwrap();
        index.add_all(["docs", "specifications"], git2::IndexAddOption::DEFAULT, None).unwrap();
        let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
        let by = git2::Signature::now("A", "a@example.com").unwrap();
        let head = repo.head().ok().and_then(|head| head.peel_to_commit().ok());
        let parents: Vec<_> = head.iter().collect();
        repo.commit(Some("HEAD"), &by, &by, "A choice", &tree, &parents).unwrap();
    };
    commit("Text.");
    commit(NEW);
    w
}

fn side(level: &str, at: &str, quote: &str) -> Value {
    match level {
        "feature" => json!({ "level": level, "ref": at, "quote": quote }),
        _ => json!({ "level": level, "path": at, "quote": quote }),
    }
}

fn difference(statement: &str, kind: &str, sides: Vec<Value>) -> Value {
    json!({
        "question": "Does a refund need you?", "statement": statement, "feature_ids": ["A-1"],
        "kind": kind, "sides": sides,
        "answers": {
            "design": { "label": "Yes", "consequence": "You decide.", "work": "Change it." },
            "built": { "label": "No", "consequence": "It goes.",
                "edits": [{ "path": "docs/HLD.md", "old": OLD, "new": NEW }] },
        },
    })
}

fn old_text(statement: &str) -> Value {
    let sides = vec![side("hld", "docs/HLD.md", OLD), side("specification", SPEC, NEW)];
    difference(statement, "old_text", sides)
}

fn missing(statement: &str, item: &str, quote: &str) -> Value {
    let sides = vec![side("feature", item, quote), json!({ "level": "specification" })];
    difference(statement, "missing_work", sides)
}

fn gerald(discussion_id: &str) -> Reporter {
    Reporter { discussion_id: discussion_id.into(), agent_id: "gerald".into() }
}

fn part(title: &str, state: PartState) -> ReportedPart {
    ReportedPart {
        title: title.into(),
        features: vec!["A-1".into(), "f1".into()],
        specifications: vec![SPEC.into()],
        state,
        why: Some("No time".into()),
    }
}

fn report(w: &World, report: Report) -> Result<Reported, String> {
    report_impl(&w.app(), &BUFFER, &gerald("d"), report).map_err(|e| e.code)
}

fn check(w: &World, id: &str) -> DriftCheck {
    read_impl(&w.app(), &BUFFER, id).expect("the check")
}

// DRF-FR-JDDW, DRF-FR-CKDX, DRF-FR-AUSK, DRF-FR-JSID, DRF-FR-CRRV, DRF-FR-HOOL, DRF-FR-SIKR, DRF-FR-WIDF,
// DRF-FR-BVEA, DRF-FR-VTMV, DRF-FR-UNEL: an agent
// reports step by step. Each difference stands alone against the files of the active worktree
// and the text of the plan, and a wrong one comes back with its problem.
#[test]
fn the_default_agent_reports_its_own_comparison() {
    let w = world();
    assert_eq!(report(&w, Report::default()).unwrap_err(), "request_invalid");
    let first = Report {
        request: Some(" Do the specifications say it? ".into()),
        parts: vec![ReportedPart {
            specifications: vec![SPEC.into(), "specifications/no.md".into()],
            ..part("Refunds", PartState::PartlyChecked)
        }],
        differences: vec![
            old_text("A small refund needs nobody."),
            missing("No letter goes out.", "f1", PROMISE),
            json!({ "statement": "Half of one" }),
            missing("It is not quoted.", "f1", "The system sends a pigeon."),
            missing("No such item.", "f9", PROMISE),
            difference("One side.", "your_call", vec![side("feature", "f1", NEW); 2]),
        ],
        planned: 2,
        ..Report::default()
    };
    let done = report(&w, first).expect("reported");
    let id = done.check.id.clone();
    assert!(done.first);
    assert_eq!((done.stored, done.known, done.unknown.len()), (2, 0, 1));
    let refused: Vec<(usize, &str)> =
        done.refused.iter().map(|one| (one.index, one.problems[0].as_str())).collect();
    for ((index, problem), (at, words)) in refused.iter().zip([
        (2, "shape of a difference"),
        (3, "`f1` does not hold the quote"),
        (4, "no item `f9`"),
        (5, "`specification`"),
    ]) {
        assert!(*index == at && problem.contains(words), "{index}: {problem}");
    }
    let shown = check(&w, &id);
    assert_eq!((shown.summary.area, shown.summary.run_id.as_deref()), (Area::Design, None));
    assert_eq!((shown.summary.state, shown.summary.cause), (CheckState::Running, Cause::Agent));
    assert_eq!(shown.summary.request, "Do the specifications say it?");
    assert_eq!((shown.parts[0].specifications.len(), shown.parts[0].feature_ids.len()), (1, 2));
    let [old, gone] = &shown.differences[..] else { panic!("{:?}", shown.differences) };
    assert_eq!((old.kind, old.sides[1].line), (Kind::OldText, Some(5)));
    assert_eq!(old.decision.as_ref().map(|d| d.name.as_str()), Some("A choice"));
    assert_eq!((gone.kind, gone.gap), (Kind::MissingWork, Some(Gap::NoTask)));
    assert_eq!((&gone.sides[0].path, gone.sides[0].reference.as_deref()), (&None, Some("f1")));

    // The next call sends a stored one again, names one with `same_as`, and ends the check.
    let mut same = old_text("Another sentence.");
    same["same_as"] = json!(format!("{id}-1"));
    let last = Report {
        check_id: Some(id.clone()),
        parts: vec![part("Refunds", PartState::Checked)],
        differences: vec![missing("No  letter goes out.", "f1", PROMISE), same],
        planned: 1,
        ended: true,
        ..Report::default()
    };
    let done = report(&w, last).expect("reported");
    assert!(!done.first, "the same turn");
    assert_eq!((done.stored, done.known), (0, 2));
    let shown = check(&w, &id).summary;
    assert_eq!((shown.state, shown.end), (CheckState::Ended, Some(EndReason::AllChecked)));
    assert_eq!((shown.parts.total, shown.planned, shown.known_open), (1, 3, 0));

    // A call that forgets the id reports to the check of its turn, and not to a new one.
    let again = Report { planned: 1, ended: true, ..Report::default() };
    let again = report(&w, again).expect("reported");
    assert_eq!(
        (again.check.id.as_str(), again.first, again.check.planned),
        (id.as_str(), false, 4)
    );
    let mut turn = floor_turn(&w, "t1");
    turn.agent_id = "gerald".into();
    on_turn_ended(&w.app(), &turn);
    assert_eq!(check(&w, &id).summary.end, Some(EndReason::AllChecked), "it ended before");

    // Another check knows them, and says that they are still open.
    let known = known_now(&w.app()).expect("the known ones");
    assert_eq!(
        known.iter().map(|k| k.id.clone()).collect::<Vec<_>>(),
        [1, 2].map(|n| format!("{id}-{n}"))
    );
    let again = Report {
        request: Some("Again?".into()),
        differences: vec![old_text("A small refund needs nobody.")],
        ended: true,
        ..Report::default()
    };
    let again = report(&w, again).expect("reported").check;
    assert_eq!((again.open.total(), again.known_open), (0, 1));

    let filter = crate::logging::LogFilter::default();
    let (records, _) = BUFFER.export_text(&filter).expect("the records");
    assert!(records.contains("report_drift_check"));
    for text in ["Do the specifications", OLD, PROMISE, "pigeon", "needs nobody"] {
        assert!(!records.contains(text), "a record holds {text:?}");
    }
}

// DRF-FR-AUSK, DRF-FR-QDRM, DRF-FR-QEZN: one call takes 20 differences, and a check 100. The
// others come back, and a full check with a part that is left says why it ended.
#[test]
fn a_call_and_a_check_have_their_limits() {
    let w = world();
    let some = |from: usize, count: usize| -> Vec<Value> {
        (from..from + count).map(|n| old_text(&format!("Number {n}."))).collect()
    };
    let asked = Report {
        request: Some("Q".into()),
        parts: vec![part("Refunds", PartState::PartlyChecked)],
        differences: some(0, 21),
        ..Report::default()
    };
    let done = report(&w, asked).expect("reported");
    assert_eq!((done.stored, done.refused.len(), done.refused[0].index), (20, 1, 20));
    let more = |from: usize, count, ended| Report {
        check_id: Some(done.check.id.clone()),
        differences: some(from, count),
        ended,
        ..Report::default()
    };
    for from in [20, 40, 60] {
        assert_eq!(report(&w, more(from, 20, false)).expect("reported").stored, 20);
    }
    assert_eq!(report(&w, more(80, 19, false)).expect("reported").stored, 19);
    let last = report(&w, more(99, 2, true)).expect("reported");
    assert_eq!((last.stored, last.refused[0].index), (1, 1));
    assert!(last.refused[0].problems[0].contains("100 differences"), "{:?}", last.refused);
    assert_eq!(last.check.end, Some(EndReason::PageFull));
}

// DRF-FR-JSID: a plan that cannot be read refuses the quotes of it, and nothing else.
#[test]
fn a_plan_that_cannot_be_read_refuses_its_quotes_alone() {
    let w = world();
    w.h.write(FLOW, "{");
    let differences = vec![missing("No letter.", "f1", PROMISE), old_text("Nobody.")];
    let asked = Report { request: Some("Q".into()), differences, ..Report::default() };
    let done = report(&w, asked).expect("reported");
    assert_eq!((done.stored, done.refused.len()), (1, 1));
    assert!(done.refused[0].problems[0].starts_with("plan_unavailable"));
}

// DRF-FR-WIDF, DRF-FR-JFGW: a kept difference about a plan item is known while the item
// holds its quote, and comes back when the text of the item changed.
#[test]
fn a_kept_difference_of_a_feature_comes_back_with_its_text() {
    let w = world();
    let differences = vec![missing("A letter goes out.", "f1", PROMISE)];
    let asked = Report { request: Some("Q".into()), differences, ..Report::default() };
    let id = report(&w, asked).expect("reported").check.id;
    super::change_check(&w.app(), &id, |check| {
        check.differences[0].state = super::model::DifferenceState::Kept;
    })
    .unwrap();
    let known = || known_now(&w.app()).expect("the known ones").len();
    assert_eq!(known(), 1);
    w.h.write(FLOW, &w.h.read(FLOW).replace("send a letter", "send two letters"));
    assert_eq!(known(), 0);
}

fn gap(h: &Harness, items: &[&str]) -> Option<Gap> {
    let snapshot = Snapshot::take(&h.handle(), &LiveEffects).expect("the plan");
    let plan = PlanItems::of(&snapshot).expect("a plan");
    let quoted = |id: &&str| Side {
        level: Level::Feature,
        path: None,
        line: None,
        reference: Some(plan.find(id).expect("an item").0.to_string()),
        quote: Some("x".into()),
    };
    plan.gap_of(&items.iter().map(quoted).collect::<Vec<_>>())
}

// DRF-FR-GPXI: the plan says why the author can believe that missing work is done. A ticket
// that is closed by hand counts, with no run and no pull request, and one that is closed as
// not planned promises nothing.
#[test]
fn the_plan_gives_the_gap_of_a_feature() {
    use crate::factory::orchestrator::store::update;
    use crate::factory::orchestrator::tests_fake::{flow_harness, FakeEffects};
    use crate::factory::orchestrator::tests_start_due::ready;
    let github = |number: u64, state: &str, reason| {
        let h = Harness::github_plan();
        h.save_delivery_settings(&crate::delivery::settings::DeliverySettings {
            source: crate::delivery::settings::DeliverySourceChoice::Github,
            ..Default::default()
        });
        {
            let mut fake = h.fake.lock();
            let issue = fake.issues.iter_mut().find(|i| i.number == number).unwrap();
            (issue.state, issue.state_reason) = (state.into(), reason);
        }
        crate::delivery::github::load_plan_impl(&h.handle(), true).unwrap();
        h
    };
    use crate::delivery::github::adapter::StateReason::{Completed, NotPlanned};
    let open = github(2, "open", None);
    assert_eq!(gap(&open, &["2"]), Some(Gap::NoTask), "GitHub, open");
    assert_eq!(gap(&open, &["#2", "issue-3"]), None, "GitHub, an open task holds it");
    assert_eq!(gap(&github(2, "closed", Some(Completed)), &["2"]), Some(Gap::Closed), "GitHub");
    assert_eq!(gap(&github(2, "closed", Some(NotPlanned)), &["2"]), None, "GitHub, dropped");
    let tasks = github(3, "closed", Some(Completed));
    assert_eq!(gap(&tasks, &["2"]), Some(Gap::Closed), "GitHub, each task is closed");

    // A Flow plan has no ticket: its feature is done when each of its tasks is merged.
    let h = flow_harness();
    ready(&h, &FakeEffects::default());
    assert_eq!(gap(&h, &["f1"]), Some(Gap::NoTask), "Flow, open");
    assert_eq!(gap(&h, &["f1", "t2"]), None, "Flow, an open task holds it");
    for (task, expected) in [("t1", Gap::NoTask), ("t2", Gap::Closed)] {
        update(&home(&h.handle()).unwrap(), |state| {
            state.task_mut(task).merged = true;
            Ok(())
        })
        .unwrap();
        assert_eq!(gap(&h, &["f1"]), Some(expected), "Flow, {task} is merged");
    }
    // A task that is not in the plan yet is open work, and a shelved feature promises nothing.
    let id = crate::tasks::create_task_impl(&h.root(), Some("More"), None).unwrap().task.id;
    update(&home(&h.handle()).unwrap(), |state| {
        let more = crate::factory::orchestrator::store::UnpublishedTask::new("f1", &id);
        state.unpublished.push(more);
        Ok(())
    })
    .unwrap();
    assert_eq!(gap(&h, &["f1"]), Some(Gap::NoTask), "Flow, a task that is not in the plan");
    let shelve = crate::factory::orchestrator::ops_shelf::shelve_items_impl;
    shelve(&h.handle(), &BUFFER, &FakeEffects::default(), &["f1".to_string()], None).unwrap();
    assert_eq!(gap(&h, &["f1"]), None, "Flow, on the shelf");
}

// DRF-FR-QEZN, DRF-FR-EDXA: the end of the turn of the agent ends its check, also after a
// restart, and the agent can go on with it in a later turn.
#[test]
fn the_end_of_the_turn_ends_the_check() {
    let turns = FakeTurns::default();
    for restarts in [false, true] {
        let w = world();
        let asked = Report {
            request: Some("Q".into()),
            parts: vec![part("Refunds", PartState::NotChecked)],
            ..Report::default()
        };
        let id = report(&w, asked).expect("reported").check.id;
        let mut turn = floor_turn(&w, "t1");
        turn.agent_id = "another".into();
        on_turn_ended(&w.app(), &turn);
        assert_eq!(check(&w, &id).summary.state, CheckState::Running, "the turn of another agent");
        turn.agent_id = "gerald".into();
        match restarts {
            true => on_project_opened(&w.app(), &turns),
            false => on_turn_ended(&w.app(), &turn),
        }
        let ended = check(&w, &id);
        assert_eq!(ended.summary.end, Some(EndReason::TurnEnd));
        let (cause, left_out) = (&ended.parts[0].cause, &ended.parts[0].not_checked[0]);
        assert_eq!((cause, left_out.what.as_str()), (&None, "The full part"));
        assert_eq!(left_out.why, "No time");

        let goes_on = Report {
            check_id: Some(id.clone()),
            parts: vec![part("Refunds", PartState::Checked)],
            ended: true,
            ..Report::default()
        };
        let done = report(&w, goes_on).expect("reported");
        assert!(done.first, "another turn shows the card again");
        assert_eq!((done.check.end, done.check.parts.left), (Some(EndReason::AllChecked), 0));
    }
}

// DRF-FR-SZBL, DRF-FR-IPTN: the next part of such a check is a turn of the default agent,
// which the author started. An agent goes on with its check itself.
#[test]
fn the_author_goes_on_with_a_turn_of_the_default_agent() {
    let w = world();
    let differences = vec![old_text("A small refund needs nobody.")];
    let asked = Report {
        request: Some("Is it said?".into()),
        parts: vec![part("Refunds", PartState::Checked), part("Letters", PartState::NotChecked)],
        differences,
        ended: true,
        ..Report::default()
    };
    let id = report(&w, asked).expect("reported").check.id;
    let start = |cause| start_impl(&w.app(), &BUFFER, None, Some(id.clone()), cause);
    assert_eq!(start(Cause::Agent).unwrap_err().code, "own_work");

    let next = || StoredCheck {
        continues: Some(id.clone()),
        parts: super::progress::parts_left(&stored_check(&w, &id), |_| true),
        ..StoredCheck::of_design("Is it said?".into(), Cause::Author)
    };
    let refuses = FakeTurns { refuses: true, ..FakeTurns::default() };
    let home = home(&w.app()).unwrap();
    let refused = start_next(&w.app(), &home, &refuses, next()).unwrap_err();
    assert_eq!(refused.code, "slot_agent_unavailable");
    assert_eq!(super::load(&home).unwrap().checks.len(), 2, "the check is gone again");

    let turns = FakeTurns::default();
    let started = start_next(&w.app(), &home, &turns, next()).expect("a turn");
    let body = turns.started.lock().unwrap().pop().expect("a comment");
    for text in [
        "The request: \"Is it said?\"",
        "- Letters: A-1, f1, specifications/refund.md",
        &format!("`{id}-1`"),
        &started.id,
    ] {
        assert!(body.contains(text), "{text}: {body}");
    }
    let held = stored_check(&w, &started.id).turn.expect("a turn");
    assert_eq!(held.turn_id.as_deref(), Some("turn-1"));
    let comment = held.comment_id.expect("a comment");
    // DRT-FR-MFZP: so the agent can report in this turn.
    let cause = |id: &str| {
        let by = crate::comments::Participant::synthesis();
        crate::factory::maintainer::ops::cause_of(&w.app(), id, &by)
    };
    assert_eq!(cause(&comment), Some(ActionCause::Author));
    assert_eq!(cause("c9"), None);
    assert_eq!(check(&w, &started.id).summary.state, CheckState::Running);
    on_project_opened(&w.app(), &turns);
    assert_eq!(check(&w, &started.id).summary.state, CheckState::Running, "its turn still runs");
    // The agent names no check, and ends it with a part that it does not have.
    let other = Report {
        request: Some("Is it said?".into()),
        parts: vec![part("Another subject", PartState::Checked)],
        ended: true,
        ..Report::default()
    };
    let thread = stored_check(&w, &started.id).turn.expect("a turn").discussion_id;
    let done = report_impl(&w.app(), &BUFFER, &gerald(&thread), other).expect("reported");
    assert_eq!(done.check.id, started.id, "the result goes to the check that the author opened");
    assert!(done.first, "the turn shows the card of the next part");
    assert_eq!((done.check.end, done.check.parts.left), (Some(EndReason::TurnEnd), 1));
    let mut turn = floor_turn(&w, "turn-1");
    turn.agent_id = "gerald".into();
    on_turn_ended(&w.app(), &turn);
    let ended = check(&w, &started.id);
    assert_eq!(
        (ended.summary.end, ended.parts[0].state),
        (Some(EndReason::TurnEnd), PartState::Waiting)
    );
}

fn stored_check(w: &World, id: &str) -> StoredCheck {
    super::load_home(&w.app()).unwrap().1.check(id).cloned().expect("the check")
}
