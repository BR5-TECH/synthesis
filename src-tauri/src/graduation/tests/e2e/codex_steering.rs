//! Steering a Codex turn through the production executor and the served
//! author tools (`../../../../../specifications/core/RST-run-steering.md`
//! RST-FR-PPUU, `GXD-graduation-execution.md` GXD-FR-IOWL,
//! `../../../../../specifications/tools/RAM-read-author-messages-tool.md`).
//! The launch attaches the tools, so the live turn becomes steerable, and the
//! agent reads the messages with `read_author_messages` at the endpoint.

use std::sync::{Arc, Mutex};

use tauri::Manager;

use super::codex_journeys::{
    codex_fixture, codex_stream, drive, review_ready, work_success, CodexTurn, ExecutorDispatch,
};
use crate::agentic::CodexAuthMode;
use crate::graduation::live_turn::{LiveTurn, SteeringDelivery};
use crate::graduation::GraduationRunState;
use crate::implementation_agents::SteeringMode;

type Seen = Arc<Mutex<Option<(Option<LiveTurn>, Vec<Result<String, String>>)>>>;

/// A hook that reads the live turn and then steers each message, and keeps
/// both for the test to check after the drive.
fn steering_hook(
    app: &tauri::AppHandle<super::super::Runtime>,
    run_id: &str,
    messages: &'static [(&'static str, SteeringMode)],
    seen: &Seen,
) -> Option<Box<dyn FnOnce() + Send>> {
    let (app, run_id, sink) = (app.clone(), run_id.to_string(), seen.clone());
    Some(Box::new(move || {
        let live = crate::graduation::load_run(&app, &run_id).ok().and_then(|r| r.live_turn);
        let ids = messages
            .iter()
            .map(|(text, mode)| {
                crate::graduation::steer_graduation_turn(
                    app.clone(),
                    run_id.clone(),
                    text.to_string(),
                    *mode,
                    Default::default(),
                )
                .map(|entry| entry.id)
            })
            .collect();
        *sink.lock().unwrap() = Some((live, ids));
    }))
}

// RST-FR-BXLC, RST-FR-PPUU, GXD-FR-IOWL, RAM-FR-QBZZ, RAM-FR-XCUS,
// RAM-FR-HVHK, RST-FR-ANKF: a Codex work turn whose launch attached the
// author tools is steerable on read; a milestone answer counts the messages;
// `read_author_messages` at the endpoint answers them interrupt first and
// delivers them; no steering record reaches the activity; the run graduates.
#[test]
fn a_codex_turn_reads_the_authors_messages_through_the_served_tool() {
    let fx = codex_fixture(CodexAuthMode::AccessToken);
    let stream = fx.stream("editor");
    let run = fx.enqueue(&stream, "Add the empty state to the panel.");
    let seen: Seen = Arc::default();
    const MESSAGES: &[(&str, SteeringMode)] =
        &[("Later.", SteeringMode::AfterStep), ("Now.", SteeringMode::Interrupt)];
    let dispatch = ExecutorDispatch::new(
        &fx,
        vec![
            CodexTurn {
                writes: vec![("src/panel.ts", "export const panel = 1;\n")],
                lines: codex_stream(work_success()),
                calls: vec![
                    ("read_milestones", serde_json::json!({})),
                    ("read_author_messages", serde_json::json!({})),
                ],
                hook: steering_hook(&fx.app, &run.id, MESSAGES, &seen),
            },
            CodexTurn { lines: codex_stream(review_ready()), ..CodexTurn::default() },
        ],
    );
    let finished = drive(&fx, &run, &dispatch);

    let (live, ids) = seen.lock().unwrap().take().expect("the hook ran");
    let live = live.expect("the work turn is live");
    assert!(
        matches!(live.backend, crate::implementation_agents::AgentIdentity::Cli { ref vendor } if vendor == "codex")
    );
    assert!(live.steerable, "the launch attached the author tools");
    assert_eq!(live.delivery, SteeringDelivery::OnRead);
    let ids: Vec<String> = ids.into_iter().map(|id| id.expect("accepted")).collect();

    let replies = dispatch.replies();
    assert_eq!(replies[0]["author_messages_waiting"], 2);
    let read = &replies[1];
    assert_eq!(read["author_messages_waiting"], 0);
    assert_eq!(
        read["messages"],
        serde_json::json!([
            { "id": ids[1], "text": "Now.", "mode": "interrupt", "from": "author" },
            { "id": ids[0], "text": "Later.", "mode": "after_step", "from": "author" }
        ])
    );

    assert_eq!(finished.state, GraduationRunState::Completed, "the run graduated");
    assert_eq!(dispatch.turns_left(), 0);
    for (seq, id) in [&ids[1], &ids[0]].into_iter().enumerate() {
        let entry = finished.steering.iter().find(|e| &e.id == id).expect("the entry");
        assert_eq!(entry.state, "delivered");
        assert!(entry.delivered_at.is_some());
        assert_eq!(entry.delivery_seq, Some(seq as u64 + 1));
    }
    let activity = fx.app.state::<Arc<crate::agent_activity::ActivityStore>>();
    let records = activity.read(&run.id, None, None).records;
    assert!(!records.is_empty(), "the turns left activity");
    assert!(records.iter().all(|r| r.kind != "steering"), "RST-FR-ANKF");
}

// RST-FR-PPUU: a message that the agent does not read stays with the run: the
// turn ends and the entry is undelivered, not delivered by the executor.
#[test]
fn a_message_the_codex_agent_does_not_read_is_undelivered() {
    let fx = codex_fixture(CodexAuthMode::AccessToken);
    let stream = fx.stream("editor");
    let run = fx.enqueue(&stream, "Add the empty state to the panel.");
    let seen: Seen = Arc::default();
    const MESSAGES: &[(&str, SteeringMode)] = &[("Unread.", SteeringMode::Interrupt)];
    let dispatch = ExecutorDispatch::new(
        &fx,
        vec![
            CodexTurn {
                writes: vec![("src/panel.ts", "export const panel = 1;\n")],
                lines: codex_stream(work_success()),
                calls: vec![("read_milestones", serde_json::json!({}))],
                hook: steering_hook(&fx.app, &run.id, MESSAGES, &seen),
            },
            CodexTurn { lines: codex_stream(review_ready()), ..CodexTurn::default() },
        ],
    );
    let finished = drive(&fx, &run, &dispatch);
    let (_, ids) = seen.lock().unwrap().take().expect("the hook ran");
    let id = ids[0].clone().expect("accepted");
    assert_eq!(dispatch.replies()[0]["author_messages_waiting"], 1);
    let entry = finished.steering.iter().find(|e| e.id == id).expect("the entry");
    assert_eq!(entry.state, "undelivered");
    assert!(entry.delivered_at.is_none());
}
