//! MVC-FR-AERK: the acceptance test of Mistral Vibe.
//!
//! It runs the real `vibe`, at the version that the agent image pins, through
//! the real executor, real Docker, and the real tool server of the application.
//! Only the Mistral API is a stand-in, so the test needs no key and no money. It
//! proves the parts of the protocol that a test double cannot: the variables
//! that the vendor does not document, the served tools, and a resumed session.
//!
//! Ignored by default, and run by no pipeline lane. Run it with:
//!
//! ```text
//! task uat:mistral-vibe
//! ```

use super::mistral_vibe::Desk;
use super::*;
use crate::docker::{DockerBackendConfig, DockerBackendMode, DockerBackendSeams, DockerEndpoint};
use crate::isolation::{IsolationMode, IsolationRecord};
use crate::tools::author_tools::AuthorDesk;
use crate::tools::pull_request_tools::{tests::a_desk, Access};

const API_KEY: &str = "mistral-FAKE-TEST-KEY-0000";
const IMAGE: &str = "synthesis-uat-mistral-vibe:local";
const AGENT_DOCKERFILE: &str =
    include_str!("../../../../../docker/agent-images/mistral-vibe/Dockerfile");

/// Builds a small image with the CLI at the version that the agent image pins.
fn build_image(docker: &str) {
    let version = AGENT_DOCKERFILE
        .lines()
        .find_map(|line| line.strip_prefix("ARG MISTRAL_VIBE_VERSION="))
        .expect("the agent Dockerfile pins MISTRAL_VIBE_VERSION");
    let context = tempfile::tempdir().unwrap();
    let write = |name: &str, text: &str| std::fs::write(context.path().join(name), text).unwrap();
    write("stub_api.py", include_str!("fixtures/mistral_vibe/stub_api.py"));
    write("entrypoint.sh", include_str!("fixtures/mistral_vibe/entrypoint.sh"));
    write(
        "Dockerfile",
        &format!(
            "FROM debian:13-slim\n\
             RUN apt-get update && apt-get install --no-install-recommends --yes \
             ca-certificates curl git python3 python3-pip python3-venv\n\
             RUN python3 -m venv /opt/vibe && /opt/vibe/bin/pip install --no-cache-dir \
             mistral-vibe=={version} && ln -s /opt/vibe/bin/vibe /usr/local/bin/vibe\n\
             ENV HOME=/home/agent\n\
             RUN mkdir -p /home/agent/.vibe && chmod -R a+rwX /home/agent\n\
             COPY stub_api.py entrypoint.sh /opt/\n\
             RUN chmod a+rx /opt/entrypoint.sh /opt/stub_api.py\n\
             ENTRYPOINT [\"/opt/entrypoint.sh\"]\n"
        ),
    );
    let built = std::process::Command::new(docker)
        .args(["build", "--quiet", "--tag", IMAGE])
        .arg(context.path())
        .output()
        .expect("docker build runs");
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
}

/// The Docker CLI on this machine.
fn docker_cli() -> String {
    let found = std::process::Command::new("sh").args(["-c", "command -v docker"]).output();
    let path = String::from_utf8(found.expect("sh runs").stdout).expect("a path");
    assert!(!path.trim().is_empty(), "no `docker` executable is on PATH");
    path.trim().to_string()
}

struct OneImage;

impl VendorImageSource for OneImage {
    fn image_for(&self, _vendor: &str) -> Result<String, String> {
        Ok(IMAGE.to_string())
    }
}

/// A step in which the agent calls served tools from `run_typescript`.
fn served(body: &str) -> serde_json::Value {
    let code = format!("async function main() {{ {body} }}");
    json!({ "calls": [{ "name": "run_typescript", "args": { "code": code } }] })
}

// MVC-FR-AERK: a fresh turn that works, reports a milestone, notes, and asks, and
// then a resumed turn in a new container that still knows the first one.
#[test]
#[ignore = "needs Docker; run task uat:mistral-vibe"]
fn mistral_vibe_uat() {
    let docker = docker_cli();
    build_image(&docker);
    let harness = harness_verified_with(
        "mistral_vibe",
        Some(VerifyConfig {
            path: Some("/usr/bin/vibe".into()),
            api_key: Some(API_KEY.into()),
            ..Default::default()
        }),
    );
    agentic::set_model_impl(
        &harness.store,
        &harness.ai,
        "mistral_vibe",
        None,
        Some("mistral-5-flash"),
    )
    .expect("the model");
    agentic::set_effort_impl(&harness.store, &harness.ai, "mistral_vibe", None, Some("max"))
        .expect("the level");
    crate::docker::verify_docker_backend_with(
        &Silent,
        &crate::logging::BUFFER,
        &harness.store,
        &DockerBackendSeams::default(),
        DockerBackendConfig {
            mode: DockerBackendMode::DockerCli,
            endpoint: DockerEndpoint::Automatic,
            cli_path: Some(docker),
        },
    )
    .expect("the Docker backend verifies");
    let isolation = IsolationRecord { mode: IsolationMode::None, ..Default::default() };
    harness.store.save_isolation(&isolation).expect("the isolation saves");

    let uat = harness.workspace().join(".uat");
    std::fs::create_dir_all(&uat).unwrap();
    std::fs::write(harness.workspace().join("AGENTS.md"), "Use British spelling.\n").unwrap();
    let executor = AgentCliExecutor::default().with_session_state_root(harness.sessions_root());
    let context = LaunchContext { images: &OneImage, ..harness.context() };
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().expect("runtime");
    let access = std::cell::Cell::new(Access::Read);
    let launch = |script: serde_json::Value, resume: Option<SessionRef>, holds: bool| {
        let mut pull_requests = a_desk();
        pull_requests.binding.access = access.get();
        std::fs::write(uat.join("script.json"), script.to_string()).unwrap();
        let _ = std::fs::remove_file(uat.join("seen.jsonl"));
        let mut task = task("Do the work.");
        (task.resume, task.execution.timeout_ms) = (resume, 240_000);
        let (desk, activity) = (
            Arc::new(Desk { holds, ..Default::default() }),
            Arc::new(CollectedActivity::default()),
        );
        let execution = rt
            .block_on(executor.execute_resolved(
                &Silent,
                &context,
                AgentExecutionRequest {
                    author_desk: Some(desk.clone()),
                    pull_request_desk: Some(pull_requests),
                    exchange: None,
                    sandbox_scope: None,
                    turn_kind: TurnKind::Work,
                    execution_directory: harness.workspace(),
                    task,
                    cancellation: CancellationToken::new(),
                    activity: Some(activity.clone()),
                    durable_output: None,
                    supplementary_mount: None,
                    milestone_seed: None,
                    addressable_ids: Vec::new(),
                },
            ))
            .expect("the turn launches");
        let seen: Vec<serde_json::Value> = std::fs::read_to_string(uat.join("seen.jsonl"))
            .unwrap_or_default()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        (execution, desk, activity, seen)
    };
    let turn = |script, resume, holds| {
        let ended = launch(script, resume, holds);
        let stderr = String::from_utf8_lossy(&ended.0.stderr.bytes).into_owned();
        assert_eq!(ended.0.process_outcome, ProcessOutcome::Completed, "{stderr}");
        ended
    };

    let answer = json!({ "text": envelope_json("success") });
    let first = json!([
        { "text": "I start.", "calls": [{ "name": "bash",
            "args": { "command": "echo made > made.txt", "description": "Make a file" } }] },
        served(r#"return await tools.mcp_synthesis.update_milestones({ milestones: [{ title: "Make the file", status: "done" }] });"#),
        served(r#"return await tools.mcp_synthesis.notify_author({ level: "info", text: "A note." });"#),
        served(r#"return await tools.mcp_synthesis.escalate_to_user({ reason: "Two ways.", questions: [{ question: "Which?" }] });"#),
        answer,
    ]);
    let (execution, desk, activity, seen) = turn(first, None, false);
    assert_eq!(std::fs::read_to_string(harness.workspace().join("made.txt")).unwrap(), "made\n");
    // MVC-FR-WASU, MVC-FR-YDOA, MVC-FR-ABEA: the model, the level, and the AGENTS.md reach the API.
    // MVC-FR-UFRT: the key of the vault is the one that the API gets.
    let bearer = json!(format!("Bearer {API_KEY}"));
    assert!(seen.iter().all(|request| request["authorization"] == bearer));
    assert_eq!(
        (&seen[0]["model"], &seen[0]["reasoning_effort"]),
        (&json!("mistral-5-flash"), &json!("max"))
    );
    assert!(seen[0]["messages"].to_string().contains("British spelling"));
    // MVC-FR-SNIN, MVC-FR-GVII: each served tool did its work in the application.
    let kinds = activity.kinds();
    assert!(kinds.iter().any(|kind| kind == "milestone"), "{kinds:?}");
    assert!(activity.rendered().contains("Make the file"));
    assert_eq!(*desk.noted.lock().unwrap(), ["A note."]);
    assert_eq!(*desk.asked.lock().unwrap(), ["Two ways."]);
    assert_eq!(desk.question_wait(), Duration::from_secs(45), "EAC-FR-OPPF");
    let told = seen.last().unwrap()["messages"].to_string();
    assert!(told.contains("The author has not answered yet"), "the agent knows to stop: {told}");
    // MVC-FR-PKER, EAC-FR-DMFI: five model calls, and no report is left.
    assert_eq!(execution.usage.map(|usage| (usage.input, usage.output)), Some((500, 50)));
    let reports =
        std::path::Path::new(&harness.session_state_dir("mistral_vibe")).join("synthesis-reports");
    assert_eq!(std::fs::read_dir(reports).unwrap().count(), 0);

    let session = execution.session.expect("a session");
    let (resumed, _, _, seen) = turn(json!([answer]), Some(session.clone()), false);
    assert_eq!(resumed.session.expect("a session").session_id, session.session_id);
    assert!(!resumed.resume_unavailable);
    assert!(seen[0]["messages"].to_string().contains("echo made > made.txt"), "it still knows");
    assert_eq!(seen[0]["model"], "mistral-5-flash", "the session keeps its model");

    // MVC-FR-EIOZ, MVC-FR-MZOK: a turn with more tools sees them, although the folder of the CLI
    // knows the list of the turns before it, and the text says how to call them.
    access.set(Access::Full);
    let more = json!([
        { "calls": [{ "name": "search_tool_functions",
            "args": { "mode": "details", "functions": ["mcp_synthesis.create_pull_request"] } }] },
        answer,
    ]);
    let (_, _, _, seen) = turn(more, None, false);
    let told = seen.last().unwrap()["messages"].as_array().unwrap().last().unwrap().to_string();
    assert!(told.contains("function create_pull_request"), "{told}");
    assert!(seen[0]["messages"].to_string().contains("How to call the tools of Synthesis"));

    // MVC-FR-IDBL, EAC-FR-PAFB: a call that the application holds gets its answer before the CLI
    // cancels it.
    let slow = json!([
        served(
            r#"return await tools.mcp_synthesis.escalate_to_user({ reason: "Two ways.", questions: [{ question: "Which?" }] });"#
        ),
        answer,
    ]);
    let (_, _, _, seen) = turn(slow, None, true);
    let told = seen.last().unwrap()["messages"].to_string();
    assert!(told.contains("The application continues it"), "{told}");
    assert!(!told.contains("time budget"), "{told}");

    // MVC-FR-VMEF, MVC-FR-FSXY: a session that is not there starts no other one, and says so.
    let lost = SessionRef {
        session_id: Some("99999999-1111-4111-8111-111111111111".into()),
        continuation_token: None,
        vendor: None,
    };
    let (failed, _, _, seen) = launch(json!([answer]), Some(lost), false);
    assert_eq!((failed.process_outcome, failed.exit_code), (ProcessOutcome::NonZeroExit, Some(1)));
    assert!(failed.stdout.bytes.is_empty() && seen.is_empty());
    assert!(failed.vendor_failure.expect("why").starts_with("Session not found"));

    // MVC-FR-IFLN: the key is in no file of the state folder.
    let found = std::process::Command::new("grep")
        .args(["-r", "-l", API_KEY, &harness.session_state_dir("mistral_vibe")])
        .output()
        .expect("grep runs");
    assert_eq!(String::from_utf8_lossy(&found.stdout), "");
}
