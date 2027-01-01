//! The tests of the plan fields that a GitHub plan keeps in text and in
//! labels: the read of the HLD line, the release line and label, and the
//! priority (`GDP-github-delivery-plan.md` GDP-FR-YFYS, GDP-FR-PHUU,
//! GDP-FR-AWXU), and the edits that write them (GDP-FR-XLST, GDP-FR-LXYJ,
//! GDP-FR-JSPL), against a fake tracker adapter in a mock application.

use super::super::adapter::{StatusChoice, StatusFieldRead};
use super::super::edits::{apply_edit_impl, GithubDeliveryEdit as E};
use super::super::*;
use super::fake::*;
use crate::flow_validation::model::Priority;

fn edit(h: &Harness, e: E) -> Result<GithubDeliveryPlan, DeliveryError> {
    apply_edit_impl(&h.handle(), e)
}

/// The plan of `Harness::github_plan`, with a defect (#4) under the feature.
fn loaded() -> (Harness, GithubDeliveryPlan) {
    let h = Harness::github_plan();
    let mut defect = issue(4, Some("Bug"));
    defect.parent = Some(link(2, "open"));
    h.fake.board_issue(defect, Some("Todo"));
    let plan = load_plan_impl(&h.handle(), true).unwrap();
    h.fake.lock().calls.clear();
    (h, plan)
}

fn stamp(plan: &GithubDeliveryPlan, id: &str) -> String {
    plan.tracker.iter().find(|t| t.item_id == id).unwrap().updated_at.clone()
}

fn item<'a>(plan: &'a GithubDeliveryPlan, id: &str) -> &'a crate::flow_validation::model::Item {
    plan.document.items.iter().find(|i| i.id == id).unwrap()
}

fn priority_field() -> StatusFieldRead {
    let option = |id: &str, name: &str| StatusChoice { id: id.into(), name: name.into() };
    StatusFieldRead {
        field_id: "FIELD_priority".into(),
        options: vec![option("P_high", "High"), option("P_low", "Low")],
    }
}

fn strings(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

/// GDP-FR-YFYS, GDP-FR-NFWA, GDP-FR-PHUU, GDP-FR-MYLM, GDP-FR-AWXU: the read
/// takes the HLD line out of an issue body, the release line out of a
/// milestone description, the release of a defect from its label, and the
/// priority from the `Priority` field, else from a label. The plan is a
/// valid Flow document.
#[test]
fn a_read_takes_the_plan_fields_from_text_labels_and_the_priority_field() {
    let h = Harness::github_plan();
    {
        let mut s = h.fake.lock();
        s.milestones[0].description = "Goal.\nRelease: R1".into();
        s.issues.iter_mut().find(|i| i.number == 2).unwrap().body =
            "Stories.\n\nHLD: PAY-3, PAY-4".into();
        s.issues.iter_mut().find(|i| i.number == 1).unwrap().body = "Epic.\nHLD: EP-1".into();
        s.priority_field = Some(priority_field());
        s.priorities.insert("ITEM_3".into(), "High".into());
        s.priorities.insert("ITEM_1".into(), "High".into());
        s.issue_labels.insert(4, strings(&["bug", "release:R2", "priority:low"]));
        s.issue_labels.insert(1, strings(&["priority:low"]));
    }
    let mut defect = issue(4, Some("Bug"));
    defect.parent = Some(link(2, "open"));
    h.fake.board_issue(defect, None);
    let plan = load_plan_impl(&h.handle(), true).unwrap();

    let m = item(&plan, "milestone-1");
    assert_eq!((m.description.as_deref(), m.release.as_deref()), (Some("Goal."), Some("R1")));
    let f = item(&plan, "issue-2");
    assert_eq!(f.description.as_deref(), Some("Stories."));
    assert_eq!(f.hld, Some(strings(&["PAY-3", "PAY-4"])));
    assert_eq!(item(&plan, "issue-1").hld, Some(strings(&["EP-1"])));
    assert_eq!(item(&plan, "issue-1").priority, None, "an epic carries no priority");
    assert_eq!(item(&plan, "issue-3").priority, Some(Priority::High), "the field option");
    assert_eq!(item(&plan, "issue-3").release, None, "a task carries no release");
    let x = item(&plan, "issue-4");
    assert_eq!(x.release.as_deref(), Some("R2"));
    assert_eq!(x.priority, Some(Priority::Low), "no option: the label");
    assert_eq!(x.hld, None);

    // FDL-FR-GYWL, FDL-FR-LKBF: the states carry the fields. The task sits
    // in its parent feature, which is under no milestone (GDP-FR-KBWK).
    let state = |id: &str| plan.states.iter().find(|s| s.item_id == id).unwrap();
    assert_eq!(state("milestone-1").release.as_deref(), Some("R1"));
    assert_eq!(state("issue-4").release.as_deref(), Some("R2"));
    let st = state("issue-3");
    assert_eq!((st.hld.clone(), st.hld_inherited), (strings(&["PAY-3", "PAY-4"]), true));

    let body = serde_json::to_string(&plan.document).unwrap();
    let report = crate::flow_validation::validate(&body);
    assert!(report.valid, "{:?}", report.violations);
}

/// GDP-FR-XLST: `set_hld` adds, replaces, and removes the HLD line, and
/// `set_description` keeps it. A milestone carries no citation.
#[test]
fn set_hld_writes_the_hld_line() {
    let (h, plan) = loaded();
    let at = stamp(&plan, "issue-2");
    let plan = edit(
        &h,
        E::SetHld {
            item_id: "issue-2".into(),
            hld: strings(&["A-1", " B-2", "A-1"]),
            updated_at: at,
        },
    )
    .unwrap();
    assert_eq!(h.fake.lock().issues[1].body, "Body 2\n\nFrom the HLD: A-1\nFrom the HLD: B-2");
    assert_eq!(item(&plan, "issue-2").hld, Some(strings(&["A-1", "B-2"])));
    assert_eq!(item(&plan, "issue-2").description.as_deref(), Some("Body 2"));

    let at = stamp(&plan, "issue-2");
    let plan = edit(
        &h,
        E::SetDescription {
            item_id: "issue-2".into(),
            description: "New text".into(),
            updated_at: at,
        },
    )
    .unwrap();
    assert_eq!(
        h.fake.lock().issues[1].body,
        "New text\n\nFrom the HLD: A-1\nFrom the HLD: B-2",
        "the line stays"
    );

    let at = stamp(&plan, "issue-2");
    let plan =
        edit(&h, E::SetHld { item_id: "issue-2".into(), hld: strings(&["C-3"]), updated_at: at })
            .unwrap();
    assert_eq!(h.fake.lock().issues[1].body, "New text\n\nFrom the HLD: C-3");

    let at = stamp(&plan, "issue-2");
    let plan =
        edit(&h, E::SetHld { item_id: "issue-2".into(), hld: Vec::new(), updated_at: at }).unwrap();
    assert_eq!(h.fake.lock().issues[1].body, "New text");
    assert_eq!(item(&plan, "issue-2").hld, None);

    h.fake.lock().calls.clear();
    let refused = edit(
        &h,
        E::SetHld {
            item_id: "milestone-1".into(),
            hld: strings(&["A-1"]),
            updated_at: stamp(&plan, "milestone-1"),
        },
    )
    .unwrap_err();
    assert_eq!(refused.code, ERR_KIND_CHANGE_UNSUPPORTED);
    assert!(h.fake.writes().is_empty());
}

/// GDP-FR-LXYJ: `set_release` writes the release line of a milestone and
/// keeps the rest of the description; for a defect it sets the one
/// `release:` label. A label that does not exist is `label_unknown`, and a
/// task carries no release.
#[test]
fn set_release_writes_the_line_or_the_label() {
    let (h, _) = loaded();
    h.fake.lock().milestones[0].description = "Goal.".into();
    let plan = load_plan_impl(&h.handle(), true).unwrap();
    let at = stamp(&plan, "milestone-1");
    let plan = edit(
        &h,
        E::SetRelease { item_id: "milestone-1".into(), release: Some("R1".into()), updated_at: at },
    )
    .unwrap();
    assert_eq!(h.fake.lock().milestones[0].description, "Goal.\n\nRelease: R1");
    assert_eq!(item(&plan, "milestone-1").release.as_deref(), Some("R1"));
    let at = stamp(&plan, "milestone-1");
    let plan = edit(
        &h,
        E::SetDescription {
            item_id: "milestone-1".into(),
            description: "Aim.".into(),
            updated_at: at,
        },
    )
    .unwrap();
    assert_eq!(h.fake.lock().milestones[0].description, "Aim.\n\nRelease: R1");
    let at = stamp(&plan, "milestone-1");
    let plan =
        edit(&h, E::SetRelease { item_id: "milestone-1".into(), release: None, updated_at: at })
            .unwrap();
    assert_eq!(h.fake.lock().milestones[0].description, "Aim.");

    {
        let mut s = h.fake.lock();
        s.labels.extend(strings(&["release:R1", "release:R2"]));
        s.issue_labels.insert(4, strings(&["bug", "release:R1"]));
    }
    let at = stamp(&plan, "issue-4");
    let plan = edit(
        &h,
        E::SetRelease { item_id: "issue-4".into(), release: Some("R2".into()), updated_at: at },
    )
    .unwrap();
    assert_eq!(h.fake.lock().issue_labels[&4], strings(&["bug", "release:R2"]));
    assert_eq!(item(&plan, "issue-4").release.as_deref(), Some("R2"));

    h.fake.lock().calls.clear();
    let at = stamp(&plan, "issue-4");
    let refused = edit(
        &h,
        E::SetRelease { item_id: "issue-4".into(), release: Some("R3".into()), updated_at: at },
    )
    .unwrap_err();
    assert_eq!(refused.code, ERR_LABEL_UNKNOWN);
    assert!(h.fake.writes().is_empty());

    let at = stamp(&plan, "issue-4");
    edit(&h, E::SetRelease { item_id: "issue-4".into(), release: None, updated_at: at }).unwrap();
    assert_eq!(h.fake.lock().issue_labels[&4], strings(&["bug"]));

    let refused = edit(
        &h,
        E::SetRelease {
            item_id: "issue-3".into(),
            release: Some("R1".into()),
            updated_at: stamp(&plan, "issue-3"),
        },
    )
    .unwrap_err();
    assert_eq!(refused.code, ERR_KIND_CHANGE_UNSUPPORTED);
}

/// GDP-FR-JSPL: `set_priority` sets the `Priority` option where the field
/// holds it, else the one `priority:` label. With neither it refuses with
/// `priority_unavailable` and writes nothing. An epic carries no priority.
#[test]
fn set_priority_sets_the_option_or_the_label() {
    let (h, plan) = loaded();
    h.fake.lock().priority_field = Some(priority_field());
    let at = stamp(&plan, "issue-3");
    let plan = edit(
        &h,
        E::SetPriority { item_id: "issue-3".into(), priority: Priority::High, updated_at: at },
    )
    .unwrap();
    assert!(
        h.fake
            .writes()
            .contains(&format!("set_project_status {PROJECT} ITEM_3 FIELD_priority P_high")),
        "{:?}",
        h.fake.writes()
    );
    assert_eq!(item(&plan, "issue-3").priority, Some(Priority::High));

    // The field has no `normal` option: the label takes its place.
    {
        let mut s = h.fake.lock();
        s.labels.extend(strings(&["priority:normal", "priority:low"]));
        s.issue_labels.insert(4, strings(&["priority:low", "bug"]));
    }
    let at = stamp(&plan, "issue-4");
    let plan = edit(
        &h,
        E::SetPriority { item_id: "issue-4".into(), priority: Priority::Normal, updated_at: at },
    )
    .unwrap();
    assert_eq!(h.fake.lock().issue_labels[&4], strings(&["bug", "priority:normal"]));
    assert_eq!(item(&plan, "issue-4").priority, Some(Priority::Normal));

    // No option and no label.
    h.fake.lock().priority_field = None;
    h.fake.lock().labels.retain(|l| l != "priority:normal");
    h.fake.lock().calls.clear();
    let refused = edit(
        &h,
        E::SetPriority {
            item_id: "issue-3".into(),
            priority: Priority::Normal,
            updated_at: stamp(&plan, "issue-3"),
        },
    )
    .unwrap_err();
    assert_eq!(refused.code, ERR_PRIORITY_UNAVAILABLE);
    assert!(h.fake.writes().is_empty(), "{:?}", h.fake.writes());

    let refused = edit(
        &h,
        E::SetPriority {
            item_id: "issue-1".into(),
            priority: Priority::High,
            updated_at: stamp(&plan, "issue-1"),
        },
    )
    .unwrap_err();
    assert_eq!(refused.code, ERR_KIND_CHANGE_UNSUPPORTED, "an epic");
    let refused = edit(
        &h,
        E::SetPriority {
            item_id: "milestone-1".into(),
            priority: Priority::High,
            updated_at: stamp(&plan, "milestone-1"),
        },
    )
    .unwrap_err();
    assert_eq!(refused.code, ERR_KIND_CHANGE_UNSUPPORTED, "a milestone");
}

/// GDP contract surface: the wire form of the three edits.
#[test]
fn the_field_edits_read_from_the_wire() {
    let read = |v: serde_json::Value| serde_json::from_value::<E>(v).unwrap();
    assert_eq!(
        read(serde_json::json!({ "kind": "set_hld", "itemId": "issue-2", "hld": ["A-1"],
                                 "updatedAt": "t" })),
        E::SetHld { item_id: "issue-2".into(), hld: strings(&["A-1"]), updated_at: "t".into() }
    );
    assert_eq!(
        read(serde_json::json!({ "kind": "set_release", "itemId": "m", "release": null,
                                 "updatedAt": "t" })),
        E::SetRelease { item_id: "m".into(), release: None, updated_at: "t".into() }
    );
    assert_eq!(
        read(serde_json::json!({ "kind": "set_priority", "itemId": "i", "priority": "low",
                                 "updatedAt": "t" })),
        E::SetPriority { item_id: "i".into(), priority: Priority::Low, updated_at: "t".into() }
    );
}

/// GDP-FR-OSBK, FGV-FR-MZIA: `set_hld` on a milestone, `set_release` on an
/// issue that is not a defect, and `set_priority` on a milestone or an epic
/// refuse with `kind_change_unsupported` and write nothing.
#[test]
fn a_field_edit_on_a_kind_that_holds_no_such_field_writes_nothing() {
    let (h, plan) = loaded();
    let at = |id: &str| stamp(&plan, id);
    let refused = [
        E::SetHld {
            item_id: "milestone-1".into(),
            hld: strings(&["A-1"]),
            updated_at: at("milestone-1"),
        },
        E::SetRelease {
            item_id: "issue-1".into(),
            release: Some("R1".into()),
            updated_at: at("issue-1"),
        },
        E::SetRelease {
            item_id: "issue-2".into(),
            release: Some("R1".into()),
            updated_at: at("issue-2"),
        },
        E::SetRelease { item_id: "issue-3".into(), release: None, updated_at: at("issue-3") },
        E::SetPriority {
            item_id: "issue-1".into(),
            priority: Priority::Low,
            updated_at: at("issue-1"),
        },
        E::SetPriority {
            item_id: "milestone-1".into(),
            priority: Priority::Low,
            updated_at: at("milestone-1"),
        },
    ];
    for e in refused {
        let name = e.name();
        let error = edit(&h, e).unwrap_err();
        assert_eq!(error.code, ERR_KIND_CHANGE_UNSUPPORTED, "{name}");
    }
    assert!(h.fake.writes().is_empty(), "{:?}", h.fake.writes());
}
