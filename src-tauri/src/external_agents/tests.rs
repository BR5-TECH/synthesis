//! External connections against an open project, over the real MCP server
//! (`EXA-external-agent-connections.md`, `XDT-external-discussion-tools.md`,
//! AME-FR-OLKK to AME-FR-QADE).

use serde_json::{json, Value};
use tauri::Manager;
use tempfile::TempDir;

use super::connections::{self, PortState};
use super::tool_set::{ACT, IN_DISCUSSION, READ};
use crate::agent_mcp::{self, agent_mcp_endpoint};
use crate::comments::Participant;
use crate::delivery::github::tests::fake::Harness;
use crate::factory::orchestrator::tests_fake::flow_harness;
use crate::global_settings::GlobalSettingsStore;
use crate::tools::external_discussions as xdt;

/// An open project with a Flow plan, a settings store, and one connection.
struct World {
    h: Harness,
    settings: TempDir,
    port: u16,
    token: String,
    connection: String,
}

fn project_id(h: &Harness) -> String {
    use crate::project::OpenProject as _;
    h.handle().open_project_state().map(|p| p.slot_key()).unwrap_or_default()
}

impl World {
    fn new() -> World {
        let h = flow_harness();
        h.write(
            ".synthesis/skills/house-style/SKILL.md",
            "---\nname: house-style\ndescription: The style of the project.\nlicense: MIT\n---\n\nWrite short.\n",
        );
        h.write(".synthesis/skills/house-style/notes/a b.md", "More.\n");
        h.write(
            ".synthesis/skills/no-name/SKILL.md",
            "---\ndescription: It has no name.\n---\n\nText.\n",
        );
        h.write(
            ".claude/skills/local/SKILL.md",
            "---\nname: local\ndescription: A skill of the harness itself.\n---\n\nText.\n",
        );
        let settings = TempDir::new().unwrap();
        h.app.manage(GlobalSettingsStore::with_path(settings.path().join("synthesis.toml")));
        let indexer = crate::bm25_index::Bm25Indexer::default();
        indexer.mount(&h.root());
        h.app.manage(crate::progress::ProgressRegistry::default());
        h.app.manage(crate::scanning::CandidateStore::default());
        let generation = indexer.generation();
        h.app.manage(indexer);
        h.app
            .state::<crate::bm25_index::Bm25Indexer>()
            .run_pass(&h.handle(), &h.root(), crate::bm25_index::PassScope::ALL, generation)
            .expect("the pass publishes");
        super::install(&h.handle());
        let endpoint = agent_mcp_endpoint().expect("the endpoint starts");
        let made = connections::create(
            &h.app.state::<GlobalSettingsStore>(),
            &endpoint,
            &project_id(&h),
            &["critic".to_string()],
            "claude",
        )
        .expect("a connection");
        let port = endpoint.port();
        assert_eq!(made.url, format!("http://127.0.0.1:{port}/mcp"));
        World { h, settings, port, token: made.token, connection: made.connection.id }
    }

    fn store(&self) -> tauri::State<'_, GlobalSettingsStore> {
        self.h.app.state::<GlobalSettingsStore>()
    }

    fn rpc(&self, method: &str, params: Value) -> (u16, Value) {
        let body = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
        let auth = format!("Bearer {}", self.token);
        let (status, text) =
            agent_mcp::tests::post(self.port, Some(&auth), body.to_string().as_bytes());
        (status, serde_json::from_str(&text).unwrap_or(Value::Null))
    }

    /// The refusal of a call: its text, and whether a further call can succeed.
    fn refused(&self, name: &str, arguments: Value) -> (String, Value) {
        let (_, reply) = self.rpc("tools/call", json!({ "name": name, "arguments": arguments }));
        assert_eq!(reply["result"]["isError"], true, "{name} {arguments}: {reply}");
        let text = reply["result"]["content"][0]["text"].as_str().unwrap().to_string();
        (text, reply["result"]["_meta"]["synthesis/retryable"].clone())
    }

    fn call(&self, name: &str, arguments: Value) -> Result<Value, String> {
        let (_, reply) = self.rpc("tools/call", json!({ "name": name, "arguments": arguments }));
        let result = &reply["result"];
        if result["isError"] == false {
            return Ok(result["structuredContent"].clone());
        }
        let text = result["content"][0]["text"].as_str();
        Err(text.map_or_else(|| reply["error"].to_string(), str::to_string))
    }

    fn open(&self, target: Value, comment: Option<&str>) -> String {
        let opened = self.call("open_discussion", json!({ "target": target, "comment": comment }));
        opened.expect("a discussion")["discussion_id"].as_str().unwrap().to_string()
    }

    fn read(&self, id: &str) -> Vec<Value> {
        let read = self.call("read_discussion", json!({ "discussion_id": id })).expect("read");
        read["comments"].as_array().unwrap().clone()
    }
}

// EXA-FR-TXIH, EXA-FR-MDRH, EXA-FR-IFAM, AME-FR-ZOQN, TLC-FR-UBBX, XDT-FR-MVVA: the external
// set is exactly the one of the contract surface. The names stand here as text,
// so a name that is added to the code alone fails. Each propose tool asks for
// its discussion first.
#[test]
fn the_external_set_is_the_stated_one_and_decides_nothing() {
    let w = World::new();
    let (_, reply) = w.rpc("tools/list", json!({}));
    let tools = reply["result"]["tools"].as_array().unwrap();
    let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    let stated = [
        "search_specifications read_file search_changes read_change search_notes",
        "search_documents get_document measure_document list_skills search_skills load_skill read_hld_feature",
        "list_hld_features list_specifications read_factory_brief read_factory_state read_factory_inbox",
        "read_factory_spend read_run_facts read_run_activity read_task_coverage",
        "list_plan_issues search_plan_issues read_plan_issue",
        "list_plan_milestones list_openspec_specs read_openspec_spec list_openspec_changes",
        "list_discussions read_discussion open_discussion post_comment",
        "message_run restart_run_turn hold_item create_document",
        "ask_user_comment ask_discussion_questions show_surface request_document_export",
        "propose_change_edits propose_prompt_changes propose_diagram_changes propose_new_change",
        "propose_plan_changes propose_openspec_change_edits propose_new_openspec_change",
        "request_openspec_change_action",
        "decide_change_edits decide_prompt_changes decide_openspec_change_edits",
        "propose_queue_change propose_run_start propose_focus show_decisions",
        "pause_factory_runs report_task_coverage",
    ]
    .join(" ");
    assert_eq!(names.join(" "), stated);
    for tool in tools {
        let name = tool["name"].as_str().unwrap();
        let reads = READ.contains(&name) || ["list_discussions", "read_discussion"].contains(&name);
        assert_eq!(tool["annotations"]["readOnlyHint"], reads, "{name}");
        assert_eq!(tool["annotations"]["destructiveHint"], false, "{name}");
        assert_eq!(tool["inputSchema"]["type"], "object", "{name}");
        let required = &tool["inputSchema"]["required"];
        if IN_DISCUSSION.contains(&name) {
            assert_eq!(required[0], "discussion_id", "{name}");
            assert!(tool["inputSchema"]["properties"]["discussion_id"].is_object(), "{name}");
        }
    }
    // EXA-FR-CWNA, MEM-FR-EZGH: a tool that is a part of a turn or of a run is not
    // reachable, and no tool of the memory of an agent is.
    let memory = ["recall", "remember", "confirm_memory", "forget"];
    for name in ["delegate_tasks", "ask_advisors", "escalate_to_user"].into_iter().chain(memory) {
        assert!(w.call(name, json!({})).unwrap_err().contains("-32602"), "{name}");
    }
}

// EXA-FR-RQHZ: a decision tool reaches the proposals on the words of the author
// in the application, and stops at the authority on other words.
#[test]
fn a_decision_tool_works_on_the_words_of_the_author() {
    let w = World::new();
    let id =
        w.open(json!({ "kind": "artifact", "path": "stories/f1.md" }), Some("\nThe story of f1"));
    let decide = json!({ "discussion_id": id, "instruction": "accept it",
        "decisions": [{ "id": "p1", "action": "accept" }] });
    let (before, _) = w.refused("decide_prompt_changes", decide.clone());
    let comment = crate::notes::new_note_id();
    crate::comments::append_agent_comment_with(
        &w.h.machine_store(),
        crate::comments::ThreadRef::artifact_discussion("stories/f1.md"),
        &id,
        comment.clone(),
        "Accept it.".into(),
        Vec::new(),
        crate::comments::Stamp {
            by: &Participant::Human { login: "octo".into(), display_name: None, email: None },
            at: &crate::notes::now_rfc3339(),
        },
    )
    .unwrap();
    w.h.app.manage(crate::agent_conversations::TurnRegistry::default());
    crate::agent_conversations::note_author_comment(&w.h.handle(), &comment);
    let (after, _) = w.refused("decide_prompt_changes", decide);
    assert!(after.contains("No proposal is open on this file"), "{after}");
    assert_ne!(before, after, "the comment of the external agent authorizes nothing");
}

// EXA-FR-CWNA: each tool that `conversation_tools` gives a turn on any target is
// in the external set. The dispatch adds the tools that start a part of a turn.
#[test]
fn an_external_agent_gets_each_tool_of_an_internal_one() {
    use crate::comments::{DiscussionTarget as T, FactorySurface};
    let w = World::new();
    let root = w.h.root();
    let roots = crate::agent_conversations::OwnedRoots::new(root.clone(), root);
    let surface = |surface| T::Factory { surface, subject: None };
    for target in [
        T::Draft { draft_id: "d".into() },
        T::Artifact { artifact_id: "a.md".into() },
        T::Change { stream_id: "s".into(), change: "c".into() },
        T::Map,
        surface(FactorySurface::Floor),
        surface(FactorySurface::Roadmap),
    ] {
        let origin = crate::agent_conversations::ConversationOrigin {
            discussion_id: String::new(),
            target,
            fragment_target: None,
        };
        let author = Participant::synthesis();
        let (app, roots) = (w.h.handle(), roots.borrowed());
        let mut of_turn =
            crate::agent_conversations::external_tools(&app, "", roots, &origin, &author);
        of_turn.extend(crate::agent_conversations::external_tools_ungated(
            &app, roots, &origin, &author,
        ));
        for tool in of_turn {
            let name = tool.name();
            assert!(super::tool_set::serves(name.as_str()), "{name:?} on {:?}", origin.target);
        }
    }
}

// EXA-FR-CWNA, MNT-FR-CKVS, MNT-FR-YJOJ: an external agent holds an item with no
// discussion, and the record names it as the cause.
#[test]
fn an_external_agent_takes_the_actions_of_the_maintainer() {
    use crate::factory::maintainer::{model::ActionCause, ops::list_actions};
    use crate::factory::orchestrator::{tests_fake::FakeEffects, tests_start_due::ready};
    let w = World::new();
    ready(&w.h, &FakeEffects::default());
    let hold = json!({ "item_id": "d1", "until": ["t1"], "reason": "Both change the API." });
    assert_eq!(w.call("hold_item", hold).expect("held")["done"], true);
    let (text, _) =
        w.refused("message_run", json!({ "run_id": "g9", "text": "Stop.", "mode": "interrupt" }));
    assert!(text.contains("No run has this id"), "{text}");
    let actions = list_actions(&w.h.handle(), None, None).unwrap();
    assert_eq!(actions.len(), 1);
    assert_eq!(actions[0].cause, ActionCause::External);
}

// EXA-FR-FQKG, EXA-FR-IFAM, CMS-FR-TGAL, XDT-FR-SUFD, XDT-FR-IECV, XDT-FR-PYXP,
// XDT-FR-YMRU, XDT-FR-DIOB, FOR-FR-QLXC: an external agent proposes a queue change on the
// Dashboard conversation, and reads there that it waits, and what the author decided.
#[test]
fn an_external_agent_proposes_and_reads_the_decision() {
    use crate::factory::orchestrator::{model::ProposalDecision, ops_control::decide_impl};
    let w = World::new();
    let floor = json!({ "kind": "factory", "surface": "floor" });
    let id = w.open(floor.clone(), Some("I look at the queue."));
    assert_eq!(w.open(floor.clone(), None), id, "the current discussion of the surface");
    let before = w.read(&id);
    let last = before.last().unwrap();
    assert_eq!((&last["author"], &last["author_kind"]), (&json!("claude"), &json!("agent")));
    assert_eq!(last["text"], "I look at the queue.");

    let steps = json!([{ "kind": "set_priority", "item_id": "t2", "priority": "high" }]);
    let propose = json!({ "discussion_id": id, "reason": "It is urgent.", "steps": steps });
    let proposed = w.call("propose_queue_change", propose.clone());
    assert_eq!(proposed.expect("a proposal")["proposed"], true);
    let new =
        w.call("read_discussion", json!({ "discussion_id": id, "after_comment_id": last["id"] }));
    let new = new.unwrap()["comments"].as_array().unwrap().clone();
    assert_eq!(new.len(), 1);
    let proposal = &new[0]["proposals"][0];
    assert_eq!(
        (&proposal["kind"], &proposal["state"]),
        (&json!("queue_change"), &json!("waiting"))
    );

    let decide = |decision| {
        let state = w.call("read_factory_state", json!({})).unwrap();
        let recorded = &state["queueProposals"][0];
        assert_eq!(recorded["agentId"], format!("external:{}", w.connection));
        decide_impl(
            &w.h.handle(),
            &crate::logging::BUFFER,
            &crate::factory::orchestrator::effects::LiveEffects,
            recorded["id"].as_str().unwrap(),
            decision,
            recorded["planRevision"].as_str().unwrap(),
        )
        .expect("the author decides");
        w.read(&id).last().unwrap()["proposals"][0]["state"].clone()
    };
    assert_eq!(decide(ProposalDecision::Reject), "rejected");
    w.call("propose_queue_change", propose).expect("a second proposal");
    assert_eq!(decide(ProposalDecision::Accept), "accepted");

    let listed = w.call("list_discussions", json!({ "target": floor })).unwrap();
    assert_eq!(listed["discussions"][0]["id"], id.as_str());
    assert_eq!(listed["discussions"][0]["comments"], w.read(&id).len());
}

// XDT-FR-YMRU, EXA-FR-MDRH, FTL-FR-ESQL: a start proposal starts nothing. It
// waits while its items are ready, and is closed after that.
#[test]
fn a_start_proposal_waits_while_its_items_are_ready() {
    use crate::factory::orchestrator::ops_control::get_state_impl;
    use crate::factory::orchestrator::ops_items::{
        approve_impl, link_change_request_impl, revoke_impl,
    };
    use crate::factory::orchestrator::tests_fake::FakeEffects;
    let w = World::new();
    let (app, log, fx) = (w.h.handle(), &crate::logging::BUFFER, FakeEffects::default());
    let change = crate::factory::hld::ChangeRequestRef::Openspec { change: "c-d1".into() };
    link_change_request_impl(&app, log, &fx, "d1", change).unwrap();
    let revision = get_state_impl(&app, log, &fx).unwrap().plan_revision;
    approve_impl(&app, log, &fx, "d1", &revision).unwrap();
    let id = w.open(json!({ "kind": "factory", "surface": "floor" }), None);
    let start = json!({ "discussion_id": id, "reason": "It is ready.", "item_ids": ["d1"] });
    w.call("propose_run_start", start).expect("a proposal");
    let state = || w.read(&id).last().unwrap()["proposals"][0].clone();
    assert_eq!((&state()["kind"], &state()["state"]), (&json!("run_start"), &json!("waiting")));
    let runs = |item: &str| {
        let state = w.call("read_factory_state", json!({})).unwrap();
        let items = state["items"].as_array().unwrap().clone();
        items.into_iter().find(|i| i["itemId"] == item).unwrap()
    };
    assert_eq!(runs("d1")["status"], "ready", "nothing started");
    revoke_impl(&app, log, &fx, "d1").unwrap();
    assert_eq!(state()["state"], "closed");
}

// EXA-FR-MDRH, EXA-FR-IFAM, FTL-FR-YNUZ: an external agent can pause new runs.
#[test]
fn an_external_agent_can_pause_new_runs() {
    let w = World::new();
    let id = w.open(json!({ "kind": "factory", "surface": "floor" }), None);
    let paused = w.call("pause_factory_runs", json!({ "discussion_id": id, "reason": "Wait." }));
    assert_eq!(paused.unwrap()["paused"], true);
    use crate::factory::maintainer::{model::ActionCause, ops::list_actions};
    let kept = list_actions(&w.h.handle(), None, None).unwrap();
    assert_eq!(kept.iter().map(|a| a.cause).collect::<Vec<_>>(), [ActionCause::External]);
    assert!(!w.call("read_factory_state", json!({})).unwrap()["paused"].is_null());
}

// XDT-FR-SUFD, XDT-FR-UZFQ, XDT-FR-AQNE, XDT-FR-WMED, EXA-FR-IFAM, EXA-FR-HCVY,
// EXA-FR-UBSE: each refusal says what makes the call succeed, and whether a
// further call can.
#[test]
fn a_wrong_call_says_what_to_do() {
    let w = World::new();
    let artifact = json!({ "kind": "artifact", "path": "stories/f1.md" });
    let file = w.open(artifact.clone(), Some("\nThe story of f1\n\nMore text."));
    let floor = w.open(json!({ "kind": "factory", "surface": "floor" }), None);
    let roadmap = w.open(json!({ "kind": "factory", "surface": "roadmap" }), None);
    let closed = w.open(artifact.clone(), Some("An old question."));
    let listed = |w: &World| {
        let listed = w.call("list_discussions", json!({ "target": artifact })).unwrap();
        let titles = listed["discussions"].as_array().unwrap().clone();
        titles.iter().map(|d| d["title"].as_str().unwrap().to_string()).collect::<Vec<_>>()
    };
    assert_eq!(listed(&w).len(), 2);
    let store = w.h.machine_store();
    let by = Participant::Human { login: "octo".into(), display_name: None, email: None };
    let now = crate::notes::now_rfc3339();
    let whole = crate::comments::ThreadRef::artifact_discussion("stories/f1.md");
    crate::comments::set_resolution_to(&store, whole, &closed, true, &by, &now).expect("resolved");
    assert_eq!(listed(&w), ["The story of f1"], "a resolved one is not listed");

    let edits = json!({ "path": "a.md", "rationale": "x", "edits": [] });
    let start = json!({ "reason": "Go.", "item_ids": ["t1"] });
    let with = |args: &Value, id: &str| {
        let mut args = args.clone();
        args["discussion_id"] = json!(id);
        args
    };
    let open = |target: Value| json!({ "target": target, "comment": "x" });
    for (name, arguments, expected, retryable) in [
        ("propose_change_edits", with(&edits, "nothing"), "No open discussion has this", true),
        ("propose_change_edits", edits.clone(), "No open discussion has this", true),
        ("propose_prompt_changes", with(&edits, &closed), "No open discussion has this", true),
        ("propose_change_edits", with(&edits, &floor), "in a discussion about a change", true),
        ("propose_new_change", with(&edits, &file), "in a discussion about a change", true),
        ("propose_queue_change", with(&edits, &file), "about a Factory surface", true),
        ("report_task_coverage", with(&edits, &file), "about a Factory surface", true),
        ("propose_run_start", with(&start, &roadmap), "the Factory surface `floor`", true),
        ("show_decisions", with(&start, &roadmap), "about the Factory surface `floor`.", true),
        ("decide_change_edits", with(&edits, &file), "in a discussion about a change", true),
        ("decide_prompt_changes", with(&edits, &floor), "in a discussion about a file", true),
        ("decide_openspec_change_edits", with(&edits, &file), "about an OpenSpec change", true),
        ("show_surface", with(&edits, &floor), "or the map", true),
        ("request_document_export", with(&edits, &floor), "or the map", true),
        ("list_openspec_specs", json!({}), "does not use OpenSpec now", false),
        (
            "read_discussion",
            json!({ "discussion_id": "nothing" }),
            "No discussion has this id",
            true,
        ),
        (
            "read_discussion",
            json!({ "discussion_id": file, "after_comment_id": "nothing" }),
            "no comment with this",
            true,
        ),
        ("post_comment", json!({ "discussion_id": closed, "text": "x" }), "it is resolved", true),
        ("post_comment", json!({ "discussion_id": file, "text": " " }), "blank or longer", true),
        (
            "post_comment",
            json!({ "discussion_id": file, "text": "x".repeat(20_001) }),
            "blank or longer",
            true,
        ),
        ("open_discussion", json!({ "target": artifact }), "blank or longer", true),
        (
            "open_discussion",
            open(json!({ "kind": "artifact", "path": "none.md" })),
            "no file at this",
            true,
        ),
        (
            "open_discussion",
            open(json!({ "kind": "artifact", "path": "../../etc/hosts" })),
            "no file at this",
            true,
        ),
        (
            "open_discussion",
            open(json!({ "kind": "change", "change_id": "none" })),
            "no change with this",
            true,
        ),
        ("open_discussion", open(json!({ "kind": "note", "note_id": "n" })), "about a note", true),
        (
            "open_discussion",
            json!({ "target": { "kind": "factory", "surface": "run" } }),
            "does not match the `surface`",
            true,
        ),
    ] {
        let (text, further) = w.refused(name, arguments.clone());
        assert!(text.contains(expected), "{name} {arguments}: {text}");
        assert_eq!(further, retryable, "{name} {arguments}");
    }
    // EXA-FR-UBSE: with no valid plan, the plan tools are not available.
    w.h.write(crate::factory::orchestrator::tests_fake::FLOW, "not a plan");
    for (name, arguments) in
        [("list_plan_issues", json!({})), ("propose_plan_changes", with(&edits, &floor))]
    {
        let (text, further) = w.refused(name, arguments);
        assert!(text.contains("The plan of this project is not available now"), "{name}: {text}");
        assert_eq!(further, false, "{name}");
    }
}

// XDT-FR-XMUW, AGC-FR-HIOA, FDS-FR-FZIK: a comment of an external agent, and a
// comment of the author that addresses one, start no turn.
#[test]
fn nothing_around_an_external_agent_starts_a_turn() {
    use crate::factory::discussions::routing::route_comment;
    let w = World::new();
    let floor = crate::comments::DiscussionTarget::Factory {
        surface: crate::comments::FactorySurface::Floor,
        subject: None,
    };
    let id = w.open(json!({ "kind": "factory", "surface": "floor" }), None);
    let count = || w.read(&id).len();
    let before = count();
    w.call("post_comment", json!({ "discussion_id": id, "text": "@all look" })).unwrap();
    assert_eq!(count(), before + 1);
    let store = w.h.machine_store();
    let say = |text: &str| {
        let thread = crate::comments::locate_discussion_of(&store, &floor, &id).unwrap();
        let by = Participant::Human { login: "octo".into(), display_name: None, email: None };
        let comment = crate::notes::new_note_id();
        let appended = crate::comments::append_agent_comment_with(
            &store,
            thread.log_ref(),
            &id,
            comment.clone(),
            text.into(),
            Vec::new(),
            crate::comments::Stamp { by: &by, at: &crate::notes::now_rfc3339() },
        )
        .unwrap();
        route_comment(&w.h.handle(), &appended, &comment);
    };
    // The project has no agent, so a comment that goes to the slot leaves the
    // notice of FDS-FR-YEGZ.
    say("@claude, propose it again.");
    assert_eq!(count(), before + 2, "addressed to the external agent");
    say("What do you think?");
    assert_eq!(count(), before + 4, "to the slot agent, and its notice");
    // The same for the answers to a question set, of which one names it.
    use crate::factory::discussions::routing::route_answers;
    let answer = |set: &str, n: usize, text: &str| {
        let thread = crate::comments::locate_discussion_of(&store, &floor, &id).unwrap();
        let by = Participant::Human { login: "octo".into(), display_name: None, email: None };
        crate::comments::append_agent_comment_with(
            &store,
            thread.log_ref(),
            &id,
            format!("{set}:0{n}-2a"),
            text.into(),
            Vec::new(),
            crate::comments::Stamp { by: &by, at: &crate::notes::now_rfc3339() },
        )
        .unwrap()
    };
    answer("s1", 1, "@claude you decide");
    let answered = answer("s1", 2, "one");
    route_answers(&w.h.handle(), &answered, "s1", "s1:02-2a");
    assert_eq!(count(), before + 6, "for the external agent alone");
    let answered = answer("s2", 1, "two");
    route_answers(&w.h.handle(), &answered, "s2", "s2:01-2a");
    assert_eq!(count(), before + 8, "to the slot agent, and its notice");
}

// EXA-FR-KDUH, EXA-FR-VFGQ: with the project closed the list stays and each call
// says what to do; the instructions name the project and the skill.
#[test]
fn a_closed_project_keeps_its_tools_and_refuses_their_calls() {
    let w = World::new();
    // The first list of this process is made while the project is closed.
    w.h.app.state::<crate::project::ProjectState>().clear_root();
    let listed = w.rpc("tools/list", json!({})).1;
    let count = READ.len() + xdt::NAMES.len() + ACT.len() + IN_DISCUSSION.len();
    assert_eq!(listed["result"]["tools"].as_array().unwrap().len(), count);
    let (refused, further) = w.refused("read_factory_state", json!({}));
    assert_eq!(further, true);
    assert!(refused.starts_with("Open the project "), "{refused}");
    let init = json!({ "protocolVersion": "2025-11-25", "capabilities": {},
                       "clientInfo": { "name": "test", "version": "1" } });
    let (_, reply) = w.rpc("initialize", init);
    let capabilities = &reply["result"]["capabilities"];
    assert!(capabilities["extensions"]["io.modelcontextprotocol/skills"].is_object());
    assert!(capabilities["resources"].is_object(), "AME-FR-OLKK");
    let instructions = reply["result"]["instructions"].as_str().unwrap();
    assert!(instructions.contains("`synthesis-factory`"));
    assert!(instructions.contains("compare the HLD with the specifications"));
    let name = w.h.dir.path().file_name().unwrap().to_str().unwrap();
    assert!(refused.contains(name) && instructions.contains(name));
}

// AME-FR-OLKK, AME-FR-VFTI, AME-FR-VHJG, AME-FR-AQXQ, AME-FR-VQOU, AME-FR-QADE,
// EXA-FR-SFWE: the skills of the application and of the project, with their
// files. A skill of a harness folder and one with no name are not served.
#[test]
fn a_connection_reads_the_skills_of_the_application_and_the_project() {
    let w = World::new();
    #[cfg(unix)]
    {
        let folder = w.h.dir.path().join(".synthesis/skills/house-style");
        w.h.write("private/secret.md", "Not for the skill.\n");
        let private = w.h.dir.path().join("private");
        std::os::unix::fs::symlink(private.join("secret.md"), folder.join("link.md")).unwrap();
        std::os::unix::fs::symlink(&private, folder.join("linked")).unwrap();
    }
    let (_, reply) = w.rpc("skills/list", json!({}));
    let skills = reply["result"]["skills"].as_array().unwrap().clone();
    let uris: Vec<&str> = skills.iter().map(|s| s["uri"].as_str().unwrap()).collect();
    let mut builtin = crate::skills::builtin::enumerate_builtin().0;
    // DSL-FR-YLQL: a surface skill is for a turn of the application.
    builtin.retain(|skill| skill.surface.is_none());
    for skill in &builtin {
        let uri = format!("skill://builtin/{}/SKILL.md", skill.name);
        assert!(uris.contains(&uri.as_str()), "{uri}");
    }
    assert!(uris.contains(&"skill://builtin/synthesis-factory/SKILL.md"));
    let own = "skill://synthesis/house-style/SKILL.md";
    assert_eq!(uris.len(), builtin.len() + 1, "{uris:?}");
    let skill = skills.iter().find(|s| s["uri"] == own).expect("the skill of the project");
    assert_eq!(skill["frontmatter"]["license"], "MIT", "the whole frontmatter");

    let (_, got) = w.rpc("skills/get", json!({ "uri": own }));
    assert_eq!(got["result"]["skill"], *skill);
    let files = skill["resources"].as_array().unwrap();
    let paths: Vec<&str> = files.iter().map(|f| f["uri"].as_str().unwrap()).collect();
    assert_eq!(paths, [own, "skill://synthesis/house-style/notes/a%20b.md"], "no link");
    for file in files {
        let (_, read) = w.rpc("resources/read", json!({ "uri": file["uri"] }));
        let text = read["result"]["contents"][0]["text"].as_str().unwrap();
        assert_eq!(file["size"], text.len());
        assert_eq!(file["digest"], rmcp::model::sha256_digest(text.as_bytes()));
    }
    for unknown in [
        "skill://synthesis/house-style/none.md",
        "skill://synthesis/house-style/link.md",
        "skill://synthesis/house-style/linked/secret.md",
        "skill://synthesis/house-style/../no-name/SKILL.md",
        "skill://claude/local/SKILL.md",
        "file:///etc/hosts",
    ] {
        let (_, read) = w.rpc("resources/read", json!({ "uri": unknown }));
        assert_eq!(read["error"]["code"], -32602, "{unknown}");
    }
    let listed = w.rpc("resources/list", json!({})).1;
    assert_eq!(listed["result"]["resources"].as_array().unwrap().len(), uris.len());
    // A harness with no skills extension has the tools.
    let named = w.call("list_skills", json!({})).unwrap().to_string();
    assert!(named.contains("house-style") && !named.contains("\"local\""), "{named}");
    let (text, _) = w.refused("load_skill", json!({ "name": "local" }));
    assert!(!text.contains("harness itself"));
}

// EXA-FR-BGPG, EXA-FR-LORZ, EXA-FR-RNRX, EXA-FR-JAJM, EXA-FR-KSTQ, EXA-FR-QSHG,
// GSS-FR-KIXN: a connection is stored with no token, belongs to its project, and
// loses its access when it is removed.
#[test]
fn a_connection_is_made_listed_and_removed() {
    let w = World::new();
    let store = w.store();
    let endpoint = agent_mcp_endpoint().unwrap();
    let id = project_id(&w.h);
    let agents = ["critic".to_string()];
    let refused = connections::create(&store, &endpoint, &id, &agents, "CLAUDE").err();
    assert_eq!(refused.as_deref(), Some("duplicate_name"));
    connections::create(&store, &endpoint, "/other", &agents, "claude").expect("another project");
    let saved = std::fs::read_to_string(w.settings.path().join("synthesis.toml")).unwrap();
    assert!(!saved.contains(&w.token), "no token is stored");

    connections::create(&store, &endpoint, &id, &agents, "a-second").unwrap();
    // A new start of the application reads the same connections.
    let again = GlobalSettingsStore::with_path(w.settings.path().join("synthesis.toml"));
    let listed = connections::list(&again, &id, Some(w.port)).unwrap();
    let names: Vec<&str> = listed.connections.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["claude", "a-second"], "of this project, in the order of creation");
    assert_eq!(listed.url, Some(format!("http://127.0.0.1:{}/mcp", w.port)));
    let stopped = connections::list(&again, &id, None).unwrap();
    assert_eq!((stopped.port_state, stopped.url), (PortState::Unavailable, None));
    assert_eq!((listed.port_state, listed.saved_port), (PortState::Ok, Some(w.port)));
    assert_eq!(
        connections::remove(&store, "/other", &w.connection).unwrap_err(),
        "unknown_connection"
    );
    assert_eq!(w.rpc("tools/list", json!({})).0, 200);
    connections::remove(&store, &id, &w.connection).unwrap();
    assert_eq!(w.rpc("tools/list", json!({})).0, 401);
}

// EXA-FR-VEGB, FSA-FR-29: a call reads files of the project alone, through a file
// session that ends with the call.
#[test]
fn a_read_has_a_file_session_of_its_own() {
    let w = World::new();
    let (_, reply) = w.rpc(
        "tools/call",
        json!({ "name": "read_file", "arguments": { "path": "stories/f1.md" } }),
    );
    let result = &reply["result"];
    assert_eq!(result["content"][0]["text"], "Given a story\n", "{reply}");
    assert!(result["structuredContent"].is_null(), "AME-FR-PTSI: a document is text");
    let outside = w.call("read_file", json!({ "path": "../secret" })).unwrap_err();
    assert!(outside.contains("outside this project"), "{outside}");
    assert_eq!(w.h.app.state::<crate::fs::FsAccessState>().agent_session_count(), 0);
}

// EXA-FR-GSGW: the endpoint runs from the start of the application where a
// connection exists.
#[test]
fn the_endpoint_starts_with_the_application_where_a_connection_exists() {
    let (_settings, store) = store_with_one_connection();
    let app = tauri::test::mock_app();
    app.manage(store);
    assert_eq!(agent_mcp::running_port(), None);
    super::install(app.handle());
    for _ in 0..4000 {
        if agent_mcp::running_port().is_some() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("the endpoint did not start");
}

// EXA-FR-WCES, EXA-FR-FBSF, XDT-FR-OODZ: the use of a connection is announced,
// and no record holds a token, its hash, a name, or a text.
#[test]
fn the_window_is_told_and_the_log_holds_no_content() {
    use tauri::Listener as _;
    let w = World::new();
    let (tell, told) = std::sync::mpsc::channel();
    w.h.app.listen_any(super::commands::CHANGED, move |_| {
        let _ = tell.send(());
    });
    let id =
        w.open(json!({ "kind": "artifact", "path": "stories/f1.md" }), Some("a private sentence"));
    w.read(&id);
    told.recv_timeout(std::time::Duration::from_secs(20)).expect("the use is announced");
    let everything = crate::logging::LogFilter::default();
    let page =
        crate::logging::BUFFER.query(&everything, None, crate::logging::BUFFER_CAPACITY).unwrap();
    let records = page.records;
    let log: Vec<String> =
        records.iter().map(|r| format!("{} {}", r.message, json!(r.fields))).collect();
    let log = log.join("\n");
    assert!(log.contains("open_discussion"), "the call is in the log");
    let hash = w.store().load_external_connections().unwrap().connections[0].token_sha256.clone();
    for private in
        [w.token.as_str(), hash.as_str(), "a private sentence", "\"claude\"", "stories/f1.md"]
    {
        assert!(!log.contains(private), "{private}");
    }
}

// EXA-FR-RLPK: the last use is stored at most one time each minute.
#[test]
fn the_last_use_is_stored_one_time_each_minute() {
    let (_settings, store) = store_with_one_connection();
    let record = || store.load_external_connections().unwrap().connections[0].clone();
    assert!(connections::note_used(&store, &record(), 1_000));
    assert!(!connections::note_used(&store, &record(), 1_059));
    assert!(connections::note_used(&store, &record(), 1_061));
    assert_eq!(record().last_used_at.as_deref(), Some("1970-01-01T00:17:41Z"));
}

/// A settings store with one connection of the project `/p`, and no endpoint.
fn store_with_one_connection() -> (TempDir, GlobalSettingsStore) {
    let settings = TempDir::new().unwrap();
    let store = GlobalSettingsStore::with_path(settings.path().join("synthesis.toml"));
    let record = connections::ConnectionRecord { project_id: "/p".into(), ..Default::default() };
    store
        .update_external_connections(|saved| {
            saved.connections.push(record);
            Ok::<_, String>(())
        })
        .unwrap()
        .unwrap();
    (settings, store)
}

// EXA-FR-DRNT, EXA-FR-HMHO, EXA-FR-DONE, EXA-FR-MDDV, AME-FR-UQMD: the endpoint takes the
// saved port, and another one where a program has it. No connection is made then,
// and the saved port stays until the author saves the new one.
#[test]
fn the_saved_port_is_used_again_or_reported_as_in_use() {
    let (_settings, store) = store_with_one_connection();
    let holder = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let taken = holder.local_addr().unwrap().port();
    connections::save_port(&store, taken).unwrap();
    agent_mcp::prefer_port(store.load_external_connections().unwrap().port);
    let endpoint = agent_mcp_endpoint().expect("it starts on another port");
    let port = endpoint.port();
    assert_ne!(port, taken);
    let refused = connections::create(&store, &endpoint, "/p", &[], "second").err();
    assert_eq!(refused.as_deref(), Some("port_in_use"));
    let listed = connections::list(&store, "/p", Some(port)).unwrap();
    assert_eq!((listed.port_state, listed.saved_port), (PortState::InUse, Some(taken)));
    connections::save_port(&store, port).unwrap();
    let listed = connections::list(&store, "/p", Some(port)).unwrap();
    assert_eq!((listed.port_state, listed.saved_port), (PortState::Ok, Some(port)));
}

// CMS-FR-TGAL, AGC-FR-HIOA: only the participant of a connection is external.
#[test]
fn only_a_connection_is_an_external_agent() {
    assert!(super::is_external(&super::participant("c1", "claude")));
    let agent = |id: &str| Participant::Agent {
        agent_id: id.into(),
        handle: "claude".into(),
        model: None,
        title: None,
    };
    assert!(!super::is_external(&agent("a1")));
    assert!(!super::is_external(&Participant::synthesis()));
}

mod isolation;
