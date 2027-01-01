//! The plan-work set that every turn on every target is offered
//! (`CVL-conversation-loop.md` CVL-FR-HDQY).
//!
//! One part of `../tests/mod.rs`, which holds the harness.

use std::collections::BTreeSet;

use super::plan_chaining::plan_project;
use super::*;
use crate::comments::{DiscussionTarget, FactorySurface, Opening, Stamp};

const STREAM: &str = "pw-stream";
const CHANGE: &str = "add-auth";
const DOCUMENT_ID: &str = "doc-0000000000000000000000000000c0de";

/// CVL-FR-RWQB: the plan tools, in the order of `plan_tools_for_turn`.
const PLAN: [&str; 5] = [
    "list_plan_issues",
    "search_plan_issues",
    "read_plan_issue",
    "list_plan_milestones",
    "propose_plan_changes",
];

/// One turn to start: the label of its target, the origin, and the comment that
/// addresses the agent.
struct Target {
    what: String,
    origin: ConversationOrigin,
    trigger: String,
    factory: bool,
}

fn target_of(what: &str, thread: &Discussion) -> Target {
    Target {
        what: what.to_string(),
        origin: ConversationOrigin::of(thread),
        trigger: thread.comments[0].id.clone(),
        factory: false,
    }
}

fn discussion_on(h: &Harness, target: &DiscussionTarget) -> Discussion {
    crate::comments::open_discussion_unchecked(
        &h.root(),
        target,
        None,
        "@arch what is missing?".into(),
        Vec::new(),
        &human("ada"),
        "2026-03-01T10:00:00Z",
    )
    .expect("a discussion")
}

/// A stream working copy that holds one OpenSpec change, registered for the
/// turn builders.
fn working_copy() -> tempfile::TempDir {
    let dir = tempfile::TempDir::new().expect("tempdir");
    let base = dir.path().join(format!("openspec/changes/{CHANGE}"));
    std::fs::create_dir_all(&base).expect("dirs");
    std::fs::write(base.join("proposal.md"), "## Why\n\nUsers need to log in.\n")
        .expect("proposal");
    crate::change_proposals::set_test_stream(
        STREAM,
        "Auth stream",
        crate::fs::RootFs::for_root(dir.path()),
    );
    dir
}

/// How many turns [`targets`] makes: a fragment and a whole discussion of a
/// file, a task, a note, an OpenSpec change, the Map, a document, and each
/// Factory surface.
const TURNS: usize = 7 + FactorySurface::ALL.len();

/// One turn of each target of a conversation.
fn targets(h: &Harness) -> Vec<Target> {
    let mut all = Vec::new();
    let file_fragment = h.seed_artifact_thread("spec.md", "Some artifact source here.");
    all.push(target_of("a fragment of a file", &file_fragment));
    let file = discussion_on(h, &DiscussionTarget::Artifact { artifact_id: "spec.md".into() });
    all.push(target_of("a file", &file));
    let (_, task) = seed_discussion(h, &["@arch what now?"]);
    all.push(target_of("a task", &task));
    let (note_id, note) =
        seed_note_discussion(h, crate::notes::NoteScope::Project, "a project note", "@arch so?");
    let trigger =
        crate::comments::note_discussion_of(&h.root(), &note_id).expect("a note").comments[0]
            .id
            .clone();
    all.push(Target { what: "a note".into(), origin: note, trigger, factory: false });
    let change = discussion_on(
        h,
        &DiscussionTarget::Change { stream_id: STREAM.into(), change: CHANGE.into() },
    );
    all.push(target_of("an OpenSpec change", &change));
    let map = crate::comments::open_map_discussion_in(
        &h.root(),
        None,
        Opening {
            body: "@arch what is missing?".into(),
            attachments: Vec::new(),
            spoken_original: None,
        },
        Stamp { by: &human("ada"), at: "2026-03-01T10:00:00Z" },
    )
    .expect("a Map thread")
    .discussion;
    all.push(target_of("the Map", &map));
    crate::documents::set_test_document(
        DOCUMENT_ID,
        Ok(crate::documents::ReferenceText {
            name: "manual.md".into(),
            text: "# Manual\n\nThe device restarts.\n".into(),
            ..Default::default()
        }),
    );
    let document =
        discussion_on(h, &DiscussionTarget::Document { document_id: DOCUMENT_ID.into() });
    all.push(target_of("a document", &document));
    for surface in FactorySurface::ALL {
        // FDS-FR-WLNJ: a surface of one item or one run takes a subject.
        let subject = (!surface.has_no_subject()).then(|| "t1".to_string());
        let thread = discussion_on(h, &DiscussionTarget::Factory { surface, subject });
        let mut factory = target_of(&format!("the {surface:?} surface"), &thread);
        factory.factory = true;
        all.push(factory);
    }
    assert_eq!(all.len(), TURNS);
    all
}

/// The names of the tools of the one turn that `target` starts, in the order
/// the request carries them.
fn offered(h: &Harness, target: &Target) -> Vec<String> {
    let before = h.seam.requests().len();
    let turn = h.dispatch("arch", target.origin.clone(), &target.trigger).expect("dispatch");
    wait_for_terminal(h, &turn.id);
    let request = h.seam.requests().into_iter().nth(before).expect("the request of the turn").0;
    request.tools.iter().map(|t| t.name.to_string()).collect()
}

/// CVL-FR-HDQY, CDT-FR-YTPE: what `names` of a turn on `target` holds of the plan-work set,
/// where the plan tools are `with_plan`.
fn assert_plan_work_set(target: &Target, names: &[String], with_plan: bool) {
    let what = &target.what;
    let unique: BTreeSet<&String> = names.iter().collect();
    assert_eq!(unique.len(), names.len(), "{what}: a tool is offered twice: {names:?}");
    // CVL-FR-HDQY: a turn on an OpenSpec change has `propose_new_openspec_change`
    // in place of `propose_new_task`.
    let change = target.origin.is_change();
    // FDS-FR-OLLE: a turn on a request from outside causes no write.
    let intake = target.origin.factory_target().is_some_and(|(s, _)| s == FactorySurface::Intake);
    let task_tool = "propose_new_task";
    for name in ["read_file", "read_hld_part", "list_hld_parts", "list_specifications"] {
        assert!(names.iter().any(|n| n == name), "{what}: {name} is missing from {names:?}");
    }
    for name in ["create_document", "report_hld_check", "new_requirement_ids"] {
        assert_eq!(names.iter().any(|n| n == name), !intake, "{what}: {name}: {names:?}");
    }
    assert_eq!(
        names.iter().any(|n| n == task_tool),
        !change && !intake,
        "{what}: {task_tool} is offered or withheld against the target: {names:?}",
    );
    assert_eq!(
        names.iter().any(|n| n == crate::tools::propose_new_change::NAME),
        change,
        "{what}: the split tool of an OpenSpec change is offered or withheld against the target: {names:?}",
    );
    for name in PLAN {
        assert_eq!(
            names.iter().any(|n| n == name),
            with_plan,
            "{what}: {name} is offered or withheld against the delivery source: {names:?}",
        );
    }
    // The order: the plan tools, then the rest of the set. A Factory turn ends
    // with `read_file` too, and no other tool follows the set (no MCP tool is
    // ready in this project).
    let mut tail: Vec<&str> = Vec::new();
    if with_plan {
        tail.extend(PLAN);
    }
    if target.factory {
        tail.push("read_file");
    }
    tail.extend(["read_hld_part", "list_hld_parts", "list_specifications"]);
    if !intake {
        tail.extend(["report_hld_check", "new_requirement_ids", "create_document"]);
    }
    if !change && !intake {
        tail.push(task_tool);
    }
    // CVL-FR-JQUM.
    if !intake {
        tail.extend(["read_ticket", "list_unplanned_issues"]);
    }
    // MRT-FR-YTMG, DLG-FR-DJSK: after the set, the tool that reads an earlier
    // discussion and the tool that delegates.
    tail.extend(["read_discussion", "delegate_tasks"]);
    let ends: Vec<&str> = names.iter().rev().take(tail.len()).rev().map(String::as_str).collect();
    assert_eq!(ends, tail, "{what}: the plan-work set is not last, in order: {names:?}");
}

// CVL-FR-HDQY, CVL-FR-JQUM, CVL-FR-ETSC, FTL-FR-OOUJ, FTL-FR-VMCA, PND-FR-YFES: a turn on
// every target (a file, a task, a note, an OpenSpec change, the Map, a
// document, and every Factory surface) is offered `read_file`,
// the HLD tools, and `propose_new_task`, last and
// in order, and none of them twice. A turn on an OpenSpec change is offered
// `propose_new_openspec_change` and not `propose_new_task`. No plan tool is offered where the delivery
// source does not allow them, apart from a turn of the Dashboard conversation
// (CVL-FR-NTZZ).
#[test]
fn a_turn_on_every_target_is_offered_the_plan_work_set() {
    let h = Harness::new((0..TURNS).map(|_| Ok("ok".into())).collect());
    h.mount();
    h.create_agent("arch", "");
    let _working_copy = working_copy();
    for target in targets(&h) {
        let names = offered(&h, &target);
        let floor = target
            .origin
            .factory_target()
            .is_some_and(|(surface, _)| surface == FactorySurface::Floor);
        assert_plan_work_set(&target, &names, floor);
    }
}

// CVL-FR-HDQY, CVL-FR-RWQB, CVL-FR-VLIN: where the delivery source allows the
// plan tools, a turn on every target is offered the five plan tools before the
// rest of the plan-work set.
#[test]
fn a_turn_on_every_target_with_a_plan_is_offered_the_plan_tools_and_the_plan_work_set() {
    let replies = (0..TURNS).map(|_| Ok(ScriptedReply::answer(said("ok")))).collect();
    let h = plan_project(replies);
    let _working_copy = working_copy();
    for target in targets(&h) {
        let names = offered(&h, &target);
        assert_plan_work_set(&target, &names, true);
    }
}

// CVL-FR-JQUM, RTK-FR-ZHGS, LUI-FR-HZNE: each turn has `read_ticket` and
// `list_unplanned_issues`, and each one answers only where a comment of a person
// started the turn. A comment of the application, as an event or a follow-up appends
// it, opens no ticket. This harness holds no delivery project, so a person gets the
// plan refusal of `list_unplanned_issues`.
#[test]
fn only_a_person_lets_a_turn_read_the_tickets() {
    use crate::tools::list_unplanned_issues as unplanned;
    use crate::tools::read_ticket as ticket;
    let floor = DiscussionTarget::Factory { surface: FactorySurface::Floor, subject: None };
    let one = serde_json::json!({ "ticket": "that ticket" });
    let list = serde_json::json!({});
    let system = Participant::synthesis;
    for (name, arguments, target, author, answer) in [
        (ticket::NAME, &one, floor.clone(), human("ada"), ticket::NOT_AN_ADDRESS),
        (ticket::NAME, &one, floor.clone(), system(), ticket::NO_PERSON),
        (ticket::NAME, &one, DiscussionTarget::Project, human("ada"), ticket::NOT_AN_ADDRESS),
        (unplanned::NAME, &list, floor.clone(), human("ada"), unplanned::PLAN_NOT_READ),
        (unplanned::NAME, &list, floor, system(), unplanned::NO_PERSON),
    ] {
        let h = Harness::scripted(vec![
            Ok(ScriptedReply::calls(name, arguments.clone())),
            Ok(ScriptedReply::answer(said("ok"))),
        ]);
        h.mount();
        h.create_agent("arch", "");
        let thread = crate::comments::open_discussion_unchecked(
            &h.root(),
            &target,
            None,
            "@arch look at #290".into(),
            Vec::new(),
            &author,
            "2026-03-01T10:00:00Z",
        )
        .expect("a discussion");
        let turn = h
            .dispatch("arch", ConversationOrigin::of(&thread), &thread.comments[0].id)
            .expect("dispatch");
        wait_for_terminal(&h, &turn.id);
        let results = tool_results(&h.seam.exchanges()[1]);
        assert!(results.iter().any(|r| r.contains(answer)), "{name} {author:?}: {results:?}");
    }
}

// TKS-FR-WJQJ, TKS-FR-CKHC: a turn that no person started gets the ticket
// search too, and only while the author turned it on.
#[test]
fn the_ticket_search_reaches_a_turn_only_while_it_is_on() {
    let fixture = crate::ticket_search::tests::Fixture::new();
    let root = crate::fs::RootFs::for_root(fixture.harness.dir.path());
    let store = crate::fs::RootFs::for_root(fixture.harness.store.path());
    let origin = ConversationOrigin::stub_note("t", "n");
    let attached = || {
        crate::agent_conversations::tool_wiring::plan_work_tools(
            &fixture.handle(),
            Roots::new(&root, &store),
            &origin,
            &crate::tools::tests::plan_fixture::agent(),
            &Default::default(),
            false,
        )
        .iter()
        .any(|tool| tool.name() == crate::tools::ticket_search::NAME)
    };

    assert!(!attached());
    fixture.enable();
    assert!(attached());
}
