//! The tests of the Factory tools (`FTL-factory-tools.md`), on an open project
//! with a Flow plan.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use rig::tool::PortableTool;

use super::hld::NO_PLAN_NOTE;
use super::queue::{PauseFactoryRunsArgs, ProposeQueueChangeArgs};
use super::reads::{
    ReadFactoryInboxArgs, ReadFactorySpendArgs, ReadFactoryStateArgs, ReadRunFactsArgs,
    SpendScopeArg,
};
use super::*;
use crate::agent_conversations::{ConversationOrigin, OwnedRoots};
use crate::comments::{DiscussionTarget, FactorySurface, Participant};
use crate::delivery::github::tests::fake::Harness;
use crate::factory::orchestrator::model::PauseReason;
use crate::factory::orchestrator::store::{home, load};
use crate::factory::orchestrator::tests_fake::{flow_harness, FLOW};
use crate::factory::settings::{set_settings_impl, FactorySettings};
use crate::logging::{LogBuffer, LogFilter, LogLevel, BUFFER};

const HLD: &str = "# HLD\n\n### Sign in\n\n#### A-1 Login.\n\nThe user signs in with a token.\n";

fn harness() -> Harness {
    let h = flow_harness();
    h.write("docs/HLD.md", HLD);
    h
}

fn agent() -> Participant {
    Participant::Agent { agent_id: "a1".into(), handle: "foreman".into(), model: None, title: None }
}

fn roots(h: &Harness) -> OwnedRoots {
    OwnedRoots::new(h.root(), h.machine_store())
}

/// The origin of a Factory discussion of `surface`.
fn origin(h: &Harness, surface: FactorySurface) -> ConversationOrigin {
    let target = DiscussionTarget::Factory { surface, subject: None };
    let thread = crate::factory::discussions::open_impl(&h.handle(), &BUFFER, &target).unwrap();
    ConversationOrigin::of(&thread)
}

fn comments_of(h: &Harness, origin: &ConversationOrigin) -> Vec<crate::comments::Comment> {
    crate::comments::locate_discussion_of(
        &h.machine_store(),
        &origin.target,
        origin.discussion_id(),
    )
    .unwrap()
    .comments
}

fn steps(json: serde_json::Value) -> Vec<StepArg> {
    serde_json::from_value(json).unwrap()
}

// FTL-FR-VMCA, FTL-FR-OOUJ, FTL-FR-JCGI: the set is twenty-one tools with the
// fixed descriptions and schemas of the contract surface, and none of them
// approves, starts, resumes, merges, or sets a level or a limit.
#[test]
fn the_set_has_twenty_one_tools_with_fixed_definitions() {
    type M = tauri::test::MockRuntime;
    let h = harness();
    let app = h.handle();
    let names = [
        <ReadFactoryBriefTool<M> as PortableTool>::NAME,
        <ReadFactoryStateTool<M> as PortableTool>::NAME,
        <ReadFactoryInboxTool<M> as PortableTool>::NAME,
        <ReadHldPartTool<M> as PortableTool>::NAME,
        <ListHldPartsTool<M> as PortableTool>::NAME,
        <ListSpecificationsTool<M> as PortableTool>::NAME,
        <ReportHldCheckTool<M> as PortableTool>::NAME,
        <NewRequirementIdsTool<M> as PortableTool>::NAME,
        <ReadFactorySpendTool<M> as PortableTool>::NAME,
        <ReadRunFactsTool<M> as PortableTool>::NAME,
        <ProposeQueueChangeTool<M> as PortableTool>::NAME,
        <ProposeRunStartTool<M> as PortableTool>::NAME,
        <ProposeFocusTool<M> as PortableTool>::NAME,
        <ShowDecisionsTool<M> as PortableTool>::NAME,
        <ShowWorkQueueTool<M> as PortableTool>::NAME,
        <PauseFactoryRunsTool<M> as PortableTool>::NAME,
        <ReadRunActivityTool<M> as PortableTool>::NAME,
        <MessageRunTool<M> as PortableTool>::NAME,
        <RestartRunTurnTool<M> as PortableTool>::NAME,
        <HoldItemTool<M> as PortableTool>::NAME,
        <ReviseFollowUpTool<M> as PortableTool>::NAME,
    ];
    assert_eq!(names, NAMES);
    assert!(ReadFactoryStateTool::new(app.clone())
        .description()
        .starts_with("Read the state of the Factory"));
    assert!(ReadRunFactsTool::new(app.clone())
        .description()
        .ends_with("It gives no source code and no diff."));
    let params = ReadHldPartTool::new(app.clone()).parameters();
    assert_eq!(params["required"], serde_json::json!(["part"]));
    assert!(NAMES.iter().all(|n| !n.starts_with("start_")));
    for forbidden in ["approve", "resume", "merge", "autonomy", "limit", "publish"] {
        assert!(NAMES.iter().all(|n| !n.contains(forbidden)), "{forbidden}");
    }
}

// FTL-FR-ZVSR, FTL-FR-NCWT: the state of the Factory, limited to a milestone
// where one is named; a call changes no store and no plan.
#[test]
fn read_factory_state_limits_to_a_milestone_and_changes_nothing() {
    let h = harness();
    let tool = ReadFactoryStateTool::new(h.handle());
    let plan = h.read(FLOW);
    let all = tool.run(ReadFactoryStateArgs::default()).unwrap();
    assert!(all.items.iter().any(|i| i.item_id == "d1"));
    let m1 = tool.run(ReadFactoryStateArgs { milestone: Some("m1".into()) }).unwrap();
    let ids: Vec<&str> = m1.items.iter().map(|i| i.item_id.as_str()).collect();
    assert_eq!(ids, ["f1", "t1", "t2"]);
    assert_eq!(
        tool.run(ReadFactoryStateArgs { milestone: Some("t1".into()) }).unwrap_err().code,
        "unknown_milestone"
    );
    assert_eq!(h.read(FLOW), plan);
    assert!(!home(&h.handle()).unwrap().state_path().exists());
}

// FTL-FR-XKDU: the inbox items, under a named field.
#[test]
fn read_factory_inbox_returns_the_items() {
    let h = harness();
    let out = ReadFactoryInboxTool::new(h.handle()).run(ReadFactoryInboxArgs {}).unwrap();
    let wire = serde_json::to_value(&out).unwrap();
    assert!(wire["items"].is_array());
}

// FTL-FR-PXOO: one HLD part with its text, its trace, and its state; an
// unknown name is `unknown_part`.
#[test]
fn read_hld_part_returns_text_and_trace() {
    let h = harness();
    let tool = ReadHldPartTool::new(h.handle());
    let out = tool.run(ReadHldPartArgs { part: "A-1".into() }).unwrap();
    assert_eq!((out.name.as_str(), out.title.as_str()), ("A-1", "Login"));
    assert_eq!(out.path, "docs/HLD.md");
    assert!(out.text.contains("signs in with a token"));
    assert!(out.trace.unwrap().items.iter().any(|i| i.item_id == "f1"));
    assert_eq!((out.gap, out.plan_note), (Some(false), None));
    assert_eq!(tool.run(ReadHldPartArgs { part: "Z-9".into() }).unwrap_err().code, "unknown_part");
}

// FTL-FR-CKYE, FTL-FR-JVQH: every part of the HLD with its file, its links, and
// its state, within a scope or all, and the HLD files with their counts.
#[test]
fn list_hld_parts_returns_each_part_with_its_state() {
    let h = harness();
    let list = |scope: Option<&str>| {
        ListHldPartsTool::new(h.handle()).run(ListHldPartsArgs { scope: scope.map(str::to_string) })
    };
    let out = list(None).unwrap();
    let names: Vec<&str> = out.parts.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["HLD", "Sign in", "A-1"]);
    let part = &out.parts[2];
    assert_eq!((part.title.as_str(), part.path.as_str()), ("Login", "docs/HLD.md"));
    assert_eq!((part.gap, part.changed_since_planned), (Some(false), Some(false)));
    assert!(part.items.iter().any(|i| i == "f1"), "{:?}", part.items);
    let wire = serde_json::to_value(&out).unwrap();
    assert!(wire["parts"][2]["changedSincePlanned"].is_boolean());
    assert!(wire["offHld"].is_array() && wire["unknownCitations"].is_array());
    assert!(wire.get("planNote").is_none(), "the plan was read");
    let file = |count: usize, path: &str, missing: bool| serde_json::json!([{ "path": path, "partCount": count, "missing": missing }]);
    assert_eq!(wire["hldFiles"], file(3, "docs/HLD.md", false));
    assert_eq!(list(Some("Sign in")).unwrap().parts.len(), 2);
    assert_eq!(list(Some("Nowhere")).unwrap_err().code, "unknown_part");

    let settings = FactorySettings {
        hld_paths: Some(vec!["gone/HLD.md".into()]),
        proof_of_delivery: true,
        ..FactorySettings::default()
    };
    set_settings_impl(&h.handle(), &BUFFER, settings).unwrap();
    let gone = serde_json::to_value(list(None).unwrap()).unwrap();
    assert_eq!(gone["hldFiles"], file(0, "gone/HLD.md", true));
}

// FTL-FR-HEZJ: the specifications with their paths and titles.
#[test]
fn list_specifications_names_each_specification() {
    let h = harness();
    h.write("specifications/a.md", "# Alpha\n");
    let tool = ListSpecificationsTool::new(h.handle());
    let out = tool.run(ListSpecificationsArgs {}).unwrap();
    assert_eq!(
        serde_json::to_value(out).unwrap(),
        serde_json::json!({ "specifications": [{ "path": "specifications/a.md", "title": "Alpha" }] })
    );
}

// FTL-FR-WZKD: a plan that can not be read hides no HLD text, and the answer
// does not claim a state of the plan. FTL-FR-CKYE: a finding still names its
// part by the name of the part.
#[test]
fn the_hld_tools_answer_without_a_plan_that_can_not_be_read() {
    let h = harness();
    h.write(FLOW, "{ this is no plan");
    let finding = serde_json::json!({ "kind": "partial", "part": "a-1", "text": "No expiry." });
    let report = serde_json::from_value(serde_json::json!({ "findings": [finding] })).unwrap();
    ReportHldCheckTool::new(h.handle()).run(report).unwrap();
    let out = ListHldPartsTool::new(h.handle()).run(ListHldPartsArgs::default()).unwrap();
    let wire = serde_json::to_value(&out).unwrap();
    assert_eq!(wire["planNote"], NO_PLAN_NOTE);
    let row = &wire["parts"][2];
    assert_eq!((&row["name"], &row["title"]), (&"A-1".into(), &"Login".into()));
    assert_eq!(wire["findings"][0]["part"], "A-1");
    for state in ["gap", "changedSincePlanned"] {
        assert!(row[state].is_null(), "{state}: {row}");
    }

    let read =
        |part: &str| ReadHldPartTool::new(h.handle()).run(ReadHldPartArgs { part: part.into() });
    let one = read("A-1").unwrap();
    assert!(one.text.contains("signs in with a token"));
    assert_eq!(one.plan_note, Some(NO_PLAN_NOTE));
    assert!(one.trace.is_none() && one.gap.is_none());
    assert_eq!(read("Z-9").unwrap_err().code, "unknown_part");
}

// FTL-FR-RMNT, FTL-FR-GDXL: a check is recorded and read back with the list; a
// finding with no part or no text, a finding of an unknown part, an unknown
// scope, and a count outside its range are refused.
#[test]
fn a_check_and_new_requirement_ids_write_only_the_hld_store() {
    let h = harness();
    let report = ReportHldCheckTool::new(h.handle());
    let args = |value: serde_json::Value| serde_json::from_value(value).unwrap();
    let finding = serde_json::json!({ "kind": "partial", "part": "A-1", "text": "No expiry." });
    let out = report.run(args(serde_json::json!({ "findings": [finding] }))).unwrap();
    assert_eq!(out.recorded, 1);
    let listed = ListHldPartsTool::new(h.handle()).run(ListHldPartsArgs::default()).unwrap();
    assert_eq!(listed.findings[0].text, "No expiry.");
    assert!(listed.checked_at.is_some());

    let blank = serde_json::json!({ "kind": "partial", "part": " ", "text": "x" });
    let refused = |value| report.run(args(value)).unwrap_err().code;
    assert_eq!(refused(serde_json::json!({ "findings": [blank] })), "bad_findings");
    assert_eq!(refused(serde_json::json!({ "scope": "Nowhere", "findings": [] })), "unknown_part");
    let wrong = serde_json::json!({ "kind": "no_ticket", "part": "Z-9", "text": "x" });
    let refusal = report.run(args(serde_json::json!({ "findings": [wrong] }))).unwrap_err();
    assert_eq!(refusal.code, "unknown_part");
    assert!(refusal.message.contains("Z-9"), "{}", refusal.message);

    let ids = NewRequirementIdsTool::new(h.handle());
    assert_eq!(ids.run(NewRequirementIdsArgs { count: 2 }).unwrap().ids, ["RQ-1", "RQ-2"]);
    for count in [0, 51] {
        assert_eq!(ids.run(NewRequirementIdsArgs { count }).unwrap_err().code, "bad_count");
    }
}

// FTL-FR-NGMM: the spend of a scope; an id that is not a milestone is
// `unknown_milestone`.
#[test]
fn read_factory_spend_reads_a_scope() {
    let h = harness();
    let tool = ReadFactorySpendTool::new(h.handle());
    let project = tool.run(ReadFactorySpendArgs { scope: SpendScopeArg::Project }).unwrap();
    assert_eq!(project.tokens.input, 0);
    let args: ReadFactorySpendArgs = serde_json::from_value(
        serde_json::json!({ "scope": { "kind": "milestone", "item_id": "m1" } }),
    )
    .unwrap();
    assert!(tool.run(args).is_ok());
    let args = ReadFactorySpendArgs { scope: SpendScopeArg::Milestone { item_id: "t1".into() } };
    assert_eq!(tool.run(args).unwrap_err().code, "unknown_milestone");
}

// FTL-FR-AUQL, FTL-FR-LIFX: an unknown run is `unknown_run`; the facts name a
// changed path with its line counts alone.
#[test]
fn read_run_facts_refuses_an_unknown_run_and_shows_counts_only() {
    let h = harness();
    let out = ReadRunFactsTool::new(h.handle()).run(ReadRunFactsArgs { run_id: "nope".into() });
    assert_eq!(out.unwrap_err().code, "unknown_run");
    let paths =
        [crate::factory::run_facts::ChangedPath { path: "src/a.rs".into(), added: 3, removed: 1 }];
    assert_eq!(
        crate::factory::run_facts::paths_text(&paths),
        "Changed paths (1):\n  src/a.rs +3 -1\n"
    );
}

// FTL-FR-JHGR, FTL-FR-BGAJ, FTL-FR-MLYJ, FTL-FR-JQRI, FTL-FR-ZQNL: a valid
// change is previewed, recorded with the plan revision, and announced in one
// comment of the agent whose id the proposal names; the turn ends on it.
#[test]
fn propose_queue_change_records_one_proposal_and_one_comment() {
    let h = harness();
    let o = origin(&h, FactorySurface::Floor);
    let proposed = Arc::new(AtomicBool::new(false));
    let tool =
        ProposeQueueChangeTool::new(h.handle(), roots(&h), o.clone(), agent(), proposed.clone());
    let out = tool
        .run(ProposeQueueChangeArgs {
            reason: "D1 should wait for the login.".into(),
            steps: steps(serde_json::json!([{ "kind": "add_edge", "from": "t2", "to": "d1" }])),
        })
        .unwrap();
    assert!(out.proposed);
    assert!(proposed.load(Ordering::SeqCst));
    let state = load(&home(&h.handle()).unwrap()).unwrap();
    let proposal = state.queue_proposals.iter().find(|p| p.id == out.proposal_id).unwrap();
    assert_eq!(proposal.agent_id, "a1");
    let comments = comments_of(&h, &o);
    let card =
        comments.iter().find(|c| c.id == proposal.comment_ref).expect("the comment of the card");
    assert!(card.body.starts_with("D1 should wait for the login."));
    assert!(card.body.contains("New order:"));
    assert!(state.approvals.is_empty());
    assert!(!h.read(FLOW).contains("\"d1\", \"type\""), "nothing is written to the plan");
}

// FTL-FR-BGAJ: an unknown item, a cycle, and a release on a task are the
// invalid change refusal of their step; a blank reason and no step are
// refused; nothing is recorded.
#[test]
fn propose_queue_change_refuses_invalid_changes() {
    let h = harness();
    let o = origin(&h, FactorySurface::Floor);
    let proposed = Arc::new(AtomicBool::new(false));
    let tool = ProposeQueueChangeTool::new(h.handle(), roots(&h), o, agent(), proposed.clone());
    let run = |reason: &str, json: serde_json::Value| {
        tool.run(ProposeQueueChangeArgs { reason: reason.into(), steps: steps(json) }).unwrap_err()
    };
    let unknown = run(
        "r",
        serde_json::json!([
            { "kind": "set_priority", "item_id": "t1", "priority": "high" },
            { "kind": "add_edge", "from": "t1", "to": "zz" }
        ]),
    );
    assert_eq!(unknown.code, "invalid_change");
    assert!(unknown.message.starts_with("Step 2 "), "{}", unknown.message);
    let cycle = run("r", serde_json::json!([{ "kind": "add_edge", "from": "t2", "to": "t1" }]));
    assert!(cycle.message.starts_with("Step 1 "), "{}", cycle.message);
    let release =
        run("r", serde_json::json!([{ "kind": "set_release", "item_id": "t1", "release": "2.0" }]));
    assert!(release.message.contains("milestone or a defect"), "{}", release.message);
    assert_eq!(
        run("  ", serde_json::json!([{ "kind": "add_edge", "from": "t2", "to": "d1" }])).code,
        "blank_reason"
    );
    assert_eq!(run("r", serde_json::json!([])).code, "invalid_change");
    assert!(!proposed.load(Ordering::SeqCst));
    assert!(load(&home(&h.handle()).unwrap()).unwrap().queue_proposals.is_empty());
}

// FTL-FR-YNUZ, FTL-FR-VSGI: a pause stops new runs with the reason `agent`
// and posts one comment; a second call changes nothing.
#[test]
fn pause_factory_runs_pauses_once() {
    let h = harness();
    let o = origin(&h, FactorySurface::Floor);
    let tool = PauseFactoryRunsTool::new(h.handle(), roots(&h), o.clone(), agent());
    let first =
        tool.run(PauseFactoryRunsArgs { reason: "Two runs failed the same way.".into() }).unwrap();
    assert_eq!(serde_json::to_value(&first).unwrap(), serde_json::json!({ "paused": true }));
    let state = load(&home(&h.handle()).unwrap()).unwrap();
    assert_eq!(state.pause.unwrap().reason, PauseReason::Agent);
    let before = comments_of(&h, &o).len();
    assert!(comments_of(&h, &o).last().unwrap().body.contains("Two runs failed the same way."));
    let second = tool.run(PauseFactoryRunsArgs { reason: "Again.".into() }).unwrap();
    assert_eq!(
        serde_json::to_value(&second).unwrap(),
        serde_json::json!({ "paused": true, "already_paused": true })
    );
    assert_eq!(comments_of(&h, &o).len(), before);
    assert_eq!(
        tool.run(PauseFactoryRunsArgs { reason: "".into() }).unwrap_err().code,
        "blank_reason"
    );
}

// FTL-FR-CWOF: with no project open, each tool returns the shared refusal,
// and each call logs its tool, its outcome, and its duration, and no reason.
#[test]
fn each_tool_refuses_without_a_project_and_logs_no_reason() {
    static LOG: LogBuffer = LogBuffer::new();
    let h = Harness::with_buffer(&LOG);
    let o = ConversationOrigin::stub_artifact("d", "a.md", false);
    let pause =
        PauseFactoryRunsTool::new(h.handle(), roots(&h), o.clone(), agent()).with_buffer(&LOG);
    pause.run(PauseFactoryRunsArgs { reason: "A SECRET REASON".into() }).unwrap();
    h.close();
    let app = h.handle();
    let codes = [
        ReadFactoryStateTool::new(app.clone())
            .with_buffer(&LOG)
            .run(ReadFactoryStateArgs::default())
            .unwrap_err()
            .code,
        ReadFactoryInboxTool::new(app.clone()).run(ReadFactoryInboxArgs {}).unwrap_err().code,
        // RTC-FR-FERK.
        ReadTaskCoverageTool::new(app.clone())
            .with_buffer(&LOG)
            .run(serde_json::from_value(serde_json::json!({ "feature_id": "f1" })).unwrap())
            .unwrap_err()
            .code,
        ReportTaskCoverageTool::new(app.clone(), agent())
            .with_buffer(&LOG)
            .run(
                serde_json::from_value(
                    serde_json::json!({ "feature_id": "f1", "basis": "b", "requirements": [] }),
                )
                .unwrap(),
            )
            .unwrap_err()
            .code,
        ReadHldPartTool::new(app.clone())
            .run(ReadHldPartArgs { part: "A-1".into() })
            .unwrap_err()
            .code,
        ReadFactorySpendTool::new(app.clone())
            .run(ReadFactorySpendArgs { scope: SpendScopeArg::Project })
            .unwrap_err()
            .code,
        ReadRunFactsTool::new(app.clone())
            .run(ReadRunFactsArgs { run_id: "r".into() })
            .unwrap_err()
            .code,
        ProposeQueueChangeTool::new(app.clone(), roots(&h), o.clone(), agent(), Arc::default())
            .run(ProposeQueueChangeArgs { reason: "r".into(), steps: Vec::new() })
            .unwrap_err()
            .code,
        pause.run(PauseFactoryRunsArgs { reason: "r".into() }).unwrap_err().code,
    ];
    assert!(codes.iter().all(|c| *c == "no_project_open"), "{codes:?}");
    let page = LOG
        .query(&LogFilter { min_level: LogLevel::Debug, ..LogFilter::default() }, None, 1000)
        .unwrap();
    let text = serde_json::to_string(&page.records).unwrap();
    assert!(!text.contains("A SECRET REASON"), "{text}");
    assert!(page
        .records
        .iter()
        .any(|r| r.fields.get("tool").and_then(|v| v.as_str()) == Some(READ_FACTORY_STATE)
            && r.fields.contains_key("ms")));
}
