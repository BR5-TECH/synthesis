//! The tests of the pure parts of the brief (`FBR-factory-brief.md`).

use serde_json::json;

use super::derive::{changed, focus_view, next, stuck, waits};
use super::journal::{changes, JournalRecord, Statuses};
use super::model::{NextReason as N, RootBlocker};
use super::outside::pull_request_of;
use crate::factory::orchestrator::model::{
    ApprovalState, ExternalWait, FactoryItem, FactoryItemKind as K, ItemStatus as S,
};
use crate::factory::orchestrator::store::UnpublishedTask;
use crate::flow_validation::model::{parse_valid, FlowDocument};
use crate::project_settings::factory_settings::{AutonomyLevel, Focus};

fn item(id: &str, kind: K, status: S) -> FactoryItem {
    let approval =
        if status == S::NotApproved { ApprovalState::Proposed } else { ApprovalState::Approved };
    crate::factory::inbox::tests::item(id, kind, status, approval)
}

/// FBR-FR-CJCH, FBR-FR-NHUT: a record for each status that differs, `None`
/// before an item that is new, and nothing for one that left the plan.
#[test]
fn a_record_names_each_status_that_changed() {
    let before: Statuses =
        [("a", S::Ready), ("b", S::Ready), ("gone", S::Ready)].map(|(i, s)| (i.into(), s)).into();
    let now: Statuses = [("a", S::Running), ("b", S::Ready), ("new", S::Waiting)]
        .map(|(i, s)| (i.into(), s))
        .into();
    let got: Vec<_> =
        changes(&before, &now, "T").into_iter().map(|r| (r.item_id, r.before, r.after)).collect();
    assert_eq!(
        got,
        [("a".to_string(), Some(S::Ready), S::Running), ("new".to_string(), None, S::Waiting)]
    );
}

/// FBR-FR-DFDH: the net change after the instant, the newest first. An item
/// that is back at its status has no entry.
#[test]
fn the_change_of_an_item_is_net_since_the_last_visit() {
    let record = |at: &str, id: &str, before: S, after: S| JournalRecord {
        at: at.into(),
        item_id: id.into(),
        before: Some(before),
        after,
    };
    let journal = [
        record("2026-01-01", "a", S::Waiting, S::Ready),
        record("2026-01-02", "a", S::Ready, S::Running),
        record("2026-01-03", "b", S::Ready, S::Held),
        record("2026-01-04", "b", S::Held, S::Ready),
        record("2026-01-05", "c", S::Running, S::Failed),
        record("2026-01-06", "a", S::Running, S::Merged),
    ];
    let got: Vec<_> = changed(&journal, "2026-01-01")
        .into_iter()
        .map(|c| (c.item_id, c.before.unwrap(), c.after))
        .collect();
    assert_eq!(
        got,
        [("a".to_string(), S::Ready, S::Merged), ("c".to_string(), S::Running, S::Failed)]
    );
}

/// The plan `m1 > f1 > (t1, t2)`, `f2 > t3`, `f3` with no task, and `d1`.
fn plan() -> FlowDocument {
    let body = json!({ "version": 3, "items": [
        { "id": "m1", "kind": "milestone", "name": "M1" },
        { "id": "f1", "kind": "feature", "name": "F1", "parentId": "m1" },
        { "id": "t1", "kind": "task", "name": "T1", "parentId": "f1" },
        { "id": "t2", "kind": "task", "name": "T2", "parentId": "f1" },
        { "id": "f2", "kind": "feature", "name": "F2" },
        { "id": "t3", "kind": "task", "name": "T3", "parentId": "f2" },
        { "id": "f3", "kind": "feature", "name": "F3" },
        { "id": "d1", "kind": "defect", "name": "D1" }
    ] });
    parse_valid(&body.to_string()).unwrap()
}

/// FBR-FR-UPPV: the root blocker is at the end of the chain. A chain that moves
/// on its own is not stuck, and a wait cycle ends.
#[test]
fn a_stuck_item_names_what_does_not_move() {
    let waits_for = |id: &str, on: &[&str]| {
        let mut i = item(id, K::Task, S::Waiting);
        i.waits_on = on.iter().map(|s| s.to_string()).collect();
        i
    };
    let blocker = ExternalWait { title: "API".into(), url: "https://x/1".into() };
    let mut external = item("t3", K::Task, S::Waiting);
    external.external_waits = vec![blocker.clone()];
    let mut flagged = item("t3", K::Task, S::Waiting);
    flagged.blocked_on_tracker = true;
    let root = |id: &str, status: S| RootBlocker::Item { item_id: id.into(), status };
    for (name, items, expected) in [
        (
            "a failed run behind a chain",
            vec![
                waits_for("t2", &["t3"]),
                waits_for("t3", &["d1"]),
                item("d1", K::Defect, S::Failed),
            ],
            Some(root("d1", S::Failed)),
        ),
        (
            "a feature waits for its tasks",
            vec![
                waits_for("d1", &["f2"]),
                item("f2", K::Feature, S::Waiting),
                item("t3", K::Task, S::AwaitingMerge),
            ],
            Some(root("t3", S::AwaitingMerge)),
        ),
        (
            "a feature with no task",
            vec![waits_for("d1", &["f3"]), item("f3", K::Feature, S::NotApproved)],
            Some(root("f3", S::NotApproved)),
        ),
        (
            "another project",
            vec![waits_for("t2", &["t3"]), external],
            Some(RootBlocker::External(blocker)),
        ),
        (
            "the Blocked status",
            vec![waits_for("t2", &["t3"]), flagged],
            Some(RootBlocker::TrackerStatus { item_id: "t3".into() }),
        ),
        ("work in progress", vec![waits_for("t2", &["t3"]), item("t3", K::Task, S::Running)], None),
        ("a cycle", vec![waits_for("t2", &["t3"]), waits_for("t3", &["t2"])], None),
    ] {
        let got = stuck(&plan(), &items);
        assert_eq!(got.first().map(|s| s.root.clone()), expected, "{name}");
    }
}

/// FBR-FR-PBHB, FBR-FR-YKKP: the reason of each next item, the focus first,
/// then the queue order, and at most three. An item of the inbox, on the
/// shelf, or finished is left out.
#[test]
fn the_next_items_start_with_the_focus() {
    let mut ready = item("d1", K::Defect, S::Ready);
    let mut items = vec![
        item("f1", K::Feature, S::Waiting),
        item("t1", K::Task, S::Ready),
        item("t2", K::Task, S::Waiting),
        item("f2", K::Feature, S::NotApproved),
        item("t3", K::Task, S::NotApproved),
        item("f3", K::Feature, S::Waiting),
        ready.clone(),
    ];
    let order: Vec<String> = ["d1", "t1", "t2", "t3"].map(str::to_string).into();
    let run = |items: &[FactoryItem], tasks: &[UnpublishedTask], focus: &[&str], inbox: &[_]| {
        let focus: Vec<String> = focus.iter().map(|s| s.to_string()).collect();
        next(&plan(), items, &order, tasks, &focus, &waits(inbox))
            .into_iter()
            .map(|n| (n.item_id, n.reason, n.in_focus))
            .collect::<Vec<_>>()
    };
    let row = |id: &str, reason: N, focus: bool| (id.to_string(), reason, focus);
    assert_eq!(
        run(&items, &[], &[], &[]),
        [row("d1", N::Start, false), row("t1", N::Start, false), row("f2", N::Go, false)],
        "queue order, and three at most"
    );
    assert_eq!(
        run(&items, &[], &["f3", "m1"], &[]),
        [row("t1", N::Start, true), row("f3", N::Plan, true), row("d1", N::Start, false)],
        "t1 is under m1"
    );
    let mut listed = crate::factory::inbox::tests::a_question();
    (listed.item_id, listed.item_ids) = (None, vec!["d1".into()]);
    assert_eq!(run(&items, &[], &[], &[listed])[0], row("t1", N::Start, false), "d1 waits above");
    let mut outside = items.clone();
    outside[6].delivered_outside = true;
    assert_eq!(run(&outside, &[], &[], &[])[0], row("t1", N::Start, false), "d1 is done");
    let task = UnpublishedTask::new("f3", "draft");
    assert_eq!(run(&items, &[task], &["f3"], &[])[0], row("f3", N::Go, true), "it has a task");

    ready.level = AutonomyLevel::NextGate;
    items[6] = ready;
    items[1].status = S::Merged;
    items[3].status = S::Shelved;
    assert_eq!(
        run(&items, &[], &[], &[]),
        [row("f3", N::Plan, false)],
        "d1 starts on its own, t1 is merged, and f2 is on the shelf"
    );
    items[6].waits_after_discard = true;
    assert_eq!(run(&items, &[], &[], &[])[0], row("d1", N::Start, false), "after a discard");
}

/// FBR-FR-PBDD: an item that the plan does not hold is left out, and a
/// container is finished with all that is under it.
#[test]
fn the_focus_marks_what_is_finished() {
    let items = [
        item("t1", K::Task, S::Merged),
        item("t2", K::Task, S::Dropped),
        item("t3", K::Task, S::Ready),
    ];
    let focus =
        Focus { text: "Ship".into(), item_ids: ["m1", "t3", "gone"].map(str::to_string).into() };
    let view = focus_view(&focus, &plan(), &items);
    let got: Vec<_> = view.items.iter().map(|i| (i.item_id.as_str(), i.finished)).collect();
    assert_eq!(got, [("m1", true), ("t3", false)]);
}

/// FBR-FR-GZBG: the pull request number of a merge title.
#[test]
fn a_merge_title_names_its_pull_request() {
    for (title, expected) in [
        ("Group settings by topic (#244)", Some(244)),
        ("Merge pull request #12 from acme/x", Some(12)),
        ("Fix (#12) again", None),
        ("Fix the list (part 2)", None),
        ("", None),
    ] {
        assert_eq!(pull_request_of(title), expected, "{title:?}");
    }
}
