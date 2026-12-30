//! A drift check of the area `design` at size, through the turn engine with a scripted
//! model (`DRF-drift-checks.md` DRF-FR-JDDW, `DLT-delegate-tasks-tool.md`): the default
//! agent divides 48 specifications between sub-agents, two rounds of three, and reports
//! after each round.

use serde_json::{json, Value};

use super::agent_groups::*;
use super::factory_turns::{open_project, thread_on};
use super::*;
use crate::comments::{Attachment, FactorySurface};
use crate::delegation::record::{self, DelegatedTaskState};
use crate::factory::drift::model::{CheckState, EndReason};
use crate::factory::drift::read::{list_impl, read_impl};
use crate::logging::BUFFER;

const GROUPS: usize = 6;
const IN_GROUP: usize = 8;

fn paths(group: usize) -> Vec<String> {
    (0..IN_GROUP).map(|n| format!("specifications/s{group}-{n}.md")).collect()
}

/// The calls of the coordinator, one after the other.
fn step(at: usize) -> ModelReply {
    let groups = |round: usize| round * 3..(round + 1) * 3;
    let delegate = |round: usize| {
        let task = |group: usize| json!({ "title": format!("Group {group}"), "brief": format!("BRIEF {group}") });
        tool_reply(
            "delegate_tasks",
            json!({ "tasks": groups(round).map(task).collect::<Vec<_>>() }),
        )
    };
    let report = |round: usize| {
        let part = |group: usize| {
            json!({ "title": format!("Group {group}"), "features": ["A-1"],
            "specifications": paths(group), "state": "checked" })
        };
        let mut args = json!({ "parts": groups(round).map(part).collect::<Vec<_>>(),
            "differences": [difference(round)], "ended": round == 1 });
        if round == 0 {
            args["request"] = json!("Is everything still said?");
        }
        tool_reply("report_drift", args)
    };
    match at {
        0 => delegate(0),
        1 => report(0),
        2 => delegate(1),
        3 => report(1),
        _ => text_reply(said("Two places do not agree.")),
    }
}

fn difference(round: usize) -> Value {
    let answer = json!({ "label": "L", "consequence": "C.", "work": "W." });
    json!({ "question": "Q?", "statement": format!("Place {round}."), "feature_ids": ["A-1"],
        "kind": "your_call", "answers": { "design": answer, "built": answer }, "sides": [
            { "level": "hld", "path": "docs/HLD.md", "quote": "It waits one day." },
            { "level": "specification", "path": paths(round * 3)[0], "quote": "It waits two days." }] })
}

// DRF-FR-JDDW, DRF-FR-CKDX, DSL-FR-SBAP, DRT-FR-DDAA, DRT-FR-XCRM, DLG-FR-OETW: each sub-agent
// reads the files of its group with its few calls and cannot report. The one check holds all
// 48 specifications, and one card shows it.
#[test]
fn a_large_comparison_is_divided_and_reported_round_by_round() {
    let seam = RoutedSeam::replying(|request, exchange| {
        let brief = request.input.iter().find(|section| section.tag == "task_brief");
        let Some(brief) = brief else { return Ok(step(exchange / 2)) };
        let group: usize = brief.body.trim_start_matches("BRIEF ").trim().parse().expect("a group");
        Ok(match exchange / 2 {
            at if at < IN_GROUP => tool_reply("read_file", json!({ "path": paths(group)[at] })),
            _ => text_reply(format!("Group {group} is read.")),
        })
    });
    let h = Harness::with_patient_seam(Box::new(seam.clone()));
    let root = h.root();
    root.write_text_atomic("docs/HLD.md", "# HLD\n\n- **A-1 Wait.** It waits one day.\n").unwrap();
    for path in (0..GROUPS).flat_map(paths) {
        root.write_text_atomic(&path, "# S\n\n**HLD:** A-1\n\nIt waits two days.\n").unwrap();
    }
    git2::Repository::init(root.path()).unwrap();
    h.mount();
    h.create_agent("arch", "");
    open_project(&h);
    let thread = thread_on(&h, FactorySurface::Floor, "Is everything still said?");
    let origin = ConversationOrigin::of(&thread);
    let turn = h.dispatch("arch", origin.clone(), &thread.comments[0].id).expect("dispatch");
    let ended = wait_for_terminal(&h, &turn.id);

    let app = h.app.handle();
    let listed = list_impl(app, &BUFFER).expect("the checks").checks;
    let [check] = &listed[..] else { panic!("{listed:?} {:?}", ended.failure) };
    assert_eq!((check.state, check.end), (CheckState::Ended, Some(EndReason::AllChecked)));
    assert_eq!((check.parts.checked, check.open.your_call), (GROUPS, 2));
    let parts = read_impl(app, &BUFFER, &check.id).expect("the check").parts;
    let specifications: usize = parts.iter().map(|part| part.specifications.len()).sum();
    assert_eq!(specifications, GROUPS * IN_GROUP);

    let delegations = record::list(&root, origin.discussion_id()).expect("records").records;
    let tasks: Vec<_> = delegations.iter().flat_map(|d| &d.tasks).collect();
    assert_eq!((delegations.len(), tasks.len()), (2, GROUPS));
    for task in tasks {
        assert_eq!((task.state, task.tool_calls.len()), (DelegatedTaskState::Done, IN_GROUP));
        assert!(task.tool_calls.iter().all(|call| call.state == "done"), "{:?}", task.tool_calls);
    }
    for request in seam.requests().iter().filter(|r| r.input.iter().any(|s| s.tag == "task_brief"))
    {
        let has = |name: &str| request.tools.iter().any(|tool| tool.name.as_str() == name);
        for name in ["read_hld_feature", "read_file", "read_drift"] {
            assert!(has(name), "{name}");
        }
        assert!(!has("report_drift") && !has("check_drift"));
    }
    let store = h.root();
    let talk =
        crate::comments::locate_discussion_of(&store, &origin.target, origin.discussion_id());
    let cards: Vec<_> = talk
        .expect("the conversation")
        .comments
        .into_iter()
        .flat_map(|comment| comment.attachments)
        .filter(|card| matches!(card, Attachment::DriftCheck { .. }))
        .collect();
    assert_eq!(cards.len(), 1, "{cards:?}");
}
