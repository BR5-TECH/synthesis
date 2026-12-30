//! Journey 64 of the coverage matrix: one drift check from its request to the turn
//! that tells the agent (`../../../../../specifications/core/DRF-drift-checks.md`),
//! with the real `agentic-cli-mock` executable as the coding agent.
//!
//! Each turn goes to the **production** executor. Only the container runtime is
//! another one: it launches the mock with the argument vector of the launch, and the
//! mock refuses a vector or a task that is not the one that its scenario names. So
//! the answer of each step crosses a process boundary in the event stream of a CLI,
//! and the application reads it as it reads the answer of each agent.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use super::super::drift_run::{difference, findings, project_on};
use super::super::{canonical, Runtime};
use super::codex_journeys::{codex_fixture, codex_stream, run_production};
use crate::agentic::CodexAuthMode;
use crate::conversation::answering::DRIFT_LEAD;
use crate::factory::drift::model::{Cause, CheckState, EndReason, Kind, PartState};
use crate::factory::drift::{read, start};
use crate::graduation::GraduationRunState;
use crate::implementation_agents::AgentTurn;
use crate::logging::BUFFER;
use crate::tools::agent_exec::cli_agents::codex;
use crate::tools::agent_exec::mock_binary::mock_binary;
use crate::tools::agent_exec::runtime::{
    BoxFuture, ContainerRemoval, DockerRuntime, HostDockerCli, RunRequest, RuntimeError,
    RuntimeOutcome,
};
use crate::tools::agent_exec::AgentCliExecutor;

/// What the mock is told of its next launch: the task document and the contract of
/// the turn, as the loop composed them.
#[derive(Clone, Default)]
struct Expected {
    stdin: String,
    schema: String,
}

/// A container runtime that launches the mock in place of `docker`, one time for each
/// scripted answer.
struct MockCli {
    scratch: tempfile::TempDir,
    answers: Mutex<Vec<Value>>,
    expected: Mutex<Expected>,
}

impl MockCli {
    /// The scenario of the next launch, as a file.
    fn next_scenario(&self) -> PathBuf {
        let result = self.answers.lock().unwrap().remove(0);
        let envelope = json!({
            "protocol_version": 1, "outcome": "success", "summary": "The step is done.",
            "result": result, "failure": null, "escalation": null, "session": null,
            "metadata": null
        });
        let Expected { stdin, schema } = self.expected.lock().unwrap().clone();
        let scenario = json!({
            "version": 1,
            "expected": {
                "required_args": [
                    { "value": "exec" }, { "name": "--output-schema", "value": schema },
                ],
                "stdin": { "encoding": "utf8", "value": stdin },
            },
            "response": {
                "stdout": format!("{}\n", codex_stream(envelope).join("\n")),
                "stderr": "", "exit_code": 0,
            },
        });
        let directory = canonical(self.scratch.path());
        let path = directory.join("scenario.json");
        crate::fs::FsAccess::builder()
            .allow_root(&directory)
            .build()
            .expect("a real directory")
            .write_text_atomic(&path, &scenario.to_string())
            .expect("the scenario is writable");
        path
    }
}

impl DockerRuntime for MockCli {
    fn ensure_available(&self) -> BoxFuture<'_, Result<(), RuntimeError>> {
        Box::pin(async { Ok(()) })
    }

    fn has_image<'a>(&'a self, _image: &'a str) -> BoxFuture<'a, Result<bool, RuntimeError>> {
        Box::pin(async { Ok(true) })
    }

    fn run<'a>(
        &'a self,
        request: RunRequest<'a>,
    ) -> BoxFuture<'a, Result<RuntimeOutcome, RuntimeError>> {
        Box::pin(async move {
            let scenario = self.next_scenario().to_string_lossy().into_owned();
            let own = ["--tool", "docker+codex", "--scenario", &scenario, "--"];
            HostDockerCli::with_program(mock_binary().to_string_lossy().into_owned())
                .with_arg_prefix(own.map(str::to_string).to_vec())
                .run(request)
                .await
        })
    }

    fn remove_container<'a>(
        &'a self,
        _name: &'a str,
    ) -> BoxFuture<'a, Result<ContainerRemoval, RuntimeError>> {
        Box::pin(async { Ok(ContainerRemoval::Gone) })
    }
}

/// The dispatch seam of the journey: each turn goes to the production executor.
struct MockCliDispatch {
    executor: AgentCliExecutor,
    runtime: Arc<MockCli>,
    project_root: PathBuf,
    parts: Mutex<Vec<String>>,
}

impl crate::graduation::driver::scripted::TurnScript for MockCliDispatch {
    fn dispatch_graduation_turn<'a>(
        &'a self,
        app: &'a tauri::AppHandle<Runtime>,
        project_key: &'a str,
        turn: AgentTurn,
    ) -> crate::implementation_agents::TurnFuture<'a> {
        let contract = turn.task.result_contract.expect("each step has a contract");
        *self.runtime.expected.lock().unwrap() = Expected {
            stdin: String::from_utf8(turn.task.to_stdin_bytes().expect("within limits"))
                .expect("utf8"),
            schema: format!("/opt/synthesis/vendor/{}", codex::output_schema_file(contract)),
        };
        let input = turn.task.input.as_ref().expect("a task input");
        let part = input["drift"]["part"]["title"].as_str().unwrap_or("all").to_string();
        self.parts.lock().unwrap().push(format!("{}: {part}", contract.as_str()));
        Box::pin(run_production(&self.executor, &self.project_root, app, project_key, turn))
    }

    fn probe_graduation_image<'a>(
        &'a self,
        _app: &'a tauri::AppHandle<Runtime>,
        _project_key: &'a str,
        _request: crate::implementation_agents::ToolCheck,
    ) -> crate::implementation_agents::ToolCheckFuture<'a> {
        Box::pin(async { Ok(crate::implementation_agents::ToolCheckOutcome::NotApplicable) })
    }
}

// GTE-FR-QNXD, DRF-FR-PLCW, DRF-FR-XQZZ, DRF-FR-GHUJ, DRF-FR-YGBV, DRF-FR-NYEK,
// DRF-FR-HAVS, EAC-FR-FVMZ: a check of an agent goes through its scope, two parts, and
// the proof of the one difference, each step in a process of its own. Its end is one
// line for the agent alone in the Dashboard conversation.
#[test]
fn a_drift_check_runs_from_its_request_to_the_comment_that_tells_the_agent() {
    let fx = project_on(codex_fixture(CodexAuthMode::AccessToken));
    let request = Some("Is the end of a run still true?".to_string());
    let id = start::start_impl(&fx.app, &BUFFER, request, None, Cause::Agent).expect("started").id;
    let summary = read::read_impl(&fx.app, &BUFFER, &id).unwrap().summary;
    let run = fx.reload(&summary.run_id.expect("a run"));

    let part = |title: &str| {
        json!({ "title": title, "feature_ids": ["RUN-1"],
            "specifications": ["specifications/run.md"], "code_paths": ["src"] })
    };
    let mut tested = difference("A run opens a pull request.");
    tested["id"] = json!("1");
    let answers = vec![
        json!({ "parts": [part("End"), part("Wait")] }),
        findings(vec![difference("A run opens a pull request.")]),
        findings(vec![tested]),
        findings(Vec::new()),
    ];
    let runtime = Arc::new(MockCli {
        scratch: tempfile::tempdir().expect("a scratch folder"),
        answers: Mutex::new(answers),
        expected: Mutex::default(),
    });
    let dispatch = Arc::new(MockCliDispatch {
        executor: AgentCliExecutor::new(runtime.clone())
            .with_session_state_root(canonical(fx.store.path()).join("agent-exec")),
        runtime: runtime.clone(),
        project_root: fx.root(),
        parts: Mutex::default(),
    });
    crate::graduation::driver::drive_for_test(
        &fx.app,
        &run.id,
        &run.queue_key(),
        dispatch.clone() as Arc<dyn crate::graduation::driver::GraduationDispatch<Runtime>>,
    );

    assert_eq!(
        *dispatch.parts.lock().unwrap(),
        ["drift_scope: all", "drift_findings: End", "drift_findings: End", "drift_findings: Wait"]
    );
    assert!(runtime.answers.lock().unwrap().is_empty());
    assert_eq!(fx.reload(&run.id).state, GraduationRunState::Completed);
    let check = read::read_impl(&fx.app, &BUFFER, &id).unwrap();
    assert_eq!(
        (check.summary.state, check.summary.end),
        (CheckState::Ended, Some(EndReason::AllChecked))
    );
    assert!(check.parts.iter().all(|part| part.state == PartState::Checked), "{:?}", check.parts);
    let [found] = &check.differences[..] else { panic!("{:?}", check.differences) };
    assert_eq!((found.kind, found.sides[1].line), (Kind::OldText, Some(5)));
    assert!(found.decision.is_some(), "the history proves the decision");

    let floor = crate::comments::DiscussionTarget::floor();
    let talk = crate::factory::discussions::open_impl(&fx.app, &BUFFER, &floor).unwrap();
    let told: Vec<&str> = talk
        .comments
        .iter()
        .map(|comment| comment.body.as_str())
        .filter(|body| body.starts_with(DRIFT_LEAD))
        .collect();
    assert_eq!(told.len(), 1);
    assert!(
        told[0].contains("1 old_text, 0 missing_work, 0 missing_test, 0 your_call"),
        "{}",
        told[0]
    );
}
