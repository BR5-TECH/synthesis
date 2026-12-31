//! Turns of remote agents (`../../../../specifications/core/RAC-remote-agent-conversations.md`)
//! against a test agent that speaks AG-UI 1.0 and 1.1 on a loopback address.

use std::collections::VecDeque;

use serde_json::{json, Value};

use super::agent_groups::{dispatch_group, proposal_args, switch, text_reply, RoutedSeam};
use super::asking_author::folded_discussion;
use super::stable_prefix::{remember, with_memory};
use super::*;
use crate::remote_agents::conversation::{ConversationSetting, Level};
use crate::remote_agents::tests::server::{MockServer, Reply};
use crate::remote_agents::tests::world::Secrets;
use crate::remote_agents::RemoteAgents;

const VERSIONS: [&str; 2] = ["1.0", "1.1"];
const SCHEMA: &str = include_str!("../testdata/ag-ui-1.0.schema.json");

/// How the test agent answers one request.
#[derive(Clone)]
enum Answer {
    Events(Vec<Value>),
    Status(u16),
    Hangup,
    Silent,
    /// These events, after a change that comes while the run is open.
    After(Arc<dyn Fn() + Send + Sync>, Vec<Value>),
}

/// A test agent. Each run takes the next answer, and the last one repeats.
struct TestAgent {
    server: MockServer,
    answers: Arc<Mutex<VecDeque<Answer>>>,
}

impl TestAgent {
    fn start(version: &'static str) -> Self {
        let answers: Arc<Mutex<VecDeque<Answer>>> = Arc::default();
        let next = answers.clone();
        let server = MockServer::start(move |base, request| {
            if request.path == "/.well-known/agent-card.json" {
                return Reply::Json(card(base, version));
            }
            if request.path != "/agui" {
                return Reply::Status(404);
            }
            let mut queue = next.lock().unwrap();
            let answer = match queue.len() {
                0 => Answer::Status(500),
                1 => queue[0].clone(),
                _ => queue.pop_front().unwrap(),
            };
            match answer {
                Answer::Events(events) => Reply::Events(events),
                Answer::Status(status) => Reply::Status(status),
                Answer::Hangup => Reply::Hangup,
                Answer::Silent => Reply::Silent,
                Answer::After(change, events) => {
                    change();
                    Reply::Events(events)
                }
            }
        });
        Self { server, answers }
    }

    fn answer(&self, answers: impl IntoIterator<Item = Answer>) {
        *self.answers.lock().unwrap() = answers.into_iter().collect();
    }

    /// The bodies of the runs that came, each checked against the protocol.
    fn runs(&self) -> Vec<Value> {
        let schema: Value = serde_json::from_str(SCHEMA).unwrap();
        let input = json!({ "$ref": "#/$defs/RunAgentInput", "$defs": schema["$defs"] });
        let validator = jsonschema::validator_for(&input).expect("the schema");
        let runs: Vec<Value> = self
            .server
            .requests()
            .into_iter()
            .filter(|r| r.path == "/agui")
            .map(|r| r.body)
            .collect();
        for run in &runs {
            let faults: Vec<String> = validator.iter_errors(run).map(|e| e.to_string()).collect();
            assert_eq!(faults, Vec::<String>::new(), "{run}");
        }
        runs
    }
}

fn card(base: &str, version: &str) -> Value {
    json!({
        "name": "Analyst",
        "description": "Analyses.",
        "supportedInterfaces": [
            { "url": format!("{base}/agui"), "protocolBinding": "AG-UI",
              "protocolVersion": version },
        ],
        "capabilities": {},
        "defaultInputModes": ["text/plain"],
        "defaultOutputModes": ["text/plain"],
        "skills": [{ "id": "one", "name": "One", "description": "One." }],
    })
}

/// A whole run of these events.
fn run(events: Vec<Value>) -> Answer {
    ended(events, json!({ "type": "success" }))
}

fn ended(events: Vec<Value>, outcome: Value) -> Answer {
    let mut all = vec![json!({ "type": "RUN_STARTED", "threadId": "t", "runId": "r" })];
    all.extend(events);
    all.push(json!({ "type": "RUN_FINISHED", "threadId": "t", "runId": "r", "outcome": outcome }));
    Answer::Events(all)
}

fn text(delta: &str) -> Vec<Value> {
    vec![
        json!({ "type": "TEXT_MESSAGE_START", "messageId": "m", "role": "assistant" }),
        json!({ "type": "TEXT_MESSAGE_CONTENT", "messageId": "m", "delta": delta }),
        json!({ "type": "TEXT_MESSAGE_END", "messageId": "m" }),
    ]
}

fn call(id: &str, name: &str, arguments: Value) -> Vec<Value> {
    vec![
        json!({ "type": "TOOL_CALL_START", "toolCallId": id, "toolCallName": name }),
        json!({ "type": "TOOL_CALL_ARGS", "toolCallId": id, "delta": arguments.to_string() }),
        json!({ "type": "TOOL_CALL_END", "toolCallId": id }),
    ]
}

/// What only AG-UI 1.1 adds, which a turn ignores.
fn later_parts(version: &str) -> Vec<Value> {
    if version == "1.0" {
        return Vec::new();
    }
    vec![
        json!({ "type": "REASONING_ENCRYPTED_VALUE", "subtype": "message", "entityId": "m",
            "encryptedValue": "x", "encryptedValueType": "opaque" }),
        json!({ "type": "TOOL_CALL_RESULT", "messageId": "r", "toolCallId": "none",
            "content": "", "error": "failed" }),
    ]
}

/// A git project with the test agent turned on as `@sage` at `level`.
fn connect(h: &Harness, agent: &TestAgent, level: Level) -> String {
    git2::Repository::init(h.root.path()).expect("a repository");
    h.mount();
    let project = h.app.state::<ProjectState>();
    project.set_root(h.root.path().to_path_buf());
    project.set_anchor(PROJECT_KEY.to_string());
    let secrets: Arc<Secrets> = Arc::default();
    h.app.manage(RemoteAgents::new(Arc::new(move |_| secrets.clone())));
    let context = crate::remote_agents::commands::context(h.app.handle()).expect("a project");
    let id = context.add(&agent.server.url, None).expect("an address");
    context.read(&id).expect("a card");
    let setting = ConversationSetting {
        card_key: "Analyst".into(),
        enabled: true,
        nickname: "sage".into(),
        title: "Analyst".into(),
        level,
    };
    context.set_conversation(&id, setting, &[]).expect("turned on");
    id
}

/// Call `@sage` on the last comment of `thread`, and wait for the turn.
fn call_sage(h: &Harness, thread: &Discussion) -> AgentTurn {
    let comment = &thread.comments.last().expect("a comment").id;
    let turn = h.dispatch("sage", ConversationOrigin::of(thread), comment).expect("a turn");
    h.join_turns();
    wait_for_terminal(h, &turn.id)
}

fn reply(h: &Harness, task_id: &str, thread: &Discussion, body: &str) -> Discussion {
    crate::comments::add_comment_to(
        &h.root(),
        crate::comments::ThreadRef::discussion(task_id),
        &thread.id,
        body.to_string(),
        Vec::new(),
        Vec::new(),
        crate::comments::Stamp { by: &human("ada"), at: "2099-01-01T00:00:00Z" },
    )
    .expect("reply")
}

/// The comments of agents: their handle and their visible text.
fn answers(discussion: &Discussion) -> Vec<(String, String)> {
    discussion
        .comments
        .iter()
        .filter_map(|c| match &c.author {
            Participant::Agent { handle, .. } => {
                Some((handle.clone(), crate::comments::visible_body(&c.body).trim().to_string()))
            }
            _ => None,
        })
        .collect()
}

/// The content of each message of `role` in one run.
fn messages<'a>(run: &'a Value, role: &str) -> Vec<&'a str> {
    let messages = run["messages"].as_array().expect("messages");
    let of_role = messages.iter().filter(|m| m["role"] == role);
    of_role.filter_map(|m| m["content"].as_str()).collect()
}

fn tools(run: &Value) -> Vec<&str> {
    let tools = run["tools"].as_array().expect("tools");
    tools.iter().filter_map(|t| t["name"].as_str()).collect()
}

// RAC-FR-WXWX, RAC-FR-RJDN, RAC-FR-BWNL, RAC-FR-MXOZ, RAC-FR-KGGG,
// RAC-FR-ERQI, LVT-FR-CYTT: a call by name streams an answer of a remote agent
// into the discussion.
#[test]
fn a_remote_agent_streams_its_answer() {
    for version in VERSIONS {
        let agent = TestAgent::start(version);
        let mut events = vec![
            json!({ "type": "STEP_STARTED", "stepName": "reading" }),
            json!({ "type": "REASONING_MESSAGE_CONTENT", "messageId": "r", "delta": "Think." }),
        ];
        events.extend(later_parts(version));
        events.extend(text("It is **one** spec. <spoken>One spec.</spoken>"));
        agent.answer([run(events)]);
        let (h, _author) = with_memory(Harness::scripted(Vec::new()));
        let id = connect(&h, &agent, Level::Talk);
        remember(&h, "MEMORY-ENTRY");
        let context = crate::remote_agents::commands::context(h.app.handle()).unwrap();
        context.set_token(&id, "secret-token").expect("a token");
        let live = Arc::<Mutex<String>>::default();
        let kept = live.clone();
        h.app.listen(LIVE_TEXT, move |event| kept.lock().unwrap().push_str(event.payload()));
        let (task_id, thread) = seed_discussion(&h, &["@sage is this one spec?"]);

        let turn = call_sage(&h, &thread);
        assert_eq!(turn.state, AgentTurnState::Delivered, "{version}: {:?}", turn.failure);
        let folded = folded_discussion(&h, &task_id, &thread.id);
        assert_eq!(answers(&folded), [("sage".to_string(), "It is **one** spec.".to_string())]);
        let author = &folded.comments.last().unwrap().author;
        assert!(
            matches!(author, Participant::Agent { agent_id, model: None, .. }
                if agent_id.starts_with("remote:")),
            "{author:?}"
        );
        deliver_queued_events(&h);
        let live = live.lock().unwrap().clone();
        for part in
            ["It is **one**", "REASONING_MESSAGE_CONTENT", "Think.", "remote-activity", "reading"]
        {
            assert!(live.contains(part), "{version}: {part}");
        }

        let runs = agent.runs();
        assert_eq!(runs.len(), 1, "no repeat for a missing spoken part");
        assert_eq!(runs[0]["protocolVersion"], version);
        assert_eq!(
            tools(&runs[0]),
            ["ask_user_comment", "show_surface", "ask_discussion_questions"]
        );
        assert!(messages(&runs[0], "system")[0].contains("`talk`"));
        assert!(messages(&runs[0], "user")[0].contains("is this one spec?"));
        // RAC-FR-JOBY: no memory goes to the agent.
        assert!(!runs[0].to_string().contains("MEMORY-ENTRY"), "{}", runs[0]);
        // RAC-FR-TNJV: the token goes with the run.
        let sent = agent.server.requests().into_iter().find(|r| r.path == "/agui").unwrap();
        assert_eq!(sent.authorization.as_deref(), Some("Bearer secret-token"));
    }
}

// RAC-FR-KNCT, RAC-FR-NFFS: a question ends the turn, and the answer of the
// author goes back as the resume of the interrupt. A panel is shown.
#[test]
fn a_remote_agent_asks_a_question_and_shows_a_panel() {
    for version in VERSIONS {
        let agent = TestAgent::start(version);
        let interrupt = json!({ "type": "interrupt", "interrupts": [
            { "id": "i1", "reason": "input_required", "message": "Which part?" },
        ] });
        let surface = json!({ "a2ui_operations": [{ "version": "1.0", "createSurface": {
            "surfaceId": "s", "catalogId": crate::agent_surfaces::CATALOG_ID,
            "components": [{ "id": "root", "component": "Document", "title": "Report",
                "source": "Two parts." }],
        } }] });
        let panel = vec![json!({ "type": "ACTIVITY_SNAPSHOT", "messageId": "a",
            "activityType": "a2ui-surface", "content": surface })];
        agent.answer([ended(Vec::new(), interrupt), run(panel)]);
        let h = Harness::scripted(Vec::new());
        connect(&h, &agent, Level::Talk);
        let (task_id, thread) = seed_discussion(&h, &["@sage review it."]);

        let turn = call_sage(&h, &thread);
        assert_eq!(turn.state, AgentTurnState::AwaitingReply, "{version}: {:?}", turn.failure);
        let asked = folded_discussion(&h, &task_id, &thread.id);
        assert!(answers(&asked)[0].1.contains("Which part?"), "{:?}", answers(&asked));

        let replied = reply(&h, &task_id, &asked, "@sage The second part.");
        let turn = call_sage(&h, &replied);
        assert_eq!(turn.state, AgentTurnState::Delivered, "{version}: {:?}", turn.failure);
        let shown = folded_discussion(&h, &task_id, &thread.id);
        let surfaces = shown.comments.iter().flat_map(|c| &c.attachments);
        assert_eq!(
            surfaces.filter(|a| matches!(a, comments::Attachment::AgentSurface { .. })).count(),
            1,
            "{version}"
        );
        let runs = agent.runs();
        assert_eq!(runs[0].get("resume"), None);
        assert_eq!(
            runs[1]["resume"],
            json!([{ "interruptId": "i1", "status": "resolved",
                "payload": "@sage The second part." }])
        );
        assert_eq!(runs[0]["threadId"], runs[1]["threadId"]);
    }
}

// RAC-FR-TBHM, RAC-FR-AVBL, RAC-FR-QMVD, RAC-FR-BMXF: an agent at `read` reads
// a file of the project, and no read gives it a file that git ignores or one
// outside the project.
#[test]
fn a_remote_agent_reads_the_project() {
    for version in VERSIONS {
        let agent = TestAgent::start(version);
        let mut calls = call("c1", "read_file", json!({ "path": "specifications/notes.md" }));
        calls.extend(call("c2", "read_file", json!({ "path": ".env" })));
        calls.extend(call("c3", "read_file", json!({ "path": "../outside.md" })));
        calls.extend(call("c4", "read_openspec_spec", json!({ "capability": "hidden" })));
        calls.extend(call("c5", "read_hld_feature", json!({ "feature_id": "A-1" })));
        calls.extend(call("c6", "list_hld_features", json!({})));
        // A call with a result is the work of the agent: nothing runs.
        calls.extend(call("own", "web_lookup", json!({})));
        calls.push(json!({ "type": "TOOL_CALL_RESULT", "messageId": "o", "toolCallId": "own",
            "content": "its own result" }));
        agent.answer([run(calls), run(text("The port is 1420. <spoken>Found.</spoken>"))]);
        let h = Harness::scripted(Vec::new());
        std::fs::create_dir_all(h.root.path().join("specifications")).unwrap();
        std::fs::write(h.root.path().join("specifications/notes.md"), "The port is 1420.").unwrap();
        std::fs::write(h.root.path().join(".env"), "SECRET=1").unwrap();
        std::fs::create_dir_all(h.root.path().join("docs")).unwrap();
        let hld = "# HLD\n\n### Sign in\n\n#### A-1 Login.\n\nSECRET=1\n";
        std::fs::write(h.root.path().join("docs/HLD.md"), hld).unwrap();
        let ignored = ".env\ndocs/HLD.md\nopenspec/specs/hidden/\n";
        std::fs::write(h.root.path().join(".gitignore"), ignored).unwrap();
        connect(&h, &agent, Level::Read);
        let (_, thread) = seed_discussion(&h, &["@sage which port?"]);

        let turn = call_sage(&h, &thread);
        assert_eq!(turn.state, AgentTurnState::Delivered, "{version}: {:?}", turn.failure);
        let runs = agent.runs();
        assert!(tools(&runs[0]).contains(&"read_file"));
        assert!(!tools(&runs[0]).contains(&"propose_task_edits"));
        let results = messages(&runs[1], "tool");
        assert!(results[0].contains("The port is 1420."), "{results:?}");
        assert!(results[1..5].iter().all(|r| r.starts_with("Refused")), "{results:?}");
        assert!(results[5].contains("\"features\":[]"), "{results:?}");
        assert!(!results[5].contains("HLD.md"), "{results:?}");
        assert_eq!(results.len(), 6, "the work of the agent has no result of ours");
        assert!(!runs[1].to_string().contains("SECRET=1"));
    }
}

// RAC-FR-JOBY, RAC-FR-LENR: a remote agent that the author asks about a
// reference document gets the text of that document, also at `talk`.
#[test]
fn a_remote_agent_gets_the_reference_document_of_its_discussion() {
    let agent = TestAgent::start("1.0");
    agent.answer([run(text("Hold the button. <spoken>Hold it.</spoken>"))]);
    let h = Harness::scripted(Vec::new());
    connect(&h, &agent, Level::Talk);
    let id = format!("doc-{:032x}", 0x7ac);
    let document = crate::documents::ReferenceText {
        name: "vendor.md".into(),
        text: "The device restarts when the button is held.".into(),
        ..Default::default()
    };
    crate::documents::set_test_document(&id, Ok(document));
    let thread = crate::comments::open_discussion_unchecked(
        &h.root(),
        &DiscussionTarget::Document { document_id: id },
        None,
        "@sage what does this manual say?".into(),
        Vec::new(),
        &Participant::Human {
            login: "raver119".into(),
            display_name: None,
            email: None,
            account_id: None,
        },
        "2026-01-01T00:00:00Z",
    )
    .expect("a discussion");

    let turn = call_sage(&h, &thread);
    assert_eq!(turn.state, AgentTurnState::Delivered, "{:?}", turn.failure);
    let sent = agent.runs()[0].to_string();
    assert!(sent.contains("The device restarts when the button is held."), "{sent}");
    assert!(sent.contains("what does this manual say?"), "{sent}");
}

// RAC-FR-MTMC, RAC-FR-LENR: a proposal of a remote agent changes nothing until
// the author accepts it.
#[test]
fn an_author_accepts_the_proposal_of_a_remote_agent() {
    for version in VERSIONS {
        let agent = TestAgent::start(version);
        let proposal = call("c1", "propose_task_edits", proposal_args("Clear notes."));
        agent.answer([run(proposal)]);
        let h = Harness::scripted(Vec::new());
        connect(&h, &agent, Level::Propose);
        let (task_id, thread) = seed_discussion(&h, &["@sage make it clear."]);
        let file = |h: &Harness| {
            crate::tasks::load_task_file_impl(&h.root(), &task_id, "artifact-window.md")
                .expect("the task")
                .body
        };

        let turn = call_sage(&h, &thread);
        assert_eq!(turn.state, AgentTurnState::AwaitingReply, "{version}: {:?}", turn.failure);
        assert_eq!(file(&h), "Loose notes.");
        let folded = folded_discussion(&h, &task_id, &thread.id);
        let proposal_id = folded
            .comments
            .iter()
            .flat_map(|c| &c.attachments)
            .find_map(|a| match a {
                comments::Attachment::Proposal { proposal_id, .. } => Some(proposal_id.clone()),
                _ => None,
            })
            .expect("a proposal comment");
        let record = crate::task_proposals::proposal_as_it_stands(&h.root(), &proposal_id)
            .expect("the record");
        crate::task_proposals::accept_hunk_for_test(
            h.app.handle(),
            &h.root(),
            &h.root(),
            &proposal_id,
            &record.ledger[0].id,
            &human("ada"),
        )
        .expect("accept");
        assert_eq!(file(&h), "Clear notes.", "{version}");
    }
}

// RAC-FR-GIAO: a remote agent takes part in the group of `@all`, and a local
// agent writes the Synthesis.
#[test]
fn a_remote_agent_is_a_member_of_a_group() {
    for version in VERSIONS {
        let agent = TestAgent::start(version);
        agent.answer([run(text("REMOTE-VIEW <spoken>My view.</spoken>"))]);
        let seam = RoutedSeam::replying(|r, _| {
            let synthesis = r.input.iter().any(|s| s.body.contains("REMOTE-VIEW"));
            let reply = if synthesis { "Both views." } else { "LOCAL-VIEW" };
            Ok(text_reply(format!("{reply} <spoken>Done.</spoken>")))
        });
        let h = Harness::with_patient_seam(Box::new(seam));
        connect(&h, &agent, Level::Talk);
        h.create_agent("arch", "ARCH-PERSONA");
        switch(&h, true, 60);
        let (task_id, thread) = seed_discussion(&h, &["@all what now?"]);

        let group = dispatch_group(&h, &["arch", "sage"], &thread).expect("dispatch");
        assert_eq!((group.mode.as_str(), group.driver.as_deref()), ("synthesis", Some("arch")));
        h.join_turns();
        let folded = folded_discussion(&h, &task_id, &thread.id);
        let synthesis = folded
            .comments
            .iter()
            .find(|c| c.attachments.contains(&comments::Attachment::Synthesis))
            .unwrap_or_else(|| panic!("{version}: {:?}", answers(&folded)));
        assert!(synthesis.body.starts_with("Both views."), "{}", synthesis.body);
    }
}

// RAC-FR-GHVK, RAC-FR-XZPM, RAC-FR-LENR: a higher level from a pull has no
// effect, a level that is lowered during a turn counts at once, and each request
// above the level is refused with its reason.
#[test]
fn a_request_above_the_level_is_refused() {
    let agent = TestAgent::start("1.0");
    let h = Harness::scripted(Vec::new());
    std::fs::create_dir_all(h.root.path().join("specifications")).unwrap();
    std::fs::write(h.root.path().join("specifications/notes.md"), "HIDDEN").unwrap();
    let id = connect(&h, &agent, Level::Read);
    let definition = |level| ConversationSetting {
        card_key: "Analyst".into(),
        enabled: true,
        nickname: "sage".into(),
        title: "Analyst".into(),
        level,
    };
    // As a pull writes it: the definition, with no acceptance on this computer.
    crate::remote_agents::config::set_conversation(&h.root(), &id, &definition(Level::Propose))
        .unwrap();
    let mut calls = call("c1", "read_file", json!({ "path": "specifications/notes.md" }));
    calls.extend(call("c2", "propose_task_edits", proposal_args("Changed.")));
    calls.extend(call("c3", "create_document", json!({ "path": "a.md", "content": "x" })));
    calls.extend(call("c4", "decide_task_edits", json!({})));
    let (root, lowered) = (h.root(), definition(Level::Talk));
    let lower = Arc::new(move || {
        crate::remote_agents::config::set_conversation(&root, &id, &lowered).unwrap()
    });
    let Answer::Events(events) = run(calls) else { unreachable!() };
    agent.answer([Answer::After(lower, events), run(text("Then no. <spoken>No.</spoken>"))]);
    let (task_id, thread) = seed_discussion(&h, &["@sage change it."]);

    let turn = call_sage(&h, &thread);
    assert_eq!(turn.state, AgentTurnState::Delivered, "{:?}", turn.failure);
    let runs = agent.runs();
    assert!(tools(&runs[0]).contains(&"read_file"));
    assert!(!tools(&runs[0]).contains(&"propose_task_edits"), "the pull has no effect");
    assert_eq!(messages(&runs[1], "tool").len(), 4);
    let sent = runs[1]["messages"].as_array().unwrap();
    for (id, reason) in [
        ("c1", "`read`"),
        ("c2", "`propose`"),
        ("c3", "no permission level"),
        ("c4", "no permission level"),
    ] {
        let message = sent.iter().find(|m| m["role"] == "tool" && m["toolCallId"] == id);
        let result = message.and_then(|m| m["content"].as_str()).unwrap_or_default();
        assert!(result.starts_with("Refused") && result.contains(reason), "{id}: {result}");
    }
    assert!(!runs[1].to_string().contains("HIDDEN"));
    let folded = folded_discussion(&h, &task_id, &thread.id);
    assert!(folded.comments.iter().all(|c| c.attachments.is_empty()), "nothing was offered");
}

// RAC-FR-TNJV, RAC-FR-BGYX: nothing is sent to an address that this computer
// does not trust.
#[test]
fn an_untrusted_address_gets_no_request() {
    let agent = TestAgent::start("1.0");
    agent.answer([run(text("Hello."))]);
    let h = Harness::scripted(Vec::new());
    let id = connect(&h, &agent, Level::Talk);
    h.store().save_remote_agent_trust(PROJECT_KEY, &id, None).unwrap();
    let before = agent.server.requests().len();
    let (_, thread) = seed_discussion(&h, &["@sage hello"]);

    let turn = call_sage(&h, &thread);
    assert_eq!(turn.failure.as_deref(), Some(FAIL_REMOTE_UNAVAILABLE));
    assert_eq!(turn.provider_message.as_deref(), Some("address_untrusted"));
    assert_eq!(agent.server.requests().len(), before);
}

// RAC-FR-GAQF, RAC-FR-QWNE, RAC-FR-NTLO, RAC-FR-KBVW: a failed run shows its
// cause and offers Retry, and records no proposal.
#[test]
fn a_failed_run_shows_its_cause_and_offers_retry() {
    let agent = TestAgent::start("1.1");
    let mut cut = vec![json!({ "type": "RUN_STARTED", "threadId": "t", "runId": "r" })];
    cut.extend(call("c1", "propose_task_edits", proposal_args("Changed.")));
    let error = vec![json!({ "type": "RUN_ERROR", "message": "The model is busy." })];
    // Each event is below the limit of one event, and together they are not.
    let mut large = vec![json!({ "type": "RUN_STARTED", "threadId": "t", "runId": "r" })];
    let part = json!({ "type": "CUSTOM", "name": "x", "value": "x".repeat(1024 * 1024) });
    large.extend(std::iter::repeat_n(part, 9));
    let h = Harness::scripted(Vec::new());
    connect(&h, &agent, Level::Propose);
    let (task_id, thread) = seed_discussion(&h, &["@sage help."]);
    let rows = [
        ("no server", Answer::Status(503), FAIL_UNREACHABLE, true),
        ("no answer", Answer::Hangup, FAIL_UNREACHABLE, true),
        ("a lost connection", Answer::Events(cut), FAIL_UNREACHABLE, true),
        ("a refused token", Answer::Status(401), FAIL_REJECTED, true),
        ("an error of the agent", Answer::Events(error), FAIL_REMOTE_FAILED, true),
        ("too much", Answer::Events(large), FAIL_REMOTE_TOO_LARGE, true),
        ("no run", Answer::Events(text("Hello.")), FAIL_INVALID_RESPONSE, true),
    ];
    for (name, answer, failure, retry) in rows {
        agent.answer([answer]);
        let turn = call_sage(&h, &thread);
        assert_eq!(
            (turn.failure.as_deref(), turn.retry_permitted),
            (Some(failure), retry),
            "{name}"
        );
        let message = (failure == FAIL_REMOTE_FAILED).then_some("The model is busy.");
        assert_eq!(turn.provider_message.as_deref(), message, "{name}");
    }
    let folded = folded_discussion(&h, &task_id, &thread.id);
    assert_eq!(folded.comments.len(), 1, "no answer and no proposal");
}

// RAC-FR-KBVW, RAC-FR-QWNE: the time limit of the turn ends a silent run, and
// the turn offers Retry.
#[test]
fn a_silent_agent_ends_at_the_time_limit_with_retry() {
    let agent = TestAgent::start("1.0");
    agent.answer([Answer::Silent]);
    let h = Harness::new(Vec::new());
    connect(&h, &agent, Level::Talk);
    let (_, thread) = seed_discussion(&h, &["@sage help."]);
    let turn = call_sage(&h, &thread);
    assert_eq!((turn.failure.as_deref(), turn.retry_permitted), (Some(FAIL_TIMED_OUT), true));
}

// RAC-FR-XNVB, RAC-FR-CAPO: a stop ends a turn whose agent is silent, and
// nothing is delivered.
#[test]
fn a_stop_ends_the_turn_of_a_silent_agent() {
    let agent = TestAgent::start("1.0");
    agent.answer([Answer::Silent]);
    let h = Harness::with_patient_seam(Box::new(ScriptedCompletion::new(Vec::new())));
    connect(&h, &agent, Level::Talk);
    let (_, thread) = seed_discussion(&h, &["@sage help."]);
    let comment = &thread.comments[0].id;
    let turn = h.dispatch("sage", ConversationOrigin::of(&thread), comment).expect("a turn");
    while !agent.server.requests().iter().any(|r| r.path == "/agui") {
        std::thread::yield_now();
    }

    let cancelled =
        cancel_impl(h.app.handle(), &h.turns(), &h.progress(), &turn.id).expect("cancel");
    assert_eq!(cancelled.state, AgentTurnState::Cancelled);
    h.turns().join_turn_threads();
    assert_eq!(wait_for_terminal(&h, &turn.id).state, AgentTurnState::Cancelled);
}

// RAC-FR-JQZC, RAC-FR-PPFL, RAC-FR-WXWX: one nickname is of one agent. Where a
// pull gives a Project agent the nickname of a remote agent, the Project agent
// answers.
#[test]
fn a_project_agent_and_a_remote_agent_share_no_nickname() {
    let agent = TestAgent::start("1.0");
    let h = Harness::scripted(Vec::new());
    let created = h.create_agent("rex", "");
    connect(&h, &agent, Level::Talk);
    let draft = agents::AgentDraft {
        nickname: "Sage".into(),
        title: String::new(),
        model_id: created.model_id.clone(),
        instructions: String::new(),
        voice: String::new(),
        voice_speed_percent: None,
        voice_style: String::new(),
        reasoning: None,
        skills: Vec::new(),
        disabled_skills: Vec::new(),
        card: None,
    };
    let refused = agents::create_agent_impl(
        &h.store(),
        PROJECT_KEY,
        Some(&h.root()),
        agents::AgentScope::Project,
        &draft,
    );
    assert_eq!(refused.err().as_deref(), Some("nickname_taken"));
}

// RAC-FR-GIAO: where each addressed agent is remote, Gerald writes the
// Synthesis.
#[test]
fn a_group_of_remote_agents_is_written_by_gerald() {
    let agent = TestAgent::start("1.0");
    agent.answer([run(text("A view. <spoken>A view.</spoken>"))]);
    let h = Harness::scripted(Vec::new());
    connect(&h, &agent, Level::Talk);
    let context = crate::remote_agents::commands::context(h.app.handle()).unwrap();
    let other = TestAgent::start("1.1");
    other.answer([run(text("A second view. <spoken>A view.</spoken>"))]);
    let id = context.add(&other.server.url, None).expect("an address");
    context.read(&id).expect("a card");
    let second = ConversationSetting {
        card_key: "Analyst".into(),
        enabled: true,
        nickname: "rex".into(),
        title: "Analyst".into(),
        level: Level::Talk,
    };
    context.set_conversation(&id, second, &[]).expect("turned on");
    switch(&h, true, 60);
    let (_, thread) = seed_discussion(&h, &["@sage @rex what now?"]);

    let group = dispatch_group(&h, &["sage", "rex"], &thread).expect("dispatch");
    assert_eq!(
        group.driver.as_deref(),
        Some(agents::DEFAULT_AGENT_NICKNAME),
        "{}",
        group.mode.as_str()
    );
    h.join_turns();
}
