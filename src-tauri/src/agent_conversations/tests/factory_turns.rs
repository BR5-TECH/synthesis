//! A turn on a `factory` target (AGC-FR-05, AGC-FR-HFLM, AGC-FR-NNBD,
//! CVL-FR-HIBK, CVL-FR-ETSC, CVL-FR-PWEK, CVL-FR-TJZI, CVL-FR-06;
//! `FDS-factory-discussions.md` FDS-FR-FEAD, FDS-FR-BCFZ, FDS-FR-VZME;
//! `FTL-factory-tools.md` FTL-FR-OOUJ).

use super::*;
use crate::comments::{FactorySlot, FactorySurface};

fn factory(surface: FactorySurface) -> DiscussionTarget {
    DiscussionTarget::Factory { surface, subject: None }
}

pub(super) fn thread_on(h: &Harness, surface: FactorySurface, body: &str) -> Discussion {
    crate::comments::open_discussion_unchecked(
        &h.root(),
        &factory(surface),
        None,
        body.into(),
        Vec::new(),
        &human("ada"),
        "2026-03-01T10:00:00Z",
    )
    .expect("a discussion")
}

fn first_request(h: &Harness, thread: &Discussion) -> AgentRequest {
    h.mount();
    h.create_agent("arch", "");
    let turn = h
        .dispatch("arch", ConversationOrigin::of(thread), &thread.comments[0].id)
        .expect("dispatch");
    wait_for_terminal(h, &turn.id);
    h.seam.requests().into_iter().next().expect("one request").0
}

fn names(request: &AgentRequest) -> Vec<String> {
    request.tools.iter().map(|t| t.name.to_string()).collect()
}

// AGC-FR-05, CVL-FR-HIBK, FDS-FR-FEAD: a floor turn works under the floor
// prompt. CVL-FR-ETSC, CVL-FR-HDQY, FDS-FR-BCFZ, FTL-FR-OOUJ, CVL-FR-TJZI: it
// has the gathering tools, `ask_discussion_questions`, the Factory tools,
// `read_file`, `propose_new_task`, the two tools for edits of documents, and
// `show_surface`, and no task proposal tool, no decision tool, and no export or
// MCP tool.
// AGC-FR-HFLM, AGC-FR-FRAZ, FDS-FR-VZME: its material is the Sees list in
// `factory_context`, in the live part.
#[test]
fn a_floor_turn_uses_the_floor_prompt_tools_and_context() {
    let h = Harness::new(vec![Ok("ok".into())]);
    let thread = thread_on(&h, FactorySurface::Floor, "@arch what waits?");
    let kind = ConversationOrigin::of(&thread).kind();
    assert_eq!(kind, OriginKind::FactoryDiscussion(FactorySlot::Floor));
    assert_eq!(kind.as_str(), "factory_discussion");
    let request = first_request(&h, &thread);
    assert!(request.instructions.contains("You are in the **Dashboard conversation**"));
    let tools = names(&request);
    for name in crate::tools::factory_tools::NAMES.into_iter().chain([
        crate::tools::ask_discussion_questions::NAME,
        crate::tools::ask_user_comment::NAME,
        crate::tools::spec_search::NAME,
        crate::tools::task_read::NAME,
        crate::tools::measure_document::NAME,
        crate::tools::file_read::NAME,
        crate::tools::propose_new_task::NAME,
        crate::tools::propose_prompt_changes::NAME,
        crate::tools::propose_diagram_changes::NAME,
        crate::tools::show_surface::NAME,
    ]) {
        assert!(tools.iter().any(|t| t == name), "{name} missing from {tools:?}");
    }
    for name in [
        crate::tools::request_document_export::NAME,
        crate::tools::propose_task_changes::NAME,
        crate::tools::decide_prompt_changes::NAME,
        crate::tools::decide_task_changes::NAME,
    ] {
        assert!(!tools.iter().any(|t| t == name), "{name} offered on a factory turn: {tools:?}");
    }
    assert_eq!(
        material_tags(&request.input)[..3],
        ["discussion_history", "current_comment", "factory_context"]
    );
    let material = &section_of(&request.input, "factory_context").body;
    assert!(material.contains("no source code"), "{material}");
}

// CVL-FR-HIBK, FDS-FR-FEAD: a reconcile turn works under the reconcile prompt.
#[test]
fn a_reconcile_turn_works_under_the_reconcile_prompt() {
    let h = Harness::new(vec![Ok("ok".into())]);
    let thread = thread_on(&h, FactorySurface::Reconcile, "@arch compare");
    let request = first_request(&h, &thread);
    assert!(request.instructions.contains("You are on the Reconcile surface of the Factory."));
}

/// The routing reads the open project, as the commands do.
pub(super) fn open_project(h: &Harness) {
    let root = h.root().path().to_path_buf();
    let access = h.app.state::<crate::fs::FsAccessState>().get().expect("access");
    let project = h.app.state::<ProjectState>();
    project.set_root_with_access(root.clone(), Some(access));
    project.set_anchor(root.to_string_lossy().into_owned());
    project.set_store(root);
}

// FDS-FR-IWBN: the answers to a question set of the Dashboard conversation go to the
// agent that asked. The backend starts the turn of the default agent, also where the
// author named another one before, and the surface dispatches each other agent.
#[test]
fn the_answers_of_a_question_set_start_the_slot_turn_alone() {
    for (opening, asker, turns) in [
        ("What is next?", "Gerald", 2),
        ("What does @arch say?", "Gerald", 2),
        ("@arch what is next?", "arch", 1),
    ] {
        answers_after(opening, asker, turns);
    }
}

fn answers_after(opening: &str, asker: &str, turns: usize) {
    use super::question_set_turns::{asks_questions, two_questions};
    let h = Harness::scripted(vec![
        Ok(asks_questions(two_questions())),
        Ok(ScriptedReply::answer(said("Thank you."))),
    ])
    .with_default_agent();
    h.mount();
    h.create_agent("arch", "");
    open_project(&h);
    let app = h.app.handle().clone();
    let thread = thread_on(&h, FactorySurface::Floor, opening);
    let origin = ConversationOrigin::of(&thread);
    h.dispatch(asker, origin, &thread.comments[0].id).expect("dispatch");
    deliver_queued_events(&h);
    let (root, fs) = (h.root(), h.root());
    let set = comments::read_question_set(&root, &fs, &thread.id).expect("a set");
    let own = |position| comments::QuestionAnswer {
        question_position: position,
        option_position: None,
        option_value: None,
        own_answer: Some("The first one.".into()),
        note: None,
    };
    let answers = set.questions.iter().map(|q| own(q.position)).collect();
    comments::submit_discussion_question_answers(
        app.clone(),
        thread.id.clone(),
        set.set_id,
        answers,
        app.state(),
        app.state::<ProjectState>().into(),
    )
    .expect("submitted");
    deliver_queued_events(&h);
    let after = comments::read_discussion_by_id(&root, &fs, &thread.id).expect("thread");
    let thanked = after.comments.iter().any(|c| c.body.starts_with("Thank you."));
    assert_eq!((h.seam.requests().len(), thanked), (turns, turns == 2), "{opening}");
}

// AGC-FR-NNBD, FDS-FR-IWBN: a factory comment that addresses no agent starts
// one turn of the agent of the slot, which is the default agent while the
// slot is unset (FDS-FR-DIKX).
#[test]
fn a_comment_that_addresses_no_agent_starts_the_slot_turn() {
    let h = Harness::new(vec![Ok("ok".into())]).with_default_agent();
    h.mount();
    h.create_agent("arch", "");
    let thread = thread_on(&h, FactorySurface::Batch, "What should start first?");
    let app = h.app.handle().clone();
    open_project(&h);
    assert_eq!(
        crate::factory::discussions::slot_agent(&app, FactorySlot::Floor).map(|a| a.nickname),
        Some("Gerald".to_string())
    );
    let comment = &thread.comments[0].id;
    // CMS-FR-EAJZ: nor does one that asks for no answer.
    let route = crate::factory::discussions::routing::route_author_comment;
    route(&app, &thread, comment, Some(true));
    route(&app, &thread, comment, None);
    // A comment that names the agent starts nothing here: the surface
    // dispatches it.
    let named = thread_on(&h, FactorySurface::Floor, "@arch and now?");
    crate::factory::discussions::routing::route_comment(&app, &named, &named.comments[0].id);
    deliver_queued_events(&h);
    let ended = h.terminal.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let of = |id: &str| ended.iter().filter(|t| t.origin.discussion_id() == id).count();
    assert_eq!(of(&thread.id), 1, "{ended:?}");
    assert_eq!(of(&named.id), 0, "{ended:?}");
    assert!(ended.iter().all(|t| t.nickname == "Gerald"));
}

// CVL-FR-YNJS: a factory turn goes on after the twelfth model call, with no
// plan tool too.
#[test]
fn a_factory_turn_goes_on_after_twelve_model_calls() {
    let mut replies: Vec<Result<ScriptedReply, &'static str>> = (0..12)
        .map(|_| Ok(ScriptedReply::calls(crate::tools::skill_list::NAME, serde_json::json!({}))))
        .collect();
    replies.push(Ok(ScriptedReply::answer(said("Two items wait."))));
    let h = Harness::scripted(replies);
    let thread = thread_on(&h, FactorySurface::Floor, "@arch what waits?");
    first_request(&h, &thread);
    assert_eq!(h.seam.call_count(), 13);
}

// AGC-FR-GLYA: a turn on a task of a feature is sent the feature in
// `discussion_state`.
#[test]
fn a_turn_on_a_task_is_sent_its_feature() {
    use crate::factory::orchestrator::effects::LiveEffects;
    let h = Harness::new(vec![Ok("ok".into())]);
    h.mount();
    h.create_agent("arch", "");
    let root = h.root();
    let app = h.app.handle().clone();
    let access = app.state::<crate::fs::FsAccessState>().get().expect("access");
    let project = app.state::<ProjectState>();
    project.set_root_with_access(root.path().to_path_buf(), Some(access));
    project.set_anchor(root.path().to_string_lossy().into_owned());
    project.set_store(root.path().to_path_buf());
    let plan = crate::factory::orchestrator::tests_fake::plan_body().to_string();
    root.write_text_atomic(".synthesis/plan.flow", &plan).unwrap();
    let settings = crate::delivery::settings::DeliverySettings {
        source: crate::delivery::settings::DeliverySourceChoice::plan(),
        ..Default::default()
    };
    crate::project_settings::save_delivery_settings_to(&root, &settings).unwrap();
    let task_id = crate::tasks::create_task_impl(&root, Some("One"), None).unwrap().task.id;
    crate::factory::orchestrator::ops_publish::attach_task(
        &app,
        &crate::logging::BUFFER,
        &LiveEffects,
        "f1",
        &task_id,
    )
    .unwrap();
    let thread = crate::comments::open_discussion_unchecked(
        &root,
        &DiscussionTarget::Task { task_id },
        None,
        "@arch check it".into(),
        Vec::new(),
        &human("ada"),
        "2026-03-01T10:00:00Z",
    )
    .unwrap();
    let turn = h
        .dispatch("arch", ConversationOrigin::of(&thread), &thread.comments[0].id)
        .expect("dispatch");
    wait_for_terminal(&h, &turn.id);
    let request = h.seam.requests().into_iter().next().expect("one request").0;
    let state = request.input.iter().find(|s| s.tag == "discussion_state").expect("the state");
    assert!(state.body.starts_with("This task belongs to the feature f1"));
}

// DRF-FR-HAVS, DRF-FR-TASY, DRF-FR-CWCD, DRF-FR-SZBL, DRF-FR-QEZN, DRF-FR-KVRJ, DRF-FR-CXFU,
// DCC-FR-BFIX: the end of a check, the plan of its work, the next part of a check of the
// documents, and a new text each start one turn of the agent of the Dashboard conversation.
// The end of a turn that did nothing leaves nothing open.
#[test]
fn a_drift_check_starts_the_turns_of_the_default_agent() {
    use crate::factory::drift::model::{Cause, DifferenceState as S};
    use crate::factory::drift::planning::{plan_impl, LivePlanTurns};
    use crate::factory::drift::tests_deciding::{difference, store_check, stored};
    let replies = vec![
        Ok("It is not true.".into()),
        Ok("I propose nothing.".into()),
        Ok("I compare nothing.".into()),
        Ok("I write nothing.".into()),
    ];
    let h = Harness::new(replies).with_default_agent();
    h.mount();
    h.create_agent("arch", "");
    open_project(&h);
    let app = h.app.handle().clone();
    let mut to_plan = difference("d1", Vec::new());
    (to_plan.state, to_plan.answer) = (S::ToPlan, Some("design".into()));
    store_check(&app, stored("dc1", Cause::Agent, vec![to_plan]));
    let state = || {
        let (_, file) = crate::factory::drift::load_home(&app).unwrap();
        file.checks[0].differences[0].state
    };
    let asked = |at: usize| {
        let request = h.seam.requests().into_iter().nth(at).expect("a request").0;
        request.input.iter().map(|section| section.body.clone()).collect::<String>()
    };

    let completed = crate::graduation::GraduationRunState::Completed;
    crate::factory::drift::run_side::on_run_changed(&app, "dc1", completed);
    deliver_queued_events(&h);
    assert_eq!(h.seam.call_count(), 1);
    assert!(asked(0).contains("A drift check that you started ended.") && asked(0).contains("dc1"));

    let planned = plan_impl(&app, &crate::logging::BUFFER, &LivePlanTurns, "dc1").expect("a turn");
    assert_eq!(planned.planned, 1);
    deliver_queued_events(&h);
    assert_eq!(h.seam.call_count(), 2);
    assert!(asked(1).contains("Work: Secret work."));
    assert_eq!(state(), S::ToPlan);

    use crate::factory::drift::model::{Area, EndReason, StoredCheck};
    git2::Repository::init(h.root().path()).unwrap();
    let mut mine = stored("dc2", Cause::Agent, vec![difference("d2", Vec::new())]);
    (mine.area, mine.run_id) = (Area::Design, None);
    store_check(&app, mine);
    let buffer = &crate::logging::BUFFER;
    let next = crate::factory::drift::start::start_impl(
        &app,
        buffer,
        None,
        Some("dc2".into()),
        Cause::Author,
    )
    .expect("a turn");
    assert_eq!((next.area, next.continues.as_deref()), (Area::Design, Some("dc2")));
    deliver_queued_events(&h);
    assert_eq!(h.seam.call_count(), 3);
    assert!(asked(2).contains(&next.id));
    let held = |id: &str| -> StoredCheck {
        crate::factory::drift::load_home(&app).unwrap().1.check(id).cloned().expect("the check")
    };
    let ended = held(&next.id);
    assert_eq!((ended.end, ended.part_counts().left), (Some(EndReason::TurnEnd), 1));

    let rewrite = crate::factory::drift::rewriting::rewrite_impl;
    rewrite(&app, buffer, &LivePlanTurns, "dc2", "d2").expect("a turn");
    deliver_queued_events(&h);
    assert_eq!(h.seam.call_count(), 4);
    assert!(asked(3).contains("`d2`") && !held("dc2").differences[0].rewriting);
}
