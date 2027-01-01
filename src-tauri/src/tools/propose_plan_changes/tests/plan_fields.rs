//! PPT-FR-CKTB, MPR-FR-ZSCK: the plan fields of the rows of a GitHub plan.

use super::*;

/// PPT-FR-CKTB, MPR-FR-ZSCK: a new defect carries its release, its priority,
/// and its HLD links. A change records the priority before and after, and a
/// release on an issue that is not a defect is refused.
#[test]
fn github_rows_carry_the_plan_fields() {
    let f = Fixture::new();
    f.rows(json!([
        { "key": "a", "op": "create_issue", "title": "Crash", "type": "Bug", "release": "R1", "priority": "high" },
        modify("b", 3, json!({ "priority": "low", "hld": [] })),
    ]))
    .unwrap();
    let proposal = &f.proposals()[0];
    assert_eq!(proposal.source, crate::map_plan::PlanSource::Github);
    let created = create_fields(&proposal.rows[0]);
    assert_eq!(created.release.as_deref(), Some("R1"));
    assert_eq!(created.priority, Some(crate::flow_validation::model::Priority::High));
    let changes = &modify_fields(&proposal.rows[1]).changes;
    let fields: Vec<&str> = changes.iter().map(|c| c.field.as_str()).collect();
    assert_eq!(fields, ["priority"], "an empty HLD list over none changes nothing");
    assert_eq!((changes[0].before.clone(), changes[0].after.clone()), (Value::Null, json!("low")));
    f.decide_all();
    let refusal = refused(f.rows(json!([modify("c", 3, json!({ "release": "R1" }))])));
    assert_eq!(refusal.code, "release_not_allowed");
    let refusal = refused(f.rows(json!([modify("c", 3, json!({ "priority": "soon" }))])));
    assert_eq!(refusal.code, "bad_priority");
}
