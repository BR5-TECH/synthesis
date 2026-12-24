//! Which agent a role of a run is bound to (IMA-FR-HTJC, IMA-FR-XOPN).

use super::*;
use crate::agent_protocols::{Protocol, ProtocolBackendRecord, StageBinding, Stages, Transport};
use crate::agentic::{AgenticRecord, PathOrigin};
use crate::implementation_agents::{resolver, AgentIdentity, AgentRole, SteeringWay};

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
// with no stage takes the CLI of the project.
#[test]
fn each_role_binds_the_agent_that_its_stage_selects() {
    use AgentRole::{PrMaintenance, Review, SemanticRebase, Work};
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
    let item =
        std::collections::BTreeMap::from([("review".to_string(), "protocol:served".to_string())]);

    for (role, overrides, expected, steering) in [
        (Work, None, "a2a:remote", SteeringWay::Prompt),
        (Review, None, "cli:codex", SteeringWay::OnRead),
        (Review, Some(&item), "acp:served", SteeringWay::Prompt),
        (Work, Some(&item), "a2a:remote", SteeringWay::Prompt),
        (SemanticRebase, None, "cli:claude_code", SteeringWay::OnRead),
        (PrMaintenance, Some(&item), "cli:claude_code", SteeringWay::OnRead),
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
