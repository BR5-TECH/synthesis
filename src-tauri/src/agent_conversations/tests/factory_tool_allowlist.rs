//! The exact tool set of a turn on a `factory` target
//! (`CVL-conversation-loop.md` CVL-FR-ETSC, CVL-FR-PWEK, CVL-FR-VLIN;
//! `FDS-factory-discussions.md` FDS-FR-BCFZ; `FTL-factory-tools.md`
//! FTL-FR-OOUJ, FTL-FR-JCGI).
//!
//! One part of `../tests/mod.rs`, which holds the harness.

use std::collections::BTreeSet;

use super::plan_chaining::plan_project;
use super::*;
use crate::comments::FactorySurface;

/// CVL-FR-08: the twelve gathering tools, except `read_file` (CVL-FR-ETSC).
const GATHERING: [&str; 11] = [
    "search_specifications",
    "search_changes",
    "read_change",
    "measure_document",
    "search_notes",
    "search_documents",
    "get_document",
    "search_skills",
    "list_skills",
    "load_skill",
    "ask_user_comment",
];

/// FTL-FR-VMCA: the seven Factory tools.
const FACTORY: [&str; 7] = [
    "read_factory_state",
    "read_factory_inbox",
    "read_hld_feature",
    "read_factory_spend",
    "read_run_facts",
    "propose_queue_change",
    "pause_factory_runs",
];

/// CVL-FR-RWQB: the plan tools.
const PLAN: [&str; 5] = [
    "list_plan_issues",
    "search_plan_issues",
    "read_plan_issue",
    "list_plan_milestones",
    "propose_plan_changes",
];

fn thread_on(h: &Harness, surface: FactorySurface) -> Discussion {
    crate::comments::open_discussion_unchecked(
        &h.root(),
        &DiscussionTarget::Factory { surface, subject: None },
        None,
        "@arch what waits?".into(),
        Vec::new(),
        &human("ada"),
        "2026-03-01T10:00:00Z",
    )
    .expect("a discussion")
}

/// The names of the tools of the one turn that the first comment of `thread`
/// starts.
fn offered(h: &Harness, thread: &Discussion) -> BTreeSet<String> {
    let before = h.seam.requests().len();
    let turn = h
        .dispatch("arch", ConversationOrigin::of(thread), &thread.comments[0].id)
        .expect("dispatch");
    wait_for_terminal(h, &turn.id);
    let request = h.seam.requests().into_iter().nth(before).expect("the request of the turn").0;
    let names: Vec<String> = request.tools.iter().map(|t| t.name.to_string()).collect();
    let set: BTreeSet<String> = names.iter().cloned().collect();
    assert_eq!(set.len(), names.len(), "a tool is offered twice: {names:?}");
    set
}

fn set_of(groups: &[&[&str]]) -> BTreeSet<String> {
    groups.iter().flat_map(|g| g.iter()).map(|n| n.to_string()).collect()
}

// CVL-FR-ETSC, FDS-FR-BCFZ, FTL-FR-OOUJ, FTL-FR-JCGI, FOR-FR-PSZE: a floor
// turn is offered exactly the gathering tools but `read_file`,
// `ask_discussion_questions`, and the seven Factory tools. No other tool, so
// no tool that approves, starts, resumes, sets a level or a limit, answers a
// run question, merges, or writes to a main branch. A reconcile turn is
// offered the same set and `propose_prompt_changes` (CVL-FR-PWEK).
#[test]
fn a_factory_turn_is_offered_exactly_its_tools() {
    let h = Harness::new(vec![Ok("ok".into()), Ok("ok".into())]);
    h.mount();
    h.create_agent("arch", "");
    let floor = offered(&h, &thread_on(&h, FactorySurface::Floor));
    assert_eq!(floor, set_of(&[&GATHERING, &["ask_discussion_questions"], &FACTORY]));
    let reconcile = offered(&h, &thread_on(&h, FactorySurface::Reconcile));
    assert_eq!(
        reconcile,
        set_of(&[&GATHERING, &["ask_discussion_questions"], &FACTORY, &["propose_prompt_changes"]])
    );
}

// CVL-FR-VLIN, CVL-FR-ETSC, FTL-FR-OOUJ, FTL-FR-JCGI: where the delivery
// source allows the plan tools, a floor turn and a reconcile turn are
// offered exactly their set and the five plan tools, and nothing more.
#[test]
fn a_factory_turn_with_a_plan_is_offered_exactly_its_tools_and_the_plan_tools() {
    let replies = (0..2).map(|_| Ok(ScriptedReply::answer(said("ok")))).collect();
    let h = plan_project(replies);
    let floor = offered(&h, &thread_on(&h, FactorySurface::Floor));
    assert_eq!(floor, set_of(&[&GATHERING, &["ask_discussion_questions"], &FACTORY, &PLAN]));
    let reconcile = offered(&h, &thread_on(&h, FactorySurface::Reconcile));
    assert_eq!(
        reconcile,
        set_of(&[
            &GATHERING,
            &["ask_discussion_questions"],
            &FACTORY,
            &PLAN,
            &["propose_prompt_changes"]
        ])
    );
}

// FTL-FR-OOUJ: the Factory tools are attached to no turn on a target other
// than `factory`.
#[test]
fn a_turn_on_a_file_is_offered_no_factory_tool() {
    let h = Harness::new(vec![Ok("ok".into())]);
    h.mount();
    h.create_agent("arch", "");
    std::fs::write(h.root().path().join("spec.md"), "# Spec\n\nPayments.\n").expect("a file");
    let file = crate::comments::open_discussion_unchecked(
        &h.root(),
        &DiscussionTarget::Artifact { artifact_id: "spec.md".into() },
        None,
        "@arch what is missing?".into(),
        Vec::new(),
        &human("ada"),
        "2026-03-01T10:00:00Z",
    )
    .expect("a discussion");
    let tools = offered(&h, &file);
    for name in FACTORY {
        assert!(!tools.contains(name), "{name} offered on a file turn: {tools:?}");
    }
}
