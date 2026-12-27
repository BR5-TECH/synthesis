//! External connections against an open project, over the real MCP server
//! (`EXA-external-agent-connections.md`, `ITL-intake-tools.md`, AME-FR-OLKK to
//! AME-FR-QADE).

use std::sync::Arc;

use serde_json::{json, Value};
use tauri::Manager;
use tempfile::TempDir;

use super::connections::{self, PortState};
use crate::agent_mcp::{self, agent_mcp_endpoint};
use crate::comments::Participant;
use crate::delivery::github::tests::fake::Harness;
use crate::factory::intake::turns::{Turns, TurnsSeam};
use crate::factory::orchestrator::tests_fake::flow_harness;
use crate::global_settings::GlobalSettingsStore;

/// Turns that start and stay in work.
struct NoAgent;

impl Turns<tauri::test::MockRuntime> for NoAgent {
    fn runs_in(&self, _: &tauri::AppHandle<tauri::test::MockRuntime>, _: &str) -> bool {
        false
    }

    fn ended(
        &self,
        _: &tauri::AppHandle<tauri::test::MockRuntime>,
        _: &str,
    ) -> Option<Option<String>> {
        None
    }

    fn start(
        &self,
        _: &tauri::AppHandle<tauri::test::MockRuntime>,
        _: &crate::comments::Discussion,
        _: &str,
    ) -> Result<String, String> {
        Ok("t1".into())
    }
}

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
        let settings = TempDir::new().unwrap();
        h.app.manage(GlobalSettingsStore::with_path(settings.path().join("synthesis.toml")));
        h.app.manage(TurnsSeam::<tauri::test::MockRuntime>(Arc::new(NoAgent)));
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
}

// EXA-FR-TXIH, EXA-FR-MDRH, FTL-FR-VLYJ, ITL-FR-ELJJ, AME-FR-ZOQN, TLC-FR-UBBX: the
// set is exactly the one of the contract surface. The names stand here as text, so
// a name that is added to the code alone fails. A tool of a conversation turn does
// not exist for a connection.
#[test]
fn a_connection_has_the_intake_tools_and_the_brief() {
    let w = World::new();
    let (_, reply) = w.rpc("tools/list", json!({}));
    let tools = reply["result"]["tools"].as_array().unwrap();
    let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(
        names,
        ["submit_request", "read_requests", "reply_to_request", "read_factory_brief"]
    );
    for tool in tools {
        let name = tool["name"].as_str().unwrap();
        assert_eq!(tool["annotations"]["readOnlyHint"], name.starts_with("read_"), "{name}");
        assert_eq!(tool["annotations"]["destructiveHint"], false, "{name}");
        assert_eq!(tool["inputSchema"]["type"], "object", "{name}");
    }
    for name in ["propose_plan_changes", "read_file", "pause_factory_runs", "recall"] {
        assert!(w.call(name, json!({})).unwrap_err().contains("-32602"), "{name}");
    }
    assert!(w.call("read_factory_brief", json!({})).is_ok());
}

// ITL-FR-LAWL, ITL-FR-PZMN, ITL-FR-KALX, ITL-FR-WATH, ITL-FR-LMEL, ITL-FR-CWIJ,
// EXA-FR-FQKG, CMS-FR-TGAL: a request over the server, in the name of its
// connection. Each refusal says what to do. The rules of the intake have their
// tests in `factory::intake`.
#[test]
fn an_external_agent_sends_a_request_and_reads_it() {
    let w = World::new();
    let wish = json!({ "title": "Send one alert", "text": "An alert comes two times." });
    let sent = w.call("submit_request", wish).expect("a request");
    assert_eq!(sent["state"], "in_work");
    assert!(sent["next"].as_str().unwrap().contains("read_requests"));
    let id = sent["request_id"].clone();
    let listed = w.call("read_requests", json!({})).unwrap();
    assert_eq!(listed["requests"][0]["id"], id);
    assert_eq!(listed["requests"][0]["from"], "claude");
    let read = w.call("read_requests", json!({ "request_id": id, "wait_seconds": 0 })).unwrap();
    assert_eq!(read["request"]["source"]["connection_id"], w.connection);
    assert_eq!(read["request"]["text"], "An alert comes two times.");

    let answers = json!([{ "question": 1, "option": 1 }]);
    for (name, arguments, says) in [
        ("submit_request", json!({ "title": " ", "text": "x" }), "at most 200 characters"),
        ("read_requests", json!({ "request_id": "none" }), "No request has this"),
        ("reply_to_request", json!({ "request_id": id }), "and not both"),
        (
            "reply_to_request",
            json!({ "request_id": id, "answers": answers, "message": "x" }),
            "and not both",
        ),
        (
            "reply_to_request",
            json!({ "request_id": id, "answers": answers }),
            "Read the request again",
        ),
    ] {
        let (text, further) = w.refused(name, arguments);
        assert!(text.contains(says), "{name}: {text}");
        assert_eq!(further, true, "{name}");
    }
    let more = json!({ "request_id": id, "message": "Only for email." });
    assert_eq!(w.call("reply_to_request", more).unwrap()["state"], "in_work");
}

// EXA-FR-KDUH, EXA-FR-VFGQ: with the project closed the list stays and each call
// says what to do; the instructions name the project and the skill.
#[test]
fn a_closed_project_keeps_its_tools_and_refuses_their_calls() {
    let w = World::new();
    // The first list of this process is made while the project is closed.
    w.h.app.state::<crate::project::ProjectState>().clear_root();
    let listed = w.rpc("tools/list", json!({})).1;
    assert_eq!(listed["result"]["tools"].as_array().unwrap().len(), 4);
    let (refused, further) = w.refused("read_factory_brief", json!({}));
    assert_eq!(further, true);
    assert!(refused.starts_with("Open the project "), "{refused}");
    let init = json!({ "protocolVersion": "2025-11-25", "capabilities": {},
                       "clientInfo": { "name": "test", "version": "1" } });
    let (_, reply) = w.rpc("initialize", init);
    let capabilities = &reply["result"]["capabilities"];
    assert!(capabilities["extensions"]["io.modelcontextprotocol/skills"].is_object());
    assert!(capabilities["resources"].is_object(), "AME-FR-OLKK");
    let instructions = reply["result"]["instructions"].as_str().unwrap();
    assert!(instructions.contains("`synthesis-intake`"));
    for says in
        ["do not build it yourself", "do not answer for your user", "waits for the Go, stop"]
    {
        assert!(instructions.contains(says), "{says}");
    }
    let name = w.h.dir.path().file_name().unwrap().to_str().unwrap();
    assert!(refused.contains(name) && instructions.contains(name));
}

// AME-FR-OLKK, AME-FR-VFTI, AME-FR-VHJG, AME-FR-AQXQ, AME-FR-QADE, EXA-FR-UGCT,
// DSL-FR-ACFU: a connection reads the one skill of the intake, with its files. No
// other skill of the application or of the project is served.
#[test]
fn a_connection_reads_the_skill_of_the_intake_alone() {
    let w = World::new();
    w.h.write(
        ".synthesis/skills/house-style/SKILL.md",
        "---\nname: house-style\ndescription: The style of the project.\n---\n\nWrite short.\n",
    );
    let own = "skill://builtin/synthesis-intake/SKILL.md";
    let (_, reply) = w.rpc("skills/list", json!({}));
    let skills = reply["result"]["skills"].as_array().unwrap().clone();
    assert_eq!(skills.len(), 1);
    assert_eq!(skills[0]["uri"], own);
    assert_eq!(skills[0]["frontmatter"]["name"], "synthesis-intake");
    let (_, got) = w.rpc("skills/get", json!({ "uri": own }));
    assert_eq!(got["result"]["skill"], skills[0]);
    let file = &skills[0]["resources"][0];
    let (_, read) = w.rpc("resources/read", json!({ "uri": file["uri"] }));
    let text = read["result"]["contents"][0]["text"].as_str().unwrap();
    assert_eq!(file["size"], text.len());
    assert_eq!(file["digest"], rmcp::model::sha256_digest(text.as_bytes()));
    // The skill names each tool that a connection has, and no other tool.
    for name in ["submit_request", "read_requests", "reply_to_request", "read_factory_brief"] {
        assert!(text.contains(&format!("`{name}`")), "{name}");
    }
    for unknown in [
        "skill://builtin/synthesis-intake/none.md",
        "skill://builtin/synthesis-intake/../gap-analysis/SKILL.md",
        "skill://builtin/gap-analysis/SKILL.md",
        "skill://synthesis/house-style/SKILL.md",
        "file:///etc/hosts",
    ] {
        let (_, read) = w.rpc("resources/read", json!({ "uri": unknown }));
        assert_eq!(read["error"]["code"], -32602, "{unknown}");
    }
    let listed = w.rpc("resources/list", json!({})).1;
    assert_eq!(listed["result"]["resources"].as_array().unwrap().len(), 1);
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

// EXA-FR-WCES, EXA-FR-FBSF, ITL-FR-UTPQ, FIN-FR-WHXM: the use of a connection is announced,
// and no record holds a token, its hash, a name, or a text.
#[test]
fn the_window_is_told_and_the_log_holds_no_content() {
    use tauri::Listener as _;
    let w = World::new();
    let (tell, told) = std::sync::mpsc::channel();
    w.h.app.listen_any(super::commands::CHANGED, move |_| {
        let _ = tell.send(());
    });
    w.call(
        "submit_request",
        json!({
            "title": "zq-title-7", "text": "zq-text-7", "links": ["https://zq-link-7.example"],
        }),
    )
    .expect("a request");
    w.refused("submit_request", json!({ "title": " ", "text": "zq-refused-7" }));
    let id = w.call("read_requests", json!({})).unwrap()["requests"][0]["id"].clone();
    w.call("reply_to_request", json!({ "request_id": id, "message": "zq-reply-7" })).unwrap();
    told.recv_timeout(std::time::Duration::from_secs(20)).expect("the use is announced");
    let everything = crate::logging::LogFilter::default();
    let page =
        crate::logging::BUFFER.query(&everything, None, crate::logging::BUFFER_CAPACITY).unwrap();
    let records = page.records;
    let log: Vec<String> =
        records.iter().map(|r| format!("{} {}", r.message, json!(r.fields))).collect();
    let log = log.join("\n");
    assert!(log.contains("submit_request"), "the call is in the log");
    let hash = w.store().load_external_connections().unwrap().connections[0].token_sha256.clone();
    for private in [w.token.as_str(), hash.as_str(), "\"claude\"", "zq-"] {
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
