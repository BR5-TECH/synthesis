//! Work for a remote agent through the turn engine: the sections, the tool, and
//! the report of a background job as a turn of the delegating agent.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};

use super::agent_groups::*;
use super::factory_turns::open_project;
use super::*;
use crate::comments::Discussion;
use crate::delegation::commands::{cancel_delegated_task, list_delegations};
use crate::delegation::record::DelegatedTaskState;
use crate::delegation::Delegations;
use crate::project::ProjectState;
use crate::remote_agents::config::AgentSetting;
use crate::remote_agents::tests::server::{MockServer, Reply};
use crate::remote_agents::tests::world::Secrets;
use crate::remote_agents::{Approval, RemoteAgents};

fn card(base: &str) -> Value {
    json!({
        "name": "Scribe",
        "description": "REMOTE-DESCRIPTION",
        "supportedInterfaces": [{
            "url": format!("{base}/a2a"),
            "protocolBinding": "HTTP+JSON",
            "protocolVersion": "1.0",
        }],
        "skills": [{ "id": "write", "name": "Write" }],
    })
}

fn remote_task(state: &str) -> Value {
    json!({
        "id": "r1",
        "contextId": "c1",
        "status": { "state": state },
        "artifacts": [{ "artifactId": "a", "parts": [{ "text": "REMOTE-RESULT" }] }],
    })
}

/// Its task works until `finish` is set.
fn remote_server(finish: Arc<AtomicBool>) -> MockServer {
    MockServer::start(move |base, request| match request.path.as_str() {
        "/.well-known/agent-card.json" => Reply::Json(card(base)),
        "/a2a/message:send" => Reply::Json(json!({ "task": remote_task("TASK_STATE_WORKING") })),
        "/a2a/tasks/r1" if finish.load(Ordering::SeqCst) => {
            Reply::Json(remote_task("TASK_STATE_COMPLETED"))
        }
        "/a2a/tasks/r1" => Reply::Json(remote_task("TASK_STATE_WORKING")),
        _ => Reply::Status(404),
    })
}

/// A project whose one remote agent sends without asking.
fn with_remote_agent(seam: Arc<RoutedSeam>, server: &MockServer) -> (Harness, Discussion) {
    let (h, thread) = group_harness(seam);
    open_project(&h);
    let secrets = Arc::new(Secrets::default());
    h.app.manage(RemoteAgents::new(Arc::new(move |_| secrets.clone())));
    let app = h.app.handle().clone();
    let context = crate::remote_agents::commands::context(&app).expect("a context");
    let address = context.add(&server.url, None).expect("added");
    context.read(&address).expect("read");
    let auto = AgentSetting { enabled: true, approval: Approval::Auto };
    context.set_setting(&address, "Scribe/write", auto).expect("setting");
    (h, thread)
}

fn wait_for_comment(h: &Harness, text: &str) {
    while !agent_comments(h).iter().any(|(_, body, _)| body.contains(text)) {
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// A turn that gives one task to the background, and a later turn that answers
/// a report.
fn background_seam() -> Arc<RoutedSeam> {
    RoutedSeam::replying(|request, exchange| {
        let reported = request.input.iter().any(|s| s.tag == "remote_results");
        Ok(match (reported, exchange) {
            (false, 1) => tool_reply(
                "delegate_to_remote_agents",
                json!({
                    "tasks": [{ "agent": "scribe-write", "title": "Draft", "brief": "BRIEF" }],
                    "wait": "background",
                }),
            ),
            (false, _) => text_reply(said("Sent.")),
            (true, _) => text_reply(said("Reported.")),
        })
    })
}

// RDG-FR-JXKC, RDG-FR-WQNB, RDG-FR-TLOD, RDG-FR-XCOV, RDG-FR-GTAH, RDG-FR-VOSD,
// RAT-FR-QDMX, RAT-FR-UTCY: a turn reads the offered agents and gives work to one in the
// background. The project closes and opens again, the settled job starts a
// turn of the same agent, and that turn reads the result.
#[test]
fn a_background_job_of_a_turn_is_reported_in_a_later_turn() {
    let finish = Arc::new(AtomicBool::new(false));
    let server = remote_server(finish.clone());
    let seam = background_seam();
    let (h, thread) = with_remote_agent(seam.clone(), &server);
    let app = h.app.handle().clone();

    h.dispatch("arch", ConversationOrigin::of(&thread), &thread.comments[0].id).expect("dispatch");
    wait_for_comment(&h, "Sent.");
    server.wait_for("GET /a2a/tasks/r1");
    h.settle();
    crate::remote_delegation::on_project_closed(&app);
    finish.store(true, Ordering::SeqCst);
    crate::remote_delegation::on_content_root_mounted(&app);
    wait_for_comment(&h, "Reported.");
    h.settle();

    let requests = seam.requests();
    let first = &requests[0];
    let agents = first.input.iter().find(|s| s.tag == "remote_agents").expect("the agents");
    assert!(agents.body.contains("id: scribe-write"), "{}", agents.body);
    assert!(first.instructions.contains("## Remote agents"));
    assert!(first.tools.iter().any(|t| t.name.as_str() == "delegate_to_remote_agents"));
    let later = requests.last().expect("the report turn");
    let results = later.input.iter().find(|s| s.tag == "remote_results").expect("the results");
    assert!(results.body.contains("REMOTE-RESULT"), "{}", results.body);

    let comments = agent_comments(&h);
    let report = comments.iter().find(|c| c.0 == "Synthesis").expect("the report comment");
    assert!(report.1.contains("The remote task “Draft” of Write is done."), "{}", report.1);
}

// RAT-FR-PZOT, RAT-FR-VKJE, RDG-FR-CWLT, RDG-FR-VOSD: a call with one bad entry
// sends nothing. A later turn reads the task that waits for input, and answers
// it in the same remote task.
#[test]
fn a_turn_answers_a_remote_agent_that_asks_for_input() {
    let sends = Arc::new(AtomicUsize::new(0));
    let count = sends.clone();
    let server = MockServer::start(move |base, request| match request.path.as_str() {
        "/.well-known/agent-card.json" => Reply::Json(card(base)),
        "/a2a/message:send" if count.fetch_add(1, Ordering::SeqCst) == 0 => {
            Reply::Json(json!({ "task": remote_task("TASK_STATE_INPUT_REQUIRED") }))
        }
        "/a2a/message:send" => Reply::Json(json!({ "task": remote_task("TASK_STATE_COMPLETED") })),
        _ => Reply::Status(404),
    });
    let entry = |agent: &str| json!({ "agent": agent, "title": "Draft", "brief": "BRIEF" });
    let turns = Arc::new(AtomicUsize::new(0));
    let turn = turns.clone();
    let seam = RoutedSeam::replying(move |request, exchange| {
        let asked = request.input.iter().find(|s| s.tag == "remote_results");
        let tool = |arguments| Ok(tool_reply("delegate_to_remote_agents", arguments));
        match (asked, exchange) {
            (None, 1) => tool(json!({ "tasks": [entry("scribe-write"), entry("nobody")] })),
            (None, 3) => tool(json!({ "tasks": [entry("scribe-write")] })),
            (None, _) => Ok(text_reply(said("Asked."))),
            (Some(results), 1) => {
                turn.fetch_add(1, Ordering::SeqCst);
                let id = results.body[results.body.find("rd-").expect("a task id")..]
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '-')
                    .collect::<String>();
                tool(json!({ "tasks": [{ "task_id": id, "brief": "ANSWER" }] }))
            }
            (Some(_), _) => Ok(text_reply(said("Answered."))),
        }
    });
    let (h, thread) = with_remote_agent(seam.clone(), &server);
    let dispatch = || {
        h.dispatch("arch", ConversationOrigin::of(&thread), &thread.comments[0].id)
            .expect("dispatch")
    };

    dispatch();
    wait_for_comment(&h, "Asked.");
    h.settle();
    assert_eq!(sends.load(Ordering::SeqCst), 1, "the call with a bad entry sent nothing");

    dispatch();
    wait_for_comment(&h, "Answered.");
    h.settle();
    assert_eq!(turns.load(Ordering::SeqCst), 1);
    let answer = server.requests().pop().unwrap();
    assert_eq!(answer.message()["taskId"], "r1");
    assert_eq!(answer.message()["parts"][0]["text"], "ANSWER");
}

// RDG-FR-DIBN, DLC-FR-VFWA: the card lists a remote job with no protocol state,
// and the cancel of the author reaches the remote agent.
#[test]
fn the_cancel_command_of_the_card_ends_a_remote_job() {
    let server = remote_server(Arc::default());
    let (h, thread) = with_remote_agent(background_seam(), &server);
    let app = h.app.handle().clone();
    let origin = ConversationOrigin::of(&thread);
    h.dispatch("arch", origin.clone(), &thread.comments[0].id).expect("dispatch");
    wait_for_comment(&h, "Sent.");
    server.wait_for("GET /a2a/tasks/r1");
    h.settle();

    let listed = list_delegations(
        origin.discussion_id().to_string(),
        app.clone(),
        h.app.state::<Delegations>().into(),
        h.app.state::<ProjectState>().into(),
    )
    .expect("listed");
    let task = &listed[0].tasks[0];
    assert!(task.remote.as_ref().expect("a remote task").protocol.is_none());

    let cancelled = cancel_delegated_task(
        listed[0].id.clone(),
        task.id.clone(),
        app,
        h.app.state::<Delegations>().into(),
        h.app.state::<ProjectState>().into(),
    )
    .expect("cancelled");
    assert_eq!(cancelled.tasks[0].state, DelegatedTaskState::Cancelled);
    server.wait_for("POST /a2a/tasks/r1:cancel");
}
