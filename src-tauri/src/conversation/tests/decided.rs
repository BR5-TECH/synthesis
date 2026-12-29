use super::*;
use crate::conversation::commands::list_decisions_impl;
use crate::conversation::decisions::{read, DecisionEntry, DecisionKind};
use crate::conversation::edits::{record_edits, record_edits_undone, EditsDecided};
use crate::conversation::{DecisionOutcome as O, Place, SubjectKind};
use crate::factory::brief::ops::record_focus_proposal;
use crate::factory::decided::Author;
use crate::factory::hld::TaskText;
use crate::factory::orchestrator::go::model::{Go, GoScope};
use crate::factory::orchestrator::go::preview::preview_impl;
use crate::factory::orchestrator::model::{PauseReason, ProposalDecision, QueueStep};
use crate::factory::orchestrator::ops_control::{get_state_impl, record_queue_proposal, set_pause};
use crate::factory::orchestrator::ops_items::link_task_text_impl;
use crate::factory::orchestrator::start::start_due;
use crate::factory::orchestrator::tests_fake::{flow_harness, plan_body, FakeEffects, FLOW};
use crate::factory::spend::model::{SpendLimit, SpendScope};
use crate::flow_validation::model::Priority;
use crate::logging::BUFFER;
use crate::project_settings::factory_settings::Focus;

type App = tauri::AppHandle<tauri::test::MockRuntime>;

/// The words and the outcome of each entry since the last call.
fn news(w: &World, seen: &mut usize) -> Vec<(String, O)> {
    let all = read(&w.store());
    let new = all[*seen..].iter().map(|e| (e.words.clone(), e.outcome)).collect();
    *seen = all.len();
    new
}

// CTL-FR-XMCN, CTL-FR-YXNG, CTL-FR-BIEO, CTL-FR-WDIJ: each act of the author on the
// Factory writes one entry with what it did, and one that changed nothing or was
// refused writes none.
#[test]
fn each_act_on_the_factory_writes_one_entry() {
    let w = World::new(flow_harness());
    let (app, fx): (App, _) = (w.h.handle(), FakeEffects::default());
    let author = Author { app: &app, buffer: &BUFFER, effects: &fx, place: Place::default() };
    let revision = || get_state_impl(&app, &BUFFER, &fx).unwrap().plan_revision;
    let mut seen = 0;
    let one = |words: &str, outcome| vec![(words.to_string(), outcome)];
    for id in ["t1", "t2"] {
        let task_text = TaskText::Openspec { change: format!("c-{id}") };
        link_task_text_impl(&app, &BUFFER, &fx, id, task_text).unwrap();
    }

    assert!(author.approve("t9", &revision()).is_err());
    assert_eq!(news(&w, &mut seen), [], "a refusal is no decision");
    author.approve("f1", &revision()).unwrap();
    assert_eq!(news(&w, &mut seen), one("You approved Secret feature", O::Done));
    author.approve("f1", &revision()).unwrap();
    assert_eq!(news(&w, &mut seen), [], "it is approved already");
    author.revoke("f1").unwrap();
    let words = "You took back the approval of Secret feature";
    assert_eq!(news(&w, &mut seen), one(words, O::Undone));

    // `t1` has no approval, so nothing starts.
    let refused = author.start_runs(vec!["t1".into()], vec![]).unwrap();
    assert_eq!(refused.refused.len(), 1);
    assert_eq!(news(&w, &mut seen), []);

    author.resume().unwrap();
    assert_eq!(news(&w, &mut seen), [], "nothing was paused");
    set_pause(&app, PauseReason::Author).unwrap();
    author.resume().unwrap();
    assert_eq!(news(&w, &mut seen), one("You resumed new runs", O::Done));

    let focus = || Some(Focus { text: "Ship the vault".into(), item_ids: vec![] });
    for expected in [one("You set the goal: Ship the vault", O::Done), vec![]] {
        author.set_focus(focus()).unwrap();
        assert_eq!(news(&w, &mut seen), expected);
    }
    let limit = || Some(SpendLimit { money: Some(50.0), tokens: None });
    let scope = || SpendScope::Milestone { item_id: "m1".into() };
    for expected in [one("You set the limit of M1 to 50 USD", O::Done), vec![]] {
        author.set_limit(scope(), limit()).unwrap();
        assert_eq!(news(&w, &mut seen), expected);
    }
    author.set_limit(scope(), None).unwrap();
    assert_eq!(news(&w, &mut seen), one("You removed the limit of M1", O::Done));

    let change = || vec![QueueStep::SetPriority { item_id: "t1".into(), priority: Priority::High }];
    let id = record_queue_proposal(&app, &BUFFER, change(), "a1", "c1", &revision()).unwrap();
    author.decide_queue(&id, ProposalDecision::Reject, &revision()).unwrap();
    assert_eq!(news(&w, &mut seen), one("You kept the order of the work", O::Refused));
}

// CTL-FR-FCTC, TPL-FR-OWUG, TPL-FR-TLWQ: a focus that the agent proposed in the
// conversation settles its topic, also where the author decides on another surface.
#[test]
fn a_decided_proposal_settles_the_topic_of_its_comment() {
    let w = World::new(flow_harness());
    let (app, fx): (App, _) = (w.h.handle(), FakeEffects::default());
    let author = Author { app: &app, buffer: &BUFFER, effects: &fx, place: Place::default() };
    let tag = tagged(r#"{"title":"Focus","state":"open"}"#);
    w.say("c1", &gerald(), "2026-01-01T09:00:00Z", &tag);
    let focus = Focus { text: "Ship it".into(), item_ids: vec![] };
    let id = record_focus_proposal(&app, &BUFFER, focus, "gerald", "c1").unwrap();
    // Another act on the same comment leaves the topic open while the proposal
    // waits.
    let here = Author { place: Place::comment(&w.id, "c1"), ..author };
    here.approve("f1", &get_state_impl(&app, &BUFFER, &fx).unwrap().plan_revision).unwrap();
    assert_eq!(w.topics()[0].state, TopicState::Open);
    let author = Author { place: Place::default(), ..here };
    author.decide_focus(&id, ProposalDecision::Accept).unwrap();
    let topic = &w.topics()[0];
    assert_eq!(topic.state, TopicState::Decided);
    assert_eq!(topic.outcome.as_deref(), Some("You accepted the goal: Ship it"));
    assert_eq!(read(&w.store()).last().unwrap().comment_id, None);
}

// CTL-FR-YXNG, CTL-FR-BIEO: a Go is one entry with the counts of what it did, and
// one that is refused writes none.
#[test]
fn a_go_writes_one_entry_with_what_it_did() {
    let w = World::new(flow_harness());
    let (app, fx): (App, _) = (w.h.handle(), FakeEffects::default());
    let author = Author { app: &app, buffer: &BUFFER, effects: &fx, place: Place::default() };
    for id in ["t1", "t2"] {
        let task_text = TaskText::Openspec { change: format!("c-{id}") };
        link_task_text_impl(&app, &BUFFER, &fx, id, task_text).unwrap();
    }
    let scope = GoScope::Feature { item_id: "f1".into() };
    let shown = preview_impl(&app, &BUFFER, &fx, &scope, &[]).unwrap();
    let go = |plan_revision: &str| Go {
        scope: scope.clone(),
        plan_revision: plan_revision.into(),
        seen: shown.seen.clone(),
        order: Vec::new(),
        hold: Vec::new(),
        merge_rule: None,
    };
    assert!(author.go(go("old")).is_err());
    assert!(author.go(go(&shown.plan_revision)).unwrap().complete);
    let entries = read(&w.store());
    assert_eq!(entries.len(), 1, "{entries:?}");
    let words = "You gave the go for Secret feature: 3 items approved";
    assert_eq!(entries[0].words, words);
    assert_eq!(entries[0].subject.kind, SubjectKind::Item);
    // FOR-FR-RQEB: a Go that only starts a discarded item again is an act too.
    start_due(&app, &BUFFER, &fx).unwrap();
    fx.set_run("run-1", crate::graduation::GraduationRunState::Discarded);
    assert!(author.go(go(&shown.plan_revision)).unwrap().complete);
    let last = read(&w.store()).pop().unwrap();
    assert_eq!(last.words, "You gave the go for Secret feature: 1 started");
    // CTL-FR-NUFE, CTL-FR-CYOA: the plan on this machine says if the feature has one task.
    let title = || list_decisions_impl(&app, "2026", None).unwrap()[0].group.title.clone();
    assert_eq!(title(), "Secret feature");
    let mut plan = plan_body();
    let items = plan["items"].as_array_mut().unwrap();
    items.retain(|i| i["id"] != "t2");
    let task = items.iter().find(|i| i["id"] == "t1").unwrap()["name"].clone();
    plan["edges"] = serde_json::json!([]);
    w.h.write(FLOW, &plan.to_string());
    assert_eq!(title(), task);
}

// CTL-FR-AXKT, PCP-FR-NTEQ: edits that the author took back name the decision that
// they undo.
#[test]
fn an_undo_of_edits_names_the_acceptance_that_it_takes_back() {
    let w = World::new(Harness::new());
    let app: App = w.h.handle();
    let accepted = EditsDecided {
        subject: crate::conversation::DecisionSubject::file("docs/HLD.md"),
        accepted: true,
        count: Some(2),
        asked_in: (&w.id, "c1"),
        place: Place::default(),
    };
    record_edits(&app, accepted);
    record_edits_undone(&app, "docs/HLD.md", 2, Place::comment(&w.id, "c1"));
    let entries = read(&w.store());
    let words: Vec<&str> = entries.iter().map(|e| e.words.as_str()).collect();
    assert_eq!(words, ["You accepted 2 edits in HLD.md", "You took back 2 edits in HLD.md"]);
    assert_eq!(entries[1].undoes.as_ref(), Some(&entries[0].id));
    assert_eq!(entries[1].comment_id.as_deref(), Some("c1"));
}

// DCC-FR-BFIX, FTL-FR-CWDG: only a decision on a card that an agent's comment holds
// asks for an answer. The line speaks about the author, and no surface shows it.
#[test]
fn a_decision_on_a_card_of_the_agent_asks_for_one_answer() {
    use crate::conversation::answering::{
        is_for_agent_alone, request_body, wants_answer, write_request,
    };
    let w = World::new(Harness::new());
    w.say("mine", &author(), "2026-01-01T09:00:00Z", "What waits?");
    let talk = w.say("card", &gerald(), "2026-01-01T09:01:00Z", "This merge.");
    let entry = |kind, comment: Option<&str>, inbox: Option<&str>, outcome| DecisionEntry {
        id: "d".into(),
        at: "2026-01-01T10:00:00Z".into(),
        kind,
        outcome,
        subject: crate::conversation::DecisionSubject::project(),
        words: "You merged Card vault".into(),
        reason: None,
        by: None,
        inbox_id: inbox.map(str::to_string),
        discussion_id: Some(w.id.clone()),
        comment_id: comment.map(str::to_string),
        topic_id: None,
        undoes: None,
    };
    for (kind, comment, inbox, outcome, wants) in [
        (DecisionKind::Merge, Some("card"), Some("i1"), O::Done, true),
        (DecisionKind::FollowUp, Some("card"), Some("i1"), O::Refused, true),
        (DecisionKind::Focus, Some("card"), None, O::Done, true),
        // A question of a run is answered on its card.
        (DecisionKind::Answer, Some("card"), Some("i1"), O::Done, true),
        // The current card, which the author opened.
        (DecisionKind::Merge, None, Some("i1"), O::Done, false),
        (DecisionKind::Merge, Some("mine"), Some("i1"), O::Done, false),
        (DecisionKind::Merge, Some("card"), None, O::Done, false),
        // The decision comment and the answers start their own turn.
        (DecisionKind::Edits, Some("card"), Some("i1"), O::Done, false),
        (DecisionKind::Answer, Some("card"), None, O::Done, false),
        (DecisionKind::Focus, Some("card"), None, O::Undone, false),
    ] {
        let entry = entry(kind, comment, inbox, outcome);
        assert_eq!(wants_answer(&entry, &talk), wants, "{kind:?} {comment:?} {inbox:?}");
    }
    let body = request_body(&["You merged Card vault".to_string()]);
    assert!(body.ends_with("\n\n- The author merged Card vault"), "{body}");
    let (thread, id) = write_request(&w.h.handle(), &w.id, body).expect("the line");
    let line = thread.comments.iter().find(|c| c.id == id).unwrap();
    assert!(is_for_agent_alone(line) && !is_for_agent_alone(&talk.comments[1]));
}

// DCC-FR-BFIX: the record of a decision asks for the answer, one time for a card of
// the agent, and not for a card that the author opened.
#[test]
fn the_record_of_a_decision_asks_for_the_answer() {
    use crate::conversation::answering::DECIDED_LEAD;
    use crate::conversation::{record_author_decision, Decided, DecisionSubject};
    let w = World::new(Harness::new());
    w.say("card", &gerald(), "2026-01-01T09:01:00Z", "This merge.");
    let decide = |comment: Option<&str>| {
        let place = Place {
            discussion_id: Some(w.id.clone()),
            comment_id: comment.map(str::to_string),
            inbox_id: Some("merge:r1".into()),
            reason: None,
        };
        let words = "You merged Card vault";
        let decided = Decided::new(DecisionKind::Merge, DecisionSubject::project(), words, place);
        record_author_decision(&w.h.handle(), decided).expect("an entry");
        let thread = w.conversation();
        thread.comments.iter().filter(|c| c.body.starts_with(DECIDED_LEAD)).count()
    };
    assert_eq!(decide(None), 0);
    assert_eq!(decide(Some("card")), 1);
}

// CTL-FR-BIEO: a batch counts the edits before the one that stopped it.
#[test]
fn a_batch_counts_what_it_accepted() {
    use crate::conversation::edits::accepted_in_batch;
    let ids = ["h1", "h2", "h3"].map(str::to_string);
    for (stopped, count) in [(None, 3), (Some("h1"), 0), (Some("h2"), 1), (Some("gone"), 3)] {
        assert_eq!(accepted_in_batch(&ids, stopped), count, "{stopped:?}");
    }
}
