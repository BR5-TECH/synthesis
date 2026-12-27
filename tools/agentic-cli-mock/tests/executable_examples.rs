//! Executable-level tests of the shipped example scenarios, the docker
//! adapter, and the crate's own isolation and documentation. Every one of
//! these launches the real binary or reads the crate's own files.

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::Value;

mod cli_support;

use cli_support::*;

/// ACM-FR-30 / ACM-FR-29 — *every* shipped example is valid, not just the two
/// this file happens to name. An example that drifts from the schema has to
/// fail the suite, which means the suite must discover them rather than list
/// them.
#[test]
fn every_shipped_example_scenario_is_valid_under_the_schema() {
    let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios");

    let examples: Vec<_> = std::fs::read_dir(&directory)
        .expect("scenarios/ exists")
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|e| e == "json"))
        .collect();

    assert!(!examples.is_empty(), "scenarios/ ships no examples");

    // Every registered adapter has at least one example named after it.
    for tool in ["claude", "codex", "vibe", "docker"] {
        assert!(
            examples.iter().any(|path| path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(tool))),
            "no example scenario for {tool}"
        );
    }

    // Loading each one proves it parses under the schema: a document the mock
    // rejects exits 64 with `check: "scenario"`, whatever the arguments were.
    for path in &examples {
        let output = Command::new(MOCK)
            .arg("--tool")
            .arg("claude")
            .arg("--scenario")
            .arg(path)
            .args(["--", "-p", "irrelevant to loading"])
            .output()
            .expect("launch");

        if code(&output) == 64 {
            panic!(
                "example {} is not valid under the schema: {}",
                path.display(),
                String::from_utf8_lossy(&output.stderr)
            );
        }
    }
}

/// ACM-FR-29, ACM-FR-30 — and the two documented examples run end to end.
#[test]
fn the_shipped_example_scenarios_run_end_to_end() {
    let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios");

    let claude = directory.join("claude-headless.json");
    let output = Command::new(MOCK)
        .arg("--tool")
        .arg("claude")
        .arg("--scenario")
        .arg(&claude)
        .args(["--", "-p", "Summarise the staged diff in one sentence."])
        .output()
        .expect("launch");
    assert_eq!(
        code(&output),
        0,
        "claude example failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!output.stdout.is_empty());
    // The example's stdout is exact serialized JSON the mock never re-parsed.
    let parsed: Value = serde_json::from_slice(&output.stdout).expect("example emits valid JSON");
    assert_eq!(parsed["result"], "ok");

    let codex = directory.join("codex-headless.json");
    let output = Command::new(MOCK)
        .arg("--tool")
        .arg("codex")
        .arg("--scenario")
        .arg(&codex)
        .args(["--", "exec", "cargo test --manifest-path Cargo.toml"])
        .output()
        .expect("launch");
    assert_eq!(
        code(&output),
        0,
        "codex example failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!output.stdout.is_empty());
    assert!(!output.stderr.is_empty(), "the codex example exercises stderr");
}

/// ACM-FR-10, ACM-FR-12, ACM-FR-18, ACM-FR-20 — the `docker` example run end to end, which is what standing in
/// for the container runtime looks like from a caller's side: the whole `docker
/// run` vector is validated, the vendor's own vector rides along as its tail,
/// the task payload arrives on stdin, and the configured bytes come back as the
/// container's streams.
///
/// The vector below is the shape `EAC`'s `docker_run_args` generates. Two parts
/// of a real one are deliberately matched by `required_args` rather than as an
/// exact vector, because they vary by machine and by launch: the container name
/// (unique per request) and the host `uid:gid`. Everything a reviewer would
/// want pinned — the flags, the mount, the env *name*, and the whole vendor
/// tail — is pinned.
#[test]
fn the_docker_example_asserts_the_runtime_and_vendor_vectors_together() {
    let scenario =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios").join("docker-run.json");

    let vector = [
        "run",
        "--rm",
        "--init",
        "--interactive",
        "--name",
        "synthesis-agent-4242-1700000000000000000-0",
        "--network",
        "bridge",
        "--user",
        "501:20",
        "--workdir",
        "/workspace",
        "--cap-drop",
        "ALL",
        "--security-opt",
        "no-new-privileges",
        "--mount",
        "type=bind,source=/host/worktree,target=/workspace",
        // The session-state mount, without which no session survives the
        // container that created it (EAC-FR-31).
        "--mount",
        "type=bind,source=/host/sessions,target=/home/agent/.claude",
        "--env",
        "CLAUDE_CODE_OAUTH_TOKEN",
        "--env",
        "CLAUDE_CONFIG_DIR=/home/agent/.claude",
        "ghcr.io/br5-tech/synthesis-agent-claude-code@sha256:abababababababababababababababababababababababababababababababab",
        "-p",
        "--output-format",
        "stream-json",
        "--verbose",
        // The envelope schema is fixed text the executor compiles in; the
        // scenario pins the flag and leaves the kilobyte of JSON beside it to
        // the executor's own tests, which compare it byte for byte.
        "--json-schema",
        "{\"type\":\"object\"}",
        "--permission-mode",
        "bypassPermissions",
        "--session-id",
        "00000000-0000-4000-8000-000000000000",
    ];
    let stdin = concat!(
        r#"{"protocol_version":1,"instruction":"revise the draft","input":null,"#,
        r#""resume":null,"execution":{"timeout_ms":60000,"cancellation":"caller_controlled"}}"#
    );

    let output = run_at(&scenario, "docker", &vector, stdin.as_bytes());
    assert_eq!(
        code(&output),
        0,
        "docker example failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    // The replayed stdout is the vendor's own event stream: one JSON object per
    // line, with the response envelope carried by the result event where the
    // executor's descriptor says to look for it.
    let stdout = String::from_utf8_lossy(&output.stdout);
    let events: Vec<Value> = stdout
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str(line).expect("valid JSON"))
        .collect();
    assert!(events.len() > 1, "the replay is a stream, not one document");
    let result =
        events.iter().rev().find(|event| event["type"] == "result").expect("a result event");
    let envelope: Value =
        serde_json::from_str(result["result"].as_str().expect("result is JSON text"))
            .expect("the envelope parses");
    assert_eq!(envelope["outcome"], "success");

    // The same vector's tail is the claude vendor vector, so the claude adapter
    // validates it too — one recorded invocation covers both halves.
    let output = run_at(&scenario, "claude", &vector, stdin.as_bytes());
    assert_eq!(code(&output), 0);

    // A tail that differs from what the scenario expected fails, so the vendor
    // half is genuinely asserted rather than carried along. The regression
    // chosen is a real one: `acceptEdits` leaves a container-isolated agent
    // unable to run the commands its turn depends on, and it is exactly what
    // this vector used to carry.
    let mut wrong = vector;
    let at = wrong.iter().position(|a| *a == "bypassPermissions").expect("the permission mode");
    wrong[at] = "acceptEdits";
    let output = run_at(&scenario, "docker", &wrong, stdin.as_bytes());
    assert_eq!(code(&output), 65);
    let record = failure_record(&output);
    assert_eq!(record["check"], "required_args");

    // And stdin is compared byte for byte: a task the caller did not send is a
    // mismatch, not a pass.
    let output = run_at(&scenario, "docker", &vector, b"{}");
    assert_eq!(code(&output), 65);
    assert_eq!(failure_record(&output)["check"], "stdin");
}

/// ACM-FR-18, ACM-FR-28 — the runtime's own refusal code passes through unchanged, so a
/// caller can still tell "the runtime would not start a container" from "the
/// agent failed".
#[test]
fn a_runtime_refusal_exit_code_passes_through_unchanged() {
    let fixture = Fixture::new(
        r#"{
            "version": 1,
            "expected": { "required_args": [{ "value": "run" }] },
            "response": {
                "stdout": "",
                "stderr": "docker: Error response from daemon: no such image.\n",
                "exit_code": 125
            }
        }"#,
    );

    let output = fixture.run("docker", &["run", "missing-image"]);
    assert_eq!(code(&output), 125);
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("no such image"));
    // Not a failure record: 125 is the configured response, not a mock verdict.
    assert!(serde_json::from_slice::<Value>(&output.stderr).is_err());
}

/// ACM-FR-02, ACM-FR-06 / ACM-FR-01 — the crate's isolation, as far as the manifest can
/// prove it: no workspace membership, no path dependency on the application,
/// and exactly the three dependencies the spec allows.
///
/// This is what makes "builds with `src-tauri/` absent" true. The claim itself
/// is not asserted by a run — a test that shelled out to `cargo build` in a
/// scratch directory would need a warm registry to be reliable — so what is
/// checked here is the property that produces it. The `CI / mock` lane
/// separately proves the crate needs none of the system packages the
/// application links against, by installing none of them and still compiling.
#[test]
fn the_manifest_keeps_the_crate_independent_of_the_application() {
    let raw = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml"),
    )
    .expect("read manifest");

    // Declarations only — the manifest's comments legitimately mention the
    // application by name while explaining why nothing here depends on it.
    let manifest: String = raw
        .lines()
        .filter(|line| !line.trim_start().starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n");

    assert!(!manifest.contains("path ="), "a path dependency ties this crate to its neighbours");
    assert!(!manifest.contains("synthesis"), "this crate must not depend on the application");
    assert!(
        !manifest.contains("[workspace]"),
        "this crate is its own workspace root and declares no membership"
    );

    // ACM-FR-01: a JSON reader and a base64 codec, the runtime, HTTP/1.1 and
    // WebSocket crates of the server modes (ACM-FR-TKDQ), and no crate that
    // links a system library: no TLS stack and no HTTP client.
    let (runtime, development) =
        manifest.split_once("[dev-dependencies]").expect("manifest declares dev-dependencies");
    let runtime = runtime.split_once("[dependencies]").expect("manifest declares dependencies").1;

    for crate_name in ["serde", "serde_json", "base64"] {
        assert!(runtime.contains(crate_name), "missing {crate_name}");
    }
    for forbidden in
        ["tauri", "git2", "keyring", "ureq", "reqwest", "rustls", "native-tls", "openssl", "client"]
    {
        assert!(!runtime.contains(forbidden), "{forbidden} is not permitted in this crate");
    }
    assert!(development.contains("tempfile"));
}

/// ACM-FR-01, ACM-FR-02, ACM-FR-06 — the scenario is the only file touched, and it is read-only.
///
/// "Opened no socket" and "spawned no child process" are not observed here:
/// doing so portably would need a syscall tracer this suite deliberately does
/// not depend on. What is asserted is every filesystem effect a run could have.
#[test]
fn a_run_creates_nothing_and_leaves_the_scenario_untouched() {
    let workspace = tempfile::tempdir().expect("temp dir");
    let scenario = workspace.path().join("scenario.json");
    let text = r#"{
        "version": 1,
        "expected": {"args": ["-p", "hi"], "stdin": "input\n"},
        "response": {"stdout": "out\n", "stderr": "err\n", "exit_code": 3}
    }"#;
    std::fs::write(&scenario, text).expect("write scenario");

    let before = std::fs::metadata(&scenario).expect("stat").modified().ok();

    // A working directory of its own, so anything the mock wrote relative to
    // the cwd would land somewhere observable.
    let cwd = tempfile::tempdir().expect("temp cwd");
    let mut child = Command::new(MOCK)
        .current_dir(cwd.path())
        .arg("--tool")
        .arg("claude")
        .arg("--scenario")
        .arg(&scenario)
        .args(["--", "-p", "hi"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("launch");
    write_stdin_and_close(&mut child, b"input\n");
    let output = child.wait_with_output().expect("collect");

    assert_eq!(code(&output), 3);
    assert_eq!(output.stdout, b"out\n");

    // Nothing created anywhere the run could reach by a relative path.
    let created: Vec<_> = std::fs::read_dir(cwd.path())
        .expect("read cwd")
        .filter_map(Result::ok)
        .map(|entry| entry.file_name())
        .collect();
    assert!(created.is_empty(), "the run created {created:?}");

    // The scenario is input, not a workspace: same bytes, and not rewritten.
    assert_eq!(std::fs::read_to_string(&scenario).expect("reread"), text);
    let after = std::fs::metadata(&scenario).expect("stat").modified().ok();
    assert_eq!(before, after, "the scenario file was written to");

    // And the directory holding it gained nothing either — no lock file, no
    // sibling temp file.
    let siblings: Vec<_> = std::fs::read_dir(workspace.path())
        .expect("read dir")
        .filter_map(Result::ok)
        .map(|entry| entry.file_name())
        .collect();
    assert_eq!(siblings.len(), 1, "the scenario's directory gained {siblings:?}");
}

/// ACM-FR-07 — a caller may always write and close.
#[test]
fn writing_to_a_scenario_that_ignores_stdin_never_breaks_the_pipe() {
    let fixture = Fixture::new(
        r#"{
            "version": 1,
            "expected": {"args": ["-p"]},
            "response": {"stdout": "ok", "stderr": "", "exit_code": 0}
        }"#,
    );

    // A megabyte, far past any pipe buffer, into a scenario that omits
    // `expected.stdin` entirely.
    let payload = vec![b'x'; 1024 * 1024];
    let output = fixture.run_with_stdin("claude", &["-p"], &payload);

    assert_eq!(code(&output), 0);
    assert_eq!(output.stdout, b"ok");
}

/// ACM-FR-07, second clause — a caller that never closes stdin gets no
/// response, and its own timeout is what ends the run.
///
/// This is the property that makes the mock usable from a harness at all: if
/// the blocking read were ever "fixed" into a non-blocking one, the mock would
/// start answering before the caller had finished writing.
#[test]
fn a_stdin_that_never_closes_keeps_the_run_pending() {
    let fixture = Fixture::new(
        r#"{
            "version": 1,
            "expected": {"args": ["-p"], "stdin": "anything"},
            "response": {"stdout": "TOO EARLY", "stderr": "", "exit_code": 0}
        }"#,
    );

    // stdin is piped and the handle is deliberately kept alive, so the pipe
    // never reaches EOF.
    let mut child = fixture
        .command("claude", &["-p"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("launch the mock");

    let deadline = Instant::now() + Duration::from_millis(400);
    while Instant::now() < deadline {
        assert!(
            child.try_wait().expect("poll").is_none(),
            "the mock answered before stdin reached EOF"
        );
        std::thread::sleep(Duration::from_millis(20));
    }

    child.kill().expect("terminate");
    let output = child.wait_with_output().expect("collect");
    assert!(output.stdout.is_empty(), "no response while stdin was open");
    assert!(output.stderr.is_empty());
}

/// ACM-FR-25 — the `arity` record shape, across the process boundary: element
/// counts and no index.
#[test]
fn an_arity_mismatch_reports_counts_and_no_index() {
    let fixture = Fixture::new(
        r#"{
            "version": 1,
            "expected": {"args": ["-p", "one", "two"]},
            "response": {"stdout": "o", "stderr": "", "exit_code": 0}
        }"#,
    );
    let output = fixture.run("claude", &["-p"]);

    assert_eq!(code(&output), 65);
    let record = failure_record(&output);
    assert_eq!(record["check"], "args");
    assert_eq!(record["mismatch_type"], "arity");
    assert!(record.get("index").is_none(), "an arity failure has no single position to blame");
    assert_eq!(record["expected_length"], 3);
    assert_eq!(record["actual_length"], 1);
    assert!(record.get("name").is_none());
}

/// ACM-FR-25 — `bad_type`, end to end rather than only in the parser's own
/// tests.
#[test]
fn a_structurally_wrong_scenario_reports_bad_type() {
    let fixture = Fixture::new(
        r#"{"version":1,"expected":{"args":"-p"},"response":{"stdout":"","stderr":"","exit_code":0}}"#,
    );
    let output = fixture.run("claude", &["-p"]);

    assert_eq!(code(&output), 64);
    let record = failure_record(&output);
    assert_eq!(record["kind"], "configuration_error");
    assert_eq!(record["mismatch_type"], "bad_type");
}

/// ACM-FR-04 — an argument that is not valid Unicode reaches the comparison as
/// the bytes the operating system delivered. This is what `args_os` in
/// `main.rs` buys, and without a test the deliberate choice looks incidental.
#[cfg(unix)]
#[test]
fn a_non_utf8_argument_is_compared_as_bytes_and_never_disclosed() {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;

    let fixture = Fixture::new(
        r#"{
            "version": 1,
            "expected": {"args": ["-p", "abc"]},
            "response": {"stdout": "o", "stderr": "", "exit_code": 0}
        }"#,
    );

    // Four bytes, one of them a lone continuation byte: not valid UTF-8.
    let invalid = OsString::from_vec(vec![b'a', 0xff, b'c', b'd']);
    let output =
        fixture.command("claude", &[]).arg("--").arg("-p").arg(&invalid).output().expect("launch");

    assert_eq!(code(&output), 65, "the argument does not match `abc`");
    let record = failure_record(&output);
    assert_eq!(record["check"], "args");
    assert_eq!(record["mismatch_type"], "value");
    assert_eq!(record["index"], 1);
    assert_eq!(record["expected_length"], 3);
    // Four bytes were delivered and four were counted — nothing was lossily
    // converted on the way in.
    assert_eq!(record["actual_length"], 4);

    // And the record is still clean UTF-8 containing none of those bytes.
    let stderr = String::from_utf8(output.stderr.clone()).expect("record is utf8");
    assert!(!stderr.as_bytes().contains(&0xff));
}

/// ACM-FR-30 — the README documents what the spec requires it to. Without this
/// the documentation requirement is the one FR nothing holds in place.
#[test]
fn the_readme_documents_everything_the_spec_requires() {
    let readme =
        std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("README.md"))
            .expect("read README.md");

    let required: [(&str, &str); 9] = [
        ("the build command", "cargo build --manifest-path tools/agentic-cli-mock/Cargo.toml"),
        ("the executable path", "tools/agentic-cli-mock/target/debug/agentic-cli-mock"),
        (
            "the command-line grammar",
            "--tool <claude|codex|vibe|docker|docker+claude|docker+codex|docker+vibe>",
        ),
        ("the delay bound", "0..=10000"),
        ("the configuration-error code", "`64`"),
        ("the expectation-mismatch code", "`65`"),
        ("the failure record shape", "\"mismatch_type\""),
        ("the stdin-closure requirement", "stdin must reach EOF"),
        ("the harness-responsibility note", "harness's responsibility"),
    ];

    for (what, needle) in required {
        assert!(
            readme.contains(needle),
            "README.md does not document {what} (looked for {needle:?})"
        );
    }

    // The record shape section must also say what it never contains.
    assert!(
        readme.contains("never contains an expected or actual value"),
        "README.md must state the disclosure rule of ACM-FR-24"
    );
}
