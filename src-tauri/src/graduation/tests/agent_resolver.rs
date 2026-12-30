//! Which agent a role of a run is bound to, and what a dispatch does with it
//! (IMA-FR-HTJC, IMA-FR-XOPN, IMA-FR-YBGL).

use super::*;
use crate::agent_protocols::{Protocol, ProtocolBackendRecord, StageBinding, Stages, Transport};
use crate::agentic::{AgenticRecord, PathOrigin};
use crate::graduation::driver::scripted::TurnScript as _;
use crate::graduation::driver::GraduationDispatch;
use crate::implementation_agents::{
    resolver, AgentIdentity, AgentRole, ImplementationAgent, StartStep, SteeringWay, TurnFailure,
    TurnFuture,
};

fn cli(vendor: &str) -> AgenticRecord {
    AgenticRecord {
        vendor: vendor.into(),
        binary_path: Some(format!("/opt/agents/{vendor}")),
        path_origin: PathOrigin::Detected,
        ..AgenticRecord::default()
    }
}

fn backend(id: &str, protocol: Protocol, transport: Transport) -> ProtocolBackendRecord {
    let skill = |id: &str| (protocol == Protocol::A2a).then(|| id.to_string());
    ProtocolBackendRecord {
        id: id.into(),
        name: id.into(),
        protocol,
        transport,
        url: Some("https://agent.example/".into()),
        verified_at: Some("2026-12-18T10:00:00Z".into()),
        stages: Stages {
            work: Some(StageBinding { skill_id: skill("code") }),
            review: Some(StageBinding { skill_id: skill("code") }),
        },
        card: (protocol == Protocol::A2a).then(|| crate::agent_protocols::A2aCardSummary {
            streaming: true,
            skills: vec![crate::agent_protocols::CardSkill {
                id: "code".into(),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..ProtocolBackendRecord::default()
    }
}

// IMA-FR-HTJC, IMA-FR-XOPN, IMA-FR-LTAM, AIC-FR-ZTTQ, FOR-FR-TFKN: each role
// binds the adapter that its stage selects, the work and the review apart. The
// override of a Factory item comes before the one of the project, and a role
// with no override takes the CLI of the project.
#[test]
fn each_role_binds_the_agent_that_its_stage_selects() {
    use AgentRole::{DriftCheck, PrMaintenance, Review, SemanticRebase, Work};
    let fx = Fixture::new();
    fx.allow_execution();
    let store = fx.app.state::<crate::global_settings::GlobalSettingsStore>();
    store
        .save_agentic_registry(vec![cli("claude_code"), cli("codex")], Some("claude_code".into()))
        .expect("two CLIs");
    store
        .save_protocol_registry(vec![
            backend("remote", Protocol::A2a, Transport::A2aJsonrpc),
            backend("served", Protocol::Acp, Transport::AcpWebsocket),
        ])
        .expect("two backends");
    let key = fx.project_key();
    store.save_agentic_stage_override(&key, "work", Some("protocol:remote")).expect("work");
    store.save_agentic_stage_override(&key, "review", Some("codex")).expect("review");
    store.save_agentic_stage_override(&key, "semantic_rebase", Some("codex")).expect("rebase");
    store.save_agentic_stage_override(&key, "drift_check", Some("codex")).expect("drift");
    let item =
        std::collections::BTreeMap::from([("review".to_string(), "protocol:served".to_string())]);

    for (role, overrides, expected, steering) in [
        (Work, None, "a2a:remote", SteeringWay::Prompt),
        (Review, None, "cli:codex", SteeringWay::OnRead),
        (Review, Some(&item), "acp:served", SteeringWay::Prompt),
        (Work, Some(&item), "a2a:remote", SteeringWay::Prompt),
        (SemanticRebase, None, "cli:codex", SteeringWay::OnRead),
        (PrMaintenance, Some(&item), "cli:claude_code", SteeringWay::OnRead),
        (DriftCheck, None, "cli:codex", SteeringWay::OnRead),
    ] {
        let agent = resolver::agent_for(&fx.app, &key, role, overrides).expect("an agent");
        let bound = match agent.identity() {
            AgentIdentity::Cli { vendor } => format!("cli:{vendor}"),
            AgentIdentity::Protocol { protocol, backend_id, .. } => {
                format!("{protocol}:{backend_id}")
            }
        };
        assert_eq!((bound.as_str(), agent.steering()), (expected, steering), "{role:?}");
    }
}

type Overrides = BTreeMap<String, String>;

/// A seam that gives another agent at each call, or none where `turns` is
/// absent.
#[derive(Default)]
struct CountingSeam {
    turns: Option<Arc<ScriptedDispatch>>,
    /// The role and the overrides of each call.
    asked: Mutex<Vec<(AgentRole, Option<Overrides>)>>,
    /// For each turn, the agent that ran it and the live turn of the run.
    ran: Mutex<Vec<(AgentIdentity, Option<AgentIdentity>)>>,
}

struct CountedAgent<'a> {
    seam: &'a CountingSeam,
    turns: &'a ScriptedDispatch,
    app: &'a tauri::AppHandle<Runtime>,
    project_key: &'a str,
    identity: AgentIdentity,
}

impl GraduationDispatch<Runtime> for CountingSeam {
    fn agent_for<'a>(
        &'a self,
        app: &'a tauri::AppHandle<Runtime>,
        project_key: &'a str,
        role: AgentRole,
        overrides: Option<&Overrides>,
    ) -> Result<Box<dyn ImplementationAgent + 'a>, TurnFailure> {
        let mut asked = self.asked.lock().unwrap();
        asked.push((role, overrides.cloned()));
        let turns = self.turns.as_deref().ok_or_else(|| resolver::unresolved("none"))?;
        let identity = AgentIdentity::Cli { vendor: format!("agent-{}", asked.len()) };
        Ok(Box::new(CountedAgent { seam: self, turns, app, project_key, identity }))
    }
}

impl ImplementationAgent for CountedAgent<'_> {
    fn identity(&self) -> AgentIdentity {
        self.identity.clone()
    }

    fn steering(&self) -> SteeringWay {
        SteeringWay::OnRead
    }

    fn check_start(&self, _role: AgentRole, _step: StartStep) -> Result<(), String> {
        Ok(())
    }

    fn run_turn(&self, turn: AgentTurn) -> TurnFuture<'_> {
        let run = &crate::graduation::list_graduation_queue(self.app.clone(), Default::default())
            .expect("the queue")
            .runs[0];
        let live = run.live_turn.as_ref().map(|live| live.backend.clone());
        self.seam.ran.lock().unwrap().push((self.identity.clone(), live));
        self.turns.dispatch_graduation_turn(self.app, self.project_key, turn)
    }
}

fn drive_with(fx: &Fixture, run: &GraduationRun, seam: Arc<CountingSeam>) -> GraduationRun {
    crate::graduation::driver::drive_for_test(&fx.app, &run.id, &run.queue_key(), seam);
    fx.reload(&run.id)
}

// IMA-FR-YBGL, GXD-FR-LTVQ, FOR-FR-KNKB: each dispatch asks for its agent one
// time, with the stage overrides of the run, and the live turn names the agent
// that runs the turn.
#[test]
fn a_dispatch_resolves_its_agent_one_time() {
    let fx = Fixture::new();
    let stream = fx.stream("editor");
    let mut run = fx.enqueue(&stream, "Write the panel.");
    let overrides = Overrides::from([("review".to_string(), "codex".to_string())]);
    run.stage_overrides = Some(overrides.clone());
    crate::graduation::save_run(&fx.app, &mut run).expect("saved");
    let seam = Arc::new(CountingSeam {
        turns: Some(ScriptedDispatch::new(vec![
            Turn::work().writing("src/panel.ts", "1\n"),
            Turn::ready(),
        ])),
        ..Default::default()
    });
    let done = drive_with(&fx, &run, seam.clone());

    assert_eq!(done.state, GraduationRunState::Completed, "{:?}", done.interruption);
    assert_eq!(
        *seam.asked.lock().unwrap(),
        [(AgentRole::Work, Some(overrides.clone())), (AgentRole::Review, Some(overrides))]
    );
    let agent = |n: u32| AgentIdentity::Cli { vendor: format!("agent-{n}") };
    assert_eq!(*seam.ran.lock().unwrap(), [(agent(1), Some(agent(1))), (agent(2), Some(agent(2)))]);
}

// GXD-FR-XEUX, IMA-FR-BIDY: a project that resolves no agent rests the run with
// the correction, and no turn was live.
#[test]
fn a_run_with_no_agent_rests_with_the_correction() {
    let fx = Fixture::new();
    let stream = fx.stream("editor");
    let run = fx.enqueue(&stream, "Write the panel.");
    let rested = drive_with(&fx, &run, Arc::new(CountingSeam::default()));

    assert_eq!(rested.state, GraduationRunState::Interrupted);
    let stop = rested.interruption.expect("a stop");
    assert_eq!(stop.reason, GraduationInterruptionReason::LaunchFailed);
    assert!(
        stop.detail.contains("Choose one in Settings → Project basics → Project"),
        "{}",
        stop.detail
    );
    assert!(rested.live_turn.is_none() && rested.work_backend.is_none());
}
