//! Steering a CLI turn through the author tools (`RST-run-steering.md`
//! RST-FR-BXLC, RST-FR-PPUU, RST-FR-ANKF; `GXD-graduation-execution.md`
//! GXD-FR-IOWL; `RAM-read-author-messages-tool.md`).

use std::sync::Mutex;

use super::steering_log::steer;
use super::*;
use crate::tools::agent_exec::SteeringMode;
use crate::tools::author_tools::AuthorDesk;

#[derive(Default)]
struct Seen {
    accepted: Vec<String>,
    waiting: Vec<usize>,
    read: Vec<(String, &'static str)>,
    second: usize,
    unsupported: Option<String>,
}

// GXD-FR-IOWL: a CLI live turn becomes steerable with the delivery `on_read`
// where its dispatch carries an author desk, and a protocol turn keeps
// `prompt`.
#[test]
fn a_cli_turn_with_a_desk_is_steerable_on_read() {
    let cli = LiveTurn {
        turn_kind: "work".into(),
        backend: LiveBackend::Cli { vendor: "claude_code".into() },
        steerable: false,
        delivery: Default::default(),
    };
    let with = cli.clone().with_author_desk();
    assert!(with.steerable);
    assert_eq!(with.delivery, crate::graduation::live_turn::SteeringDelivery::OnRead);
    assert_eq!(serde_json::to_value(&with).unwrap()["delivery"], "on_read");
    let protocol = LiveTurn {
        backend: LiveBackend::Protocol {
            backend_id: "pab-1".into(),
            name: "Agent".into(),
            protocol: "acp".into(),
            transport: "acp_websocket".into(),
        },
        steerable: true,
        ..cli
    };
    let kept = protocol.with_author_desk();
    assert_eq!(kept.delivery, crate::graduation::live_turn::SteeringDelivery::Prompt);
}

// RST-FR-BXLC, RST-FR-PPUU, RAM-FR-XCUS, RAM-FR-HVHK, RAM-FR-QBZZ: a message
// to a live CLI turn with the author tools is accepted, counted as waiting,
// and delivered when the agent reads it, interrupt first; a CLI turn with no
// desk refuses steering.
#[test]
fn a_message_to_a_cli_turn_is_delivered_when_the_agent_reads_it() {
    let fx = Fixture::new();
    let stream = fx.stream("editor");
    let run = fx.enqueue(&stream, "Write the panel.");
    let seen = Arc::new(Mutex::new(Seen::default()));
    let (app, run_id, observed) = (fx.app.clone(), run.id.clone(), seen.clone());
    let turn = Turn::work().with_desk(move |desk: Arc<dyn AuthorDesk>| {
        let (app, run_id, observed) = (app.clone(), run_id.clone(), observed.clone());
        Box::pin(async move {
            let mut o = observed.lock().unwrap();
            // The fixture resolves no agent CLI, so the live turn is set as a
            // CLI turn with a desk resolves it.
            let generation = crate::graduation::live_turn::next_generation();
            let cli = LiveTurn {
                turn_kind: "work".into(),
                backend: LiveBackend::Cli { vendor: "claude_code".into() },
                steerable: false,
                delivery: Default::default(),
            };
            crate::graduation::live_turn::begin(&run_id, generation, cli.clone());
            o.unsupported = steer(&app, &run_id, "No desk.", SteeringMode::AfterStep).err();
            crate::graduation::live_turn::begin(&run_id, generation, cli.with_author_desk());
            for (text, mode) in
                [("Later.", SteeringMode::AfterStep), ("Now.", SteeringMode::Interrupt)]
            {
                o.accepted.push(steer(&app, &run_id, text, mode).expect("accepted").id);
            }
            o.waiting.push(desk.messages_waiting());
            o.read = desk.read_messages().into_iter().map(|m| (m.text, m.mode)).collect();
            o.waiting.push(desk.messages_waiting());
            o.second = desk.read_messages().len();
            assert!(crate::graduation::live_turn::end(&run_id, generation));
        })
    });
    let ended = fx.drive(&run, ScriptedDispatch::new(vec![turn, Turn::ready()]));
    let o = seen.lock().unwrap();
    assert_eq!(o.unsupported.as_deref(), Some("steering_unsupported"));
    assert_eq!(o.accepted.len(), 2);
    assert_eq!(o.waiting, [2, 0]);
    assert_eq!(o.read, [("Now.".to_string(), "interrupt"), ("Later.".to_string(), "after_step")]);
    assert_eq!(o.second, 0, "a second read delivers nothing");
    let delivered: Vec<_> =
        ended.steering.iter().filter(|e| e.state == "delivered").map(|e| e.text.as_str()).collect();
    assert_eq!(delivered.len(), 2, "RST-FR-ANKF: the log records the deliveries");
}
