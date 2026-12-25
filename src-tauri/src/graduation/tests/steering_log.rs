//! The run's steering log and the author's two commands
//! (`RST-run-steering.md`), driven through the production loop with the
//! execution agent removed at the dispatch seam.

use std::collections::VecDeque;

use tauri::Listener;

use crate::agent_protocols::{
    PermissionPolicy, Protocol, ProtocolBackendRecord, StageBinding, Stages, Transport,
};
use crate::implementation_agents::protocol::{
    AgentTaskRequest, Cancellation, ExecutionControls, LimitName,
};
use crate::implementation_agents::{SteeringInbox, SteeringMode};
use crate::logging::{LogFilter, BUFFER};

use super::*;

/// What a hook does inside one turn: it gets the app and the turn's inbox.
type Hook = Box<dyn FnOnce(&tauri::AppHandle<Runtime>, Option<Arc<dyn SteeringInbox>>) + Send>;

/// The scripted seam, with a hook for each turn that runs before the turn
/// answers.
struct SteeringDispatch {
    inner: Arc<ScriptedDispatch>,
    hooks: Mutex<VecDeque<Option<Hook>>>,
}

impl crate::graduation::driver::scripted::TurnScript for SteeringDispatch {
    fn probe_graduation_image<'a>(
        &'a self,
        app: &'a tauri::AppHandle<Runtime>,
        project_key: &'a str,
        request: crate::implementation_agents::ToolCheck,
    ) -> crate::implementation_agents::ToolCheckFuture<'a> {
        self.inner.probe_graduation_image(app, project_key, request)
    }

    fn dispatch_graduation_turn<'a>(
        &'a self,
        app: &'a tauri::AppHandle<Runtime>,
        project_key: &'a str,
        request: AgentTurn,
    ) -> crate::implementation_agents::TurnFuture<'a> {
        if let Some(hook) = self.hooks.lock().unwrap().pop_front().flatten() {
            hook(app, request.author.steering.clone());
        }
        self.inner.dispatch_graduation_turn(app, project_key, request)
    }
}

/// A stream run whose `work` stage runs on an ACP backend. The `review`
/// stage stays on the agent CLI.
fn protocol_run(fx: &Fixture) -> GraduationRun {
    let store = fx.app.state::<crate::global_settings::GlobalSettingsStore>();
    store
        .save_protocol_registry(vec![ProtocolBackendRecord {
            id: "pab-1".into(),
            name: "Gemini coder".into(),
            protocol: Protocol::Acp,
            transport: Transport::AcpWebsocket,
            url: Some("wss://agent.example/acp".into()),
            permission_policy: PermissionPolicy::AskAuthor,
            verified_at: Some("2026-12-18T10:00:00Z".into()),
            stages: Stages { work: Some(StageBinding { skill_id: None }), review: None },
            ..ProtocolBackendRecord::default()
        }])
        .expect("registry");
    store
        .save_agentic_stage_override(&fx.project_key(), "work", Some("protocol:pab-1"))
        .expect("override");
    let stream = fx.stream("editor");
    fx.enqueue(&stream, "Write the panel.")
}

pub(super) fn steer(
    app: &tauri::AppHandle<Runtime>,
    run_id: &str,
    text: &str,
    mode: SteeringMode,
) -> Result<SteeringEntry, String> {
    crate::graduation::steer_graduation_turn(
        app.clone(),
        run_id.to_string(),
        text.to_string(),
        mode,
        Default::default(),
    )
}

pub(super) fn withdraw(
    app: &tauri::AppHandle<Runtime>,
    run_id: &str,
    steering_id: &str,
) -> Result<SteeringEntry, String> {
    crate::graduation::withdraw_graduation_steering(
        app.clone(),
        run_id.to_string(),
        steering_id.to_string(),
        Default::default(),
    )
}

/// What the hooks saw.
#[derive(Default)]
struct Observed {
    first: Option<SteeringEntry>,
    during: Vec<SteeringEntry>,
    refusals: Vec<String>,
    withdrawn: Option<SteeringEntry>,
    taken: Vec<String>,
    review_refusal: Option<String>,
}

/// The events of the steering log.
pub(super) fn collect_events(fx: &Fixture) -> Arc<Mutex<Vec<serde_json::Value>>> {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = seen.clone();
    fx.app.listen(GRADUATION_STEERING_CHANGED, move |event| {
        sink.lock().unwrap().push(serde_json::from_str(event.payload()).unwrap());
    });
    seen
}

// RST-FR-MWAE, RST-FR-BXLC, RST-FR-ODKU, RST-FR-TIYN, RST-FR-WQFY,
// RST-FR-KCPL, RST-FR-VYNG, RST-FR-ADRQ, RST-FR-NUZP, RST-FR-RJIM: during a
// live protocol turn, the commands add, refuse, and withdraw entries; the
// turn's inbox delivers the `interrupt` entry first; the entry left queued is
// undelivered when the turn ends; a live CLI turn refuses steering; the log
// is durable; the review turn carries the delivered entry alone; every change
// is an event without text, and every command one log record without text.
#[test]
fn a_live_protocol_turn_keeps_a_steering_log() {
    let fx = Fixture::new();
    let run = protocol_run(&fx);
    let events = collect_events(&fx);
    let observed = Arc::new(Mutex::new(Observed::default()));
    let (seen, run_id) = (observed.clone(), run.id.clone());
    let work: Hook = Box::new(move |app, inbox| {
        let mut o = seen.lock().unwrap();
        o.first = steer(app, &run_id, "  Use the cache.  ", SteeringMode::Interrupt).ok();
        let after = steer(app, &run_id, "Also the empty case.", SteeringMode::AfterStep).unwrap();
        let third = steer(app, &run_id, "Third message", SteeringMode::AfterStep).unwrap();
        o.withdrawn = withdraw(app, &run_id, &third.id).ok();
        o.refusals.push(withdraw(app, &run_id, &third.id).unwrap_err());
        o.refusals.push(withdraw(app, &run_id, "no-such-entry").unwrap_err());
        o.refusals.push(steer(app, &run_id, " \n ", SteeringMode::Interrupt).unwrap_err());
        let long = "a".repeat(8001);
        o.refusals.push(steer(app, &run_id, &long, SteeringMode::AfterStep).unwrap_err());
        let inbox = inbox.expect("GXD-FR-GBBC: the run's steering inbox");
        // RST-FR-ZNEV: the `interrupt` entry first; an `after_step` entry
        // only after a normal end.
        o.taken.extend(inbox.take(false).map(|m| m.id));
        assert!(inbox.take(false).is_none());
        let first_id = o.first.as_ref().unwrap().id.clone();
        o.refusals.push(withdraw(app, &run_id, &first_id).unwrap_err());
        o.during = crate::graduation::load_run(app, &run_id).unwrap().steering;
        let _ = after;
    });
    let (seen, run_id) = (observed.clone(), run.id.clone());
    let review: Hook = Box::new(move |app, _| {
        // The fixture holds no verified agent CLI, so the review turn's live
        // turn is set as a CLI turn resolves it (GXD-FR-LTVQ), and ended
        // again by the hook.
        let generation = crate::graduation::live_turn::next_generation();
        crate::graduation::live_turn::begin(
            &run_id,
            generation,
            LiveTurn {
                turn_kind: "review".into(),
                backend: crate::implementation_agents::AgentIdentity::Cli {
                    vendor: "claude_code".into(),
                },
                steerable: false,
                delivery: Default::default(),
            },
        );
        seen.lock().unwrap().review_refusal =
            steer(app, &run_id, "Look again.", SteeringMode::Interrupt).err();
        assert!(crate::graduation::live_turn::end(&run_id, generation));
    });
    let inner =
        ScriptedDispatch::new(vec![Turn::work().writing("src/panel.ts", "1\n"), Turn::ready()]);
    let dispatch = Arc::new(SteeringDispatch {
        inner: inner.clone(),
        hooks: Mutex::new(VecDeque::from([Some(work), Some(review)])),
    });
    crate::graduation::driver::drive_for_test(
        &fx.app,
        &run.id,
        &run.queue_key(),
        dispatch as Arc<dyn crate::graduation::driver::GraduationDispatch<Runtime>>,
    );
    let done = fx.reload(&run.id);
    assert_eq!(done.state, GraduationRunState::Completed);
    let o = observed.lock().unwrap();

    // RST-FR-MWAE, RST-FR-ODKU: the entry as the command returned it.
    let first = o.first.clone().expect("the first entry");
    assert_eq!(first.text, "Use the cache.", "the text is trimmed");
    assert_eq!((first.mode.as_str(), first.state.as_str()), ("interrupt", "queued"));
    assert_eq!((first.turn_kind.as_str(), first.pass), ("work", 1));
    assert!(!first.submitted_at.is_empty());
    assert!(first.delivered_at.is_none());
    // RST-FR-WQFY, RST-FR-MWAE: the refusals, in order.
    assert_eq!(o.withdrawn.as_ref().map(|e| e.state.as_str()), Some("withdrawn"));
    assert_eq!(
        o.refusals,
        ["not_queued", "not_found", "text_empty", "text_too_long", "not_queued"]
    );
    assert_eq!(o.taken, std::slice::from_ref(&first.id));
    // RST-FR-TIYN: three entries, the refused ones recorded nothing.
    let states: Vec<&str> = o.during.iter().map(|e| e.state.as_str()).collect();
    assert_eq!(states, ["delivered", "queued", "withdrawn"]);
    // RST-FR-BXLC: the review turn runs on the CLI.
    assert_eq!(o.review_refusal.as_deref(), Some("steering_unsupported"));

    // RST-FR-KCPL, RST-FR-VYNG: the log on disk after the run ended.
    let states: Vec<&str> = done.steering.iter().map(|e| e.state.as_str()).collect();
    assert_eq!(states, ["delivered", "undelivered", "withdrawn"]);
    assert!(done.steering[0].delivered_at.is_some());
    assert!(done.steering[1].delivered_at.is_none());

    // RST-FR-ADRQ: the review turn carries the delivered entry alone.
    let review_input = inner.seen.lock().unwrap()[1].input.clone();
    assert_eq!(
        review_input["author_steering"],
        serde_json::json!([{ "text": "Use the cache.", "from": "author", "turn_kind": "work", "pass": 1 }])
    );
    let work_input = inner.seen.lock().unwrap()[0].input.clone();
    assert!(work_input.get("author_steering").is_none(), "nothing delivered before the work");

    // RST-FR-BXLC: a run with no live turn, and a run that does not exist.
    assert_eq!(
        steer(&fx.app, &run.id, "Too late.", SteeringMode::Interrupt).unwrap_err(),
        "no_live_turn"
    );
    assert_eq!(
        steer(&fx.app, "no-such-run", "x", SteeringMode::Interrupt).unwrap_err(),
        "run_not_found"
    );
    assert_eq!(withdraw(&fx.app, "no-such-run", "x").unwrap_err(), "run_not_found");
    assert_eq!(fx.reload(&run.id).steering.len(), 3, "refusals record nothing");

    // RST-FR-NUZP: one event for each change, with no text.
    let events = events.lock().unwrap().clone();
    let changes: Vec<(String, String)> = events
        .iter()
        .map(|e| {
            (e["steeringId"].as_str().unwrap().to_string(), e["state"].as_str().unwrap().into())
        })
        .collect();
    let id = |n: usize| done.steering[n].id.clone();
    assert_eq!(
        changes,
        [
            (id(0), "queued".to_string()),
            (id(1), "queued".to_string()),
            (id(2), "queued".to_string()),
            (id(2), "withdrawn".to_string()),
            (id(0), "delivered".to_string()),
            (id(1), "undelivered".to_string()),
        ]
    );
    assert!(events.iter().all(|e| e["runId"] == run.id.as_str()));
    let rendered = serde_json::to_string(&events).unwrap();
    assert!(!rendered.contains("cache") && !rendered.contains("empty case"));

    // RST-FR-RJIM: one record for each command, with the ids and the
    // outcome, and no text.
    let records: Vec<_> = BUFFER
        .query(&LogFilter::default(), None, 5000)
        .unwrap()
        .records
        .into_iter()
        .filter(|r| r.message.starts_with("graduation steering command"))
        .filter(|r| r.fields.get("run_id").and_then(|v| v.as_str()) == Some(run.id.as_str()))
        .collect();
    let outcomes: Vec<&str> =
        records.iter().map(|r| r.fields["outcome"].as_str().unwrap()).collect();
    assert_eq!(
        outcomes,
        [
            "queued",
            "queued",
            "queued",
            "withdrawn",
            "not_queued",
            "not_found",
            "text_empty",
            "text_too_long",
            "not_queued",
            "steering_unsupported",
            "no_live_turn",
        ]
    );
    for record in &records {
        assert!(record.fields.contains_key("steering_id") && record.fields.contains_key("mode"));
    }
    let rendered = serde_json::to_string(&records).unwrap();
    assert!(!rendered.contains("cache") && !rendered.contains("Third message"));
}

// RST-FR-KCPL: a pause undelivers every entry that waits, at once.
#[test]
fn a_pause_leaves_the_queued_steering_undelivered() {
    let fx = Fixture::new();
    let run = protocol_run(&fx);
    let observed = Arc::new(Mutex::new(Vec::<SteeringEntry>::new()));
    let (seen, run_id) = (observed.clone(), run.id.clone());
    let work: Hook = Box::new(move |app, _| {
        steer(app, &run_id, "After this step.", SteeringMode::AfterStep).unwrap();
        crate::graduation::pause_graduation_run(app.clone(), run_id.clone(), Default::default())
            .expect("paused");
        *seen.lock().unwrap() = crate::graduation::load_run(app, &run_id).unwrap().steering;
    });
    let inner = ScriptedDispatch::new(vec![Turn::work()]);
    let dispatch =
        Arc::new(SteeringDispatch { inner, hooks: Mutex::new(VecDeque::from([Some(work)])) });
    crate::graduation::driver::drive_for_test(
        &fx.app,
        &run.id,
        &run.queue_key(),
        dispatch as Arc<dyn crate::graduation::driver::GraduationDispatch<Runtime>>,
    );
    let at_pause = observed.lock().unwrap().clone();
    assert_eq!(at_pause.len(), 1);
    assert_eq!(at_pause[0].state, "undelivered");
    let rested = fx.reload(&run.id);
    assert_eq!(rested.steering[0].state, "undelivered");
}

/// A delivered entry of `text`.
fn delivered(id: &str, text: &str, at: &str) -> SteeringEntry {
    SteeringEntry {
        id: id.into(),
        text: text.into(),
        mode: "after_step".into(),
        by: Default::default(),
        state: "delivered".into(),
        turn_kind: "work".into(),
        pass: 1,
        submitted_at: "2026-12-18T10:00:00.000Z".into(),
        delivered_at: Some(at.into()),
        delivery_seq: None,
    }
}

// RST-FR-ADRQ: the input carries the delivered entries in delivery order and
// no other entry, and the field counts in the input limit of EAC-FR-08.
#[test]
fn author_steering_is_in_delivery_order_and_counts_in_the_input_limit() {
    let mut run = GraduationRun::new_for_test("g1", "d1", "2026-12-18T10:00:00Z");
    run.input.prompt = "Write the panel.".into();
    run.steering = vec![
        delivered("s1", "second", "2026-12-18T10:00:02.000Z"),
        SteeringEntry { state: "withdrawn".into(), ..delivered("s2", "gone", "") },
        delivered("s3", "first", "2026-12-18T10:00:01.000Z"),
    ];
    let input = crate::graduation::driver::task_input::compose_input(
        &run,
        crate::graduation::driver::phases::PART_REVIEW,
        crate::graduation::driver::task_input::PURPOSE_GENERATE,
    );
    let texts: Vec<&str> = input.author_steering.iter().map(|e| e.text.as_str()).collect();
    assert_eq!(texts, ["first", "second"]);

    let big = "a".repeat(8000);
    run.steering = (0..70).map(|n| delivered(&format!("s{n}"), &big, "t")).collect();
    let input = crate::graduation::driver::task_input::compose_input(
        &run,
        crate::graduation::driver::phases::PART_WORK,
        crate::graduation::driver::task_input::PURPOSE_GENERATE,
    );
    let task = AgentTaskRequest {
        protocol_version: crate::implementation_agents::protocol::PROTOCOL_VERSION,
        instruction: "Work.".into(),
        input: Some(input.to_map()),
        result_contract: None,
        resume: None,
        execution: ExecutionControls {
            cancellation: Cancellation::CallerControlled,
            timeout_ms: 60_000,
        },
    };
    assert_eq!(task.check_limits(), Err(LimitName::Input));
}
