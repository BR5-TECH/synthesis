//! The registry of the CLI adapters, and what an adapter must give.

use crate::agentic::{AgentLaunchCredential, LaunchMaterial};
use crate::implementation_agents::activity::ActivityKind;
use crate::implementation_agents::protocol::EnvelopeInvalid;
use crate::implementation_agents::{AgentTurn, TurnWorkspace};
use crate::tools::agent_exec::adapter::request_of;
use crate::tools::agent_exec::cli_agents::*;
use crate::tools::agent_exec::compose_turn::Basis;
use crate::tools::agent_exec::place::Place;

use super::*;

const SOURCES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/src");

/// The production lines of each Rust file under `root`, with no comment. `skip`
/// holds the paths, from `src/`, that a scan does not cover: a file, or a folder
/// with a slash at its end.
pub(in crate::tools::agent_exec) fn code_under(root: &str, skip: &[&str]) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut open = vec![std::path::Path::new(SOURCES).join(root)];
    while let Some(path) = open.pop() {
        if path.is_dir() {
            open.extend(std::fs::read_dir(&path).unwrap().map(|entry| entry.unwrap().path()));
            continue;
        }
        let name = path.strip_prefix(SOURCES).unwrap().to_string_lossy().replace('\\', "/");
        let test = name.contains("tests") || name.contains("fake") || name.contains("mock");
        if !name.ends_with(".rs")
            || test
            || skip.iter().any(|s| name == *s || (s.ends_with('/') && name.starts_with(s)))
        {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        let production = text.split("\n#[cfg(test)]\nmod ").next().unwrap_or_default();
        let code = production
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        found.push((name, code));
    }
    assert!(!found.is_empty(), "{root} holds code");
    found
}

// IMA-FR-EUHN: the loop, the start checks, the stream update turn, and the
// spend ledger know the port alone. A new agent then changes none of them.
#[test]
fn the_run_names_no_adapter_no_vendor_and_no_place() {
    let forbidden = [
        "agent_exec",
        "cli_agents",
        "implementation_agents::acp",
        "implementation_agents::a2a",
        "implementation_agents::connected",
        "docker",
        "sandbox",
        "devcontainer",
    ];
    for root in [
        "graduation/driver.rs",
        "graduation/driver",
        "graduation/start_preflight.rs",
        "graduation/live_turn.rs",
        "streams/semantic_turn.rs",
        "streams/updating.rs",
        "streams/update_job.rs",
        "factory/spend",
    ] {
        for (name, code) in code_under(root, &["graduation/driver/scripted.rs"]) {
            let code = code.to_lowercase();
            for word in forbidden.into_iter().chain(known().map(|facts| facts.executable)) {
                assert!(!code.contains(word), "{name} names {word}");
            }
        }
    }
}

// IMA-FR-NZGV: no step of a launch names a vendor. The one exception is the
// variable that a gateway launch of Claude Code sets, which the VM network
// reads.
#[test]
fn no_launch_step_names_a_vendor() {
    let skip = [
        "tools/agent_exec/cli_agents.rs",
        "tools/agent_exec/cli_agents/",
        "tools/agent_exec/sandbox/gateway.rs",
    ];
    let mut files = code_under("tools/agent_exec.rs", &skip);
    files.extend(code_under("tools/agent_exec", &skip));
    // IMA-FR-FHPO: the terminals read the registry too.
    files.extend(code_under("terminals", &[]));
    for (name, code) in files {
        let code = code.to_lowercase();
        for vendor in known().map(|facts| facts.executable) {
            assert!(!code.contains(vendor), "{name} names {vendor}");
        }
    }
}

// IMA-FR-TKLW: an adapter of a CLI knows no place where it runs.
#[test]
fn a_cli_adapter_names_no_place() {
    let mut files = code_under("tools/agent_exec/cli_agents.rs", &[]);
    files.extend(code_under("tools/agent_exec/cli_agents", &[]));
    for (name, code) in files {
        for word in ["place::", "sandbox::", "remote::", "docker_in_docker", "devcontainer_launch"]
        {
            assert!(!code.contains(word), "{name} names {word}");
        }
    }
}

// IMA-FR-FHPO, AIC-FR-01, EAC-FR-04: the CLIs in their stable order, the ones
// that can run, and the one list of the frontend, which holds the same facts.
#[test]
fn the_frontend_list_holds_the_facts_of_the_registry() {
    let ids: Vec<_> = known().map(|facts| facts.id).collect();
    assert_eq!(ids, ["claude_code", "codex", "mistral_vibe", "opencode"]);
    let frontend = include_str!("../../../../../src/cliVendors.ts");
    let rows: Vec<_> =
        frontend.lines().map(str::trim).filter(|line| line.starts_with("{ id: ")).collect();
    let expected: Vec<_> = REGISTRY
        .iter()
        .map(|entry| {
            let CliFacts { id, display_name, executable, .. } = entry.facts;
            format!(
                r#"{{ id: "{id}", name: "{display_name}", executable: "{executable}", canRun: {} }},"#,
                entry.agent.is_some()
            )
        })
        .collect();
    assert_eq!(rows, expected);
}

/// A CLI that prints one answer and can do nothing else.
struct Plain;

impl CliAgent for Plain {
    fn facts(&self) -> &'static CliFacts {
        &CliFacts {
            id: "plain",
            display_name: "Plain",
            executable: "plain",
            devcontainer_feature: None,
        }
    }

    fn fresh_argv(&self, _request: &ArgvRequest<'_>) -> Vec<String> {
        vec!["run".into()]
    }

    fn read_answer(&self, output: &ExtractContext<'_>) -> Result<Extracted, EnvelopeInvalid> {
        let last = output.stdout.lines().last().ok_or(EnvelopeInvalid::NotFound)?;
        Ok(Extracted {
            envelope: crate::implementation_agents::protocol::decode_envelope(last)?,
            session_id: None,
        })
    }
}

// IMA-FR-QXBE, IMA-FR-DVMR, IMA-FR-AGIC: a CLI that gives only the three
// required functions is a whole adapter. Its turn completes, each of its lines
// is one `unrecognized` activity, and it reports no session and no usage.
#[test]
fn a_cli_with_no_abilities_is_a_whole_adapter() {
    let cli: &dyn CliAgent = &Plain;
    assert_eq!(cli.abilities(), CliAbilities::default());
    let resumed = ArgvRequest { resume_session: Some("s-1"), ..Default::default() };
    assert_eq!(cli.argv(&resumed), ["run"], "it never sees a session it cannot resume");
    let read = cli.activity("working on it");
    assert_eq!((read.kind, read.summary.as_str()), (ActivityKind::Unrecognized, "working on it"));
    assert_eq!(cli.parts("working on it", &read, &|text| text.to_string()).len(), 1);

    let harness = harness_for("claude_code");
    let request = request_of(AgentTurn {
        kind: TurnKind::Work,
        task: task("go on"),
        cancellation: CancellationToken::new(),
        workspace: TurnWorkspace { directory: harness.workspace(), ..Default::default() },
        author: Default::default(),
        observers: Default::default(),
    });
    let started = std::time::Instant::now();
    let refused = |session| {
        let can_resume = cli.abilities().resume;
        launch_outcome::resume_refusal(&Silent, &request, "plain", can_resume, session, started)
    };
    assert!(refused(Some("s-1")).expect("a refusal before launch").resume_unavailable);
    assert!(refused(None).is_none(), "a fresh turn starts");

    // No served tools, so nothing carries an author message into the turn.
    let executor = AgentCliExecutor::default().with_session_state_root(harness.sessions_root());
    let served = |cli: &'static dyn CliAgent| {
        let directory = harness.workspace();
        let mount_source = directory.to_string_lossy().into_owned();
        let vendor = cli.facts().id;
        let basis = Basis { cli, vendor, directory: &directory, mount_source: &mount_source };
        let credential =
            AgentLaunchCredential { mode: None, material: LaunchMaterial::Environment(Vec::new()) };
        let (context, place) = (harness.context(), Place::Docker);
        executor
            .compose_turn(&Silent, &context, &request, &basis, &place, credential)
            .expect("a composition")
            .served
            .is_some()
    };
    assert!(served(CLAUDE_CODE), "the same turn has served tools on a CLI that can attach them");
    assert!(!served(&Plain));

    let answer = r#"{"protocol_version":1,"outcome":"success","summary":"done","result":{}}"#;
    let ended = crate::tools::agent_exec::runtime::RuntimeOutcome {
        stdout: crate::tools::agent_exec::runtime::CapturedStream {
            bytes: format!("working on it\n{answer}").into_bytes(),
            truncated: false,
        },
        ..crate::tools::agent_exec::sandbox::cancelled_outcome()
    };
    let ended = crate::tools::agent_exec::runtime::RuntimeOutcome {
        end: crate::tools::agent_exec::runtime::RunEnd::Exited,
        exit_code: Some(0),
        ..ended
    };
    let execution = AgentCliExecutor::default().interpret(
        cli,
        ended,
        std::time::Instant::now(),
        true,
        None,
        None,
    );
    assert_eq!(execution.response.expect("an answer").summary, "done");
    assert_eq!(execution.session, None);
    assert_eq!(cli.reported_usage(answer, None), None);
}
