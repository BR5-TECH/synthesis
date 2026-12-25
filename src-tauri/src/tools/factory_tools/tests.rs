//! The tests of the Factory tools (`FTL-factory-tools.md`) and of
//! `propose_prompt_changes` on a reconcile turn (`PPC-propose-prompt-changes-tool.md`
//! PPC-FR-07, PPC-FR-XQMG, PPC-FR-FVNI), on an open project with a Flow plan.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use rig::tool::PortableTool;

use super::queue::{PauseFactoryRunsArgs, ProposeQueueChangeArgs};
use super::reads::{
    ListHldFeaturesArgs, ListSpecificationsArgs, ReadFactoryInboxArgs, ReadFactorySpendArgs,
    ReadFactoryStateArgs, ReadHldFeatureArgs, ReadRunFactsArgs, SpendScopeArg,
};
use super::*;
use crate::agent_conversations::{ConversationOrigin, OwnedRoots};
use crate::comments::{DiscussionTarget, FactorySurface, Participant};
use crate::delivery::github::tests::fake::Harness;
use crate::factory::orchestrator::model::PauseReason;
use crate::factory::orchestrator::store::{home, load};
use crate::factory::orchestrator::tests_fake::{flow_harness, FLOW};
use crate::logging::{LogBuffer, LogFilter, LogLevel, BUFFER};
use crate::tools::propose_prompt_changes::{
    ProposePromptChangesArgs, ProposePromptChangesTool, NOT_AN_HLD_FILE,
};
use crate::tools::tests::block_on;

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

// FTL-FR-VMCA, FTL-FR-OOUJ, FTL-FR-JCGI: the set is sixteen tools with the
// fixed descriptions and schemas of the contract surface, and none of them
// approves, starts, resumes, merges, or sets a level or a limit.
#[test]
fn the_set_has_sixteen_tools_with_fixed_definitions() {
    type M = tauri::test::MockRuntime;
    let h = harness();
    let app = h.handle();
    let names = [
        <ReadFactoryBriefTool<M> as PortableTool>::NAME,
        <ReadFactoryStateTool<M> as PortableTool>::NAME,
        <ReadFactoryInboxTool<M> as PortableTool>::NAME,
        <ReadHldFeatureTool<M> as PortableTool>::NAME,
        <ListHldFeaturesTool<M> as PortableTool>::NAME,
        <ListSpecificationsTool<M> as PortableTool>::NAME,
        <ReadFactorySpendTool<M> as PortableTool>::NAME,
        <ReadRunFactsTool<M> as PortableTool>::NAME,
        <ProposeQueueChangeTool<M> as PortableTool>::NAME,
        <ProposeRunStartTool<M> as PortableTool>::NAME,
        <ProposeFocusTool<M> as PortableTool>::NAME,
        <PauseFactoryRunsTool<M> as PortableTool>::NAME,
        <ReadRunActivityTool<M> as PortableTool>::NAME,
        <MessageRunTool<M> as PortableTool>::NAME,
        <RestartRunTurnTool<M> as PortableTool>::NAME,
        <HoldItemTool<M> as PortableTool>::NAME,
    ];
    assert_eq!(names, NAMES);
    assert!(ReadFactoryStateTool::new(app.clone())
        .description()
        .starts_with("Read the state of the Factory"));
    assert!(ReadRunFactsTool::new(app.clone())
        .description()
        .ends_with("It gives no source code and no diff."));
    let params = ReadHldFeatureTool::new(app.clone()).parameters();
    assert_eq!(params["required"], serde_json::json!(["feature_id"]));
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

// FTL-FR-PXOO: one HLD feature with its text, its trace, and its gap state;
// an unknown id is `unknown_feature`.
#[test]
fn read_hld_feature_returns_text_and_trace() {
    let h = harness();
    let tool = ReadHldFeatureTool::new(h.handle());
    let out = tool.run(ReadHldFeatureArgs { feature_id: "A-1".into() }).unwrap();
    assert_eq!(out.title, "Login");
    assert_eq!(out.path, "docs/HLD.md");
    assert!(out.text.contains("signs in with a token"));
    assert!(out.trace.items.iter().any(|i| i.item_id == "f1"));
    assert!(!out.unplanned);
    assert_eq!(
        tool.run(ReadHldFeatureArgs { feature_id: "Z-9".into() }).unwrap_err().code,
        "unknown_feature"
    );
}

// FTL-FR-CKYE: every feature of the HLD with its file and gap state, and the
// plan items that cite no HLD feature.
#[test]
fn list_hld_features_returns_each_feature_with_its_gap_state() {
    let h = harness();
    let tool = ListHldFeaturesTool::new(h.handle());
    let out = tool.run(ListHldFeaturesArgs {}).unwrap();
    assert_eq!(out.features.len(), 1);
    let feature = &out.features[0];
    assert_eq!(feature.id, "A-1");
    assert_eq!(feature.title, "Login");
    assert_eq!(feature.path, "docs/HLD.md");
    assert!(!feature.unplanned, "the plan cites it");
    assert!(!feature.changed_since_planned);
    let wire = serde_json::to_value(&out).unwrap();
    assert!(wire["features"][0]["changedSincePlanned"].is_boolean());
    assert!(wire["offHld"].is_array());
    assert!(wire["unknownCitations"].is_array());
}

// FTL-FR-CKYE: a project with an HLD no plan item cites reports each of its
// features as unplanned.
#[test]
fn list_hld_features_reports_a_feature_with_no_plan_item() {
    let h = flow_harness();
    h.write(
        "docs/HLD.md",
        "# HLD\n\n### Sign in\n\n#### A-1 Login.\n\nText.\n\n#### A-2 Logout.\n\nText.\n",
    );
    let out = ListHldFeaturesTool::new(h.handle()).run(ListHldFeaturesArgs {}).unwrap();
    assert_eq!(out.features.len(), 2);
    let unplanned: Vec<&str> =
        out.features.iter().filter(|f| f.unplanned).map(|f| f.id.as_str()).collect();
    assert!(unplanned.contains(&"A-2"), "{unplanned:?}");
}

// FTL-FR-HEZJ, FTL-FR-CKYE, FTL-FR-PXOO: the specifications with their HLD
// features, all or only those with no HLD line, and the specifications of a
// feature in the two HLD tools.
#[test]
fn the_hld_tools_name_the_specifications_of_a_feature() {
    let h = harness();
    h.write("docs/HLD.md", &format!("{HLD}\n#### A-2 Logout.\n\nText.\n"));
    h.write("specifications/a.md", "# Alpha\n**HLD:** A-2\n");
    h.write("specifications/b.md", "# Beta\n");
    let list = |off_hld: Option<bool>| {
        let tool = ListSpecificationsTool::new(h.handle());
        serde_json::to_value(tool.run(ListSpecificationsArgs { off_hld }).unwrap()).unwrap()
    };
    let beta = serde_json::json!({ "path": "specifications/b.md", "title": "Beta", "hld": [], "hasHldLine": false });
    let alpha = serde_json::json!({ "path": "specifications/a.md", "title": "Alpha", "hld": ["A-2"], "hasHldLine": true });
    assert_eq!(list(None), serde_json::json!({ "specifications": [alpha, beta] }));
    assert_eq!(list(Some(true)), serde_json::json!({ "specifications": [beta] }));

    let features =
        ListHldFeaturesTool::new(h.handle()).run(ListHldFeaturesArgs {}).unwrap().features;
    let row = features.iter().find(|f| f.id == "A-2").unwrap();
    assert_eq!(row.specifications, ["specifications/a.md"]);
    assert!(row.specified && !row.unplanned);
    let one = ReadHldFeatureTool::new(h.handle())
        .run(ReadHldFeatureArgs { feature_id: "A-2".into() })
        .unwrap();
    assert_eq!(one.specifications, ["specifications/a.md"]);
    assert!(one.specified && !one.unplanned);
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
        ReadHldFeatureTool::new(app.clone())
            .run(ReadHldFeatureArgs { feature_id: "A-1".into() })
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

fn prompt_tool(
    h: &Harness,
    origin: ConversationOrigin,
) -> ProposePromptChangesTool<tauri::test::MockRuntime> {
    ProposePromptChangesTool::new(
        h.handle(),
        roots(h),
        origin,
        agent(),
        Arc::new(AtomicBool::new(false)),
    )
}

fn hld_change(path: &str) -> ProposePromptChangesArgs {
    serde_json::from_value(serde_json::json!({
        "path": path,
        "content": HLD.replace("a token", "a passkey"),
        "rationale": "The run built passkeys. <spoken>The HLD says tokens.</spoken>",
    }))
    .unwrap()
}

// PPC-FR-07, PPC-FR-XQMG, PPC-FR-FVNI, RCN-FR-RXQO: on a factory turn the
// tool takes an HLD file alone, records the proposal against it, and posts into
// the discussion of the turn. The proposal of a reconcile turn is an
// `hld_hunk` finding, and the proposal of another surface is none.
#[test]
fn propose_prompt_changes_on_a_factory_turn_takes_hld_files_only() {
    for (surface, findings) in [(FactorySurface::Reconcile, 1), (FactorySurface::Floor, 0)] {
        assert_eq!(hld_findings_after_a_proposal_on(surface), findings, "{surface:?}");
    }
}

fn hld_findings_after_a_proposal_on(surface: FactorySurface) -> usize {
    let h = harness();
    h.write("README.md", "# Readme\n");
    // TLC-FR-13: the tool answers from the mounted project.
    {
        use tauri::Manager;
        h.app.manage(crate::bm25_index::Bm25Indexer::default());
        h.app.state::<crate::bm25_index::Bm25Indexer>().mount(&h.root());
    }
    h.write(".synthesis/library.toml", "[assignments.\"docs/HLD.md\"]\ntype = \"doc\"\nscope = \"file\"\n\n[assignments.\"README.md\"]\ntype = \"doc\"\nscope = \"file\"\n");
    let thread = origin(&h, surface);
    let count = comments_of(&h, &thread).len();
    let other =
        block_on(prompt_tool(&h, thread.clone()).call(hld_change("README.md"))).unwrap_err();
    assert_eq!(other.to_string(), NOT_AN_HLD_FILE);
    assert_eq!(comments_of(&h, &thread).len(), count, "nothing is recorded");
    assert!(crate::prompt_proposals::pending_for(&h.root(), "README.md").is_none());
    let out = block_on(prompt_tool(&h, thread.clone()).call(hld_change("docs/HLD.md"))).unwrap();
    assert!(out.proposed);
    assert!(comments_of(&h, &thread).iter().any(|c| c.body.contains("The run built passkeys")));
    let findings = crate::factory::reconcile::list_impl(&h.handle(), &BUFFER).unwrap().findings;
    let update = serde_json::from_value(serde_json::json!({
        "path": "docs/HLD.md",
        "updates": [{ "action": "add", "after_text": "# HLD", "after": "\n\nThe design." }],
        "rationale": "It needs an introduction. <spoken>I added an introduction.</spoken>",
    }))
    .unwrap();
    let updated = block_on(prompt_tool(&h, thread.clone()).call(update)).unwrap();
    assert_eq!(updated.proposal_id, out.proposal_id);
    for finding in &findings {
        assert_eq!(finding.proposal_ref.as_ref().unwrap().proposal_id, out.proposal_id);
    }
    findings.len()
}
