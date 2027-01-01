//! The tests of the answers of the Factory read tools and of the fixed
//! definitions of the set (`FTL-factory-tools.md` FTL-FR-OOUJ, FTL-FR-XKDU,
//! FTL-FR-NGMM, FTL-FR-AUQL, FTL-FR-LIFX).

use super::reads::{ReadFactoryInboxArgs, ReadFactorySpendArgs, ReadRunFactsArgs};
use super::*;
use crate::delivery::github::tests::fake::Harness;
use crate::factory::inbox::model::{InboxGroup, InboxItem, InboxKind};
use crate::factory::orchestrator::effects::LiveEffects;
use crate::factory::orchestrator::model::QueueStep;
use crate::factory::orchestrator::ops_control::{get_state_impl, record_queue_proposal};
use crate::factory::orchestrator::store::home;
use crate::factory::orchestrator::tests_fake::{flow_harness, FakeEffects};
use crate::factory::run_facts::{AnswerFact, ChangedPath, FindingFact, PassFact, RunFacts};
use crate::factory::spend::ledger::append;
use crate::factory::spend::model::{SpendLimit, SpendRecord, SpendScope, Tokens, TurnKind};
use crate::logging::BUFFER;

type M = tauri::test::MockRuntime;

/// A text that no answer of a read tool may hold.
const MARKER: &str = "QX7-MARKER-FILE-TEXT-91";

// FTL-FR-OOUJ, FTL-FR-VMCA: each description is the fixed text of the
// contract surface, word for word as the spec gives it, and each parameter
// schema has the arguments of the contract surface. The definition is read as
// the model gets it.
#[test]
fn each_definition_is_the_fixed_text_of_the_contract() {
    let h = flow_harness();
    let app = h.handle();
    let roots = crate::agent_conversations::OwnedRoots::new(h.root(), h.machine_store());
    let origin = crate::agent_conversations::ConversationOrigin::stub_artifact("d", "a.md", false);
    let agent = crate::comments::Participant::Agent {
        agent_id: "a1".into(),
        handle: "foreman".into(),
        model: None,
        title: None,
    };
    let definitions = [
        rig::tool::tool_definition(&ReadFactoryBriefTool::new(app.clone())),
        rig::tool::tool_definition(&ReadFactoryStateTool::new(app.clone())),
        rig::tool::tool_definition(&ReadFactoryInboxTool::new(app.clone())),
        rig::tool::tool_definition(&ReadHldPartTool::new(app.clone())),
        rig::tool::tool_definition(&ListHldPartsTool::new(app.clone())),
        rig::tool::tool_definition(&ListSpecificationsTool::new(app.clone())),
        rig::tool::tool_definition(&ReportHldCheckTool::new(app.clone())),
        rig::tool::tool_definition(&NewRequirementIdsTool::new(app.clone())),
        rig::tool::tool_definition(&ReadFactorySpendTool::new(app.clone())),
        rig::tool::tool_definition(&ReadRunFactsTool::new(app.clone())),
        rig::tool::tool_definition(&ProposeQueueChangeTool::new(
            app.clone(),
            roots.clone(),
            origin.clone(),
            agent.clone(),
            Default::default(),
        )),
        rig::tool::tool_definition(&ProposeRunStartTool::new(
            app.clone(),
            roots.clone(),
            origin.clone(),
            agent.clone(),
            Default::default(),
        )),
        rig::tool::tool_definition(&ProposeFocusTool::new(
            app.clone(),
            roots.clone(),
            origin.clone(),
            agent.clone(),
            Default::default(),
        )),
        rig::tool::tool_definition(&ShowDecisionsTool::new(
            app.clone(),
            roots.clone(),
            origin.clone(),
            agent.clone(),
            Default::default(),
        )),
        rig::tool::tool_definition(&ShowWorkQueueTool::new(
            app.clone(),
            roots.clone(),
            origin.clone(),
            agent.clone(),
            Default::default(),
        )),
        rig::tool::tool_definition(&PauseFactoryRunsTool::new(app.clone(), roots, origin, agent)),
        rig::tool::tool_definition(&ReadRunActivityTool::new(app.clone())),
        rig::tool::tool_definition(&MessageRunTool::new(app.clone(), None)),
        rig::tool::tool_definition(&RestartRunTurnTool::new(app.clone(), None)),
        rig::tool::tool_definition(&HoldItemTool::new(app.clone(), None)),
        rig::tool::tool_definition(&ReviseFollowUpTool::new(app.clone(), None)),
    ];
    // The texts of the section "The descriptions" of the spec.
    let spec: [(&str, &str, &[&str], &[&str]); 21] = [
        ("read_factory_brief", "Read where the project stands: what changed since the last visit of the author, what runs, what waits for the author, what is stuck and why, what comes next, the work that merged outside the Factory, and the focus. Start here when the author asks where the project is or what to do next.", &["since"], &[]),
        ("read_factory_state", "Read the state of the Factory: the autonomy level, whether new runs are paused, and each plan item with its approval, its status, the id of its task, its runs, and what it waits for. You can limit the answer to one milestone.", &["milestone"], &[]),
        ("read_factory_inbox", "Read the decision inbox: what waits for the author, in the order that the author sees it.", &[], &[]),
        ("read_hld_part", "Read one part of the HLD by its name: its text, the plan items that link it, their tasks and runs, and whether it is a gap, changed, or decided.", &["part"], &["part"]),
        ("list_hld_parts", "List the parts of the HLD: sections, business features, and requirements, each with its name, kind, file, the tickets that link it, and whether it is a gap or changed. It also gives the plan items that link no part, the names in links that match no part, and the findings of the last check. Give `scope`, the name of a part, to read one part of a large HLD.", &["scope"], &[]),
        ("list_specifications", "List every specification of the project with its path and its title. It gives no text: read a specification with `read_file`.", &[], &[]),
        ("report_hld_check", "Record the result of a check that the author asked for: the intent that has no ticket, the requirements that the tickets deliver only in part, and the tickets that disagree with the HLD. Give `scope` where you checked one part of the HLD. Call it after you read the HLD parts and their tickets. It changes no document and no ticket.", &["scope", "findings"], &["findings"]),
        ("new_requirement_ids", "Get new requirement IDs for requirements that you add to a feature ticket. An ID is unique in the project and is never used again. Do not invent an ID.", &["count"], &["count"]),
        ("read_factory_spend", "Read the spend of the project, a milestone, or a release: tokens, money where the vendor reports it, and the limit that the author set. There is no forecast.", &["scope"], &["scope"]),
        ("read_run_facts", "Read the facts of one run: its state, its passes, the review verdicts, the questions and answers, the changed paths with their line counts, and the follow-ups that it proposed. It gives no source code and no diff.", &["run_id"], &["run_id"]),
        ("propose_queue_change", "Propose a change to the work queue: move an item, add or remove a dependency edge, or set a priority or a release. To propose a new feature, task, defect, or milestone, use `propose_plan_changes`. The author decides the proposal. Your turn ends after this call.", &["reason", "steps"], &["reason", "steps"]),
        ("propose_run_start", "Propose that the author starts items that are ready. It starts nothing: the author reviews the start and confirms it. Read the Factory state first, because each item must have the status `ready`. Your turn ends after this call.", &["reason", "item_ids"], &["reason", "item_ids"]),
        ("propose_focus", "Propose the short-term goals of the project as one short text with the plan items that they name. The author accepts or rejects it. Your turn ends after this call.", &["reason", "text", "item_ids"], &["reason", "text"]),
        ("show_decisions", "Show the author 1 to 3 items of the decision inbox as cards in this conversation, so that the author decides them here. It decides nothing and changes no item. Read the inbox first, because each id must be in it now. Your turn ends after this call, and the decision of the author starts your next turn.", &["reason", "inbox_ids"], &["reason", "inbox_ids"]),
        ("show_work_queue", "Open the implementation queue beside this conversation: what runs now and the approved work that comes next, in order. Use it when the author asks what is being built, what comes next, or for the plan of the work. Put your short answer in the reason, because it is your message. Your turn ends after this call.", &["reason"], &["reason"]),
        ("pause_factory_runs", "Pause new runs of the Factory. Runs in flight continue. Only the author can resume. Use it when new runs would add risk.", &["reason"], &["reason"]),
        ("read_run_activity", "Read what the agent of one run does now: its newest calls with their outcomes and durations, its messages, its plan steps, and its tokens. It gives no output of a call and no source code.", &["run_id", "pass"], &["run_id"]),
        ("message_run", "Send a message to the agent of a run while its work turn is live. Use it when the work drifts, goes in circles, or misses a fact. The agent sees that you sent it. It gives no new scope and no decision of the author. A coding CLI reads it only between its calls, so it does not free a command that hangs.", &["run_id", "text", "mode"], &["run_id", "text", "mode"]),
        ("restart_run_turn", "Stop the live turn of a run and start the same phase again. Use it when a command hangs or the turn cannot recover. The work in the files stays. Say in the text what went wrong and what to do in another way. Where `done` is false, the turn stopped and could not start again: tell the author to continue the run.", &["run_id", "text"], &["run_id", "text"]),
        ("hold_item", "Hold an item that did not start until other items merge. Use it when two items change the same area, or when one needs the result of the other. The author can release it. It changes no dependency edge: propose one with `propose_queue_change` where the order must stay.", &["item_id", "until", "reason"], &["item_id", "until", "reason"]),
        ("revise_follow_up", "Replace the text of a follow-up of a run that waits for the author, when the author asks for a change of it. Read it first with `read_run_facts`. Give every part again, and keep what the author did not ask to change. It accepts nothing: the author reads the new text and decides. A follow-up that the author accepted is a task, which `propose_plan_changes` changes.", &["run_id", "follow_up_id", "title", "deliverable", "context", "requirements", "acceptance_checks", "out_of_scope", "references"], &["run_id", "follow_up_id", "title", "deliverable", "context", "requirements", "acceptance_checks"]),
    ];
    for (definition, (name, description, properties, required)) in definitions.iter().zip(spec) {
        assert_eq!(definition.name, name);
        assert_eq!(definition.description, description, "{name}");
        let params = &definition.parameters;
        assert_eq!(params["type"], "object", "{name}");
        let mut keys: Vec<&str> =
            params["properties"].as_object().unwrap().keys().map(String::as_str).collect();
        keys.sort_unstable();
        let mut want = properties.to_vec();
        want.sort_unstable();
        assert_eq!(keys, want, "{name}");
        let listed: Vec<&str> = params
            .get("required")
            .and_then(|r| r.as_array())
            .map(|r| r.iter().filter_map(|v| v.as_str()).collect())
            .unwrap_or_default();
        assert_eq!(listed, required, "{name}");
    }
    let of = |name: &str| definitions.iter().find(|d| d.name == name).expect(name);
    let spend =
        &of("read_factory_spend").parameters["properties"]["scope"]["properties"]["kind"]["enum"];
    assert_eq!(*spend, serde_json::json!(["project", "milestone", "release"]));
    let step = &of("propose_queue_change").parameters["properties"]["steps"]["items"]["properties"]
        ["kind"];
    assert_eq!(
        step["enum"],
        serde_json::json!(["move", "add_edge", "remove_edge", "set_priority", "set_release"])
    );
}

/// The kind, the group, the title, the item, the items, and the features of
/// an inbox item.
type Shape<'a> = (InboxKind, InboxGroup, &'a str, Option<&'a str>, Vec<&'a str>, Vec<&'a str>);

/// The fields of an inbox item that do not depend on the instant of the call.
fn fields(item: &InboxItem) -> serde_json::Value {
    let mut wire = serde_json::to_value(item).unwrap();
    wire.as_object_mut().unwrap().remove("since");
    wire
}

// FTL-FR-XKDU, DIB-FR-WQQN: the tool returns the items of
// `list_factory_inbox` in their order, each with its kind, its group, its
// title, and its references.
#[test]
fn read_factory_inbox_returns_kind_group_title_and_references_in_order() {
    let h = flow_harness();
    // HLI-FR-RIGY: the inbox names the linked parts, so the HLD holds `A-1`.
    h.write("docs/HLD.md", "- A-1 It shall.\n");
    let app = h.handle();
    let request = crate::factory::hld::TaskText::Openspec { change: "c-t1".into() };
    crate::factory::orchestrator::ops_items::link_task_text_impl(
        &app,
        &BUFFER,
        &FakeEffects::default(),
        "t1",
        request,
    )
    .unwrap();
    let revision = get_state_impl(&app, &BUFFER, &FakeEffects::default()).unwrap().plan_revision;
    let change = vec![QueueStep::AddEdge { from: "d1".into(), to: "t1".into() }];
    let proposal =
        record_queue_proposal(&app, &BUFFER, change, "a1", "c1", &revision).expect("recorded");
    let out = ReadFactoryInboxTool::<M>::new(app.clone()).run(ReadFactoryInboxArgs {}).unwrap();
    let shape: Vec<Shape<'_>> = out
        .items
        .iter()
        .map(|i| {
            (
                i.kind,
                i.group,
                i.title.as_str(),
                i.item_id.as_deref(),
                i.item_ids.iter().map(String::as_str).collect(),
                i.feature_ids.iter().map(String::as_str).collect(),
            )
        })
        .collect();
    assert_eq!(
        shape,
        vec![
            (
                InboxKind::Go,
                InboxGroup::Approvals,
                "Secret feature",
                Some("f1"),
                vec!["f1", "t1"],
                vec!["A-1"]
            ),
            (InboxKind::QueueProposal, InboxGroup::Approvals, "D1", None, vec!["d1", "t1"], vec![]),
        ]
    );
    let queue = &out.items[1];
    assert_eq!(queue.id, format!("queue_proposal:{proposal}"));
    let reference = queue.proposal_ref.as_ref().expect("the proposal reference");
    assert_eq!((reference.kind, reference.id.as_str()), ("queue", proposal.as_str()));
    assert_eq!(queue.asked_by.as_deref(), Some("a1"));
    // The wire names of the fields, as the agent reads them.
    let wire = serde_json::to_value(&out).unwrap();
    assert_eq!(wire["items"][1]["kind"], "queue_proposal");
    assert_eq!(wire["items"][1]["group"], "approvals");
    assert_eq!(wire["items"][1]["proposalRef"]["id"], proposal.as_str());
    // The same list as the desktop operation, in the same order, less what only the
    // author can do (DIB-FR-GBVX).
    assert!(out.items.iter().all(|i| i.reject.is_none()));
    let desktop = crate::factory::inbox::ops::list_impl(&app, &BUFFER, &LiveEffects).unwrap();
    let ours: Vec<_> = out.items.iter().map(fields).collect();
    let theirs: Vec<_> =
        desktop.into_iter().map(|item| fields(&InboxItem { reject: None, ..item })).collect();
    assert_eq!(ours, theirs);
}

fn spend(
    run: Option<&str>,
    release: Option<&str>,
    tokens: (u64, u64),
    money: Option<f64>,
) -> SpendRecord {
    SpendRecord {
        at: "2026-01-01T00:00:00Z".into(),
        turn: if run.is_some() { TurnKind::Work } else { TurnKind::Discussion },
        run_id: run.map(str::to_string),
        item_id: run.map(|_| "t1".to_string()),
        conversation_id: None,
        milestone: release.map(|_| "m1".to_string()),
        release: release.map(str::to_string),
        input: tokens.0,
        output: tokens.1,
        money,
    }
}

// FTL-FR-NGMM, SPL-FR-TNGS: a release scope returns the answer of
// `load_factory_spend` for that release: the tokens and the money of its
// records alone, the count of runs with no money, and its limit. A name is
// trimmed, and a release with no record has no spend and no limit.
#[test]
fn read_factory_spend_reads_a_release() {
    let h = flow_harness();
    let app = h.handle();
    let home = home(&app).unwrap();
    for record in [
        spend(Some("r1"), Some("1.0"), (10, 5), Some(0.25)),
        spend(Some("r2"), Some("1.0"), (20, 1), None),
        spend(Some("r2"), Some("1.0"), (3, 3), None),
        spend(Some("r3"), Some("2.0"), (100, 100), Some(1.0)),
        spend(None, None, (7, 7), Some(0.5)),
    ] {
        append(&home, &record).unwrap();
    }
    let release = SpendScope::Release { name: "1.0".into() };
    let limit = SpendLimit { money: None, tokens: Some(1000) };
    crate::factory::spend::ops::set_limit_impl(&app, &BUFFER, release.clone(), Some(limit.clone()))
        .unwrap();
    let tool = ReadFactorySpendTool::<M>::new(app.clone());
    let read = |json: serde_json::Value| {
        tool.run(serde_json::from_value::<ReadFactorySpendArgs>(json).unwrap()).unwrap()
    };
    let out = read(serde_json::json!({ "scope": { "kind": "release", "name": " 1.0 " } }));
    assert_eq!(out.scope, release);
    assert_eq!(out.tokens, Tokens { input: 33, output: 9 });
    assert_eq!(out.money, Some(0.25));
    assert_eq!(out.currency, Some("USD"));
    assert_eq!((out.runs, out.runs_without_money), (2, 1));
    assert_eq!(out.limit, Some(limit));
    assert!(!out.reached);
    assert_eq!(out, crate::factory::spend::ops::load_impl(&app, &BUFFER, release).unwrap());
    let none = read(serde_json::json!({ "scope": { "kind": "release", "name": "9.9" } }));
    assert_eq!(none.tokens, Tokens::default());
    assert_eq!((none.money, none.runs, none.limit), (None, 0, None));
}

/// Commit the files of `files` on HEAD, and answer the commit id.
fn commit(h: &Harness, files: &[(&str, &str)]) -> String {
    for (path, body) in files {
        h.write(path, body);
    }
    let repo = git2::Repository::open(h.root().path()).unwrap();
    let mut index = repo.index().unwrap();
    for (path, _) in files {
        index.add_path(std::path::Path::new(path)).unwrap();
    }
    index.write().unwrap();
    let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
    let sig = git2::Signature::now("t", "t@example.com").unwrap();
    let parent = repo.head().ok().and_then(|r| r.peel_to_commit().ok());
    let parents: Vec<&git2::Commit> = parent.iter().collect();
    repo.commit(Some("HEAD"), &sig, &sig, "c", &tree, &parents).unwrap().to_string()
}

/// A failed run of two passes, whose files, diff, log, proof page, and agent
/// account hold [`MARKER`].
fn seed_run(h: &Harness) -> (String, String) {
    let base = commit(h, &[("src/a.rs", "fn a() {}\n")]);
    let tip = commit(
        h,
        &[
            ("src/a.rs", &format!("// {MARKER}\nfn b() {{}}\n")),
            ("src/b.rs", &format!("const M: &str = \"{MARKER}\";\n")),
        ],
    );
    h.write("proof/run.html", &format!("<p>{MARKER}</p>\n"));
    let mut run: crate::graduation::GraduationRun = serde_json::from_value(serde_json::json!({
        "id": "run-facts-1", "state": "failed", "createdAt": "", "updatedAt": "",
        "input": { "draftId": "", "draftName": "", "prompt": "", "promptChecksum": "", "capturedAt": "" },
        "baseCommit": base, "commits": [tip.clone()],
        "runSummary": { "title": "Add login", "description": "The login works." },
        "failure": { "code": "check_failed", "message": "The check failed.", "retryable": false },
        "rest": { "reason": "time_limit", "at": "2026-01-01T00:00:00Z" },
        "proof": { "state": "saved", "draftId": "d1", "size": 10 },
        "checkpoint": {
            "pass": 2,
            "changedPaths": ["src/a.rs", "src/b.rs"],
            "agentAccount": format!("I wrote {MARKER} into the files."),
            "decisions": [{ "question": "Which store?", "answer": "The keychain.", "turn": "work", "pass": 1 }],
            "findings": [{ "pass": 1, "status": "open", "unresolvedCount": 1,
                           "note": "The refresh path has no test.",
                           "finding": { "id": "R1.1", "severity": "major",
                                        "description": "Expiry is not tested.",
                                        "affectedFiles": ["src/a.rs"], "correction": "Add a test." } }],
        },
        "observability": {
            "observabilityVersion": 1, "currentStage": "done", "stageCondition": "stopped",
            "passes": [
                { "pass": 1, "status": "failed", "task": "Build the login.", "verdict": "revise",
                  "rationale": "No test of the expiry.",
                  "findings": [{ "severity": "major", "description": "Expiry is not tested.",
                                 "affectedFiles": ["src/a.rs"], "correction": "Add a test." }],
                  "startedAt": "2026-01-01T00:00:00Z" },
                { "pass": 2, "status": "passed", "task": "Add the test.", "verdict": "ready",
                  "startedAt": "2026-01-01T00:01:00Z" }
            ],
        },
    }))
    .expect("a run record");
    let app = h.handle();
    crate::graduation::save_run(&app, &mut run).expect("saved");
    let fs = crate::graduation::store_fs(&app).unwrap();
    let logs = crate::graduation::store_base(&app).unwrap().logs(&run.id);
    fs.create_dir(&logs).unwrap();
    fs.write_text_atomic(logs.join("activity.jsonl"), &format!("{{\"line\":\"{MARKER}\"}}\n"))
        .unwrap();
    (run.id, tip)
}

// FTL-FR-AUQL: the facts of a run: its state, its passes, the verdict of each
// review, the findings ledger, the questions and answers of its ledger, its
// failure and its rest, the changed paths with their line counts, and its
// proof state. FTL-FR-LIFX: the answer holds no text of a file, no diff, no
// log line, no text of the proof page, and no account of the agent.
#[test]
fn read_run_facts_returns_the_facts_and_no_text() {
    let h = flow_harness();
    let (run_id, tip) = seed_run(&h);
    let out = ReadRunFactsTool::<M>::new(h.handle())
        .run(ReadRunFactsArgs { run_id: format!(" {run_id} ") })
        .unwrap();
    let expected = RunFacts {
        run_id: run_id.clone(),
        state: "failed".into(),
        is_merge: false,
        summary: Some("Add login".into()),
        passes: vec![
            PassFact {
                pass: 1,
                status: "failed".into(),
                verdict: Some("revise".into()),
                rationale: Some("No test of the expiry.".into()),
            },
            PassFact {
                pass: 2,
                status: "passed".into(),
                verdict: Some("ready".into()),
                rationale: None,
            },
        ],
        findings: vec![FindingFact {
            id: Some("R1.1".into()),
            pass: 1,
            status: Some("open".into()),
            note: Some("The refresh path has no test.".into()),
            severity: "major".into(),
            description: "Expiry is not tested.".into(),
            affected_files: vec!["src/a.rs".into()],
            correction: "Add a test.".into(),
        }],
        answers: vec![AnswerFact {
            question: "Which store?".into(),
            answer: "The keychain.".into(),
            pass: 1,
        }],
        failure: Some("check_failed".into()),
        rest: Some("time_limit".into()),
        commits: vec![tip],
        changed_paths: vec![
            ChangedPath { path: "src/a.rs".into(), added: 2, removed: 1 },
            ChangedPath { path: "src/b.rs".into(), added: 1, removed: 0 },
        ],
        proof: "saved".into(),
        follow_ups: Vec::new(),
    };
    assert_eq!(out, expected);
    // FOR-FR-OHEK: the figures of the same run, for a card.
    let figures = crate::factory::run_change_facts::run_change_facts_impl(&h.handle(), &out.run_id);
    let figures = figures.unwrap();
    assert_eq!((figures.files, figures.added, figures.removed, figures.passes), (2, 3, 1, 2));
    let wire = serde_json::to_string(&out).unwrap();
    assert!(!wire.contains(MARKER), "{wire}");
    assert!(!wire.contains("fn b()") && !wire.contains("@@"), "{wire}");
    let text = crate::factory::run_facts::facts_text(&out);
    assert!(!text.contains(MARKER), "{text}");
    assert!(text.contains("Still wrong after a later review: The refresh path"), "{text}");
    assert!(text.contains("Finding R1.1 (open) [major] Expiry is not tested."), "{text}");

    // GXD-FR-HAAE: a run recorded with no ledger gives the findings of its pass
    // records, with no ID and no status.
    let app = h.handle();
    let mut run = crate::graduation::load_run(&app, &run_id).unwrap();
    // The note of a finding that a later review resolved is not shown as true.
    run.checkpoint.findings[0].status = crate::graduation::FindingStatus::Resolved;
    let facts = crate::factory::run_facts::facts_of(&run, Vec::new());
    let settled = crate::factory::run_facts::facts_text(&facts);
    assert!(settled.contains("R1.1 (resolved)") && !settled.contains("Still wrong"), "{settled}");
    run.checkpoint.findings.clear();
    let facts = crate::factory::run_facts::facts_of(&run, Vec::new());
    assert_eq!(facts.findings.len(), 1);
    assert_eq!((&facts.findings[0].id, &facts.findings[0].status), (&None, &None));
    assert_eq!(facts.findings[0].pass, 1);
    let old = crate::factory::run_facts::facts_text(&facts);
    assert!(old.contains("Finding of pass 1 [major] Expiry is not tested."), "{old}");
}
