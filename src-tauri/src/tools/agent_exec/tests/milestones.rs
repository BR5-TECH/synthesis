//! EAC-FR-HRTK … EAC-FR-KZEA — the served milestone tools of a launch, their
//! snapshots as `milestone` activities, and the milestone reminder.

use super::*;
use crate::agent_mcp::ToolAnswer;
use crate::tools::milestone_tool::MilestoneTools;

#[derive(Default)]
struct KeptActivity(StdMutex<Vec<DurableActivity>>);

impl DurableOutputSink for KeptActivity {
    fn record(&self, activity: DurableActivity) -> Result<(), DurableOutputFailure> {
        self.0.lock().unwrap().push(activity);
        Ok(())
    }
}

impl KeptActivity {
    fn kept(&self) -> Vec<DurableActivity> {
        self.0.lock().unwrap().clone()
    }
}

fn fixed_clock() -> String {
    "2026-12-21T10:00:00Z".to_string()
}

fn observer_for<'a>(
    sink: &'a Arc<dyn AgentActivitySink>,
    durable: &'a Arc<dyn DurableOutputSink>,
    tools: Option<Arc<MilestoneTools>>,
) -> LaunchObserver<'a, Silent> {
    LaunchObserver {
        descriptor: &descriptor::CLAUDE_CODE,
        carry_len: protocol::longest_secret(&[SAMPLE_TOKEN]).saturating_sub(1),
        secrets: vec![SAMPLE_TOKEN.to_string()],
        sink: Some(sink),
        durable: Some(durable),
        cancel: CancellationToken::new(),
        durable_failure: StdMutex::new(None),
        log: Silent,
        logs_activity: true,
        milestones: tools,
        vendor: "test".to_string(),
        container: "synthesis-agent-test".to_string(),
        turn: String::new(),
        workspace: None,
        carry: StdMutex::new((Vec::new(), Vec::new())),
    }
}

fn claude_text(text: &str) -> String {
    json!({"type": "assistant", "message": {"content": [{"type": "text", "text": text}]}})
        .to_string()
}

fn update(tools: &MilestoneTools, titles: &[(&str, &str)], now: &str) {
    let milestones: Vec<serde_json::Value> =
        titles.iter().map(|(title, status)| json!({ "title": title, "status": status })).collect();
    let answer = tools
        .answer("update_milestones", json!({ "milestones": milestones, "now": now }))
        .expect("a tool of the set");
    assert!(matches!(answer, ToolAnswer::Data(_)), "{answer:?}");
}

/// EAC-FR-ZNBD, EAC-FR-RGWY, EAC-FR-DWGS, EAC-FR-VSNM — each state change becomes one
/// `milestone` activity for both sinks, before the next observed line, in the order of the calls.
#[test]
fn a_state_change_becomes_a_milestone_activity_before_the_next_line() {
    let collected = Arc::new(CollectedActivity::default());
    let sink: Arc<dyn AgentActivitySink> = collected.clone();
    let kept = Arc::new(KeptActivity::default());
    let durable: Arc<dyn DurableOutputSink> = kept.clone();
    let tools = Arc::new(MilestoneTools::with_clock(None, Vec::new(), fixed_clock));
    let observer = observer_for(&sink, &durable, Some(tools.clone()));

    update(&tools, &[("Read the spec", "in_progress"), ("Write the code", "pending")], "Reading");
    update(&tools, &[("Read the spec", "done"), ("Write the code", "in_progress")], "Writing");
    observer.line(StreamChannel::Stdout, claude_text("Next step.").as_bytes(), true);

    let kinds = collected.kinds();
    assert_eq!(kinds, ["milestone", "milestone", "message"], "{kinds:?}");
    let events = collected.events();
    let first: serde_json::Value = serde_json::from_str(&events[0].summary).unwrap();
    assert_eq!(first["milestones"][0]["status"], "in_progress");
    assert_eq!(events[0].channel, "stdout");
    assert_eq!(events[0].payload, events[0].summary);
    let second: serde_json::Value = serde_json::from_str(&events[1].summary).unwrap();
    assert_eq!(second["now"], "Writing");
    let durable = kept.kept();
    assert_eq!(durable.iter().map(|a| a.kind).collect::<Vec<_>>(), kinds);
    assert_eq!(durable[0].summary, events[0].summary);
    assert!(tools.take_snapshots().is_empty(), "each snapshot is delivered once");
}

/// EAC-FR-ZNBD — a snapshot longer than an ordinary summary reaches the durable sink whole.
#[test]
fn a_long_snapshot_keeps_its_own_bound() {
    let collected = Arc::new(CollectedActivity::default());
    let sink: Arc<dyn AgentActivitySink> = collected.clone();
    let kept = Arc::new(KeptActivity::default());
    let durable: Arc<dyn DurableOutputSink> = kept.clone();
    let tools = Arc::new(MilestoneTools::with_clock(None, Vec::new(), fixed_clock));
    let observer = observer_for(&sink, &durable, Some(tools.clone()));
    let title = "t".repeat(crate::tools::milestone_tool::MAX_TITLE_CHARS);
    let titles: Vec<(&str, &str)> = (0..10).map(|_| (title.as_str(), "pending")).collect();
    update(&tools, &titles, "Planning");
    observer.deliver_milestones();

    let summary = &kept.kept()[0].summary;
    assert!(summary.chars().count() > descriptor::LIMIT_SUMMARY_LINE, "{}", summary.len());
    let read: serde_json::Value = serde_json::from_str(summary).expect("the whole snapshot");
    assert_eq!(read["milestones"].as_array().unwrap().len(), 10);
}

/// EAC-FR-29, EAC-FR-RGWY — a credential in a `now` line is masked for both sinks.
#[test]
fn a_credential_in_a_now_line_is_masked_for_both_sinks() {
    let collected = Arc::new(CollectedActivity::default());
    let sink: Arc<dyn AgentActivitySink> = collected.clone();
    let kept = Arc::new(KeptActivity::default());
    let durable: Arc<dyn DurableOutputSink> = kept.clone();
    let tools = Arc::new(MilestoneTools::with_clock(None, Vec::new(), fixed_clock));
    let observer = observer_for(&sink, &durable, Some(tools.clone()));
    update(&tools, &[("Plan", "pending")], &format!("Testing with {SAMPLE_TOKEN}"));
    observer.deliver_milestones();
    assert_eq!(collected.kinds(), ["milestone"]);
    assert!(!collected.rendered().contains(SAMPLE_TOKEN));
    assert!(!kept.kept()[0].summary.contains(SAMPLE_TOKEN));
    assert!(kept.kept()[0].summary.contains(&masked_form(SAMPLE_TOKEN)));
}

/// EAC-FR-KZEA — an observer with no served tools emits no milestone.
#[test]
fn an_observer_without_served_tools_emits_no_milestone() {
    let collected = Arc::new(CollectedActivity::default());
    let sink: Arc<dyn AgentActivitySink> = collected.clone();
    let kept = Arc::new(KeptActivity::default());
    let durable: Arc<dyn DurableOutputSink> = kept.clone();
    let observer = observer_for(&sink, &durable, None);
    observer.line(StreamChannel::Stdout, claude_text("Hello").as_bytes(), true);
    observer.deliver_milestones();
    assert_eq!(collected.kinds(), ["message"]);
}

#[test]
fn milestone_is_a_safe_kind() {
    assert!(is_safe_kind("milestone"));
    assert!(!is_safe_kind("reasoning"));
}

/// One launch of `kind` with `instruction`, and what the runtime was handed.
fn launch_of(vendor: &str, kind: TurnKind, instruction: &str) -> Recorded {
    let harness = harness_for(vendor);
    let stdout = match vendor {
        "codex" => codex_stdout(&envelope_json("success")),
        _ => valid_claude_stdout(),
    };
    let runtime = RecordingRuntime::replying(&stdout);
    let mount =
        (kind == TurnKind::SemanticRebase).then(|| SupplementaryMount::SemanticRebaseArtifact {
            host_path: rebase_bundle(&harness.sessions_root(), "served-bundle"),
        });
    let executor =
        AgentCliExecutor::new(runtime.clone()).with_session_state_root(harness.sessions_root());
    block_on(executor.execute_agent_cli(
        &Silent,
        &harness.context(),
        AgentExecutionRequest {
            stage_overrides: None,
            steering: None,
            permissions: None,
            author_desk: None,
            pull_request_desk: None,
            exchange: None,
            sandbox_scope: None,
            turn_kind: kind,
            execution_directory: harness.workspace(),
            task: task(instruction),
            cancellation: CancellationToken::new(),
            activity: None,
            durable_output: None,
            supplementary_mount: mount,
            milestone_seed: None,
            addressable_ids: Vec::new(),
        },
    ))
    .expect("the launch runs");
    runtime.only_run()
}

const WITH_BLOCK: &str = "Do the work.\n\n## Milestones\n\nCall `update_milestones`.\n";
const TOKEN_ENV: &str = crate::agent_mcp::TOKEN_ENV;

/// EAC-FR-HRTK, EAC-FR-QOWE, EAC-FR-AOOJ, EAC-FR-PSOV, CCP-FR-GIKN, CDX-FR-VKSF — the four kinds
/// of turn attach the served tools, by the vendor's own attachment and the token by name; a
/// semantic rebase turn and a PR maintenance turn attach none.
#[test]
fn the_four_kinds_of_turn_attach_the_served_tools_and_no_other() {
    for kind in [TurnKind::Work, TurnKind::Review, TurnKind::MergeWork, TurnKind::MergeReview] {
        let claude = launch_of("claude_code", kind, "go");
        let at = claude.argv.iter().position(|a| a == "--mcp-config").expect("--mcp-config");
        let config: serde_json::Value = serde_json::from_str(&claude.argv[at + 1]).unwrap();
        let server = &config["mcpServers"]["synthesis"];
        assert_eq!(server["type"], "http");
        let url = server["url"].as_str().unwrap();
        assert!(url.starts_with("http://host.docker.internal:") && url.ends_with("/mcp"), "{url}");
        assert_eq!(server["headers"]["Authorization"], "Bearer ${SYNTHESIS_MCP_TOKEN}");
        let token = claude.env.get(TOKEN_ENV).expect("the token in the environment");
        assert_eq!(token.len(), 64);
        assert!(!claude.argv.iter().any(|a| a.contains(token.as_str())), "no token on the argv");
        let container = claude.container.as_ref().expect("a container");
        assert!(container.env_names.iter().any(|n| n == TOKEN_ENV));
        assert!(!claude.argv.iter().any(|a| a == "--strict-mcp-config"), "CCP-FR-EYEB");

        let codex = launch_of("codex", kind, "go");
        assert!(codex.argv.iter().any(|a| a.starts_with("mcp_servers.synthesis.url=\"http://")));
        assert!(codex
            .argv
            .iter()
            .any(|a| a == "mcp_servers.synthesis.bearer_token_env_var=\"SYNTHESIS_MCP_TOKEN\""));
        assert_eq!(codex.argv.last().map(String::as_str), Some("-"), "CDX-FR-08");
        assert!(codex.env.contains_key(TOKEN_ENV));
    }
    for kind in [TurnKind::SemanticRebase, TurnKind::PrMaintenance] {
        let claude = launch_of("claude_code", kind, WITH_BLOCK);
        assert!(!claude.argv.iter().any(|a| a == "--mcp-config" || a == "--settings"), "{kind:?}");
        assert!(!claude.env.contains_key(TOKEN_ENV), "{kind:?}");
        let codex = launch_of("codex", kind, WITH_BLOCK);
        assert!(!codex
            .argv
            .iter()
            .any(|a| a.starts_with("mcp_servers.") || a.starts_with("hooks.")));
    }
}

/// EAC-FR-GPVY — a Docker launch on Linux maps the host alias through the gateway, and Docker
/// Desktop needs no mapping.
#[test]
fn a_docker_launch_maps_the_host_alias_only_on_linux() {
    let recorded = launch_of("claude_code", TurnKind::Work, "go");
    let hosts = &recorded.container.as_ref().unwrap().extra_hosts;
    let mapped = hosts.iter().any(|h| h == descriptor::DOCKER_HOST_GATEWAY_MAPPING);
    assert_eq!(mapped, cfg!(target_os = "linux"), "{hosts:?}");
}

/// EAC-FR-WBIF, CCP-FR-WZJS, CDX-FR-OQVA — a launch with the served tools whose instruction holds
/// the block carries its vendor's reminder hook, and no other launch carries it.
#[test]
fn only_a_launch_with_the_block_carries_the_reminder() {
    let reminder = descriptor::claude_code::milestone_reminder_args();
    for kind in [TurnKind::Work, TurnKind::Review, TurnKind::MergeWork, TurnKind::MergeReview] {
        let argv = launch_of("claude_code", kind, WITH_BLOCK).argv;
        assert_eq!(argv[argv.len() - 2..], reminder[..], "{kind:?}");
        assert_eq!(argv.iter().filter(|a| *a == "--settings").count(), 1, "{kind:?}");
        let codex = launch_of("codex", kind, WITH_BLOCK).argv;
        assert_eq!(codex.iter().filter(|a| a.starts_with("hooks.PreToolUse=")).count(), 1);
        assert!(!codex.iter().any(|a| a.contains("PostToolUse")), "{codex:?}");
    }
    // GRL-FR-LCSB: a correction turn's instruction has no block.
    let argv = launch_of("claude_code", TurnKind::Review, "Correct the verdict.").argv;
    assert!(!argv.iter().any(|a| a == "--settings"), "{argv:?}");
    assert!(argv.iter().any(|a| a == "--mcp-config"), "the tools stay attached");
    let codex = launch_of("codex", TurnKind::Review, "Correct the verdict.").argv;
    assert!(!codex.iter().any(|a| a.starts_with("hooks.")), "{codex:?}");
}

/// CCP-FR-WZJS — the settings object holds one `PostToolUse` hook for every tool, and its command
/// runs the reminder script with the event `PostToolUse`.
#[test]
fn the_claude_reminder_hook_runs_the_script() {
    let args = descriptor::claude_code::milestone_reminder_args();
    assert_eq!(args[0], "--settings");
    let settings: serde_json::Value = serde_json::from_str(&args[1]).expect("settings are JSON");
    assert_eq!(
        settings,
        json!({"hooks": {"PostToolUse": [{"matcher": "*", "hooks": [{"type": "command",
            "command": "sh /opt/synthesis/vendor/milestone-reminder.sh PostToolUse"}]}]}})
    );
}

/// The reminder script run in a shell with `input` on stdin and its own state directory.
#[cfg(unix)]
fn reminder(dir: &Path, event: &str, input: &serde_json::Value) -> String {
    use std::io::Write;
    let mut child = std::process::Command::new("sh")
        .arg("-c")
        .arg(super::super::milestone::reminder_script())
        .arg("milestone-reminder.sh")
        .arg(event)
        .env("SYNTHESIS_MILESTONE_DIR", dir)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("sh runs");
    child.stdin.take().unwrap().write_all(input.to_string().as_bytes()).unwrap();
    let out = child.wait_with_output().expect("the script ends");
    assert!(out.status.success(), "{:?}", out.status);
    assert!(out.stderr.is_empty(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).expect("UTF-8")
}

/// EAC-FR-AXJP, EAC-FR-BIIM, CCP-FR-RATJ, CDX-FR-BZEO — the script reminds a main agent once, with
/// the event it is given, prints nothing for a subagent, and prints nothing after an update.
#[cfg(unix)]
#[test]
fn the_reminder_script_reminds_once_and_never_a_subagent() {
    let dir = tempfile::tempdir().expect("a state directory");
    let state = dir.path().join("state");
    let bash = json!({"tool_name": "Bash", "session_id": "s"});
    let sub = json!({"tool_name": "Bash", "agent_id": "a1", "agent_type": "general-purpose"});
    assert_eq!(reminder(&state, "PostToolUse", &sub), "", "a subagent is never reminded");

    let printed = reminder(&state, "PreToolUse", &bash);
    let lines: Vec<&str> = printed.lines().collect();
    assert_eq!(lines.len(), 1, "{printed:?}");
    let object: serde_json::Value = serde_json::from_str(lines[0]).expect("one JSON object");
    assert_eq!(object["hookSpecificOutput"]["hookEventName"], "PreToolUse");
    assert_eq!(
        object["hookSpecificOutput"]["additionalContext"],
        super::super::milestone::REMINDER
    );
    assert_eq!(reminder(&state, "PreToolUse", &bash), "", "at most once in 5 minutes");

    let fresh = dir.path().join("fresh");
    let call = json!({"tool_name": "mcp__synthesis__update_milestones", "tool_input": {}});
    assert_eq!(reminder(&fresh, "PostToolUse", &call), "", "an update prints nothing");
    assert_eq!(reminder(&fresh, "PostToolUse", &bash), "", "no reminder after a recent update");
    let spaced = r#"{"tool_name": "mcp__synthesis__update_milestones"}"#;
    let parsed: serde_json::Value = serde_json::from_str(spaced).unwrap();
    assert_eq!(reminder(&dir.path().join("spaced"), "PostToolUse", &parsed), "");
}

/// EAC-FR-BIIM — an update or a reminder older than 5 minutes no longer holds the reminder back.
#[cfg(unix)]
#[test]
fn the_reminder_script_reminds_again_after_5_minutes() {
    let dir = tempfile::tempdir().expect("a state directory");
    let state = dir.path().join("state");
    let call = json!({"tool_name": "mcp__synthesis__update_milestones"});
    let bash = json!({"tool_name": "Bash"});
    assert_eq!(reminder(&state, "PostToolUse", &call), "");
    assert_eq!(reminder(&state, "PostToolUse", &bash), "", "a recent update holds it back");
    let backdate = |file: &str| {
        let done = std::process::Command::new("touch")
            .args(["-t", "200001010000"])
            .arg(state.join(file))
            .status()
            .expect("touch runs");
        assert!(done.success());
    };
    backdate("updated");
    assert_ne!(reminder(&state, "PostToolUse", &bash), "", "an old update does not");
    assert_eq!(reminder(&state, "PostToolUse", &bash), "", "the reminder itself is recent");
    backdate("reminded");
    assert_ne!(reminder(&state, "PostToolUse", &bash), "", "an old reminder does not");
}

/// EAC-FR-BIIM — a state directory that cannot be made prints nothing.
#[cfg(unix)]
#[test]
fn the_reminder_script_prints_nothing_without_its_state() {
    let dir = tempfile::tempdir().expect("a directory");
    let blocker = dir.path().join("file");
    crate::fs::FsAccess::builder()
        .allow_root(dir.path())
        .build()
        .unwrap()
        .write_bytes_atomic(&blocker, b"x")
        .unwrap();
    let bash = json!({"tool_name": "Bash"});
    assert_eq!(reminder(&blocker.join("state"), "PostToolUse", &bash), "");
}

/// A runtime whose one run calls served tools over HTTP, as a CLI does, before or after it prints
/// a valid Claude Code stream. It keeps the token it was given and each answer.
struct CallingRuntime {
    calls: Vec<(&'static str, serde_json::Value)>,
    after_lines: bool,
    token: StdMutex<Option<String>>,
    port: StdMutex<Option<u16>>,
    replies: StdMutex<Vec<serde_json::Value>>,
}

impl CallingRuntime {
    fn new(calls: Vec<(&'static str, serde_json::Value)>, after_lines: bool) -> Arc<Self> {
        Arc::new(CallingRuntime {
            calls,
            after_lines,
            token: StdMutex::new(None),
            port: StdMutex::new(None),
            replies: StdMutex::new(Vec::new()),
        })
    }

    fn call_all(&self, request: &RunRequest<'_>) {
        let at = request.argv.iter().position(|a| a == "--mcp-config").expect("attached");
        let config: serde_json::Value = serde_json::from_str(&request.argv[at + 1]).unwrap();
        let url = config["mcpServers"]["synthesis"]["url"].as_str().unwrap().to_string();
        let port: u16 = url
            .rsplit_once(':')
            .and_then(|(_, rest)| rest.split('/').next())
            .and_then(|p| p.parse().ok())
            .expect("a port");
        let token = request.env.get(TOKEN_ENV).expect("the token").expose().to_string();
        for (tool, arguments) in &self.calls {
            // A title may name the token, so the masking of the snapshot is seen.
            let arguments: serde_json::Value =
                serde_json::from_str(&arguments.to_string().replace("$TOKEN", &token)).unwrap();
            let body = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                "params": { "name": tool, "arguments": arguments }});
            let (status, text) = crate::agent_mcp::tests::post(
                port,
                Some(&format!("Bearer {token}")),
                body.to_string().as_bytes(),
            );
            assert_eq!(status, 200, "{text}");
            let reply: serde_json::Value = serde_json::from_str(&text).unwrap();
            self.replies.lock().unwrap().push(reply["result"]["structuredContent"].clone());
        }
        *self.token.lock().unwrap() = Some(token);
        *self.port.lock().unwrap() = Some(port);
    }
}

impl DockerRuntime for CallingRuntime {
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
            if !self.after_lines {
                self.call_all(&request);
            }
            let stdout = substitute_session(&valid_claude_stdout(), request.argv);
            if let Some(observer) = request.observer {
                for line in stdout.lines() {
                    observer.line(StreamChannel::Stdout, line.as_bytes(), true);
                }
            }
            if self.after_lines {
                self.call_all(&request);
            }
            Ok(RuntimeOutcome {
                stop_unconfirmed: false,
                end: RunEnd::Exited,
                exit_code: Some(0),
                stdout: CapturedStream { bytes: stdout.into_bytes(), truncated: false },
                stderr: CapturedStream::default(),
            })
        })
    }

    fn remove_container<'a>(
        &'a self,
        _name: &'a str,
    ) -> BoxFuture<'a, Result<ContainerRemoval, RuntimeError>> {
        Box::pin(async { Ok(ContainerRemoval::Gone) })
    }
}

/// One Claude Code Work launch through `runtime`, watched by both sinks.
fn launch_calling(
    runtime: Arc<CallingRuntime>,
    seed: Option<crate::tools::milestone_tool::MilestoneState>,
    addressable_ids: &[&str],
) -> (Arc<CollectedActivity>, Arc<KeptActivity>) {
    let harness = harness_for("claude_code");
    let collected = Arc::new(CollectedActivity::default());
    let held: Arc<dyn AgentActivitySink> = collected.clone();
    let kept = Arc::new(KeptActivity::default());
    let durable: Arc<dyn DurableOutputSink> = kept.clone();
    let executor = AgentCliExecutor::new(runtime).with_session_state_root(harness.sessions_root());
    let execution = block_on(executor.execute_agent_cli(
        &Silent,
        &harness.context(),
        AgentExecutionRequest {
            stage_overrides: None,
            steering: None,
            permissions: None,
            author_desk: None,
            pull_request_desk: None,
            exchange: None,
            sandbox_scope: None,
            turn_kind: TurnKind::Work,
            execution_directory: harness.workspace(),
            task: task(WITH_BLOCK),
            cancellation: CancellationToken::new(),
            activity: Some(held),
            durable_output: Some(durable),
            supplementary_mount: None,
            milestone_seed: seed,
            addressable_ids: addressable_ids.iter().map(|id| id.to_string()).collect(),
        },
    ))
    .expect("the launch runs");
    assert_eq!(execution.process_outcome, ProcessOutcome::Completed);
    (collected, kept)
}

fn update_call(title: &str) -> (&'static str, serde_json::Value) {
    ("update_milestones", json!({"milestones": [{"title": title, "status": "in_progress"}]}))
}

/// EAC-FR-QOWE, EAC-FR-ZNBD, EAC-FR-RGWY, EAC-FR-ZCNC, EAC-FR-29, AME-FR-BYBK, MLT-FR-FTCT — a
/// call the agent makes while the launch runs becomes a `milestone` activity of that launch before
/// `finished`, with the token masked, and the token gets 401 once the launch returned.
#[test]
fn a_call_during_the_launch_is_a_milestone_and_the_grant_ends_with_it() {
    let runtime = CallingRuntime::new(vec![update_call("Use $TOKEN")], false);
    let (collected, kept) = launch_calling(runtime.clone(), None, &[]);

    let kinds = collected.kinds();
    let milestone = kinds.iter().position(|k| k == "milestone").expect("a milestone");
    let finished = kinds.iter().rposition(|k| k == "finished").expect("finished");
    assert!(milestone < finished, "{kinds:?}");
    assert_eq!(kinds.iter().filter(|k| *k == "milestone").count(), 1);
    let kept = kept.kept();
    let snapshot = kept.iter().find(|a| a.kind == "milestone").expect("kept");
    let token = runtime.token.lock().unwrap().clone().unwrap();
    assert!(!collected.rendered().contains(&token), "the token is masked in the activity");
    assert!(!snapshot.summary.contains(&token), "the token is masked in the durable record");
    assert!(snapshot.summary.contains("Use "), "{}", snapshot.summary);

    let port = runtime.port.lock().unwrap().unwrap();
    let ping = br#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;
    let (status, _) = crate::agent_mcp::tests::post(port, Some(&format!("Bearer {token}")), ping);
    assert_eq!(status, 401, "the grant ended with the launch");
}

/// EAC-FR-RGWY, EAC-FR-ZCNC — a call after the last line of the stream is still delivered, before
/// `finished`.
#[test]
fn a_call_after_the_last_line_is_delivered_before_finished() {
    let runtime = CallingRuntime::new(vec![update_call("Late step")], true);
    let (collected, kept) = launch_calling(runtime, None, &[]);
    let kinds = collected.kinds();
    let milestone = kinds.iter().position(|k| k == "milestone").expect("a milestone");
    assert_eq!(kinds.last().map(String::as_str), Some("finished"), "{kinds:?}");
    assert!(milestone < kinds.len() - 1);
    assert!(kept.kept().iter().any(|a| a.kind == "milestone"));
}

/// EAC-FR-SJWU, MLT-FR-VUBS — the tools of a launch are bound to the IDs of its request: a call
/// that names one is recorded, and a call that names another ID is refused and records nothing.
#[test]
fn a_launch_accepts_the_ids_of_its_request_alone() {
    let call = |id: &str| {
        let item = json!({ "title": "Fix it", "status": "in_progress", "addresses": [id] });
        let milestone = json!({ "title": id, "status": "in_progress", "items": [item] });
        ("update_milestones", json!({ "milestones": [milestone] }))
    };
    let runtime = CallingRuntime::new(vec![call("R9.9"), call("R1.1")], false);
    let (_, kept) = launch_calling(runtime, None, &["R1.1"]);
    let kept = kept.kept();
    let snapshots: Vec<_> = kept.iter().filter(|a| a.kind == "milestone").collect();
    assert_eq!(snapshots.len(), 1, "the refused call records nothing");
    assert!(snapshots[0].summary.contains(r#""addresses":["R1.1"]"#), "{}", snapshots[0].summary);
}

/// EAC-FR-MGZO, MLT-FR-FTBN — a launch starts from its request's seed: `read_milestones` answers
/// it, and a read records nothing.
#[test]
fn a_launch_starts_from_its_seed() {
    let seed = crate::tools::milestone_tool::state_of_snapshot(
        r#"{"event":"milestones","milestones":[{"title":"Map the code","status":"done","since":"2026-12-21T10:00:00Z"}],"now":"Done mapping"}"#,
    )
    .expect("a snapshot");
    let runtime = CallingRuntime::new(vec![("read_milestones", json!({}))], false);
    let (collected, _) = launch_calling(runtime.clone(), Some(seed), &[]);
    let replies = runtime.replies.lock().unwrap().clone();
    assert_eq!(replies[0]["milestones"][0]["title"], "Map the code");
    assert_eq!(replies[0]["now"], "Done mapping");
    assert!(!collected.kinds().iter().any(|k| k == "milestone"), "a read records nothing");
}

/// CCP-FR-WZJS, CCP-FR-GIKN, EAC-FR-WBIF — a resumed turn carries the served tools and the
/// reminder at the end of its vector too, and neither holds anything of the task.
#[test]
fn a_resumed_turn_carries_the_tools_and_the_reminder_and_no_task_input() {
    let harness = harness_for("claude_code");
    let runtime = RecordingRuntime::replying(&valid_claude_stdout());
    run(&harness, runtime.clone(), task(WITH_BLOCK)).expect("the fresh turn runs");
    let assigned = assigned_session_id(&runtime.only_run().argv).expect("--session-id");

    let runtime = RecordingRuntime::replying(&valid_claude_stdout());
    let instruction = format!("{WITH_BLOCK}instruction-canary\n");
    let mut resumed = task(&instruction);
    resumed.input = Some([("draft".to_string(), json!("input-canary"))].into_iter().collect());
    resumed.resume =
        Some(SessionRef { session_id: Some(assigned), continuation_token: None, vendor: None });
    run(&harness, runtime.clone(), resumed).expect("the resumed turn runs");
    let argv = runtime.only_run().argv;

    let reminder = descriptor::claude_code::milestone_reminder_args();
    assert!(argv.iter().any(|a| a == "--resume"), "{argv:?}");
    assert_eq!(argv[argv.len() - 2..], reminder[..]);
    assert_eq!(argv[argv.len() - 4], "--mcp-config");
    for canary in ["instruction-canary", "input-canary"] {
        assert!(!argv.iter().any(|a| a.contains(canary)), "{canary} reached the argv");
    }
}

/// CCP-FR-GIKN, CCP-FR-RATJ, AME-FR-RQPI, MLT-FR-XXMM — the real-CLI probe: the installed Claude
/// Code CLI, given the production `--mcp-config` and the token in its environment, reaches the
/// endpoint of this process and calls `update_milestones`. Ignored by default: it needs a
/// signed-in `claude` on `PATH` and spends a few tokens. Run it with
/// `cargo nextest run --run-ignored only real_claude_code_calls_the_served_tool`.
#[test]
#[ignore = "needs a signed-in Claude Code CLI on PATH"]
fn real_claude_code_calls_the_served_tool() {
    use std::io::Write;
    let endpoint = crate::agent_mcp::agent_mcp_endpoint().expect("the endpoint starts");
    let tools = Arc::new(MilestoneTools::new(None, Vec::new()));
    let grant = endpoint.grant(tools.clone()).expect("a grant");
    let url = format!("http://127.0.0.1:{}/mcp", endpoint.port());
    let workdir = tempfile::tempdir().expect("a directory");
    let mut child = std::process::Command::new("claude")
        .args(["-p", "--output-format", "stream-json", "--verbose", "--model", "haiku"])
        .args(["--permission-mode", "bypassPermissions"])
        .args(descriptor::claude_code::served_tools_args(&url))
        .env(TOKEN_ENV, grant.token().expose())
        .current_dir(workdir.path())
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("claude runs");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(
            b"Call the update_milestones tool of the synthesis MCP server once, with the \
milestones 'Look' in_progress and 'Answer' pending, and now 'Looking'. Then reply DONE.",
        )
        .unwrap();
    let out = child.wait_with_output().expect("claude ends");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("\"synthesis\""), "the server is listed: {stdout}");
    let snapshots = tools.take_snapshots();
    assert!(!snapshots.is_empty(), "no call reached the endpoint: {stdout}");
    let state = tools.state();
    assert_eq!(state.milestones[0].title, "Look");
    assert_eq!(state.now.as_deref(), Some("Looking"));
}

/// CDX-FR-VKSF, CDX-FR-ACFG, AME-FR-RQPI, MLT-FR-XXMM — the real-CLI probe for Codex: the
/// production overrides reach the endpoint of this process. Ignored by default: it needs a
/// signed-in `codex` on `PATH` and spends a few tokens.
#[test]
#[ignore = "needs a signed-in Codex CLI on PATH"]
fn real_codex_calls_the_served_tool() {
    use std::io::Write;
    let endpoint = crate::agent_mcp::agent_mcp_endpoint().expect("the endpoint starts");
    let tools = Arc::new(MilestoneTools::new(None, Vec::new()));
    let grant = endpoint.grant(tools.clone()).expect("a grant");
    let url = format!("http://127.0.0.1:{}/mcp", endpoint.port());
    let argv = descriptor::CODEX.argv(&descriptor::ArgvRequest {
        model_id: None,
        effort_id: None,
        assigned_session_id: "IGNORED",
        resume_session: None,
        result_contract: None,
        milestone_reminder: false,
        served_tools_url: Some(&url),
        served_tool_timeout_ms: None,
    });
    let workdir = tempfile::tempdir().expect("a directory");
    // The production vector, with the overrides unquoted by the shell as Codex reads them.
    let mut child = std::process::Command::new("codex")
        .args(&argv)
        .env(TOKEN_ENV, grant.token().expose())
        .current_dir(workdir.path())
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("codex runs");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(
            b"Call the update_milestones tool of the synthesis MCP server once, with the \
milestones 'Look' in_progress and 'Answer' pending, and now 'Looking'. Then reply DONE.",
        )
        .unwrap();
    let out = child.wait_with_output().expect("codex ends");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(!tools.take_snapshots().is_empty(), "no call reached the endpoint: {stdout}");
    assert!(stdout.contains("\"mcp_tool_call\""), "{stdout}");
    assert_eq!(tools.state().milestones[0].title, "Look");
}
