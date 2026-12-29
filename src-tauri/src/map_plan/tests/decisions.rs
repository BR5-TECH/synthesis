//! MPR-FR-QUYY, MPR-FR-MQEQ, MPR-FR-SKLA, MPR-FR-HKYH: the decision on one row.

use super::*;

/// MPR-FR-SKLA, MPR-FR-MQEQ: rejecting a row sets its state, writes nothing to
/// GitHub, creates no task, makes no request, and leaves every other row as it
/// was.
#[test]
fn rejecting_a_row_touches_nothing_else() {
    let plan = setup();
    let proposal = record(
        &plan,
        vec![
            create_row("a", new_issue("One")),
            modify_row("b", 2, vec![change("title", json!("T"))]),
            task_row("c", "Three", "z"),
        ],
    );
    let decided = reject(&plan, &proposal, "b").unwrap();
    assert_eq!(state_of(&decided, "a"), RowState::Waiting);
    assert_eq!(state_of(&decided, "b"), RowState::Rejected);
    assert_eq!(state_of(&decided, "c"), RowState::Waiting);
    assert!(plan.h.fake.calls().is_empty(), "a reject makes no request");
    assert_eq!(listed(&plan)[0], decided);
    let tasks = plan.h.root().list_dir(plan.h.root().path().join(".synthesis/drafts"));
    assert!(tasks.map(|d| d.is_empty()).unwrap_or(true), "a reject creates no task");
}

/// MPR-FR-TZNY: several rows are rejected as one act. A decided row stays, and an act
/// that names an unknown row, or no row that waits, changes nothing.
#[test]
fn several_rows_are_rejected_as_one_act() {
    let plan = setup();
    let rows = ["a", "b", "c", "d"].map(|key| task_row(key, key, "x"));
    let proposal = record(&plan, rows.to_vec());
    accept(&plan, &proposal, "a").unwrap();
    let reject_all = |keys: &[&str]| {
        let keys: Vec<String> = keys.iter().map(|k| k.to_string()).collect();
        let of = (proposal.discussion_id.as_str(), proposal.id.as_str());
        crate::map_plan::reject_rows(&plan.app(), of.0, of.1, &keys)
    };
    assert_eq!(reject_all(&["b", "z"]).unwrap_err().code, "row_not_found");
    assert_eq!(state_of(&listed(&plan)[0], "b"), RowState::Waiting);
    let (decided, rejected) = reject_all(&["a", "b", "c"]).unwrap();
    assert_eq!(rejected, ["b", "c"]);
    let states = ["a", "b", "c", "d"].map(|key| state_of(&decided, key));
    use RowState::{Accepted, Rejected, Waiting};
    assert_eq!(states, [Accepted, Rejected, Rejected, Waiting]);
    assert_eq!(reject_all(&["a", "b"]).unwrap_err().code, "row_decided");
}

/// MPR-FR-SKLA: a reject needs no GitHub source and no configuration.
#[test]
fn a_reject_needs_no_github_source() {
    let plan = setup();
    plan.h.save_delivery_settings(&crate::delivery::settings::DeliverySettings::default());
    plan.h.select_project(None);
    let proposal = record(&plan, vec![create_row("a", new_issue("One"))]);
    let decided = reject(&plan, &proposal, "a").unwrap();
    assert_eq!(state_of(&decided, "a"), RowState::Rejected);
}

/// MPR-FR-QUYY: a decided row refuses every later decision with `row_decided`,
/// and nothing changes.
#[test]
fn a_decided_row_is_final() {
    let plan = setup();
    let proposal = record(&plan, vec![task_row("a", "One", "x"), task_row("b", "Two", "y")]);
    let accepted = accept(&plan, &proposal, "a").unwrap();
    reject(&plan, &proposal, "b").unwrap();
    for _ in 0..2 {
        assert_eq!(accept(&plan, &proposal, "a").unwrap_err().code, "row_decided");
        assert_eq!(reject(&plan, &proposal, "a").unwrap_err().code, "row_decided");
        assert_eq!(accept(&plan, &proposal, "b").unwrap_err().code, "row_decided");
        assert_eq!(reject(&plan, &proposal, "b").unwrap_err().code, "row_decided");
    }
    let now = &listed(&plan)[0];
    assert_eq!(row_of(now, "a"), row_of(&accepted, "a"));
    assert_eq!(state_of(now, "b"), RowState::Rejected);
}

/// MPR-FR-QUYY: a proposal, a row, or a discussion that does not match is
/// refused with its typed error.
#[test]
fn unknown_targets_are_refused() {
    let plan = setup();
    let proposal = record(&plan, vec![task_row("a", "One", "x")]);
    let app = plan.app();
    assert_eq!(
        accept_row(&app, &plan.discussion, "nope", "a").unwrap_err().code,
        "proposal_not_found"
    );
    assert_eq!(
        accept_row(&app, &plan.discussion, "../x", "a").unwrap_err().code,
        "proposal_not_found"
    );
    assert_eq!(
        accept_row(&app, "other", &proposal.id, "a").unwrap_err().code,
        "proposal_not_found"
    );
    assert_eq!(
        reject_row(&app, &plan.discussion, &proposal.id, "z").unwrap_err().code,
        "row_not_found"
    );
    assert_eq!(state_of(&listed(&plan)[0], "a"), RowState::Waiting);
}

/// MPR-FR-HKYH: decisions on one row run one at a time. Two that arrive
/// together make one decision, and the second finds the row decided.
#[test]
fn two_decisions_on_one_row_make_one() {
    let plan = setup();
    let proposal = record(&plan, vec![task_row("a", "One", "x")]);
    let outcomes: Vec<Result<MapPlanProposal, MapPlanError>> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..4)
            .map(|n| {
                let app = plan.app();
                let (discussion, id) = (plan.discussion.clone(), proposal.id.clone());
                scope.spawn(move || {
                    if n % 2 == 0 {
                        accept_row(&app, &discussion, &id, "a")
                    } else {
                        reject_row(&app, &discussion, &id, "a")
                    }
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    assert_eq!(outcomes.iter().filter(|o| o.is_ok()).count(), 1);
    for refused in outcomes.iter().filter_map(|o| o.as_ref().err()) {
        assert_eq!(refused.code, "row_decided");
    }
    // One decision won. An accept made one task, and a reject made none.
    let made = crate::tasks::list_tasks_impl(&plan.h.root()).tasks.len();
    let state = state_of(&listed(&plan)[0], "a");
    assert_eq!(made, usize::from(state == RowState::Accepted));
}

/// CTL-FR-JIAA, CTL-FR-BIEO, TPL-FR-OWUG: the plan card of the default agent has the
/// topic of its answer. The decision about its last row settles that topic, and a
/// row that is not decided has no entry.
#[test]
fn a_decided_row_is_recorded_and_the_last_one_settles_the_topic() {
    let plan = setup();
    let store = plan.h.machine_store();
    let proposal = record(&plan, vec![task_row("a", "One", "x"), task_row("b", "Two", "y")]);
    let thread = crate::comments::read_discussion_by_id(&store, &store, &proposal.discussion_id)
        .expect("the discussion");
    let gerald = crate::comments::Participant::Agent {
        agent_id: crate::agents::DEFAULT_AGENT_ID.into(),
        handle: "Gerald".into(),
        model: None,
        title: None,
    };
    crate::comments::append_map_proposal_comment(
        &store,
        thread.log_ref(),
        &thread.id,
        "card".into(),
        r#"A plan. <topic>{"title":"Plan","state":"open"}</topic>"#.into(),
        None,
        &proposal.id,
        None,
        crate::comments::Stamp { by: &gerald, at: "2026-01-01T09:00:00Z" },
    )
    .expect("the card");
    let app = plan.app();
    let words = || -> Vec<String> {
        crate::conversation::decisions::read(&store).into_iter().map(|e| e.words).collect()
    };
    let topic = || crate::conversation::topics::read(&store).remove(0).state.as_str();
    let mut expected: Vec<&str> = Vec::new();
    for (row, accepts, entry, state) in [
        ("a", None, None, "open"),
        ("a", Some(true), Some("You accepted One into the plan"), "open"),
        ("b", Some(false), Some("You did not take Two into the plan"), "decided"),
    ] {
        let mut now = match accepts {
            None => proposal.clone(),
            Some(true) => accept(&plan, &proposal, row).unwrap(),
            Some(false) => reject(&plan, &proposal, row).unwrap(),
        };
        now.comment_id = "card".into();
        crate::map_plan::record_row_decision(&app, &now, row, None);
        expected.extend(entry);
        assert_eq!(words(), expected, "{row}");
        assert_eq!(topic(), state, "{row}");
    }
}
