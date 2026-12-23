//! The property edits of the issue view: the check of the field that the
//! author saw (GDP-FR-GBDF), the assignees (GDP-FR-OWYX), a new label
//! (GDP-FR-IPZP), a dependency that the plan cannot hold (GDP-FR-YCGM), and a
//! token that cannot write (GDP-FR-WFIC).

use super::super::edits::{apply_edit_impl, apply_edit_seen, GithubDeliveryEdit as E, SeenValue};
use super::super::*;
use super::fake::*;
use crate::flow_validation::model::{EdgeType, Kind};

/// The plan of `Harness::github_plan` with a second task (#4), and no calls.
fn loaded() -> (Harness, GithubDeliveryPlan) {
    let h = Harness::github_plan();
    h.fake.board_issue(issue(4, Some("Task")), Some("Todo"));
    let plan = load_plan_impl(&h.handle(), true).unwrap();
    h.fake.lock().calls.clear();
    (h, plan)
}

fn facts<'a>(plan: &'a GithubDeliveryPlan, id: &str) -> &'a plan::PlanTrackerFacts {
    plan.tracker.iter().find(|t| t.item_id == id).unwrap()
}

fn seen(value: Option<&str>) -> Option<SeenValue> {
    Some(SeenValue { value: value.map(str::to_string) })
}

fn names(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

/// A value that is old for every item, as after a change on GitHub.
const OLD: &str = "2020-01-01T00:00:00Z";

/// GDP-FR-GBDF: an edit that names the value seen compares that field alone.
/// Another change of the issue does not refuse it, a change of the field does,
/// and the refusal gives the value of the tracker and writes nothing.
#[test]
fn an_edit_with_the_value_seen_compares_its_field_alone() {
    let id = || "issue-4".to_string();
    let goal = || "milestone-1".to_string();
    let at = || OLD.to_string();
    type Row = (&'static str, E, Option<&'static str>, Option<&'static str>);
    let rows: Vec<Row> = vec![
        (
            "title",
            E::Rename { item_id: id(), name: "New".into(), updated_at: at() },
            Some("Issue 4"),
            Some("Issue 4"),
        ),
        (
            "description, less the HLD line and with other line ends",
            E::SetDescription { item_id: id(), description: "New".into(), updated_at: at() },
            Some("Body\nmore"),
            Some("Body\r\nmore"),
        ),
        (
            "kind",
            E::SetKind { item_id: id(), item_kind: Kind::Defect, updated_at: at() },
            Some("task"),
            Some("task"),
        ),
        (
            "status",
            E::SetStatus { item_id: id(), status: "Ready".into(), updated_at: at() },
            Some("Todo"),
            Some("Todo"),
        ),
        (
            "milestone",
            E::SetMilestone {
                item_id: id(),
                milestone_id: Some("milestone-1".into()),
                updated_at: at(),
            },
            None,
            None,
        ),
        (
            "the title of a milestone",
            E::Rename { item_id: goal(), name: "New".into(), updated_at: at() },
            Some("Milestone 1"),
            Some("Milestone 1"),
        ),
        (
            "the due date of a milestone",
            E::SetDue { item_id: goal(), due: None, updated_at: at() },
            Some("2026-12-01"),
            Some("2026-12-01"),
        ),
        (
            "the description of a milestone, less the release line",
            E::SetDescription { item_id: goal(), description: "New".into(), updated_at: at() },
            Some("Text"),
            Some("Text"),
        ),
    ];
    for (name, edit, value, current) in rows {
        let (h, _) = loaded();
        h.fake.lock().issues.iter_mut().find(|i| i.number == 4).unwrap().body =
            "Body\r\nmore\n\nHLD: A-1".into();
        h.fake.lock().milestones[0].description =
            super::super::plan_fields::with_release("Text", Some("v1"));
        let stale = apply_edit_impl(&h.handle(), edit.clone()).unwrap_err();
        assert_eq!(stale.code, ERR_CHANGED_ON_TRACKER, "{name}: no value seen is strict");
        assert_eq!(stale.conflict, None, "{name}");

        let refused =
            apply_edit_seen(&h.handle(), edit.clone(), seen(Some("something else"))).unwrap_err();
        assert_eq!(refused.code, ERR_CHANGED_ON_TRACKER, "{name}");
        assert_eq!(refused.conflict.unwrap().current.as_deref(), current, "{name}");
        assert!(h.fake.writes().is_empty(), "{name}: {:?}", h.fake.writes());

        apply_edit_seen(&h.handle(), edit, seen(value)).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        assert_eq!(h.fake.writes().len(), 1, "{name}: {:?}", h.fake.writes());
    }
}

/// GDP-FR-GBDF: a status that a teammate changed refuses the edit, although a
/// change of the status moves no `updated_at`, and the plan then shows it.
#[test]
fn a_status_that_changed_on_the_board_is_kept_and_shown() {
    let (h, plan) = loaded();
    let at = facts(&plan, "issue-4").updated_at.clone();
    h.fake.lock().board.iter_mut().find(|b| b.0 == "ITEM_4").unwrap().1 =
        Some("In Progress".into());
    let edit = E::SetStatus { item_id: "issue-4".into(), status: "Ready".into(), updated_at: at };
    let refused = apply_edit_seen(&h.handle(), edit, seen(Some("Todo"))).unwrap_err();
    assert_eq!(refused.conflict.unwrap().current.as_deref(), Some("In Progress"));
    let plan = load_plan_impl(&h.handle(), false).unwrap();
    assert_eq!(facts(&plan, "issue-4").status.as_deref(), Some("In Progress"));
}

/// GDP-FR-OWYX: assignees are added and removed, a repeat writes nothing, and a
/// change that GitHub ignores in silence is refused.
#[test]
fn assignees_change_and_an_ignored_change_is_refused() {
    let (h, _) = loaded();
    let set = |add: &[&str], remove: &[&str]| {
        apply_edit_seen(
            &h.handle(),
            E::SetAssignees {
                item_id: "issue-4".into(),
                add: names(add),
                remove: names(remove),
                updated_at: OLD.into(),
            },
            seen(None),
        )
    };
    assert_eq!(facts(&set(&["ada"], &[]).unwrap().0, "issue-4").assignees, names(&["ada"]));
    assert_eq!(facts(&set(&["mira"], &["ada"]).unwrap().0, "issue-4").assignees, names(&["mira"]));
    let before = h.fake.writes().len();
    set(&["Mira"], &["ada"]).unwrap();
    assert_eq!(h.fake.writes().len(), before, "nothing to change writes nothing");
    assert_eq!(set(&["stranger"], &[]).unwrap_err().code, ERR_ASSIGNEE_REFUSED);
}

/// GDP-FR-IPZP: a new label is created and added; one that exists is added in
/// its own spelling; an empty and a long name are refused with no write.
/// GDP-FR-ICDW: `set_labels` still creates none.
#[test]
fn a_new_label_is_created_and_added() {
    let (h, _) = loaded();
    let create = |name: &str| {
        apply_edit_seen(
            &h.handle(),
            E::CreateLabel { item_id: "issue-4".into(), name: name.into(), updated_at: OLD.into() },
            seen(None),
        )
    };
    for name in ["  ", &"x".repeat(51)] {
        assert_eq!(create(name).unwrap_err().code, ERR_LABEL_INVALID);
    }
    assert!(h.fake.writes().is_empty());
    create(" spec-debt ").unwrap();
    create("needs review").unwrap();
    assert_eq!(
        h.fake.writes(),
        ["create_label spec-debt", "add_labels 4 spec-debt", "add_labels 4 Needs Review"]
    );
    let unknown = E::SetLabels {
        item_id: "issue-4".into(),
        add: names(&["nope"]),
        remove: Vec::new(),
        updated_at: OLD.into(),
    };
    let refused = apply_edit_seen(&h.handle(), unknown, seen(None)).unwrap_err();
    assert_eq!(refused.code, ERR_LABEL_UNKNOWN);
}

/// GDP-FR-YCGM: an edge that the plan would leave out is refused before a write.
#[test]
fn a_dependency_that_the_plan_cannot_hold_is_refused() {
    let (h, _) = loaded();
    h.fake.board_issue(issue(5, Some("Task")), None);
    load_plan_impl(&h.handle(), true).unwrap();
    let add = |from: &str, to: &str| {
        apply_edit_seen(
            &h.handle(),
            E::AddEdge {
                from: from.into(),
                to: to.into(),
                edge_type: EdgeType::Blocks,
                updated_at: OLD.into(),
            },
            seen(None),
        )
    };
    add("issue-4", "issue-5").unwrap();
    add("issue-5", "issue-3").unwrap();
    let before = h.fake.writes().len();
    for (name, from, to) in [
        ("itself", "issue-4", "issue-4"),
        ("a container of it", "issue-3", "issue-2"),
        ("an item in it", "issue-2", "issue-3"),
        ("a cycle of two", "issue-5", "issue-4"),
        ("a cycle of three", "issue-3", "issue-4"),
    ] {
        assert_eq!(add(from, to).unwrap_err().code, ERR_DEPENDENCY_REFUSED, "{name}");
    }
    assert_eq!(h.fake.writes().len(), before);
}

/// GDP-FR-WFIC: a 403 on a write says that the token cannot write.
#[test]
fn a_forbidden_write_has_its_own_code() {
    let (h, _) = loaded();
    {
        let mut s = h.fake.lock();
        s.writes_before_failure = Some(0);
        s.failure_code = Some("github_request_failed#403".into());
    }
    let edit =
        E::SetStatus { item_id: "issue-4".into(), status: "Ready".into(), updated_at: OLD.into() };
    let refused = apply_edit_seen(&h.handle(), edit, seen(Some("Todo"))).unwrap_err();
    assert_eq!(refused.code, ERR_WRITE_FORBIDDEN);
}
