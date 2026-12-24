//! Steering a CLI turn through the desk of its author tools
//! (`RST-run-steering.md` RST-FR-BXLC, RST-FR-PPUU, RST-FR-ANKF;
//! `GXD-graduation-execution.md` GXD-FR-IOWL;
//! `RAM-read-author-messages-tool.md` RAM-FR-XCUS, RAM-FR-HVHK, RAM-FR-HFPG).
//! The journey through the real dispatch and the MCP endpoint is in
//! `e2e/codex_journeys.rs`.

use super::steering_log::{collect_events, steer};
use super::*;
use crate::graduation::live_escalation::GraduationAuthorDesk;
use crate::graduation::live_turn::{self, SteeringDelivery};
use crate::implementation_agents::SteeringMode;
use crate::tools::author_tools::AuthorDesk;

fn cli_turn() -> LiveTurn {
    LiveTurn {
        turn_kind: "work".into(),
        backend: crate::implementation_agents::AgentIdentity::Cli { vendor: "claude_code".into() },
        steerable: false,
        delivery: SteeringDelivery::OnRead,
    }
}

fn protocol_turn() -> LiveTurn {
    LiveTurn {
        backend: crate::implementation_agents::AgentIdentity::Protocol {
            backend_id: "pab-1".into(),
            name: "Agent".into(),
            protocol: "acp".into(),
            transport: "acp_websocket".into(),
        },
        steerable: true,
        delivery: SteeringDelivery::Prompt,
        ..cli_turn()
    }
}

fn desk(fx: &Fixture, run: &GraduationRun, generation: u64) -> Arc<GraduationAuthorDesk<Runtime>> {
    GraduationAuthorDesk::new(&fx.app, run, generation, GraduationEscalationOrigin::Work, 0)
}

/// The records the diagnostic buffer holds for one run with `message`.
fn records_of(run_id: &str, message: &str) -> Vec<crate::logging::LogRecord> {
    let filter = crate::logging::LogFilter {
        min_level: crate::logging::LogLevel::Debug,
        ..crate::logging::LogFilter::default()
    };
    let records = crate::logging::BUFFER.query(&filter, None, 5000).unwrap().records;
    records
        .into_iter()
        .filter(|r| r.fields.get("run_id").and_then(|v| v.as_str()) == Some(run_id))
        .filter(|r| r.message == message)
        .collect()
}

/// A working run with a steering log in this process.
fn working_run(fx: &Fixture) -> GraduationRun {
    let stream = fx.stream("editor");
    let mut run = fx.enqueue(&stream, "Write the panel.");
    run.state = GraduationRunState::Working;
    crate::graduation::save_run(&fx.app, &mut run).expect("saved");
    let _inbox = crate::graduation::steering::inbox_for(&fx.app, &run);
    run
}

// GXD-FR-IOWL: `with_author_desk` makes a CLI live turn steerable with the
// delivery `on_read`, and keeps `prompt` for a protocol turn. A record of an
// earlier version, with no delivery, reads as `prompt`.
#[test]
fn the_author_tools_make_a_cli_turn_steerable_on_read() {
    let with = cli_turn().with_author_desk();
    assert!(with.steerable);
    assert_eq!(with.delivery, SteeringDelivery::OnRead);
    assert_eq!(serde_json::to_value(&with).unwrap()["delivery"], "on_read");
    assert_eq!(protocol_turn().with_author_desk().delivery, SteeringDelivery::Prompt);
    let mut older = serde_json::to_value(protocol_turn()).unwrap();
    older.as_object_mut().unwrap().remove("delivery");
    let read: LiveTurn = serde_json::from_value(older).expect("an older record reads");
    assert_eq!(read.delivery, SteeringDelivery::Prompt);
}

// GXD-FR-CFSM: a `work` or `merge_work` turn gives the run its work backend,
// and each other turn gives none.
#[test]
fn only_a_work_turn_gives_the_work_backend() {
    for (kind, gives) in [
        ("work", true),
        ("merge_work", true),
        ("review", false),
        ("merge_review", false),
        ("proof", false),
    ] {
        let turn = LiveTurn { turn_kind: kind.into(), ..cli_turn() };
        assert_eq!(turn.work_backend(), gives.then(|| turn.backend.clone()), "{kind}");
    }
}

// GXD-FR-LTVQ, GXD-FR-IOWL: the live turn of a CLI dispatch has the delivery
// `on_read`, and is not steerable before its launch attaches the author tools.
#[test]
fn a_cli_dispatch_has_the_delivery_on_read_and_is_not_steerable_yet() {
    let fx = Fixture::new();
    fx.allow_execution_for(crate::agentic::AgenticRecord {
        vendor: "codex".into(),
        binary_path: Some("/opt/agents/codex".into()),
        path_origin: crate::agentic::PathOrigin::Detected,
        ..crate::agentic::AgenticRecord::default()
    });
    let kind = crate::implementation_agents::TurnKind::Work;
    let agent = crate::implementation_agents::resolver::agent_for(
        &fx.app,
        &fx.project_key(),
        kind.role(),
        None,
    )
    .expect("the dispatch resolves");
    let turn = live_turn::live_turn_of(kind, agent.as_ref());
    assert!(
        matches!(turn.backend, crate::implementation_agents::AgentIdentity::Cli { ref vendor } if vendor == "codex")
    );
    assert!(!turn.steerable);
    assert_eq!(turn.delivery, SteeringDelivery::OnRead);
}

// RST-FR-BXLC, RST-FR-PPUU, GXD-FR-IOWL, RAM-FR-XCUS, RAM-FR-HVHK,
// RAM-FR-QBZZ, RAM-FR-HFPG, RST-FR-ANKF: a live CLI turn refuses steering
// until its launch attaches the author tools; the change is on the record
// file at once; a read then delivers every message, the interrupt entries
// first and each group in the order of submission, with the delivery time and
// sequence; each delivery is one event; each read is one log record with the
// count and no text.
#[test]
fn a_message_to_a_cli_turn_is_delivered_when_the_agent_reads_it() {
    let fx = Fixture::new();
    let run = working_run(&fx);
    let events = collect_events(&fx);
    let generation = live_turn::next_generation();
    live_turn::begin(&run.id, generation, cli_turn());
    let desk = desk(&fx, &run, generation);
    let refused = steer(&fx.app, &run.id, "No tools yet.", SteeringMode::AfterStep).unwrap_err();
    assert_eq!(refused, "steering_unsupported", "no tools attached yet");

    desk.tools_attached();
    let record = crate::graduation::store_base(&fx.app).expect("a store root").record(&run.id);
    let stored: toml::Value =
        toml::from_str(&std::fs::read_to_string(&record).expect("the record")).unwrap();
    let live = &stored["liveTurn"];
    assert_eq!(live["steerable"].as_bool(), Some(true), "the record file holds the change");
    assert_eq!(live["delivery"].as_str(), Some("on_read"));

    let submitted = [
        ("A.", SteeringMode::AfterStep),
        ("B.", SteeringMode::Interrupt),
        ("C.", SteeringMode::AfterStep),
        ("D.", SteeringMode::Interrupt),
    ];
    let ids: Vec<String> = submitted
        .iter()
        .map(|(text, mode)| steer(&fx.app, &run.id, text, *mode).expect("accepted").id)
        .collect();
    assert_eq!(desk.messages_waiting(), 4);
    let read = desk.read_messages();
    let order: Vec<(&str, &str)> = read.iter().map(|m| (m.text.as_str(), m.mode)).collect();
    assert_eq!(
        order,
        [("B.", "interrupt"), ("D.", "interrupt"), ("A.", "after_step"), ("C.", "after_step")]
    );
    let read_ids: Vec<&str> = read.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(read_ids, [&ids[1], &ids[3], &ids[0], &ids[2]]);
    assert_eq!(desk.messages_waiting(), 0);
    let changes = events.lock().unwrap().len();
    assert!(desk.read_messages().is_empty(), "a second read delivers nothing");
    assert!(live_turn::end(&run.id, generation));

    let log = fx.reload(&run.id).steering;
    for (seq, id) in read_ids.iter().enumerate() {
        let entry = log.iter().find(|e| e.id == *id).expect("the entry");
        assert_eq!(entry.state, "delivered");
        assert!(entry.delivered_at.is_some(), "with the delivery time");
        assert_eq!(entry.delivery_seq, Some(seq as u64 + 1));
    }
    let events = events.lock().unwrap().clone();
    assert_eq!(events.len(), changes, "the empty read changes nothing");
    for id in &ids {
        let delivered = events
            .iter()
            .filter(|e| e["steeringId"] == id.as_str() && e["state"] == "delivered")
            .count();
        assert_eq!(delivered, 1, "one event for each delivery");
    }
    let reads = records_of(&run.id, "graduation agent read the author's messages");
    let counts: Vec<i64> = reads.iter().map(|r| r.fields["delivered"].as_i64().unwrap()).collect();
    assert_eq!(counts, [4, 0]);
    assert!(reads.iter().all(|r| r.fields["tool"] == "read_author_messages"));
    let written = serde_json::to_string(&reads).unwrap();
    assert!(!["A.", "B.", "C.", "D."].iter().any(|text| written.contains(text)), "no text");
}

// GXD-FR-IOWL: a desk of another dispatch, or of a turn that ended, counts
// and takes nothing.
#[test]
fn a_desk_of_another_dispatch_reads_nothing() {
    let fx = Fixture::new();
    let run = working_run(&fx);
    let generation = live_turn::next_generation();
    live_turn::begin(&run.id, generation, cli_turn());
    let own = desk(&fx, &run, generation);
    own.tools_attached();
    steer(&fx.app, &run.id, "Later.", SteeringMode::AfterStep).expect("accepted");
    let stale = desk(&fx, &run, generation + 1_000);
    assert_eq!(stale.messages_waiting(), 0);
    assert!(stale.read_messages().is_empty());
    assert!(live_turn::end(&run.id, generation));
    assert_eq!(own.messages_waiting(), 0, "the turn ended");
    assert!(own.read_messages().is_empty());
    let queued = fx.reload(&run.id).steering.into_iter().filter(|e| e.state == "queued").count();
    assert_eq!(queued, 1, "the message stays for the next turn");
}

// RST-FR-PPUU: `steer_on_read` changes only the CLI turn of its own dispatch
// that is not steerable yet.
#[test]
fn only_the_cli_turn_of_the_dispatch_becomes_steerable_on_read() {
    let fx = Fixture::new();
    let run = working_run(&fx);
    let generation = live_turn::next_generation();
    live_turn::begin(&run.id, generation, protocol_turn());
    assert!(!live_turn::steer_on_read(&run.id, generation), "a protocol turn");
    assert_eq!(fx.reload(&run.id).live_turn.unwrap().delivery, SteeringDelivery::Prompt);
    assert!(live_turn::end(&run.id, generation));

    live_turn::begin(&run.id, generation, cli_turn());
    assert!(!live_turn::steer_on_read(&run.id, generation + 1), "another dispatch");
    assert!(!fx.reload(&run.id).live_turn.unwrap().steerable);
    assert!(live_turn::steer_on_read(&run.id, generation));
    assert!(!live_turn::steer_on_read(&run.id, generation), "steerable already");
    assert!(live_turn::end(&run.id, generation));
    assert!(!live_turn::steer_on_read(&run.id, generation), "no live turn");
}

// RAM-FR-QBZZ: the waiting count holds the queued entries alone; a staged
// withdrawal and a delivered entry do not count, and an unknown run has none.
#[test]
fn the_waiting_count_holds_the_queued_entries_alone() {
    let fx = Fixture::new();
    let run = working_run(&fx);
    let generation = live_turn::next_generation();
    live_turn::begin(&run.id, generation, cli_turn());
    let desk = desk(&fx, &run, generation);
    desk.tools_attached();
    for text in ["One.", "Two.", "Three."] {
        steer(&fx.app, &run.id, text, SteeringMode::AfterStep).expect("accepted");
    }
    assert_eq!(crate::graduation::steering::queued_count(&run.id), 3);
    let current = fx.reload(&run.id);
    let staged = SteeringEntry { state: "withdrawn".into(), ..current.steering[0].clone() };
    crate::graduation::steering::stage(&current, staged);
    assert_eq!(crate::graduation::steering::queued_count(&run.id), 2, "a staged withdrawal");
    let read = desk.read_messages();
    assert_eq!(read.len(), 2, "a staged entry is not read");
    assert_eq!(crate::graduation::steering::queued_count(&run.id), 0);
    assert_eq!(crate::graduation::steering::queued_count("no-such-run"), 0);
    assert!(live_turn::end(&run.id, generation));
}
