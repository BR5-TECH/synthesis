//! PPT-FR-JCPZ: the plan item of a `new_change` row.

use super::*;

// PPT-FR-QCTM, PPT-FR-JCPZ: a `new_change` row names the feature or the open
// task that it is a change request of, by number or by item id. Another item, an
// item that is not in the plan, and a `parent_row` are refused.
#[test]
fn a_new_change_names_the_item_that_it_belongs_to() {
    let f = Fixture::new();
    let named = |parent: Value| {
        let mut row = draft("a");
        row["parent_issue"] = parent;
        row
    };
    for (parent, id) in
        [(json!(2), Some("issue-2")), (json!("issue-3"), Some("issue-3")), (json!(null), None)]
    {
        f.rows(json!([named(parent.clone())])).unwrap();
        let proposal = f.proposals().pop().unwrap();
        let RowFields::NewDraft(fields) = &proposal.rows[0].fields else { panic!("a draft row") };
        assert_eq!(fields.item.as_ref().map(|i| i.id.as_str()), id, "{parent}");
        assert!(fields.item.as_ref().is_none_or(|i| !i.name.is_empty()), "{parent}");
        f.decide_all();
    }
    for (parent, code) in [(json!(1), "no_change_request_here"), (json!(999), "not_a_plan_issue")] {
        assert_eq!(refused(f.rows(json!([named(parent.clone())]))).code, code, "{parent}");
    }
    // A task that has a change request takes no second one.
    let root = f.plan.h.root();
    let linked = crate::drafts::create_draft_impl(&root, Some("Linked"), None).unwrap().draft.id;
    crate::factory::orchestrator::ops_publish::attach_change_request(
        &f.plan.app(),
        &crate::logging::BUFFER,
        &crate::factory::orchestrator::effects::LiveEffects,
        "issue-3",
        &linked,
    )
    .unwrap();
    assert_eq!(refused(f.rows(json!([named(json!(3))]))).code, "no_change_request_here");
    let mut row = draft("b");
    row["parent_row"] = json!("a");
    assert_eq!(refused(f.rows(json!([create("a", "New"), row]))).code, "bad_rows");
}
