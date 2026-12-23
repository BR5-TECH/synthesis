//! External connections against an open project, over the real MCP server
//! (`EXA-external-agent-connections.md`, `XDT-external-discussion-tools.md`,
//! AME-FR-OLKK to AME-FR-QADE).

use serde_json::{json, Value};
use tauri::Manager;
use tempfile::TempDir;

use super::connections::{self, PortState};
use super::tool_set::{IN_DISCUSSION, READ};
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
// set is exactly the stated one. No tool of it decides, approves, starts,
// resumes, merges, or sets a limit, and each propose tool asks for its
// discussion first.
#[test]
fn the_external_set_is_the_stated_one_and_decides_nothing() {
    let w = World::new();
    let (_, reply) = w.rpc("tools/list", json!({}));
    let tools = reply["result"]["tools"].as_array().unwrap();
    let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    let stated: Vec<&str> =
        READ.iter().chain(xdt::NAMES.iter()).chain(IN_DISCUSSION.iter()).copied().collect();
    assert_eq!(names, stated);
    for part in ["decide", "approve", "resume", "merge", "autonomy", "limit", "answer", "publish"] {
        assert!(names.iter().all(|name| !name.contains(part)), "{part}");
    }
    assert_eq!(names.iter().filter(|name| name.starts_with("start")).count(), 0);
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
    // A tool of a conversation turn that is not in the set is not reachable.
    for name in ["decide_change_edits", "measure_document", "ask_user_comment", "show_surface"] {
        assert!(w.call(name, json!({})).unwrap_err().contains("-32602"), "{name}");
    }
}

// EXA-FR-FQKG, EXA-FR-IFAM, CMS-FR-TGAL, XDT-FR-SUFD, XDT-FR-IECV, XDT-FR-PYXP,
// XDT-FR-YMRU, XDT-FR-DIOB: an external agent proposes a queue change on the
// Factory Floor, and reads there that it waits, and that the author decided.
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
    let proposed = w.call(
        "propose_queue_change",
        json!({ "discussion_id": id, "reason": "It is urgent.", "steps": steps }),
    );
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

    let state = w.call("read_factory_state", json!({})).unwrap();
    let recorded = &state["queueProposals"][0];
    assert_eq!(recorded["agentId"], format!("external:{}", w.connection));
    decide_impl(
        &w.h.handle(),
        &crate::logging::BUFFER,
        &crate::factory::orchestrator::effects::LiveEffects,
        recorded["id"].as_str().unwrap(),
        ProposalDecision::Reject,
        recorded["planRevision"].as_str().unwrap(),
    )
    .expect("the author decides");
    assert_eq!(w.read(&id).last().unwrap()["proposals"], json!([]), "decided, so it is gone");

    let listed = w.call("list_discussions", json!({ "target": floor })).unwrap();
    assert_eq!(listed["discussions"][0]["id"], id.as_str());
    assert_eq!(listed["discussions"][0]["comments"], w.read(&id).len());
}

// EXA-FR-MDRH, EXA-FR-IFAM, FTL-FR-YNUZ: an external agent can pause new runs.
#[test]
fn an_external_agent_can_pause_new_runs() {
    let w = World::new();
    let id = w.open(json!({ "kind": "factory", "surface": "floor" }), None);
    let paused = w.call("pause_factory_runs", json!({ "discussion_id": id, "reason": "Wait." }));
    assert_eq!(paused.unwrap()["paused"], true);
    assert!(!w.call("read_factory_state", json!({})).unwrap()["paused"].is_null());
}

// XDT-FR-SUFD, XDT-FR-UZFQ, XDT-FR-AQNE, XDT-FR-XMUW, XDT-FR-WMED, EXA-FR-HCVY,
// EXA-FR-UBSE: the refusals say what makes the call succeed, and a comment that
// names an agent starts no turn.
#[test]
fn a_wrong_call_says_what_to_do() {
    let w = World::new();
    let artifact = json!({ "kind": "artifact", "path": "stories/f1.md" });
    let file = w.open(artifact.clone(), Some("\nThe story of f1\n\nMore text."));
    let floor = w.open(json!({ "kind": "factory", "surface": "floor" }), None);
    let post = w.call("post_comment", json!({ "discussion_id": file, "text": "@critic look" }));
    assert!(post.unwrap()["comment_id"].is_string());
    let listed = w.call("list_discussions", json!({ "target": artifact })).unwrap();
    assert_eq!(listed["discussions"][0]["title"], "The story of f1");
    let edits = json!({ "path": "a.md", "rationale": "x", "edits": [] });
    let with = |id: &str| {
        let mut args = edits.clone();
        args["discussion_id"] = json!(id);
        args
    };
    for (name, arguments, expected) in [
        ("propose_change_edits", with("nothing"), "No open discussion has this"),
        ("propose_change_edits", edits.clone(), "No open discussion has this"),
        ("propose_change_edits", with(&floor), "in a discussion about a change"),
        ("propose_new_change", with(&file), "in a discussion about a change"),
        ("propose_queue_change", with(&file), "in a discussion about a Factory surface"),
        ("list_openspec_specs", json!({}), "does not use OpenSpec now"),
        ("read_discussion", json!({ "discussion_id": "nothing" }), "No discussion has this id"),
        (
            "read_discussion",
            json!({ "discussion_id": file, "after_comment_id": "nothing" }),
            "no comment with this",
        ),
        ("post_comment", json!({ "discussion_id": file, "text": " " }), "blank or longer"),
        (
            "post_comment",
            json!({ "discussion_id": file, "text": "x".repeat(20_001) }),
            "blank or longer",
        ),
        ("open_discussion", json!({ "target": artifact }), "blank or longer"),
        (
            "open_discussion",
            json!({ "target": { "kind": "artifact", "path": "none.md" }, "comment": "x" }),
            "no file at this",
        ),
        (
            "open_discussion",
            json!({ "target": { "kind": "change", "change_id": "none" }, "comment": "x" }),
            "no change with this",
        ),
        (
            "open_discussion",
            json!({ "target": { "kind": "factory", "surface": "run" } }),
            "does not match the `surface`",
        ),
    ] {
        let refused = w.call(name, arguments.clone()).unwrap_err();
        assert!(refused.contains(expected), "{name} {arguments}: {refused}");
    }
}

// EXA-FR-KDUH, EXA-FR-VFGQ: with the project closed the list stays and each call
// says what to do; the instructions name the project and the skill.
#[test]
fn a_closed_project_keeps_its_tools_and_refuses_their_calls() {
    let w = World::new();
    let open = w.rpc("tools/list", json!({})).1;
    w.h.app.state::<crate::project::ProjectState>().clear_root();
    assert_eq!(w.rpc("tools/list", json!({})).1, open);
    let refused = w.call("read_factory_state", json!({})).unwrap_err();
    assert!(refused.starts_with("Open the project "), "{refused}");
    let init = json!({ "protocolVersion": "2025-11-25", "capabilities": {},
                       "clientInfo": { "name": "test", "version": "1" } });
    let (_, reply) = w.rpc("initialize", init);
    let instructions = reply["result"]["instructions"].as_str().unwrap();
    assert!(instructions.contains("`synthesis-factory`"));
    let name = w.h.dir.path().file_name().unwrap().to_str().unwrap();
    assert!(refused.contains(name) && instructions.contains(name));
}

// AME-FR-OLKK, AME-FR-VFTI, AME-FR-VHJG, AME-FR-AQXQ, AME-FR-VQOU, AME-FR-QADE,
// EXA-FR-SFWE: the skills of the application and of the project, with their
// files. A skill of a harness folder and one with no name are not served.
#[test]
fn a_connection_reads_the_skills_of_the_application_and_the_project() {
    let w = World::new();
    let (_, reply) = w.rpc("skills/list", json!({}));
    let skills = reply["result"]["skills"].as_array().unwrap().clone();
    let uris: Vec<&str> = skills.iter().map(|s| s["uri"].as_str().unwrap()).collect();
    let builtin = crate::skills::builtin::enumerate_builtin().0;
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
    assert_eq!(files[1]["uri"], "skill://synthesis/house-style/notes/a%20b.md");
    for file in files {
        let (_, read) = w.rpc("resources/read", json!({ "uri": file["uri"] }));
        let text = read["result"]["contents"][0]["text"].as_str().unwrap();
        assert_eq!(file["size"], text.len());
        assert_eq!(file["digest"], rmcp::model::sha256_digest(text.as_bytes()));
    }
    for unknown in [
        "skill://synthesis/house-style/none.md",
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
    let long = "x".repeat(41);
    for (name, expected) in [
        ("", "invalid_name"),
        ("two words", "invalid_name"),
        (long.as_str(), "invalid_name"),
        ("CLAUDE", "duplicate_name"),
        ("Critic", "duplicate_name"),
    ] {
        let refused = connections::create(&store, &endpoint, &id, &agents, name).err();
        assert_eq!(refused.as_deref(), Some(expected), "{name}");
    }
    connections::create(&store, &endpoint, "/other", &agents, "claude").expect("another project");
    let saved = std::fs::read_to_string(w.settings.path().join("synthesis.toml")).unwrap();
    assert!(!saved.contains(&w.token), "no token is stored");

    let listed = connections::list(&store, &id, Some(w.port)).unwrap();
    assert_eq!(listed.connections.len(), 1);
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
    let settings = TempDir::new().unwrap();
    let app = tauri::test::mock_app();
    let store = GlobalSettingsStore::with_path(settings.path().join("synthesis.toml"));
    store
        .update_external_connections(|saved| {
            saved.connections.push(connections::ConnectionRecord::default());
            Ok::<_, String>(())
        })
        .unwrap()
        .unwrap();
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

// EXA-FR-WCES, EXA-FR-FBSF, XDT-FR-OODZ: a use and a change of a connection are
// announced, and no record holds a token, a name, or a text.
#[test]
fn the_window_is_told_and_the_log_holds_no_content() {
    use tauri::Listener as _;
    let w = World::new();
    let told = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let count = std::sync::Arc::clone(&told);
    w.h.app.listen_any(super::commands::CHANGED, move |_| {
        count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    });
    let id =
        w.open(json!({ "kind": "artifact", "path": "stories/f1.md" }), Some("a private sentence"));
    w.read(&id);
    assert_eq!(told.load(std::sync::atomic::Ordering::SeqCst), 1, "one store in a minute");
    super::commands::announce(&w.h.handle(), "external connection removed", &w.connection);
    assert_eq!(told.load(std::sync::atomic::Ordering::SeqCst), 2);
    let everything = crate::logging::LogFilter::default();
    let page =
        crate::logging::BUFFER.query(&everything, None, crate::logging::BUFFER_CAPACITY).unwrap();
    let records = page.records;
    let log: Vec<String> =
        records.iter().map(|r| format!("{} {}", r.message, json!(r.fields))).collect();
    let log = log.join("\n");
    assert!(log.contains("open_discussion") && log.contains(&w.connection));
    for private in [w.token.as_str(), "a private sentence", "\"claude\"", "stories/f1.md"] {
        assert!(!log.contains(private), "{private}");
    }
}

// EXA-FR-RLPK: the last use is stored at most one time each minute.
#[test]
fn the_last_use_is_stored_one_time_each_minute() {
    let w = World::new();
    let store = w.store();
    let record = || store.load_external_connections().unwrap().connections[0].clone();
    assert!(connections::note_used(&store, &record(), 1_000));
    assert!(!connections::note_used(&store, &record(), 1_059));
    assert!(connections::note_used(&store, &record(), 1_061));
    assert_eq!(record().last_used_at.as_deref(), Some("1970-01-01T00:17:41Z"));
}

// EXA-FR-DRNT, EXA-FR-HMHO, EXA-FR-DONE, AME-FR-UQMD: the endpoint takes the
// saved port, and another one where a program has it. The saved port stays until
// the author saves the new one.
#[test]
fn the_saved_port_is_used_again_or_reported_as_in_use() {
    let settings = TempDir::new().unwrap();
    let store = GlobalSettingsStore::with_path(settings.path().join("synthesis.toml"));
    let holder = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let taken = holder.local_addr().unwrap().port();
    connections::save_port(&store, taken).unwrap();
    agent_mcp::prefer_port(store.load_external_connections().unwrap().port);
    let port = agent_mcp_endpoint().expect("it starts on another port").port();
    assert_ne!(port, taken);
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
