//! The tests of a Go on a package (`MPR-map-plan-proposals.md` MPR-FR-SDHR,
//! MPR-FR-GOKE): a feature that an agent proposed, with its change requests.

use std::sync::Arc;

use tauri::Manager as _;

use super::super::model::{ApprovalState, ItemStatus};
use super::super::tests_create_tasks::github;
use super::super::tests_fake::FakeEffects;
use super::model::{GoScope, GoStep, PackageEdits};
use super::tests::{go, go_of, seen_now, state};
use crate::comments::{DiscussionTarget, FactorySurface, Participant};
use crate::delivery::github::tests::fake::Harness;
use crate::map_plan::{
    CreateIssueFields, MapPlanRow, NewDraftFields, OrderRef, ProposalComment, RowEdits, RowFields,
    RowState,
};
use crate::project_settings::factory_settings::{AutonomyLevel, MergeRule};

fn row(key: &str, fields: RowFields) -> MapPlanRow {
    MapPlanRow {
        key: key.into(),
        fields,
        state: RowState::Waiting,
        blocked_by: None,
        error: None,
        result: None,
        progress: None,
    }
}

fn change(key: &str, name: &str, after: &[&str]) -> MapPlanRow {
    row(
        key,
        RowFields::NewDraft(NewDraftFields {
            name: name.into(),
            body: format!("What {name} does.\n"),
            parent_row: Some("f".into()),
            after: after.iter().map(|k| OrderRef::Row { row: k.to_string() }).collect(),
            ..Default::default()
        }),
    )
}

/// A proposal with the package `f`, `a`, `b`, and the scope of it.
fn propose(h: &Harness) -> GoScope {
    let app = h.handle();
    h.app.manage(crate::map_plan::DispatchSeam(Arc::new(|_| Ok(()))));
    let feature = RowFields::CreateIssue(CreateIssueFields {
        title: "Alerts".into(),
        body: Some("Given an alert.".into()),
        issue_type: Some("Feature".into()),
        milestone: None,
        milestone_row: None,
        parent: None,
        labels: Vec::new(),
        release: None,
        priority: None,
        hld: None,
    });
    let store = app.state::<crate::project::ProjectState>().require_store().unwrap();
    let thread = crate::comments::open_discussion_unchecked(
        &store,
        &DiscussionTarget::Factory { surface: FactorySurface::Roadmap, subject: None },
        None,
        "Plan this.".into(),
        Vec::new(),
        &Participant::Human { login: "octo".into(), display_name: None, email: None },
        "2026-01-01T00:00:00Z",
    )
    .unwrap();
    let proposal = crate::map_plan::record_map_plan_proposal(
        &app,
        &crate::agent_conversations::ConversationOrigin::of(&thread),
        vec![row("f", feature), change("b", "Second", &["a"]), change("a", "First", &[])],
        ProposalComment {
            body: "One package.".into(),
            author: Participant::Agent {
                agent_id: "a1".into(),
                handle: "planner".into(),
                model: None,
                title: None,
            },
            spoken_original: None,
        },
    )
    .unwrap();
    GoScope::Package {
        discussion_id: thread.id,
        proposal_id: proposal.id,
        row_key: "f".into(),
        edits: Vec::new(),
    }
}

// MPR-FR-GOKE, FOR-FR-URID, FOR-FR-MPXG: one Go makes the feature, its drafts,
// and its tasks in their order, approves them, and sets the merge rule and the
// level of the new feature.
#[test]
fn one_go_carries_a_package_to_the_queue() {
    let h = github();
    let fx = FakeEffects::default();
    let scope = propose(&h);
    let shown = seen_now(&h, &fx, &scope);
    assert_eq!(shown.approves, ["f", "b", "a"]);
    assert_eq!(shown.creates.len(), 2);
    assert_eq!(shown.starts_now, ["a"]);
    assert_eq!(shown.waits[0].id, "b");
    assert_eq!(shown.waits[0].on[0].id.as_deref(), Some("a"));
    assert!(h.fake.writes().is_empty(), "a preview writes nothing");

    let mut request = go_of(&scope, &shown);
    request.merge_rule = Some(MergeRule::WhenGreen);
    let answer = go(&h, &fx, request).unwrap();
    assert!(answer.complete, "{:?} at {:?}", answer.error, answer.step);
    let made = &answer.state.autonomy.items;
    assert_eq!((made.len(), made[0].level), (1, AutonomyLevel::NextGate));
    let feature = made[0].item_id.clone();
    assert_eq!(answer.state.merge_rule.features[0].item_id, feature);
    let new: Vec<_> = answer
        .state
        .items
        .iter()
        .filter(|i| i.approval == ApprovalState::Approved)
        .map(|i| i.status)
        .collect();
    assert_eq!(new, [ItemStatus::Waiting, ItemStatus::Ready, ItemStatus::Waiting]);
    assert!(answer.state.unpublished.is_empty());
}

// MPR-FR-GOKE, FOR-FR-LPUN: the edits of the author go with the Go, and a row
// that differs from what the author saw is refused before the first write.
#[test]
fn the_edits_of_the_author_are_a_part_of_what_was_seen() {
    let h = github();
    let fx = FakeEffects::default();
    let mut scope = propose(&h);
    let plain = seen_now(&h, &fx, &scope);
    if let GoScope::Package { edits, .. } = &mut scope {
        edits.push(PackageEdits {
            row_key: "a".into(),
            edits: RowEdits { name: Some("Send alerts".into()), ..RowEdits::default() },
        });
    }
    let refused = go(&h, &fx, go_of(&scope, &plain)).unwrap_err();
    assert_eq!((refused.code.as_str(), refused.key.as_deref()), ("scope_changed", Some("a")));
    assert!(h.fake.writes().is_empty());
    let shown = seen_now(&h, &fx, &scope);
    assert!(go(&h, &fx, go_of(&scope, &shown)).unwrap().complete);
    assert!(h.fake.lock().issues.iter().any(|i| i.title == "Send alerts"));
}

// FOR-FR-TNRU: a package that stops after its feature continues with the same
// rows, and makes one feature.
#[test]
fn a_package_continues_after_a_failure() {
    let h = github();
    let fx = FakeEffects::default();
    let scope = propose(&h);
    let request = go_of(&scope, &seen_now(&h, &fx, &scope));
    {
        let mut fake = h.fake.lock();
        fake.writes_before_failure = Some(fake.writes + 1);
        fake.failure_code = Some("github_unreachable".into());
    }
    let stopped = go(&h, &fx, request.clone()).unwrap();
    assert_eq!((stopped.complete, stopped.step), (false, Some(GoStep::Package)));
    assert_eq!(stopped.error.unwrap().id.as_deref(), Some("f"));
    assert_eq!(state(&h, &fx).gos.len(), 1);
    h.fake.lock().writes_before_failure = None;
    let done = go(&h, &fx, request).unwrap();
    assert!(done.complete, "{:?} at {:?}", done.error, done.step);
    for title in ["Alerts", "First", "Second"] {
        let made = h.fake.lock().issues.iter().filter(|i| i.title == title).count();
        assert_eq!(made, 1, "{title}");
    }
}

// FOR-FR-TNRU, FOR-FR-LPUN: a package that stopped, and whose new feature then
// changed, goes on after the author reads it again. FOR-FR-IKPU: a change row
// that the author cleared stays as it was.
#[test]
fn a_stopped_package_takes_a_new_look_of_the_author() {
    let h = github();
    let fx = FakeEffects::default();
    let scope = propose(&h);
    let mut request = go_of(&scope, &seen_now(&h, &fx, &scope));
    request.seen.retain(|s| s.id != "b");
    {
        let mut fake = h.fake.lock();
        fake.writes_before_failure = Some(fake.writes + 3);
        fake.failure_code = Some("github_unreachable".into());
    }
    let stopped = go(&h, &fx, request).unwrap();
    assert_eq!((stopped.complete, stopped.step), (false, Some(GoStep::Tasks)));
    {
        let mut fake = h.fake.lock();
        fake.writes_before_failure = None;
        fake.issues.iter_mut().find(|i| i.title == "Alerts").unwrap().body = "Other text.".into();
    }
    crate::delivery::github::load_plan_impl(&h.handle(), true).unwrap();
    let mut again = go_of(&scope, &seen_now(&h, &fx, &scope));
    again.seen.retain(|s| s.id != "b");
    let done = go(&h, &fx, again).unwrap();
    assert!(done.complete, "{:?} at {:?}", done.error, done.step);
    let made = |title: &str| h.fake.lock().issues.iter().filter(|i| i.title == title).count();
    assert_eq!((made("Alerts"), made("First"), made("Second")), (1, 1, 0));
    let GoScope::Package { discussion_id, proposal_id, .. } = &scope else { unreachable!() };
    let proposal = super::package::proposal_of(&h.handle(), discussion_id, proposal_id).unwrap();
    let cleared = proposal.rows.iter().find(|r| r.key == "b").unwrap();
    assert_eq!(cleared.state, RowState::Waiting);
}
