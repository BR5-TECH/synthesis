//! A call while the plan is not available (`PPT-propose-plan-changes-tool.md`
//! PPT-FR-DYGT, PPT-FR-YUYB).

use super::*;
use crate::delivery::github::tests::fake::PROJECT;
use crate::map_plan::{PlanSource, RowState};

/// The fixture with no GitHub Project, so no plan is available.
fn no_plan() -> Fixture {
    let f = Fixture::new();
    f.plan.h.select_project(None);
    f.plan.h.fake.lock().calls.clear();
    f
}

// PPT-FR-DYGT, PPT-FR-DDSX, MPR-FR-GRQW, MPR-FR-MNTY: a call of standalone
// tasks alone is recorded with no plan and no request, and an accept makes the
// task. Each other row needs the plan.
#[test]
fn a_standalone_task_needs_no_plan() {
    let f = no_plan();
    let mut of_item = task("a");
    of_item["parent_issue"] = json!(2);
    let mut of_row = task("a");
    of_row["parent_row"] = json!("b");
    for rows in [json!([task("a"), create("b", "X")]), json!([of_item]), json!([of_row])] {
        let refusal = refused(f.rows(rows));
        assert_eq!(refusal.message, unavailable("The project has no delivery source."));
        assert!(refusal.message.ends_with("no `parent_issue` and no `parent_row`."));
    }
    assert!(f.proposals().is_empty());

    f.rows(json!([task("a")])).unwrap();
    let proposal = f.proposals().remove(0);
    assert_eq!(proposal.source, PlanSource::None);
    let accepted =
        crate::map_plan::accept_row(&f.plan.app(), &f.plan.discussion_id, &proposal.id, "a")
            .expect("an accept");
    assert_eq!(accepted.rows[0].state, RowState::Accepted);
    assert!(f.plan.h.fake.calls().is_empty(), "no request");
}

// PPT-FR-YUYB: a proposal with no plan takes standalone tasks alone, also after
// the plan is available.
#[test]
fn an_update_of_a_proposal_with_no_plan_takes_standalone_tasks_alone() {
    let f = no_plan();
    f.in_one_turn();
    f.rows(json!([task("a")])).unwrap();
    let add =
        |row: Value| json!({ "updates": [{ "action": "add", "key": row["key"], "row": row }] });
    f.call(add(task("b"))).unwrap();
    assert_eq!(refused(f.call(add(create("c", "X")))).code, "plan_unavailable");

    f.plan.h.select_project(Some(PROJECT));
    assert_eq!(refused(f.call(add(create("c", "X")))).code, "source_changed");
    f.call(json!({ "updates": [{ "action": "withdraw", "key": "b" }] })).unwrap();
    let proposal = f.proposals().remove(0);
    assert_eq!((proposal.source, proposal.rows.len()), (PlanSource::None, 1));

    // MPR-FR-GRQW: its task row is still accepted with a plan present.
    let accepted =
        crate::map_plan::accept_row(&f.plan.app(), &f.plan.discussion_id, &proposal.id, "a")
            .expect("an accept");
    assert_eq!(accepted.rows[0].state, RowState::Accepted);
}

// PPT-FR-DYGT: with a GitHub source, a call of standalone tasks alone asks
// GitHub nothing, so an unchecked configuration does not stop it.
#[test]
fn a_standalone_task_of_a_github_source_reads_no_plan() {
    let f = Fixture::new();
    f.plan.h.fake.lock().calls.clear();
    f.rows(json!([task("a")])).unwrap();
    assert_eq!(f.proposals().remove(0).source, PlanSource::Github);
    assert!(f.plan.h.fake.calls().is_empty(), "no request");
}
