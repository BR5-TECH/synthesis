//! Mistral Vibe (`MVC-mistral-vibe-cli-protocol.md`): its two vectors, its
//! variables, the reading of its stream and of its report, and what a launch
//! gives it.

use super::*;
use crate::implementation_agents::activity::ActivityKind;
use crate::implementation_agents::TurnUsage;
use cli_agents::{ArgvRequest, ExtractContext, MISTRAL_VIBE};

const SESSION: &str = "11111111-1111-4111-8111-111111111111";
const API_KEY: &str = "mistral-FAKE-TEST-KEY-0000-wxyz";
const TURN: &str = include_str!("fixtures/mistral_vibe/turn.jsonl");
const REPORT_WITH_SUBAGENT: &str = include_str!("fixtures/mistral_vibe/export_subagent.json");
const REPORT_REFUSED_KEY: &str = include_str!("fixtures/mistral_vibe/export_refused_key.json");
const SERVED_URL: &str = "http://host.docker.internal:40123/mcp";

fn message(session: &str, text: &str, outcome: &str) -> String {
    json!({ "type": "message", "role": "assistant", "sessionId": session,
            "content": [{ "type": "text", "text": text }], "outcome": { "type": outcome } })
    .to_string()
}

/// The measured stream, with `envelope` as the last message of the agent.
fn vibe_stdout(envelope: &str) -> String {
    format!("{TURN}{}\n", message(SESSION_PLACEHOLDER, envelope, "committed"))
}

fn vibe_harness() -> Harness {
    harness_verified_with(
        "mistral_vibe",
        Some(VerifyConfig {
            path: Some("/usr/bin/vibe".into()),
            api_key: Some(API_KEY.into()),
            ..Default::default()
        }),
    )
}

fn request<'a>(resume: Option<&'a str>) -> ArgvRequest<'a> {
    ArgvRequest {
        model_id: Some("mistral-5-flash"),
        effort_id: Some("max"),
        assigned_session_id: SESSION,
        resume_session: resume,
        ..Default::default()
    }
}

// MVC-FR-DGXC, MVC-FR-FDGQ, MVC-FR-XOTW, MVC-FR-HRTX, MVC-FR-LOQX, MVC-FR-ABEA,
// MVC-FR-NARI, MVC-FR-OQSV, MVC-FR-YDOA, MVC-FR-KVLG, MVC-FR-TDKN: both vectors, whole. A
// resumed one has no model and no level, which the CLI refuses there.
#[test]
fn both_vectors_are_exactly_those_of_the_protocol() {
    let vector = |session: [&str; 2], tail: &[&str]| -> Vec<String> {
        let reports = format!("/home/agent/.vibe/synthesis-reports/{SESSION}");
        let head = ["-p", "--output", "streaming", "--auto-approve", "--trust"];
        head.iter()
            .chain(&session)
            .chain(&["--output-dir", reports.as_str()])
            .chain(tail)
            .map(|arg| arg.to_string())
            .collect()
    };
    let chosen = ["--model", "mistral-5-flash", "--thinking", "max"];
    let plain = ArgvRequest { model_id: None, effort_id: Some(""), ..request(None) };
    for (name, request, expected) in [
        ("fresh", request(None), vector(["--session-id", SESSION], &chosen)),
        ("no selection", plain, vector(["--session-id", SESSION], &[])),
        ("resumed", request(Some("earlier")), vector(["--resume", "earlier"], &[])),
    ] {
        assert_eq!(MISTRAL_VIBE.argv(&request), expected, "{name}");
    }
}

// MVC-FR-RBQJ, MVC-FR-WASU, MVC-FR-SNIN, IMA-FR-YIDD: the variables of each launch, and the
// document of the served tools, which names the variable of the token.
#[test]
fn the_variables_are_exactly_those_of_the_protocol() {
    let fixed = MISTRAL_VIBE.extra_environment(&[]);
    let names: Vec<_> = fixed.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(
        names,
        [
            "VIBE_ENABLE_TELEMETRY",
            "VIBE_ENABLE_UPDATE_CHECKS",
            "VIBE_ENABLE_CONNECTORS",
            "VIBE_SESSION_LOGGING__GENERATE_TITLES",
            "VIBE_MODELS"
        ]
    );
    assert!(fixed[..4].iter().all(|(_, value)| value == "false"));
    let models: serde_json::Value = serde_json::from_str(&fixed[4].1).expect("JSON");
    let model = |id: &str| json!({ "name": id, "provider": "mistral", "alias": id });
    assert_eq!(models, json!([model("mistral-large-4-0"), model("mistral-5-flash")]));

    assert!(MISTRAL_VIBE.request_environment(&request(None)).is_empty(), "no served tools");
    for (resume, timeout_ms, seconds) in
        [(None, Some(165_001), json!(166)), (Some("earlier"), None, serde_json::Value::Null)]
    {
        let served = MISTRAL_VIBE.request_environment(&ArgvRequest {
            served_tools_url: Some(SERVED_URL),
            served_tool_timeout_ms: timeout_ms,
            ..request(resume)
        });
        let [(name, document)] = served.as_slice() else { panic!("one variable: {served:?}") };
        assert_eq!(name, "VIBE_MCP_SERVERS");
        let document: serde_json::Value = serde_json::from_str(document).expect("JSON");
        let server = &document[0];
        assert_eq!(server["name"], "synthesis");
        assert_eq!(server["transport"], "http");
        assert_eq!(server["url"], SERVED_URL);
        assert_eq!(server["api_key_env"], "SYNTHESIS_MCP_TOKEN");
        assert_eq!(server["api_key_header"], "Authorization");
        assert_eq!(server["api_key_format"], "Bearer {token}");
        assert_eq!(server["tool_timeout_sec"], seconds);
    }
}

// MVC-FR-UKQP, MVC-FR-IWES, MVC-FR-UFGL, MVC-FR-JSBD, MVC-FR-NARI, MVC-FR-CKFB: the last
// kept message of the session is the answer, and nothing else is.
#[test]
fn the_answer_is_the_last_kept_message_of_the_session() {
    let good = envelope_json("success");
    let said = |text: &str| message(SESSION, text, "committed");
    let read = |lines: &[String]| {
        MISTRAL_VIBE
            .read_answer(&ExtractContext {
                stdout: &lines.join("\n"),
                assigned_session_id: Some(SESSION),
                result_contract: None,
            })
            .map(|read| read.session_id)
    };
    let ok = Ok(Some(SESSION.to_string()));
    for (name, lines, expected) in [
        ("after narration", vec![said("I look."), said(&good)], ok.clone()),
        (
            "before a discarded draft",
            vec![said(&good), message(SESSION, "x", "discarded")],
            ok.clone(),
        ),
        (
            "before another session",
            vec![said(&good), message("child", "x", "committed")],
            ok.clone(),
        ),
        ("beside noise", vec!["not json".into(), said(&good), r#"{"type":"new"}"#.into()], ok),
        ("prose at the end", vec![said(&good), said("Done.")], Err(EnvelopeInvalid::Malformed)),
        ("no message", vec![TURN.lines().next().unwrap().into()], Err(EnvelopeInvalid::NotFound)),
        (
            "another run",
            vec![message("other", &good, "committed")],
            Err(EnvelopeInvalid::SessionMismatch),
        ),
    ] {
        assert_eq!(read(&lines), expected, "{name}");
    }
    assert_eq!(MISTRAL_VIBE.reported_session(&said("x")).as_deref(), Some(SESSION));
}

// MVC-FR-BFCD, MVC-FR-UFGL, IMA-FR-AGIC: each kind of entry is one row, and the task document is not
// shown a second time.
#[test]
fn each_entry_is_one_activity() {
    use ActivityKind::*;
    for (line, kind, summary) in [
        (
            r#"{"type":"message","role":"user","content":[{"text":"task"}]}"#,
            Started,
            "turn started",
        ),
        (&message("s", "I  look", "committed"), Message, "I look"),
        (&message("s", "I look", "discarded"), Diagnostic, "message discarded"),
        (r#"{"type":"reasoning","text":"hm"}"#, Reasoning, "hm"),
        (r#"{"type":"notice","level":"error","message":"bad"}"#, Error, "bad"),
        (r#"{"type":"notice","level":"info","message":"ok"}"#, Diagnostic, "ok"),
        (
            r#"{"type":"checkpoint","kind":"compaction","message":"done"}"#,
            Diagnostic,
            "compaction done",
        ),
        (r#"{"type":"callback","title":"approve"}"#, Diagnostic, "approve"),
        (
            r#"{"type":"agent_result","agentPath":"/root/a","outcome":"failed","message":"no"}"#,
            ToolResult,
            "/root/a · failed no",
        ),
        (
            r#"{"type":"effect","detail":{"kind":"tool","toolName":"vibe.todo"},"state":{"status":"completed"}}"#,
            ToolCall,
            "vibe.todo",
        ),
        (r#"{"type":"future"}"#, Unrecognized, r#"{"type":"future"}"#),
        ("plain", Unrecognized, "plain"),
    ] {
        let read = MISTRAL_VIBE.activity(line);
        assert_eq!((read.kind, read.summary.as_str()), (kind, summary), "{line}");
    }
}

// MVC-FR-PKER, MVC-FR-CIRT, MVC-FR-VPPY, IMA-FR-QKRJ, IMA-FR-GEXQ: the measured reports. The tokens of a
// subagent count, and a cost of zero is no cost.
#[test]
fn the_report_gives_the_usage_and_the_failure() {
    let usage = |report: &str| MISTRAL_VIBE.reported_usage(TURN, Some(report));
    let both = usage(REPORT_WITH_SUBAGENT).expect("a usage");
    assert_eq!((both.input, both.output), (400, 40));
    assert!((both.money.expect("a cost") - 0.000_263_2).abs() < 1e-9);
    assert_eq!(usage(REPORT_REFUSED_KEY), Some(TurnUsage::default()));
    assert_eq!(usage(r#"{"usage":null}"#), None);
    assert_eq!(usage("cut {"), None);
    assert_eq!(MISTRAL_VIBE.reported_usage(TURN, None), None);

    let failure = |report: Option<&str>| MISTRAL_VIBE.reported_failure(TURN, report);
    let message = failure(Some(REPORT_REFUSED_KEY)).expect("a message");
    assert!(message.starts_with("Invalid API key"), "{message}");
    assert_eq!(failure(Some(REPORT_WITH_SUBAGENT)), None);
    assert_eq!(failure(None), None);
}

/// Where the CLI writes the report of the launch that `argv` starts, on this
/// machine.
fn report_folder(harness: &Harness, argv: &[String]) -> std::path::PathBuf {
    let at = argv.iter().position(|arg| arg == "--output-dir").expect("a report folder");
    let inside = argv[at + 1].strip_prefix("/home/agent/.vibe/").expect("in the session folder");
    std::path::Path::new(&harness.session_state_dir("mistral_vibe")).join(inside)
}

/// A runtime that writes `report` where the CLI would, and then answers.
struct Reporting {
    folder_of: Box<dyn Fn(&[String]) -> std::path::PathBuf + Send + Sync>,
    report: Option<&'static str>,
    inner: Arc<RecordingRuntime>,
}

impl DockerRuntime for Reporting {
    fn ensure_available(&self) -> BoxFuture<'_, Result<(), RuntimeError>> {
        self.inner.ensure_available()
    }

    fn has_image<'a>(&'a self, image: &'a str) -> BoxFuture<'a, Result<bool, RuntimeError>> {
        self.inner.has_image(image)
    }

    fn run<'a>(
        &'a self,
        request: RunRequest<'a>,
    ) -> BoxFuture<'a, Result<RuntimeOutcome, RuntimeError>> {
        if let Some(report) = self.report {
            let folder = (self.folder_of)(request.argv);
            std::fs::create_dir_all(folder.join("session")).expect("folder");
            std::fs::write(folder.join("export.json"), report).expect("report");
        }
        self.inner.run(request)
    }

    fn remove_container<'a>(
        &'a self,
        name: &'a str,
    ) -> BoxFuture<'a, Result<runtime::ContainerRemoval, RuntimeError>> {
        self.inner.remove_container(name)
    }
}

fn reporting(
    harness: &Harness,
    report: Option<&'static str>,
    inner: Arc<RecordingRuntime>,
) -> Arc<Reporting> {
    let state = harness.session_state_dir("mistral_vibe");
    let folder_of = move |argv: &[String]| {
        let at = argv.iter().position(|arg| arg == "--output-dir").expect("a report folder");
        let inside = argv[at + 1].strip_prefix("/home/agent/.vibe/").expect("inside");
        std::path::Path::new(&state).join(inside)
    };
    Arc::new(Reporting { folder_of: Box::new(folder_of), report, inner })
}

// EAC-FR-MEEC, EAC-FR-YNDX, EAC-FR-15, MVC-FR-UFRT, MVC-FR-WTTI, MVC-FR-SNIN, AIC-FR-YOOD: the key reaches the
// container by name alone, the state folder is its own, and the document of the
// served tools holds no token.
#[test]
fn a_launch_gives_the_key_by_name_and_the_tools_by_variable() {
    let harness = vibe_harness();
    let runtime = RecordingRuntime::replying(&vibe_stdout(&envelope_json("success")));
    let outcome = run(&harness, runtime.clone(), task("go")).expect("runs");
    assert_eq!(outcome.process_outcome, ProcessOutcome::Completed);
    let recorded = runtime.only_run();
    assert_eq!(outcome.session.and_then(|s| s.session_id), assigned_session_id(&recorded.argv));

    let at = recorded.argv.iter().position(|a| a == "MISTRAL_API_KEY").expect("by name");
    assert_eq!(recorded.argv[at - 1], "--env");
    assert_eq!(recorded.env.get("MISTRAL_API_KEY").map(String::as_str), Some(API_KEY));
    let token = recorded.env.get("SYNTHESIS_MCP_TOKEN").expect("the token of the tools");
    for secret in [API_KEY, token] {
        assert!(!recorded.argv.iter().any(|arg| arg.contains(secret)), "a secret in the vector");
    }
    let literal = |name: &str| {
        let start = format!("{name}=");
        recorded.argv.iter().find_map(|arg| arg.strip_prefix(&start)).map(str::to_string)
    };
    assert_eq!(literal("VIBE_HOME").as_deref(), Some("/home/agent/.vibe"));
    assert_eq!(literal("VIBE_ENABLE_CONNECTORS").as_deref(), Some("false"));
    let servers = literal("VIBE_MCP_SERVERS").expect("the served tools");
    assert!(servers.contains("/mcp") && servers.contains("SYNTHESIS_MCP_TOKEN"), "{servers}");

    let mounts = recorded.container.expect("a container").mounts;
    let state = mounts.iter().find(|m| m.target == "/home/agent/.vibe").expect("session state");
    assert_eq!(state.source, harness.session_state_dir("mistral_vibe"));
    assert!(!state.read_only);
}

// EAC-FR-ISRB, EAC-FR-DMFI, EAC-FR-KBVA: the report of the launch gives the usage and the masked
// failure, its folder is deleted, and a missing one changes no outcome.
#[test]
fn the_report_of_a_launch_is_read_and_deleted() {
    let answered = || RecordingRuntime::replying(&vibe_stdout(&envelope_json("success")));
    let failed = || RecordingRuntime::refused(TURN, "Error: x", 1);
    for (name, report, inner, outcome, input, failure) in [
        (
            "answered",
            Some(REPORT_WITH_SUBAGENT),
            answered(),
            ProcessOutcome::Completed,
            Some(400),
            None,
        ),
        ("no report", None, answered(), ProcessOutcome::Completed, None, None),
        (
            "refused key",
            Some(REPORT_REFUSED_KEY),
            failed(),
            ProcessOutcome::NonZeroExit,
            Some(0),
            Some("Invalid API key"),
        ),
    ] {
        let harness = vibe_harness();
        let runtime = reporting(&harness, report, inner.clone());
        let execution = run(&harness, runtime, task("go")).expect("runs");
        assert_eq!(execution.process_outcome, outcome, "{name}");
        assert_eq!(execution.usage.map(|usage| usage.input), input, "{name}");
        let said = execution.vendor_failure.as_deref();
        assert_eq!(
            said.map(|s| s.starts_with(failure.unwrap_or("-"))),
            failure.map(|_| true),
            "{name}: {said:?}"
        );
        let folder = report_folder(&harness, &inner.only_run().argv);
        assert!(!folder.exists(), "{name}: the folder is deleted");
        assert_eq!(adapter::report_of(execution).usage.map(|u| u.input), input, "{name}");
    }
}
