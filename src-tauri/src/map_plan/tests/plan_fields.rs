//! MPR-FR-ZSCK, GDP-FR-LXYJ, GDP-FR-JSPL, GDP-FR-XLST: the `release`,
//! `priority`, and `hld` of a row of a GitHub source, and the row writes that
//! keep the `Release:` and `HLD:` lines.

use super::*;
use crate::flow_validation::model::Priority;
use crate::map_plan::{CreateMilestoneFields, ModifyMilestoneFields};

/// The labels that the plan fields write, in the repository.
fn with_field_labels(plan: &Plan) {
    let mut fake = plan.h.fake.lock();
    fake.labels.extend(["release:R1".to_string(), "priority:high".to_string()]);
}

/// MPR-FR-ZSCK: a new defect takes its HLD line in the body, its release as its
/// `release:` label, and its priority as its `priority:` label where the
/// Project has no Priority field.
#[test]
fn a_new_issue_writes_its_plan_fields() {
    let plan = setup();
    with_field_labels(&plan);
    let mut fields = new_issue("Crash");
    fields.issue_type = Some("Bug".into());
    fields.body = Some("It crashes.".into());
    fields.release = Some("R1".into());
    fields.priority = Some(Priority::High);
    fields.hld = Some(vec!["PAY-1".into(), "PAY-2".into()]);
    let proposal = record(&plan, vec![create_row("a", fields)]);
    let done = accept(&plan, &proposal, "a").unwrap();
    let number = row_of(&done, "a").result.clone().unwrap().issue_number.unwrap().as_u64().unwrap();
    let fake = plan.h.fake.lock();
    let issue = fake.issues.iter().find(|i| i.number == number).unwrap();
    assert_eq!(issue.body, "It crashes.\n\nFrom the HLD: PAY-1\nFrom the HLD: PAY-2");
    let labels = fake.issue_labels.get(&number).cloned().unwrap_or_default();
    assert!(labels.contains(&"release:R1".to_string()), "{labels:?}");
    assert!(labels.contains(&"priority:high".to_string()), "{labels:?}");
}

/// MPR-FR-ZSCK: a change of the plan fields of an issue writes them through
/// `set_release`, `set_priority`, and `set_hld`, and the result names them.
#[test]
fn a_change_writes_the_plan_fields_of_an_issue() {
    let plan = setup();
    with_field_labels(&plan);
    let proposal = record(
        &plan,
        vec![modify_row(
            "a",
            3,
            vec![change("priority", json!("high")), change("hld", json!(["AUTH-1"]))],
        )],
    );
    let done = accept(&plan, &proposal, "a").unwrap();
    let result = row_of(&done, "a").result.clone().unwrap();
    assert_eq!(result.applied_changes.unwrap(), ["priority", "hld"].map(String::from));
    let fake = plan.h.fake.lock();
    let issue = fake.issues.iter().find(|i| i.number == 3).unwrap();
    assert!(issue.body.ends_with("HLD: AUTH-1"), "{}", issue.body);
    assert!(fake.issue_labels.get(&3).unwrap().contains(&"priority:high".to_string()));
}

/// MPR-FR-ZSCK, GDP-FR-LXYJ: a new milestone takes its release line in its
/// description.
#[test]
fn a_new_milestone_writes_its_release_line() {
    let plan = setup();
    let proposal = record(
        &plan,
        vec![row(
            "m",
            RowFields::CreateMilestone(CreateMilestoneFields {
                title: "Second".into(),
                description: Some("Ship it".into()),
                due: None,
                release: Some("R2".into()),
            }),
        )],
    );
    accept(&plan, &proposal, "m").unwrap();
    let fake = plan.h.fake.lock();
    let made = fake.milestones.iter().find(|m| m.title == "Second").unwrap();
    assert_eq!(made.description, "Ship it\n\nRelease: R2");
}

fn milestone_change_row(changes: Vec<RowChange>) -> MapPlanRow {
    row(
        "a",
        RowFields::ModifyMilestone(ModifyMilestoneFields {
            number: 1.into(),
            title: "Milestone 1".into(),
            base_updated_at: "2026-01-02T00:00:01Z".into(),
            open_issues: 1,
            closed_issues: 0,
            changes,
        }),
    )
}

/// GDP-FR-LXYJ: a new description of a milestone keeps its `Release:` line,
/// and a release change sets that line.
#[test]
fn a_milestone_row_keeps_and_sets_the_release_line() {
    let plan = setup();
    plan.h.fake.lock().milestones[0].description = "Goal.\nRelease: R1".into();
    let proposal =
        record(&plan, vec![milestone_change_row(vec![change("description", json!("New goal."))])]);
    accept(&plan, &proposal, "a").unwrap();
    assert_eq!(plan.h.fake.lock().milestones[0].description, "New goal.\n\nRelease: R1");

    let plan = setup();
    plan.h.fake.lock().milestones[0].description = "Goal.\nRelease: R1".into();
    let proposal = record(&plan, vec![milestone_change_row(vec![change("release", json!("R2"))])]);
    let done = accept(&plan, &proposal, "a").unwrap();
    assert_eq!(
        row_of(&done, "a").result.clone().unwrap().applied_changes.unwrap(),
        ["release"].map(String::from)
    );
    assert_eq!(plan.h.fake.lock().milestones[0].description, "Goal.\nRelease: R2");
}
