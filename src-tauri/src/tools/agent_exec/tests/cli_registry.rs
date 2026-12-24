//! The registry of the CLI adapters, and what an adapter must give.

use crate::implementation_agents::activity::ActivityKind;
use crate::implementation_agents::protocol::EnvelopeInvalid;
use crate::tools::agent_exec::cli_agents::*;
use crate::tools::agent_exec::AgentCliExecutor;

const SOURCES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/src");

/// The production lines of each Rust file under `root`, with no comment.
fn code_under(root: &str, skip: &[&str]) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut open = vec![std::path::Path::new(SOURCES).join(root)];
    while let Some(path) = open.pop() {
        if path.is_dir() {
            open.extend(std::fs::read_dir(&path).unwrap().map(|entry| entry.unwrap().path()));
            continue;
        }
        let name = path.strip_prefix(SOURCES).unwrap().to_string_lossy().replace('\\', "/");
        let test = name.contains("tests") || name.contains("fake") || name.contains("mock");
        if !name.ends_with(".rs") || test || skip.iter().any(|s| name.contains(s)) {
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
        "claude",
        "codex",
        "docker",
        "sandbox",
        "devcontainer",
    ];
    for root in [
        "graduation/driver",
        "graduation/start_preflight.rs",
        "graduation/live_turn.rs",
        "streams/semantic_turn.rs",
        "streams/updating.rs",
        "streams/update_job.rs",
        "factory/spend",
    ] {
        for (name, code) in code_under(root, &["scripted"]) {
            let code = code.to_lowercase();
            for word in forbidden {
                assert!(!code.contains(word), "{name} names {word}");
            }
        }
    }
}

// IMA-FR-NZGV: no step of a launch names a vendor. The two exceptions are the
// author's sentence for a login that is missing, and the variable that a
// gateway launch of Claude Code sets, which the VM network reads.
#[test]
fn no_launch_step_names_a_vendor() {
    for (name, code) in
        code_under("tools/agent_exec", &["cli_agents", "failure.rs", "sandbox/gateway.rs"])
    {
        let code = code.to_lowercase();
        for vendor in ["claude", "codex", "opencode"] {
            assert!(!code.contains(vendor), "{name} names {vendor}");
        }
    }
}

// IMA-FR-FHPO, AIC-FR-01, EAC-FR-04: the CLIs in their stable order, the ones
// that can run, and the one list of the frontend, which holds the same facts.
#[test]
fn the_frontend_list_holds_the_facts_of_the_registry() {
    let ids: Vec<_> = known().map(|facts| facts.id).collect();
    assert_eq!(ids, ["claude_code", "codex", "opencode"]);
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
    assert_eq!(cli.reported_usage(answer), None);
}
