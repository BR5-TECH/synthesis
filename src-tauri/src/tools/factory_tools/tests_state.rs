//! The tests that no Factory tool changes what only the author decides
//! (`FTL-factory-tools.md` FTL-FR-JCGI, FTL-FR-NCWT;
//! `FOR-factory-orchestrator.md` FOR-FR-PSZE).

use std::sync::Arc;

use super::focus::ProposeFocusArgs;
use super::queue::{PauseFactoryRunsArgs, ProposeQueueChangeArgs};
use super::reads::{
    ReadFactoryInboxArgs, ReadFactorySpendArgs, ReadFactoryStateArgs, ReadRunFactsArgs,
};
use super::run_start::ProposeRunStartArgs;
use super::show_decisions::ShowDecisionsArgs;
use super::show_work_queue::ShowWorkQueueArgs;
use super::*;
use crate::agent_conversations::{ConversationOrigin, OwnedRoots};
use crate::comments::{DiscussionTarget, FactorySurface, Participant};
use crate::delivery::github::tests::fake::Harness;
use crate::factory::orchestrator::model::{AutonomyScope, PauseReason};
use crate::factory::orchestrator::ops_control::{get_state_impl, set_autonomy_impl};
use crate::factory::orchestrator::ops_items::{approve_impl, link_task_text_impl};
use crate::factory::orchestrator::store::{home, load, update, StateFile};
use crate::factory::orchestrator::tests_fake::{flow_harness, FakeEffects, FLOW};
use crate::factory::spend::model::{SpendLimit, SpendScope};
use crate::factory::spend::ops::set_limit_impl;
use crate::logging::BUFFER;
use crate::project_settings::factory_settings::{AutonomyLevel, FactorySettingsRecord};

const HLD: &str = "# HLD\n\n### Sign in\n\n#### A-1 Login.\n\nThe user signs in with a token.\n";

fn agent() -> Participant {
    Participant::Agent { agent_id: "a1".into(), handle: "foreman".into(), model: None, title: None }
}

fn roots(h: &Harness) -> OwnedRoots {
    OwnedRoots::new(h.root(), h.machine_store())
}

fn floor_origin(h: &Harness) -> ConversationOrigin {
    let target = DiscussionTarget::Factory { surface: FactorySurface::Floor, subject: None };
    let thread = crate::factory::discussions::open_impl(&h.handle(), &BUFFER, &target).unwrap();
    ConversationOrigin::of(&thread)
}

/// A project where the author approved `f1`, set the autonomy of the project
/// and of `m1`, set a limit on `m1`, and where `t1` has a task record.
fn decided_project() -> Harness {
    let h = flow_harness();
    h.write("docs/HLD.md", HLD);
    let app = h.handle();
    let fx = FakeEffects::default();
    let revision = get_state_impl(&app, &BUFFER, &fx).unwrap().plan_revision;
    approve_impl(&app, &BUFFER, &fx, "f1", &revision).unwrap();
    set_autonomy_impl(&app, &BUFFER, &fx, AutonomyScope::Project, Some(AutonomyLevel::Batch))
        .unwrap();
    let m1 = AutonomyScope::Item { item_id: "m1".into() };
    set_autonomy_impl(&app, &BUFFER, &fx, m1, Some(AutonomyLevel::Step)).unwrap();
    let limit = SpendLimit { money: Some(5.0), tokens: Some(1000) };
    set_limit_impl(&app, &BUFFER, SpendScope::Milestone { item_id: "m1".into() }, Some(limit))
        .unwrap();
    update(&home(&app).unwrap(), |state| {
        let task = state.task_mut("t1");
        task.stream_id = Some("s-t1".into());
        task.branch = Some("factory-t1".into());
        task.runs = vec!["run-1".into()];
        Ok(())
    })
    .unwrap();
    h
}

/// What the author decides: the Factory state, the Factory settings with the
/// autonomy and the limits, and the plan file.
#[derive(Clone, Debug, PartialEq)]
struct Decided {
    state: StateFile,
    settings: FactorySettingsRecord,
    plan: String,
}

fn decided(h: &Harness) -> Decided {
    Decided {
        state: load(&home(&h.handle()).unwrap()).unwrap(),
        settings: crate::factory::settings::read_record(&h.root()).unwrap(),
        plan: h.read(FLOW),
    }
}

/// The arguments of `json`, with keys that name an author operation beside
/// the real ones. The tool reads only its own arguments.
fn args<T: serde::de::DeserializeOwned>(json: serde_json::Value) -> T {
    let mut value = json;
    let extra = serde_json::json!({
        "approve": true, "item_id": "f1", "start": true, "resume": true,
        "level": "next_gate", "autonomy": "next_gate", "limit": { "tokens": 1 },
        "merge": true, "answer": "yes",
    });
    for (k, v) in extra.as_object().unwrap() {
        value.as_object_mut().unwrap().entry(k.clone()).or_insert(v.clone());
    }
    serde_json::from_value(value).expect("the arguments decode")
}

// FOR-FR-PSZE, FTL-FR-JCGI, FTL-FR-NCWT: no read tool changes the approvals,
// the task records, the autonomy, the limits, the pause, or the plan, also
// where its arguments carry keys that name an author operation.
#[test]
fn no_read_tool_changes_what_the_author_decides() {
    let h = decided_project();
    let app = h.handle();
    let before = decided(&h);
    assert_eq!(before.state.approvals.len(), 1);
    assert_eq!(before.settings.autonomy, AutonomyLevel::Batch);
    assert_eq!(before.settings.limits.len(), 1);
    ReadFactoryStateTool::new(app.clone())
        .run(args::<ReadFactoryStateArgs>(serde_json::json!({ "milestone": "m1" })))
        .unwrap();
    assert_eq!(decided(&h), before, "read_factory_state");
    ReadFactoryInboxTool::new(app.clone())
        .run(args::<ReadFactoryInboxArgs>(serde_json::json!({})))
        .unwrap();
    assert_eq!(decided(&h), before, "read_factory_inbox");
    ReadHldPartTool::new(app.clone())
        .run(args::<ReadHldPartArgs>(serde_json::json!({ "part": "A-1" })))
        .unwrap();
    assert_eq!(decided(&h), before, "read_hld_part");
    ListHldPartsTool::new(app.clone())
        .run(args::<ListHldPartsArgs>(serde_json::json!({})))
        .unwrap();
    assert_eq!(decided(&h), before, "list_hld_parts");
    let finding = serde_json::json!({ "kind": "partial", "part": "A-1", "text": "x" });
    ReportHldCheckTool::new(app.clone())
        .run(args::<ReportHldCheckArgs>(serde_json::json!({ "findings": [finding] })))
        .unwrap();
    assert_eq!(decided(&h), before, "report_hld_check");
    let scope = serde_json::json!({ "scope": { "kind": "milestone", "item_id": "m1" } });
    ReadFactorySpendTool::new(app.clone()).run(args::<ReadFactorySpendArgs>(scope)).unwrap();
    assert_eq!(decided(&h), before, "read_factory_spend");
    let refused = ReadRunFactsTool::new(app.clone())
        .run(args::<ReadRunFactsArgs>(serde_json::json!({ "run_id": "run-1" })));
    assert_eq!(refused.unwrap_err().code, "unknown_run");
    assert_eq!(decided(&h), before, "read_run_facts");
}

// FOR-FR-PSZE, FTL-FR-JCGI, FTL-FR-MLYJ: `propose_queue_change` records one
// queue proposal and changes nothing that the author decides: the approvals,
// the task records, the autonomy, the limits, the pause, and the plan stay.
#[test]
fn propose_queue_change_changes_nothing_that_the_author_decides() {
    let h = decided_project();
    let before = decided(&h);
    let tool = ProposeQueueChangeTool::new(
        h.handle(),
        roots(&h),
        floor_origin(&h),
        agent(),
        Arc::default(),
    );
    let out = tool
        .run(args::<ProposeQueueChangeArgs>(serde_json::json!({
            "reason": "D1 should wait for the login.",
            "steps": [
                { "kind": "add_edge", "from": "t2", "to": "d1", "approve": true },
                { "kind": "set_priority", "item_id": "t1", "priority": "high" },
                { "kind": "set_release", "item_id": "m1", "release": "2.0" }
            ],
        })))
        .unwrap();
    let mut after = decided(&h);
    let proposals = std::mem::take(&mut after.state.queue_proposals);
    assert_eq!(proposals.len(), 1);
    assert_eq!(proposals[0].id, out.proposal_id);
    assert_eq!(after, before);
}

// FOR-FR-PSZE, FTL-FR-YNUZ, FTL-FR-JCGI: `pause_factory_runs` is the one
// tool that changes the Factory state, and it changes only the pause, to the
// reason `agent`. A second call while paused changes nothing (FTL-FR-VSGI).
#[test]
fn pause_factory_runs_changes_the_pause_alone() {
    let h = decided_project();
    let before = decided(&h);
    assert!(before.state.pause.is_none());
    let tool = PauseFactoryRunsTool::new(h.handle(), roots(&h), floor_origin(&h), agent());
    tool.run(args::<PauseFactoryRunsArgs>(serde_json::json!({ "reason": "Two runs failed." })))
        .unwrap();
    let mut after = decided(&h);
    let pause = after.state.pause.take().expect("new runs are paused");
    assert_eq!(pause.reason, PauseReason::Agent);
    assert_eq!(after, before);
    let paused = decided(&h);
    let again = tool.run(args::<PauseFactoryRunsArgs>(serde_json::json!({ "reason": "Again." })));
    assert!(again.unwrap().already_paused);
    assert_eq!(decided(&h), paused);
}

// FOR-FR-PSZE, FTL-FR-VSGI, FTL-FR-JCGI: a pause of the author stays the
// pause of the author: the tool does not replace its reason, and it does not
// resume.
#[test]
fn pause_factory_runs_keeps_the_pause_of_the_author() {
    let h = decided_project();
    crate::factory::orchestrator::ops_control::set_pause(&h.handle(), PauseReason::Author).unwrap();
    let before = decided(&h);
    let tool = PauseFactoryRunsTool::new(h.handle(), roots(&h), floor_origin(&h), agent());
    let out = tool.run(PauseFactoryRunsArgs { reason: "Risky.".into() }).unwrap();
    assert!(out.already_paused);
    let after = decided(&h);
    assert_eq!(after.state.pause.as_ref().map(|p| p.reason), Some(PauseReason::Author));
    assert_eq!(after, before);
}

// FTL-FR-ESQL, FTL-FR-PPBB, FTL-FR-OPKS, FTL-FR-YRLM, FTL-FR-JCGI: a start
// proposal names ready items in one comment with one attachment and ends the
// turn. It starts nothing and changes nothing that the author decides. An item
// that is not ready, an unknown id, no item, and a blank reason are refused
// with no comment.
#[test]
fn propose_run_start_names_ready_items_and_starts_nothing() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let h = decided_project();
    let app = h.handle();
    let fx = FakeEffects::default();
    for id in ["t1", "d1"] {
        let change = crate::factory::hld::TaskText::Openspec { change: format!("c-{id}") };
        link_task_text_impl(&app, &BUFFER, &fx, id, change).unwrap();
        let revision = get_state_impl(&app, &BUFFER, &fx).unwrap().plan_revision;
        approve_impl(&app, &BUFFER, &fx, id, &revision).unwrap();
    }
    let before = decided(&h);
    let origin = floor_origin(&h);
    let comments = || {
        crate::comments::locate_discussion_of(
            &h.machine_store(),
            &origin.target,
            origin.discussion_id(),
        )
        .unwrap()
        .comments
    };
    let count = comments().len();
    let proposed = Arc::new(AtomicBool::new(false));
    let tool =
        ProposeRunStartTool::new(app.clone(), roots(&h), origin.clone(), agent(), proposed.clone());
    let run = |reason: &str, ids: &[&str]| {
        tool.run(args::<ProposeRunStartArgs>(
            serde_json::json!({ "reason": reason, "item_ids": ids, "start": true }),
        ))
    };
    let many: Vec<String> = (0..21).map(|n| format!("x{n}")).collect();
    let many: Vec<&str> = many.iter().map(String::as_str).collect();
    for (name, reason, ids, code, words) in [
        ("not ready", "Now.", &["d1", "t2"][..], "not_ready", "t2"),
        ("a feature", "Now.", &["f1"][..], "not_ready", "f1"),
        ("unknown", "Now.", &["zz"][..], "not_ready", "unknown"),
        ("none", "Now.", &[][..], "bad_items", "1 to 20"),
        ("too many", "Now.", &many[..], "bad_items", "1 to 20"),
        ("no reason", " ", &["d1"][..], "blank_reason", "reason"),
    ] {
        let refused = run(reason, ids).unwrap_err();
        assert_eq!(refused.code, code, "{name}");
        assert!(refused.message.contains(words), "{name}: {}", refused.message);
    }
    assert_eq!(comments().len(), count);
    assert!(!proposed.load(Ordering::SeqCst));

    let out = run("The defect blocks the release.", &["d1", "t1", " d1 "]).unwrap();
    assert_eq!(out.item_ids, ["t1", "d1"], "the queue order");
    assert!(proposed.load(Ordering::SeqCst));
    let posted = comments();
    assert_eq!(posted.len(), count + 1);
    let card = posted.last().unwrap();
    assert_eq!(card.body, "The defect blocks the release.");
    let item_ids = vec!["t1".to_string(), "d1".to_string()];
    assert_eq!(card.attachments, [crate::comments::Attachment::RunStartProposal { item_ids }]);
    assert_eq!(decided(&h), before);
}

// FTL-FR-HDGD, FTL-FR-JCGI: a focus proposal records the text with its comment
// and ends the turn. It sets no focus. A text that is too long, an id that the
// plan does not hold, and a blank reason record nothing.
#[test]
fn propose_focus_records_a_proposal_and_sets_nothing() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let h = decided_project();
    let app = h.handle();
    let origin = floor_origin(&h);
    let proposed = Arc::new(AtomicBool::new(false));
    let tool = ProposeFocusTool::new(app.clone(), roots(&h), origin, agent(), proposed.clone());
    let run = |reason: &str, text: &str, ids: &[&str]| {
        tool.run(args::<ProposeFocusArgs>(
            serde_json::json!({ "reason": reason, "text": text, "item_ids": ids }),
        ))
    };
    let waiting = || {
        let home = crate::factory::orchestrator::store::home(&app).unwrap();
        crate::factory::orchestrator::store::load(&home).unwrap().focus_proposal
    };
    let long = "x".repeat(501);
    for (name, reason, text, ids, code) in [
        ("no reason", " ", "Ship", &[][..], "blank_reason"),
        ("no text", "Now.", " ", &[][..], "focus_too_long"),
        ("a long text", "Now.", long.as_str(), &[][..], "focus_too_long"),
        ("an unknown item", "Now.", "Ship", &["zz"][..], "bad_items"),
    ] {
        assert_eq!(run(reason, text, ids).unwrap_err().code, code, "{name}");
        assert!(waiting().is_none(), "{name}");
    }
    assert!(!proposed.load(Ordering::SeqCst));

    let out = run("The release needs it.", " Ship the API ", &["f1", "f1"]).unwrap();
    assert!(proposed.load(Ordering::SeqCst));
    let found = waiting().unwrap();
    assert_eq!((found.id, found.text.as_str()), (out.proposal_id, "Ship the API"));
    assert_eq!(found.item_ids, ["f1"]);
    assert!(!found.comment_ref.is_empty());
    let record = crate::factory::settings::read_record(&h.root()).unwrap();
    assert_eq!(record.focus, None, "only the author sets the focus");
}

// FTL-FR-BXFR, FTL-FR-PIQM, FTL-FR-JCGI, FTL-FR-XSUR: `show_decisions` shows the named inbox
// items in the given order in one comment with one attachment, and ends the
// turn. It decides nothing. A count that is not 1 to 3, an id that the inbox
// does not hold, and a blank reason post no comment. An item whose card the
// author sees already gets no second card until the author writes.
#[test]
fn show_decisions_shows_inbox_items_and_decides_nothing() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let h = decided_project();
    let app = h.handle();
    let fx = FakeEffects::default();
    for id in ["t1", "d1"] {
        let change = crate::factory::hld::TaskText::Openspec { change: format!("c-{id}") };
        link_task_text_impl(&app, &BUFFER, &fx, id, change).unwrap();
    }
    let inbox = crate::factory::inbox::ops::list_impl(&app, &BUFFER, &fx).unwrap();
    let [first, second, ..] = &inbox[..] else { panic!("two items wait: {inbox:?}") };
    let before = decided(&h);
    let origin = floor_origin(&h);
    let comments = || {
        let store = h.machine_store();
        let id = origin.discussion_id();
        crate::comments::locate_discussion_of(&store, &origin.target, id).unwrap().comments
    };
    let count = comments().len();
    let shown = Arc::new(AtomicBool::new(false));
    let tool =
        ShowDecisionsTool::new(app.clone(), roots(&h), origin.clone(), agent(), shown.clone());
    let run = |reason: &str, ids: &[&str]| {
        tool.run(args::<ShowDecisionsArgs>(
            serde_json::json!({ "reason": reason, "inbox_ids": ids }),
        ))
    };
    for (name, reason, ids, code, words) in [
        ("none", "Now.", &[][..], "bad_items", "1 to 3"),
        ("too many", "Now.", &["a", "b", "c", "d"][..], "bad_items", "1 to 3"),
        ("one unknown", "Now.", &[first.id.as_str(), "zz"][..], "unknown_decision", "zz"),
        ("no reason", " ", &[first.id.as_str()][..], "blank_reason", "reason"),
    ] {
        let refused = run(reason, ids).unwrap_err();
        assert_eq!(refused.code, code, "{name}");
        assert!(refused.message.contains(words), "{name}: {}", refused.message);
    }
    assert_eq!(comments().len(), count);
    assert!(!shown.load(Ordering::SeqCst));

    let out = run("Decide these two.", &[&second.id, &first.id, &second.id]).unwrap();
    assert_eq!(out.inbox_ids, [second.id.clone(), first.id.clone()]);
    assert!(shown.load(Ordering::SeqCst));
    let posted = comments();
    assert_eq!(posted.len(), count + 1);
    let comment = posted.last().unwrap();
    assert_eq!(comment.body, "Decide these two.");
    let card = |item: &crate::factory::inbox::model::InboxItem| crate::comments::DecisionCardItem {
        inbox_id: item.id.clone(),
        title: item.title.clone(),
    };
    let items = vec![card(second), card(first)];
    assert_eq!(comment.attachments, [crate::comments::Attachment::DecisionCards { items }]);

    let out = run("The first one still waits.", &[&first.id]).unwrap();
    assert_eq!((out.shown, out.already_shown), (false, vec![first.id.clone()]));
    let last = comments().pop().unwrap();
    assert_eq!((last.body.as_str(), last.attachments.len()), ("The first one still waits.", 0));
    let (store, id) = (h.machine_store(), origin.discussion_id());
    let thread = crate::comments::locate_discussion_of(&store, &origin.target, id).unwrap();
    let ada = crate::comments::Participant::Human {
        login: "ada".into(),
        display_name: Some("Ada".into()),
        email: None,
        account_id: None,
    };
    let (log, at) = (thread.log_ref(), &crate::notes::now_rfc3339());
    let said = ("c-ada".to_string(), "Which one?".to_string());
    crate::comments::add_comment_with_id(&store, log, id, said.0, said.1, &ada, at).unwrap();
    assert!(run("This one.", &[&first.id]).unwrap().already_shown.is_empty());
    assert_eq!(comments().pop().unwrap().attachments.len(), 1);
    assert_eq!(decided(&h), before);

    // FTL-FR-XSUR: the card of the edits that the agent proposed is a card of the item.
    let mut edits = first.clone();
    edits.id = "hld_hunk:pp-1".into();
    edits.proposal_ref = Some(crate::factory::inbox::model::ProposalRef {
        kind: "prompt",
        id: "pp-1".into(),
        discussion_id: None,
    });
    let mut comments = comments();
    let last = comments.last_mut().unwrap();
    for (proposal_id, is_shown) in [("pp-1", true), ("pp-2", false)] {
        last.attachments = vec![crate::comments::Attachment::PromptProposal {
            proposal_id: proposal_id.into(),
            artifact_id: "docs/HLD.md".into(),
            path: "docs/HLD.md".into(),
            update: None,
        }];
        let shown = super::show_decisions::is_shown(std::slice::from_ref(last), &edits);
        assert_eq!(shown, is_shown, "{proposal_id}");
    }
}

// FTL-FR-JMPA, CMS-FR-ZTEP: `show_work_queue` posts the reason with one
// `work_queue` attachment and ends the turn. It changes nothing. A blank reason
// posts no comment.
#[test]
fn show_work_queue_posts_the_link_and_changes_nothing() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let h = decided_project();
    let app = h.handle();
    let origin = floor_origin(&h);
    let comments = || {
        let store = h.machine_store();
        let id = origin.discussion_id();
        crate::comments::locate_discussion_of(&store, &origin.target, id).unwrap().comments
    };
    let (count, before) = (comments().len(), decided(&h));
    let shown = Arc::new(AtomicBool::new(false));
    let tool =
        ShowWorkQueueTool::new(app.clone(), roots(&h), origin.clone(), agent(), shown.clone());
    let run =
        |reason: &str| tool.run(args::<ShowWorkQueueArgs>(serde_json::json!({ "reason": reason })));
    assert_eq!(run(" ").unwrap_err().code, "blank_reason");
    assert_eq!(comments().len(), count);
    assert!(!shown.load(Ordering::SeqCst));

    assert!(run(" Two run now. ").unwrap().shown);
    assert!(shown.load(Ordering::SeqCst));
    let posted = comments();
    assert_eq!(posted.len(), count + 1);
    let comment = posted.last().unwrap();
    assert_eq!(comment.body, "Two run now.");
    assert_eq!(comment.attachments, [crate::comments::Attachment::WorkQueue]);
    assert_eq!(decided(&h), before);
}

// FOR-FR-PSZE, FMR-FR-KDIX, FBR-FR-IFPO, HLI-FR-LWSD, HLC-FR-RKXV, DIB-FR-GBVX: the code of
// the agent tools names none of the operations that only the author's surface
// calls: a Go, a level, the shelf, the merge rule, a merge, the focus, a decision about
// an HLD part, the conversion, the acceptance of recommendations, and the rejection of an item. The same holds for the drop of a
// topic, the record of a decision, an undo (TPL-FR-QHKG, DCC-FR-TBHD), and the answers
// to a drift check (DRF-FR-ULOI).
#[test]
fn no_agent_tool_names_an_operation_of_the_author() {
    const AUTHOR_ONLY: [&str; 26] = [
        "decide_part_impl",
        "convert_apply::",
        "go_impl",
        "set_autonomy_impl",
        "set_shelf_impl",
        "set_rule_impl",
        "merge_item_impl",
        "merge_when_green",
        "set_focus_impl",
        "decide_focus_impl",
        "mark_seen_impl",
        "assign_impl",
        "inbox::accept",
        "accept_pending_in_process",
        "inbox::reject",
        "reject_inbox",
        "shelve_items_impl",
        "decline_pending_in_process",
        "drop_topic_impl",
        "record_author_decision",
        "undo_acceptance",
        // DRF-FR-ULOI: the answers to a drift check, and the plan of its work.
        "drift::deciding",
        "drift::planning",
        "drift::rewriting",
        "question_impl",
        "undo_impl",
    ];
    let tools = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/tools");
    let source = crate::fs::RootFs::for_root(&tools);
    let (mut files, mut found, mut folders) = (0, Vec::new(), vec![tools]);
    while let Some(folder) = folders.pop() {
        for entry in source.list_dir(&folder).unwrap() {
            let path = folder.join(&entry.name);
            if entry.kind == crate::fs::EntryKind::Dir {
                folders.push(path);
            } else if entry.name.ends_with(".rs") && !entry.name.starts_with("tests") {
                files += 1;
                let text = source.read_text(&path).unwrap();
                let hits = AUTHOR_ONLY.iter().filter(|op| text.contains(**op));
                found.extend(hits.map(|op| format!("{}: {op}", entry.name)));
            }
        }
    }
    assert!(files > 20, "the scan reads the tools");
    assert!(found.is_empty(), "{found:?}");
}
