//! The agents that a drift check can use (AIC-FR-HOCA, AIC-FR-PQKU,
//! PAB-FR-FUAV, IMA-FR-JZOB, DRF-FR-VGRB, DRF-FR-PLCW, DRF-FR-WQHM): each CLI and each protocol backend
//! that serves the review, on the same terms.

use super::*;
use crate::agent_protocols::{
    A2aCardSummary, CardSkill, CodeExchange, Protocol, ProtocolBackendRecord, StageBinding, Stages,
    Transport,
};
use crate::agentic::{AgenticRecord, PathOrigin};
use crate::factory::drift::start::{hld_is_ignored, require_agent};
use crate::implementation_agents::{resolver, AgentIdentity, AgentRole};

fn cli(vendor: &str) -> AgenticRecord {
    AgenticRecord {
        vendor: vendor.into(),
        binary_path: Some(format!("/opt/agents/{vendor}")),
        path_origin: PathOrigin::Detected,
        ..AgenticRecord::default()
    }
}

/// A verified backend, where `review` says whether it serves the review.
fn backend(
    id: &str,
    protocol: Protocol,
    exchange: CodeExchange,
    review: bool,
) -> ProtocolBackendRecord {
    let a2a = protocol == Protocol::A2a;
    let binding = || StageBinding { skill_id: a2a.then(|| "read".to_string()) };
    ProtocolBackendRecord {
        id: id.into(),
        name: id.into(),
        protocol,
        transport: if a2a { Transport::A2aJsonrpc } else { Transport::AcpWebsocket },
        url: Some("https://agent.example/".into()),
        verified_at: Some("2026-12-18T10:00:00Z".into()),
        code_exchange: exchange,
        stages: Stages { work: Some(binding()), review: review.then(binding) },
        card: a2a.then(|| A2aCardSummary {
            streaming: true,
            skills: vec![CardSkill { id: "read".into(), ..Default::default() }],
            ..Default::default()
        }),
        ..ProtocolBackendRecord::default()
    }
}

fn image_of(fx: &Fixture, vendor: &str) {
    let access = fx.app.state::<crate::fs::FsAccessState>().get().expect("an instance");
    crate::project_settings::save_project_vendor_image_to(
        &crate::fs::RootFs::new(fx.root(), access),
        vendor,
        &crate::project_settings::images::ProjectVendorImage {
            image_name: "acme/agent".into(),
            tag: Some("latest".into()),
            dockerfile: None,
            build_context: None,
        },
    )
    .expect("an image");
}

// AIC-FR-HOCA, AIC-FR-PQKU, AIC-FR-ZTTQ, PAB-FR-FUAV, IMA-FR-JZOB, DRF-FR-VGRB,
// DRF-FR-PLCW: one table over the agents. Each one that the author chooses for the drift check
// is the one that runs it, and one that cannot start refuses with its cause.
#[test]
fn each_agent_of_the_author_runs_a_drift_check_or_says_why_not() {
    use CodeExchange::{GitBranch, ServedWorkspace};
    const SAME: &str = "";
    let rows = [
        // The agent of the row, who runs the turn, whether it reads a pushed
        // branch, and the cause of a refusal.
        (SAME, "cli:claude_code", false, None),
        ("claude_code", "cli:claude_code", false, None),
        ("codex", "cli:codex", false, None),
        ("mistral_vibe", "cli:mistral_vibe", false, None),
        ("protocol:acp-files", "acp:acp-files", false, None),
        ("protocol:acp-branch", "acp:acp-branch", true, Some("exchange_no_remote")),
        ("protocol:a2a", "a2a:a2a", true, Some("exchange_no_remote")),
        ("protocol:a2a-work", "a2a:a2a-work", true, Some("stage_not_served")),
        ("protocol:gone", ":gone", true, Some("backend_not_verified")),
    ];
    for (chosen, runs, pushed, cause) in rows {
        // DRT-FR-QCTB: the name that the default agent says.
        let named = match chosen {
            "codex" => "Codex",
            "mistral_vibe" => "Mistral Vibe",
            backend if backend.starts_with("protocol:") => backend.trim_start_matches("protocol:"),
            _ => "Claude Code",
        };
        let fx = Fixture::new();
        fx.allow_execution();
        fx.protocol_backends(vec![
            backend("acp-files", Protocol::Acp, ServedWorkspace, true),
            backend("acp-branch", Protocol::Acp, GitBranch, true),
            backend("a2a", Protocol::A2a, GitBranch, true),
            backend("a2a-work", Protocol::A2a, GitBranch, false),
        ]);
        let store = fx.app.state::<crate::global_settings::GlobalSettingsStore>();
        let sol = || Some("gpt-6.2-sol".to_string());
        let codex = AgenticRecord { selected_model: sol(), ..cli("codex") };
        let clis = vec![cli("claude_code"), codex, cli("mistral_vibe")];
        store.save_agentic_registry(clis, Some("claude_code".into())).expect("three CLIs");
        ["codex", "mistral_vibe"].iter().for_each(|vendor| image_of(&fx, vendor));
        let key = fx.project_key();
        if chosen != SAME {
            store.save_agentic_stage_override(&key, "drift_check", Some(chosen)).expect("a stage");
        }
        let agent = resolver::agent_to_check(&fx.app, &key, AgentRole::DriftCheck).expect(chosen);
        let identity = match agent.identity() {
            AgentIdentity::Cli { vendor } => format!("cli:{vendor}"),
            // A backend that is gone has no protocol of its own any more.
            AgentIdentity::Protocol { backend_id, .. } if backend_id == "gone" => ":gone".into(),
            AgentIdentity::Protocol { backend_id, protocol, .. } => {
                format!("{protocol}:{backend_id}")
            }
        };
        assert_eq!(identity, runs, "{chosen}");
        if !matches!(chosen, "protocol:gone" | "protocol:a2a-work") {
            let selection = resolver::selection_of(&fx.app, AgentRole::DriftCheck);
            assert_eq!(selection.agent, named);
            assert_eq!(selection.model, sol().filter(|_| chosen == "codex"), "{chosen}");
        }
        if chosen != "protocol:gone" {
            assert_eq!(agent.reads_pushed_code(), pushed, "{chosen}");
        }
        let root = crate::factory::settings::project_root(&fx.app).unwrap();
        let refused = require_agent(&fx.app, &key, &root).err();
        let found = refused.as_ref().map(|e| {
            assert_eq!(e.code, "agent_unavailable", "{chosen}");
            e.key.as_deref().unwrap().split(':').next().unwrap().to_string()
        });
        assert_eq!(found.as_deref(), cause, "{chosen}");
    }
}

// DRF-FR-WQHM, GBX-FR-MRUE: an agent that reads a pushed branch gets the
// uncommitted HLD with the snapshot of the exchange, but not one that Git ignores
// and does not track.
#[test]
fn only_an_ignored_hld_file_is_kept_out_of_a_pushed_branch() {
    let fx = Fixture::new();
    std::fs::create_dir_all(fx.root().join("docs")).unwrap();
    std::fs::write(fx.root().join("docs/HLD.md"), "- **RUN-1 End.** Text.\n").unwrap();
    fx.allow_execution();
    fx.protocol_backends(vec![backend("a2a", Protocol::A2a, CodeExchange::GitBranch, true)]);
    let root = crate::factory::settings::project_root(&fx.app).unwrap();
    assert!(!hld_is_ignored(&root), "not committed, and not ignored");
    std::fs::write(fx.root().join(".gitignore"), "docs/\n").unwrap();
    assert!(hld_is_ignored(&root), "ignored");
    let key = fx.project_key();
    let cause = || require_agent(&fx.app, &key, &root).err().and_then(|e| e.key);
    assert_eq!(cause(), None, "a CLI reads the files of the checkout");
    let store = fx.app.state::<crate::global_settings::GlobalSettingsStore>();
    store.save_agentic_stage_override(&key, "drift_check", Some("protocol:a2a")).expect("a stage");
    assert_eq!(cause().as_deref(), Some("hld_ignored"));
    let repo = fx.repo();
    let mut index = repo.index().unwrap();
    index.add_path(Path::new("docs/HLD.md")).unwrap();
    index.write().unwrap();
    assert!(!hld_is_ignored(&root), "ignored, and tracked all the same");
}
