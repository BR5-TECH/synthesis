//! The tests of `accept_inbox_recommendations` (`DIB-decision-inbox.md`
//! DIB-FR-EEKX, DIB-FR-DWWK), on an open project with real proposals.

use super::accept::{accept_impl, AcceptResult, AcceptedItem, Chosen};
use super::model::RecommendedAnswer::{self, Accept, Dismiss};
use super::ops::list_impl;
use super::tests_adapters::started_t1;
use super::tests_run_entries::follow_up;
use crate::comments::{DiscussionTarget, FactorySurface, Participant};
use crate::delivery::github::tests::fake::Harness;
use crate::factory::brief::ops::record_focus_proposal;
use crate::factory::orchestrator::model::QueueStep;
use crate::factory::orchestrator::ops_control::{get_state_impl, record_queue_proposal};
use crate::factory::orchestrator::store::{home, load};
use crate::factory::orchestrator::tests_fake::FakeEffects;
use crate::graduation::{FollowUpState, GraduationRun, GraduationRunState};
use crate::logging::BUFFER;
use crate::project_settings::factory_settings::Focus;
use tauri::Manager as _;

const HLD: &str = "# HLD\n\n- **A-1 Login.** The user signs in with a token.\n";

fn accept(
    h: &Harness,
    fx: &FakeEffects,
    chosen: &[(&str, RecommendedAnswer)],
) -> Vec<AcceptedItem> {
    let now = list_impl(&h.handle(), &BUFFER, fx).unwrap();
    let basis = |id: &str| {
        let item = now.iter().find(|i| i.id == id);
        item.and_then(|i| i.recommendation.clone()).map_or_else(String::new, |r| r.basis)
    };
    let chosen: Vec<Chosen> = chosen
        .iter()
        .map(|(id, answer)| Chosen { id: id.to_string(), answer: *answer, basis: basis(id) })
        .collect();
    accept_impl(&h.handle(), &BUFFER, fx, &chosen).unwrap()
}

fn codes(items: &[AcceptedItem]) -> Vec<&str> {
    items
        .iter()
        .map(|i| match (&i.result, &i.error) {
            (AcceptResult::Applied, None) => "applied",
            (AcceptResult::Refused, Some(error)) => error.code.as_str(),
            other => panic!("{other:?}"),
        })
        .collect()
}

fn propose_hld_change(h: &Harness) -> String {
    let app = h.handle();
    h.write("docs/HLD.md", HLD);
    h.write(
        ".synthesis/library.toml",
        "[assignments.\"docs/HLD.md\"]\ntype = \"doc\"\nscope = \"file\"\n",
    );
    let target = DiscussionTarget::Factory { surface: FactorySurface::Reconcile, subject: None };
    let thread = crate::factory::discussions::open_impl(&app, &BUFFER, &target).unwrap();
    let agent = Participant::Agent {
        agent_id: "a1".into(),
        handle: "arch".into(),
        model: None,
        title: None,
    };
    crate::prompt_proposals::record_prompt_proposal(
        &app,
        &h.root(),
        &h.machine_store(),
        crate::prompt_proposals::NewPromptProposal {
            artifact_id: "docs/HLD.md",
            change: crate::prompt_proposals::ProposedChange::Content(
                &HLD.replace("a token", "a passkey"),
            ),
            rationale: "The run built <spoken>passkeys</spoken>.",
            agent: &agent,
            thread_id: &thread.id,
        },
    )
    .unwrap()
    .id
}

// DIB-FR-EEKX, DIB-FR-ODMQ: each kind is decided by the operation that owns it,
// and the item leaves the list. One refusal stops no other item. DIB-FR-DWWK: a
// go has no recommendation, so it is never decided here.
#[test]
fn each_recommendation_is_applied_by_its_owner() {
    let (h, fx) = started_t1();
    let app = h.handle();
    app.manage(crate::global_settings::GlobalSettingsStore::in_memory());
    let hunk = propose_hld_change(&h);
    let revision = get_state_impl(&app, &BUFFER, &fx).unwrap().plan_revision;
    let edge = |from: &str, to: &str| {
        let step = vec![QueueStep::AddEdge { from: from.into(), to: to.into() }];
        record_queue_proposal(&app, &BUFFER, step, "a1", "c1", &revision).unwrap()
    };
    let queue = edge("d1", "t2");
    // Its edge closes a circle once the first one is in the plan.
    let circle = edge("t2", "d1");
    let focus = Focus { text: "Ship it".into(), item_ids: Vec::new() };
    let focus = record_focus_proposal(&app, &BUFFER, focus, "a1", "c1").unwrap();
    let mut run = GraduationRun::new_for_test("run-1", "d1", "2026-01-01T00:00:00Z");
    run.state = GraduationRunState::Completed;
    fx.set_run("run-1", GraduationRunState::Completed);
    // The second has the title of a task of the plan.
    let mut known = follow_up("f2", FollowUpState::Proposed, "2026-02-02T00:00:00Z");
    known.title = "t2".into();
    run.follow_ups = vec![follow_up("f1", FollowUpState::Proposed, "2026-02-01T00:00:00Z"), known];
    crate::graduation::save_run(&app, &mut run).unwrap();
    let list = || list_impl(&app, &BUFFER, &fx).unwrap();
    let recommended: Vec<(String, RecommendedAnswer)> =
        list().into_iter().filter_map(|i| Some((i.id, i.recommendation?.answer))).collect();
    let ids = [
        format!("hld_hunk:{hunk}"),
        format!("queue_proposal:{queue}"),
        format!("queue_proposal:{circle}"),
        format!("focus_proposal:{focus}"),
        "follow_up:run-1:f1".to_string(),
        "follow_up:run-1:f2".to_string(),
    ];
    let expected: Vec<(String, RecommendedAnswer)> =
        ids.iter().cloned().zip([Accept, Accept, Accept, Accept, Accept, Dismiss]).collect();
    assert_eq!(recommended, expected);

    let mut chosen: Vec<(&str, RecommendedAnswer)> =
        vec![("merge:run-1", Accept), ("go:f1", Accept)];
    // The author saw another answer than the one that holds now.
    chosen.push(("follow_up:run-1:f2", Accept));
    chosen.extend(expected.iter().map(|(id, answer)| (id.as_str(), *answer)));
    let answer = accept(&h, &fx, &chosen);
    assert_eq!(codes(&answer)[..3], ["not_recommended"; 3]);
    // One refusal of an owner stops no later item.
    let owned = &codes(&answer)[3..];
    assert_eq!((owned[0], owned[1], &owned[3..]), ("applied", "applied", &["applied"; 3][..]));
    assert!(!["applied", "not_recommended"].contains(&owned[2]), "{owned:?}");
    assert_eq!(
        answer.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(),
        chosen.iter().map(|c| c.0).collect::<Vec<_>>()
    );

    assert!(h.read("docs/HLD.md").contains("a passkey"));
    let plan: serde_json::Value =
        serde_json::from_str(&h.read(crate::factory::orchestrator::tests_fake::FLOW)).unwrap();
    let has = |from: &str, to: &str| {
        plan["edges"].as_array().unwrap().iter().any(|e| e["from"] == from && e["to"] == to)
    };
    assert!(has("d1", "t2") && !has("t2", "d1"));
    let settings = crate::factory::settings::read_record(&h.root()).unwrap();
    assert_eq!(settings.focus.unwrap().text, "Ship it");
    let state = load(&home(&app).unwrap()).unwrap();
    assert_eq!(state.queue_proposals.len(), 1, "the refused one stays");
    assert!(state.focus_proposal.is_none());
    assert_eq!(state.unpublished.len(), 1, "one draft, from the accepted follow-up");
    let left: Vec<String> =
        list().into_iter().filter(|i| i.recommendation.is_some()).map(|i| i.id).collect();
    assert_eq!(left, [ids[2].clone()]);
    // A second press decides nothing twice.
    assert_eq!(codes(&accept(&h, &fx, &[(ids[0].as_str(), Accept)])), ["not_recommended"]);
}

// DIB-FR-MBPG: what an agent changed after the author read the list is not
// accepted with it. The basis of an HLD proposal follows each hunk that waits.
#[test]
fn a_recommendation_that_changed_is_refused() {
    let (h, fx) = started_t1();
    let app = h.handle();
    app.manage(crate::global_settings::GlobalSettingsStore::in_memory());
    let hunk = propose_hld_change(&h);
    let mut record = crate::prompt_proposals::read_proposal(&h.root(), &hunk).unwrap();
    let before = crate::prompt_proposals::pending_basis(&record);
    record.ledger[0].revision += 1;
    assert_ne!(crate::prompt_proposals::pending_basis(&record), before);

    let focus = |text: &str| Focus { text: text.into(), item_ids: Vec::new() };
    let id = record_focus_proposal(&app, &BUFFER, focus("Ship it"), "a1", "c1").unwrap();
    let id = format!("focus_proposal:{id}");
    let item = list_impl(&app, &BUFFER, &fx).unwrap().into_iter().find(|i| i.id == id).unwrap();
    let seen = item.recommendation.unwrap();
    let old = Chosen { id, answer: seen.answer, basis: "what stood there before".into() };
    let answer = accept_impl(&app, &BUFFER, &fx, &[old]).unwrap();
    assert_eq!(codes(&answer), ["not_recommended"]);
    assert!(load(&home(&app).unwrap()).unwrap().focus_proposal.is_some());
}
