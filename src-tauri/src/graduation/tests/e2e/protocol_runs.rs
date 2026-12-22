//! Journey 56 of the coverage matrix
//! (`../../../../../specifications/infra/GTE-graduation-end-to-end-tests.md`
//! GTE-FR-EYCY, GTE-FR-TLJT, GTE-FR-UXLZ).
//!
//! One whole graduation run on each protocol agent backend. The dispatch seam
//! hands each turn to the **production** executors of
//! `EAP-execute-acp-agent.md` and `EAA-execute-a2a-agent.md`, which reach a
//! server mode of the real `agentic-cli-mock` executable on the loopback
//! interface. The harness acts as the author: it answers the permission
//! prompt through `answer_graduation_permission` and steers the live turn
//! through `steer_graduation_turn`, each when the turn reports the state that
//! calls for it. Nothing waits for a time, and no container starts.

use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};
use tauri::Manager;

use super::super::{Fixture, Runtime};
use crate::agent_protocols::{
    A2aCardSummary, CardInterface, CardSkill, PermissionPolicy, Protocol, ProtocolBackendRecord,
    StageBinding, Stages, Transport,
};
use crate::graduation::{GraduationRun, GraduationRunState};
use crate::tools::agent_exec::acp_turn::ProtocolCollaborators;
use crate::tools::agent_exec::exchange_turn::ExchangeScope;
use crate::tools::agent_exec::mock_binary::mock_binary;
use crate::tools::agent_exec::{
    AgentActivityEvent, AgentActivitySink, AgentCliExecutor, AgentExecutionRequest, LaunchContext,
    PermissionAnswer, PermissionAsk, PermissionDesk, SteeringMode, VendorImageSource,
};

const STEER: &str = "Name the constant PANEL, not panel.";
const BACKEND_ID: &str = "pab-e2e";

fn work_envelope() -> String {
    json!({
        "protocol_version": 1,
        "outcome": "success",
        "summary": "The panel is written.",
        "result": { "checks": [{
            "name": "tests",
            "command": "run the project's tests",
            "finished": true,
            "exit_status": 0
        }] }
    })
    .to_string()
}

fn review_envelope() -> String {
    json!({
        "protocol_version": 1,
        "outcome": "success",
        "summary": "the review ran",
        "result": { "verdict": "ready", "rationale": "The work answers the prompt.", "findings": [] }
    })
    .to_string()
}

// ---------------------------------------------------------------------------
// The mock in a server mode
// ---------------------------------------------------------------------------

/// ACM-FR-TKDQ: one server mode of the mock, listening on 127.0.0.1.
struct MockServer {
    _directory: tempfile::TempDir,
    child: Child,
    stdin: Option<ChildStdin>,
    address: String,
}

impl MockServer {
    fn start(mode: &str, scenario: Value) -> Self {
        let directory = tempfile::tempdir().expect("a scenario directory");
        let path = directory.path().join("scenario.json");
        crate::fs::FsAccess::builder()
            .allow_root(directory.path())
            .build()
            .expect("a real directory")
            .write_text_atomic(&path, &serde_json::to_string_pretty(&scenario).unwrap())
            .expect("the scenario is writable");
        let mut child = Command::new(mock_binary())
            .args(["--protocol", mode, "--scenario"])
            .arg(&path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("the mock launches");
        let stdout = child.stdout.take().expect("a stdout pipe");
        let mut line = String::new();
        BufReader::new(stdout).read_line(&mut line).expect("the listening line");
        let address = line.trim().strip_prefix("listening ").expect("listening <address>");
        // GTE-FR-UXLZ: the loopback interface alone.
        assert!(address.starts_with("127.0.0.1:"), "{address}");
        let address = address.to_string();
        let stdin = child.stdin.take();
        MockServer { _directory: directory, child, stdin, address }
    }

    /// ACM-FR-UOIL: close stdin and read the exit status and stderr. A step
    /// that failed or still waits is a non-zero status.
    fn finish(mut self) -> (i32, String) {
        if let Some(mut stdin) = self.stdin.take() {
            let _ = stdin.flush();
        }
        let output = self.child.wait_with_output().expect("the mock exits");
        (output.status.code().unwrap_or(-1), String::from_utf8_lossy(&output.stderr).into_owned())
    }
}

// ---------------------------------------------------------------------------
// The seam: the production executor, with the author's hands on the turn
// ---------------------------------------------------------------------------

/// What the author does when the turn reports an activity of a kind.
type AuthorAct = Box<dyn Fn(&tauri::AppHandle<Runtime>, &str, &AgentActivityEvent) + Send + Sync>;

/// The activity sink of the turn, with the author's act on each activity.
struct ActingSink {
    inner: Option<Arc<dyn AgentActivitySink>>,
    app: tauri::AppHandle<Runtime>,
    run_id: String,
    act: Arc<AuthorAct>,
}

impl AgentActivitySink for ActingSink {
    fn activity(&self, event: AgentActivityEvent) {
        (self.act)(&self.app, &self.run_id, &event);
        if let Some(inner) = &self.inner {
            inner.activity(event);
        }
    }
}

/// GTE-FR-TLJT: the run's own permission desk; the author answers each
/// request through the production command with the first `allow_once`
/// option, as soon as it is pending.
struct AnsweringDesk {
    inner: Arc<dyn PermissionDesk>,
    app: tauri::AppHandle<Runtime>,
    run_id: String,
    chosen: Arc<Mutex<Vec<String>>>,
}

impl PermissionDesk for AnsweringDesk {
    fn ask(&self, ask: PermissionAsk) -> PermissionAnswer {
        let option = ask.options.iter().find(|o| o.kind == "allow_once").cloned();
        let request_id = ask.request_id.clone();
        let wait = self.inner.ask(ask);
        let pending = crate::graduation::load_run(&self.app, &self.run_id).expect("the run");
        assert_eq!(pending.pending_permissions.len(), 1, "GXD-FR-PQRM: pending on the run");
        if let Some(option) = option {
            crate::graduation::answer_graduation_permission(
                self.app.clone(),
                self.run_id.clone(),
                request_id,
                option.option_id.clone(),
                Default::default(),
            )
            .expect("the answer is accepted");
            self.chosen.lock().unwrap().push(option.option_id);
        }
        wait
    }

    fn withdraw(&self, request_id: &str) {
        self.inner.withdraw(request_id);
    }
}

struct NoImages;

impl VendorImageSource for NoImages {
    fn image_for(&self, _vendor: &str) -> Result<String, String> {
        Err("a protocol turn names no vendor image".into())
    }
}

/// The dispatch seam of a protocol journey (GTE-FR-QVHM): every turn goes
/// to the production executor.
struct ProtocolDispatch {
    act: Arc<AuthorAct>,
    /// GTE-FR-EYCY: the repository the harness serves as the exchange
    /// remote.
    exchange_remote: Option<PathBuf>,
    chosen: Arc<Mutex<Vec<String>>>,
    run_id: String,
}

impl crate::graduation::driver::GraduationDispatch<Runtime> for ProtocolDispatch {
    fn probe_graduation_image<'a>(
        &'a self,
        _app: &'a tauri::AppHandle<Runtime>,
        _project_key: &'a str,
        _request: crate::tools::agent_exec::image_probe::ImageProbeRequest,
    ) -> crate::graduation::driver::seams::ProbeFuture<'a> {
        Box::pin(async { super::super::probe_answer(Some(0), "1.17.0\n") })
    }

    fn dispatch_graduation_turn<'a>(
        &'a self,
        app: &'a tauri::AppHandle<Runtime>,
        project_key: &'a str,
        mut request: AgentExecutionRequest,
    ) -> crate::graduation::driver::DispatchFuture<'a> {
        request.activity = Some(Arc::new(ActingSink {
            inner: request.activity.take(),
            app: app.clone(),
            run_id: self.run_id.clone(),
            act: self.act.clone(),
        }));
        if let Some(desk) = request.permissions.take() {
            request.permissions = Some(Arc::new(AnsweringDesk {
                inner: desk,
                app: app.clone(),
                run_id: self.run_id.clone(),
                chosen: self.chosen.clone(),
            }));
        }
        if let (Some(path), Some(scope)) = (&self.exchange_remote, request.exchange.take()) {
            request.exchange = Some(ExchangeScope {
                remote: Arc::new(crate::git_exchange::test_support::BareRemote {
                    path: path.clone(),
                    token: None,
                    calls: Mutex::new(0),
                }),
                ..scope
            });
        }
        Box::pin(async move {
            let store = app.state::<crate::global_settings::GlobalSettingsStore>();
            let integrations = app.state::<crate::agentic::AgenticIntegrations>();
            let fs = crate::graduation::store_fs(app).expect("the store's file access");
            let context = LaunchContext {
                store: &store,
                integrations: &integrations,
                project_key,
                fs: &fs,
                images: &NoImages,
                docker_in_docker: Default::default(),
                build_folders: &[],
                devcontainer: None,
            };
            let collaborators = ProtocolCollaborators {
                a2a_resubscribe_delays: Vec::new(),
                ..ProtocolCollaborators::default()
            };
            AgentCliExecutor::default()
                .with_protocol(collaborators)
                .execute_agent_cli(app, &context, request)
                .await
        })
    }
}

/// Bind the `work` and `review` stages to `record`.
fn bind_backend(fx: &Fixture, record: ProtocolBackendRecord) {
    let store = fx.app.state::<crate::global_settings::GlobalSettingsStore>();
    store.save_protocol_registry(vec![record]).expect("registry");
    let target = format!("protocol:{BACKEND_ID}");
    for stage in ["work", "review"] {
        store
            .save_agentic_stage_override(&fx.project_key(), stage, Some(&target))
            .expect("override");
    }
}

/// PAB-FR-FUAV: both stages bound, with the skill an A2A backend needs.
fn both_stages(skill: Option<&str>) -> Stages {
    let binding = Some(StageBinding { skill_id: skill.map(str::to_string) });
    Stages { work: binding.clone(), review: binding }
}

/// Steer the live turn of `run_id` once, in `interrupt` mode.
fn steer_once(app: &tauri::AppHandle<Runtime>, run_id: &str, done: &AtomicBool) {
    if done.swap(true, Ordering::SeqCst) {
        return;
    }
    let entry = crate::graduation::steer_graduation_turn(
        app.clone(),
        run_id.to_string(),
        STEER.to_string(),
        SteeringMode::Interrupt,
        Default::default(),
    )
    .expect("RST-FR-MWAE: the live protocol turn takes steering");
    assert_eq!(entry.state, "queued");
}

fn drive(fx: &Fixture, run: &GraduationRun, dispatch: ProtocolDispatch) -> GraduationRun {
    crate::graduation::driver::drive_for_test(
        &fx.app,
        &run.id,
        &run.queue_key(),
        Arc::new(dispatch) as Arc<dyn crate::graduation::driver::GraduationDispatch<Runtime>>,
    );
    fx.reload(&run.id)
}

/// The text of `path` in the last commit of `run`.
fn committed_text(fx: &Fixture, run: &GraduationRun, path: &str) -> Option<String> {
    let repo = git2::Repository::open(fx.project.path()).expect("the project repository");
    let last = run.commits.last()?;
    let commit = repo.find_commit(git2::Oid::from_str(last).ok()?).ok()?;
    let entry = commit.tree().ok()?.get_path(std::path::Path::new(path)).ok()?;
    let blob = repo.find_blob(entry.id()).ok()?;
    Some(String::from_utf8_lossy(blob.content()).into_owned())
}

/// GTE-FR-TLJT / RST-FR-TIYN: the one entry of the log is delivered.
fn assert_steering_delivered(done: &GraduationRun) {
    assert_eq!(done.steering.len(), 1, "{:?}", done.steering);
    let entry = &done.steering[0];
    assert_eq!((entry.state.as_str(), entry.mode.as_str()), ("delivered", "interrupt"));
    assert_eq!(entry.text, STEER);
    assert!(entry.delivered_at.is_some());
}

// GTE-FR-EYCY, GTE-FR-TLJT, GTE-FR-UXLZ, GTE-FR-RSQD / EAP-FR-LMOC,
// EAP-FR-CBQE, EAP-FR-VAPX, EAP-FR-SPMT, RST-FR-HQZO, GXD-FR-DMEX: an ACP run
// over a WebSocket. The work turn writes a file through the served workspace
// and asks one permission, which the author answers through the command; the
// author's `interrupt` message then stops the prompt, and the agent answers
// the steering prompt. A fresh review lets the work through, and the run
// commits it. The mock's exit status says that it received the chosen option
// and the steering text.
#[test]
fn an_acp_run_takes_a_permission_answer_and_a_steering_message() {
    // Arrange: the project, the backend, and the mock's script.
    let fx = Fixture::new();
    let stream = fx.stream("editor");
    let server = MockServer::start(
        "acp-websocket",
        json!({
            "version": 1,
            "prompts": [
                { "steps": [
                    { "request": { "method": "fs/write_text_file", "params": {
                        "sessionId": "mock-session",
                        "path": "/workspace/src/panel.ts",
                        "content": "export const PANEL = 1;\n"
                    } } },
                    { "request": { "method": "session/request_permission", "params": {
                        "sessionId": "mock-session",
                        "toolCall": { "toolCallId": "t1", "title": "Run the tests", "kind": "execute" },
                        "options": [
                            { "optionId": "allow-once", "name": "Allow once", "kind": "allow_once" },
                            { "optionId": "reject", "name": "Reject", "kind": "reject_once" }
                        ]
                    }, "holds": "allow-once" } },
                    { "expect": { "method": "session/cancel" } }
                ] },
                { "steps": [
                    { "expect": { "method": "session/prompt", "holds": STEER } },
                    { "say": work_envelope() }
                ] },
                { "steps": [{ "say": review_envelope() }] }
            ]
        }),
    );
    bind_backend(
        &fx,
        ProtocolBackendRecord {
            id: BACKEND_ID.into(),
            name: "Mock coder".into(),
            protocol: Protocol::Acp,
            transport: Transport::AcpWebsocket,
            url: Some(format!("ws://{}/acp", server.address)),
            permission_policy: PermissionPolicy::AskAuthor,
            verified_at: Some("2026-12-18T10:00:00Z".into()),
            stages: both_stages(None),
            ..ProtocolBackendRecord::default()
        },
    );
    let run = fx.enqueue(&stream, "Add the panel constant.");

    // Script: the author steers once the permission is answered.
    let steered = Arc::new(AtomicBool::new(false));
    let flag = steered.clone();
    let act: AuthorAct = Box::new(move |app, run_id, event| {
        if event.kind == "permission_decision" {
            steer_once(app, run_id, &flag);
        }
    });
    let chosen = Arc::new(Mutex::new(Vec::new()));

    // Act.
    let done = drive(
        &fx,
        &run,
        ProtocolDispatch {
            act: Arc::new(act),
            exchange_remote: None,
            chosen: chosen.clone(),
            run_id: run.id.clone(),
        },
    );
    let (status, stderr) = server.finish();

    // Assert.
    assert_eq!(status, 0, "ACM-FR-UOIL: every step of the mock was met: {stderr}");
    assert_eq!(done.state, GraduationRunState::Completed, "{:?}", done.interruption);
    assert_eq!(*chosen.lock().unwrap(), ["allow-once"]);
    assert!(steered.load(Ordering::SeqCst));
    assert_steering_delivered(&done);
    assert!(done.pending_permissions.is_empty() && done.live_turn.is_none());
    assert_eq!(
        committed_text(&fx, &done, "src/panel.ts").as_deref(),
        Some("export const PANEL = 1;\n"),
        "the run commits what the agent wrote through the served workspace"
    );
}

// GTE-FR-EYCY, GTE-FR-TLJT, GTE-FR-UXLZ, GTE-FR-RSQD / EAA-FR-EJYQ,
// EAA-FR-OCTN, GBX-FR-YTPA, RST-FR-HQZO: an A2A run. The harness serves a
// bare repository as the exchange remote. While the work task works, the
// agent pushes its commit to the run's exchange branch and the author sends
// an `interrupt` message: the task is cancelled, and a new task in the same
// context carries the message and completes. The work is applied from the
// branch, a fresh review lets it through, and the run commits it.
#[test]
fn an_a2a_run_exchanges_code_and_takes_a_steering_message() {
    // Arrange: the project, the exchange remote, the backend, and the script.
    let fx = Fixture::new();
    let stream = fx.stream("editor");
    let remote = tempfile::tempdir().expect("a remote directory");
    git2::Repository::init_bare(remote.path()).expect("a bare remote");
    let scratch = tempfile::tempdir().expect("the agent's clone");
    let server = MockServer::start(
        "a2a",
        json!({
            "version": 1,
            "card": { "name": "Mock", "supportedInterfaces": [{
                "url": "{base_url}/", "protocolBinding": "JSONRPC", "protocolVersion": "1.0"
            }] },
            "turns": [
                { "events": [{ "task": { "state": "TASK_STATE_WORKING" } }, "hold"] },
                { "holds": STEER, "events": [
                    { "artifact": { "name": "result", "data": serde_json::from_str::<Value>(&work_envelope()).unwrap() } },
                    { "status": { "state": "TASK_STATE_COMPLETED" } }
                ] },
                { "events": [
                    { "artifact": { "name": "result", "data": serde_json::from_str::<Value>(&review_envelope()).unwrap() } },
                    { "status": { "state": "TASK_STATE_COMPLETED" } }
                ] }
            ]
        }),
    );
    let url = format!("http://{}/", server.address);
    bind_backend(
        &fx,
        ProtocolBackendRecord {
            id: BACKEND_ID.into(),
            name: "Mock remote".into(),
            protocol: Protocol::A2a,
            transport: Transport::A2aJsonrpc,
            url: Some(url.clone()),
            verified_at: Some("2026-12-18T10:00:00Z".into()),
            stages: both_stages(Some("code")),
            card: Some(A2aCardSummary {
                streaming: true,
                interface: CardInterface { url, protocol_version: "1.0".into(), tenant: None },
                skills: vec![CardSkill { id: "code".into(), ..CardSkill::default() }],
                ..A2aCardSummary::default()
            }),
            ..ProtocolBackendRecord::default()
        },
    );
    let run = fx.enqueue(&stream, "Add the panel constant.");

    // Script: once the work task works, the agent pushes its commit and the
    // author steers.
    let steered = Arc::new(AtomicBool::new(false));
    let flag = steered.clone();
    let (remote_path, scratch_path) = (remote.path().to_path_buf(), scratch.path().join("clone"));
    let act: AuthorAct = Box::new(move |app, run_id, event| {
        if event.kind == "started" && !flag.load(Ordering::SeqCst) {
            crate::git_exchange::test_support::push_to_branch(
                &remote_path,
                &scratch_path,
                &crate::git_exchange::exchange_branch(run_id),
                &[("src/panel.ts", Some("export const PANEL = 1;\n"))],
            );
            steer_once(app, run_id, &flag);
        }
    });

    // Act.
    let done = drive(
        &fx,
        &run,
        ProtocolDispatch {
            act: Arc::new(act),
            exchange_remote: Some(remote.path().to_path_buf()),
            chosen: Arc::default(),
            run_id: run.id.clone(),
        },
    );
    let (status, stderr) = server.finish();

    // Assert.
    assert_eq!(status, 0, "ACM-FR-UOIL: every turn of the mock was met: {stderr}");
    assert_eq!(done.state, GraduationRunState::Completed, "{:?}", done.interruption);
    assert!(steered.load(Ordering::SeqCst));
    assert_steering_delivered(&done);
    assert_eq!(
        committed_text(&fx, &done, "src/panel.ts").as_deref(),
        Some("export const PANEL = 1;\n"),
        "the run commits what the agent pushed to the exchange branch"
    );
}
