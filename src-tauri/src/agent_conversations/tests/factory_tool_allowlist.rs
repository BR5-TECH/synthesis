//! The exact tool set of a turn on a `factory` target
//! (`CVL-conversation-loop.md` CVL-FR-ETSC, CVL-FR-PWEK, CVL-FR-VLIN;
//! `FDS-factory-discussions.md` FDS-FR-BCFZ; `FTL-factory-tools.md`
//! FTL-FR-OOUJ, FTL-FR-GDOQ, FTL-FR-JCGI).
//!
//! One part of `../tests/mod.rs`, which holds the harness.

use std::collections::BTreeSet;

use super::plan_chaining::plan_project;
use super::*;
use crate::comments::FactorySurface;

/// CVL-FR-08: the thirteen gathering tools, except `read_file`, which a Factory
/// turn has with the plan-work set (CVL-FR-ETSC, CVL-FR-HDQY).
const GATHERING: [&str; 12] = [
    "search_specifications",
    "search_tasks",
    "read_task",
    "measure_document",
    "search_notes",
    "search_documents",
    "get_document",
    "view_image",
    "search_skills",
    "list_skills",
    "load_skill",
    "ask_user_comment",
];

/// FTL-FR-VMCA, FTL-FR-GDOQ, RTC-FR-ONAT: the six Factory tools that each
/// surface takes, and the two of the task coverage check.
const FACTORY: [&str; 8] = [
    "read_factory_brief",
    "read_factory_state",
    "read_factory_inbox",
    "read_factory_spend",
    "read_run_facts",
    "propose_queue_change",
    "read_task_coverage",
    "report_task_coverage",
];

/// CVL-FR-HDQY, FTL-FR-VMCA: the tools of the plan-work set that no other rule
/// attaches. Every turn on every target has them.
const PLAN_WORK: [&str; 12] = [
    // CVL-FR-JQUM.
    "read_ticket",
    "list_unplanned_issues",
    // DLG-FR-DJSK.
    "delegate_tasks",
    // MRT-FR-YTMG: while memory is off, the one tool of the memory set.
    "read_discussion",
    "read_file",
    "read_hld_part",
    "list_hld_parts",
    "list_specifications",
    "report_hld_check",
    "new_requirement_ids",
    "create_document",
    "propose_new_task",
];

/// FTL-FR-GDOQ: the Factory tools that only a surface of the `floor` slot takes.
const PAUSE: [&str; 8] = [
    "propose_run_start",
    "propose_focus",
    "pause_factory_runs",
    "read_run_activity",
    "message_run",
    "restart_run_turn",
    "hold_item",
    "revise_follow_up",
];

/// FTL-FR-CWDG, FTL-FR-NUDS, CFT-FR-YXYG, DRT-FR-DDAA: the tools that only the surface `floor`
/// takes.
const CARDS: [&str; 8] = [
    "show_decisions",
    "show_work_queue",
    "read_conflicts",
    "suggest_conflict_answers",
    "check_drift",
    "report_drift",
    "read_drift",
    "revise_drift",
];

/// FDS-FR-OLLE: what a turn on a request from outside does not get.
const WITHHELD_FROM_INTAKE: [&str; 10] = [
    "read_ticket",
    "list_unplanned_issues",
    "ask_user_comment",
    "propose_queue_change",
    "propose_new_task",
    "report_task_coverage",
    "create_document",
    "propose_diagram_changes",
    "report_hld_check",
    "new_requirement_ids",
];

/// CVL-FR-PWEK: the document edits of each surface.
const DOCUMENT_EDITS: [&str; 2] = ["propose_prompt_changes", "propose_diagram_changes"];

/// CVL-FR-RWQB: the plan tools.
const PLAN: [&str; 5] = [
    "list_plan_issues",
    "search_plan_issues",
    "read_plan_issue",
    "list_plan_milestones",
    "propose_plan_changes",
];

fn thread_on(h: &Harness, surface: FactorySurface) -> Discussion {
    // FDS-FR-WLNJ: a surface of one item or one run takes a subject.
    let subject = (!surface.has_no_subject()).then(|| "t1".to_string());
    crate::comments::open_discussion_unchecked(
        &h.root(),
        &DiscussionTarget::Factory { surface, subject },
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

// CVL-FR-ETSC, CVL-FR-HDQY, FDS-FR-BCFZ, FTL-FR-OOUJ, FTL-FR-GDOQ,
// FTL-FR-JCGI, FOR-FR-PSZE: a turn on each surface of the `floor` slot is
// offered exactly the gathering tools but `read_file`,
// `ask_discussion_questions`, the six Factory tools, and the plan-work set
// (`read_file`, the two HLD read tools, and `propose_new_task`). A turn on the `roadmap`, `feature`, or
// `change_request` surface is offered the same set without
// `propose_run_start` and `pause_factory_runs`. The surface `floor` alone is
// offered `show_decisions` (FTL-FR-CWDG), `show_work_queue` (FTL-FR-NUDS), the drift tools (DRT-FR-DDAA), and the
// five plan tools, also with no delivery plan (CVL-FR-NTZZ). The surface
// `intake` is offered fewer
// (FDS-FR-OLLE). Each one but `reconcile` and `intake` is offered `show_surface`.
// Each one is offered
// `propose_prompt_changes` and `propose_diagram_changes` (CVL-FR-PWEK). No other
// tool, so no tool that approves, starts, resumes, sets a level or a limit, answers a run question, merges, or writes
// to a main branch.
#[test]
fn a_factory_turn_is_offered_exactly_its_tools() {
    // RTC-FR-JZCN: a turn goes on after its coverage report.
    let report = crate::tools::factory_tools::REPORT_TASK_COVERAGE;
    assert!(!super::super::turn_body::ends_turn(report));
    let h = Harness::new((0..FactorySurface::ALL.len()).map(|_| Ok("ok".into())).collect());
    h.mount();
    h.create_agent("arch", "");
    let base: Vec<&[&str]> =
        vec![&GATHERING, &["ask_discussion_questions"], &FACTORY, &PLAN_WORK, &DOCUMENT_EDITS];
    for surface in FactorySurface::ALL {
        let tools = offered(&h, &thread_on(&h, surface));
        let extra: &[&str] = match surface {
            FactorySurface::Floor
            | FactorySurface::Batch
            | FactorySurface::Run
            | FactorySurface::Failure
            | FactorySurface::Merge => &PAUSE,
            FactorySurface::Roadmap
            | FactorySurface::Feature
            | FactorySurface::FeatureTasks
            | FactorySurface::Reconcile
            | FactorySurface::Intake => &[],
        };
        let mut groups = base.clone();
        groups.push(extra);
        if surface == FactorySurface::Floor {
            groups.push(&CARDS);
            // CVL-FR-NTZZ: also with no delivery plan.
            groups.push(&PLAN);
        }
        // SSF-FR-DNZK.
        if !matches!(surface, FactorySurface::Reconcile | FactorySurface::Intake) {
            groups.push(&["show_surface"]);
        }
        let mut expected = set_of(&groups);
        if surface == FactorySurface::Intake {
            expected.retain(|name| !WITHHELD_FROM_INTAKE.contains(&name.as_str()));
        }
        assert_eq!(tools, expected, "{surface:?}");
    }
}

// CVL-FR-VLIN, CVL-FR-ETSC, CVL-FR-HDQY, FTL-FR-OOUJ, FTL-FR-GDOQ,
// FTL-FR-JCGI: where the delivery source allows the plan tools, a floor turn
// and a reconcile turn are offered exactly their set, the five plan tools, and
// the plan-work set, and nothing more.
#[test]
fn a_factory_turn_with_a_plan_is_offered_exactly_its_tools_and_the_plan_tools() {
    let replies = (0..2).map(|_| Ok(ScriptedReply::answer(said("ok")))).collect();
    let h = plan_project(replies);
    let floor = offered(&h, &thread_on(&h, FactorySurface::Floor));
    assert_eq!(
        floor,
        set_of(&[
            &GATHERING,
            &["ask_discussion_questions"],
            &FACTORY,
            &PAUSE,
            &CARDS,
            &["show_surface"],
            &PLAN,
            &PLAN_WORK,
            &DOCUMENT_EDITS
        ])
    );
    let reconcile = offered(&h, &thread_on(&h, FactorySurface::Reconcile));
    assert_eq!(
        reconcile,
        set_of(&[
            &GATHERING,
            &["ask_discussion_questions"],
            &FACTORY,
            &PLAN,
            &PLAN_WORK,
            &DOCUMENT_EDITS
        ])
    );
}

// FTL-FR-OOUJ, CVL-FR-HDQY: the five Factory tools and the pause tool are
// attached to no turn on a target other than `factory`. The two HLD read tools
// are attached to a file turn with the rest of the plan-work set.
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
    for name in FACTORY.into_iter().chain(PAUSE).chain(CARDS) {
        assert!(!tools.contains(name), "{name} offered on a file turn: {tools:?}");
    }
    for name in PLAN_WORK {
        assert!(tools.contains(name), "{name} not offered on a file turn: {tools:?}");
    }
}

/// The source files under `dir` that are no test file, with their text.
fn sources_under(dir: &std::path::Path, out: &mut Vec<(String, String)>) {
    for entry in std::fs::read_dir(dir).expect("a source folder").flatten() {
        let path = entry.path();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_string();
        if path.is_dir() {
            if name != "tests" {
                sources_under(&path, out);
            }
        } else if name.ends_with(".rs") && !name.starts_with("tests") {
            out.push((path.display().to_string(), std::fs::read_to_string(&path).expect("a file")));
        }
    }
}

// FOR-FR-XWNB, FTL-FR-JCGI, FTL-FR-JOWD: no agent tool creates or approves an
// ad-hoc item. The sources of the tools and of the agent conversations name no
// operation that creates an ad-hoc item, approves an item, or revokes an
// approval, so no allowlist can reach one. The exact tool sets above hold no
// tool of such a name.
#[test]
fn no_agent_tool_reaches_an_adhoc_or_an_approval_operation() {
    const FORBIDDEN: [&str; 8] = [
        "add_factory_adhoc_item",
        "add_adhoc_impl",
        "ops_adhoc",
        "approve_factory_item",
        "approve_impl",
        "revoke_factory_approval",
        "revoke_impl",
        "ops_items",
    ];
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    for folder in ["tools", "agent_conversations"] {
        sources_under(&src.join(folder), &mut files);
    }
    assert!(files.len() > 20, "the scan found too few sources: {}", files.len());
    for (path, text) in &files {
        for word in FORBIDDEN {
            assert!(!text.contains(word), "{path} names {word}");
        }
    }
    for tool in FACTORY.into_iter().chain(PAUSE).chain(CARDS).chain(PLAN_WORK).chain(PLAN) {
        assert!(!tool.contains("adhoc") && !tool.contains("approve"), "{tool}");
    }
}
