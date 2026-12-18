//! Executable-level tests: every one of these launches the real binary.
//!
//! They cover what the in-process tests structurally cannot — a real argument
//! vector delivered by the operating system, real pipes, a real exit status,
//! real elapsed time during a delay, and a real process that a caller can
//! terminate mid-flight.

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

mod cli_support;

use cli_support::*;

const OK_CLAUDE: &str = r#"{
    "version": 1,
    "expected": {"args": ["-p", "summarise the diff"], "stdin": null},
    "response": {
        "stdout": {"encoding": "utf8", "value": "{\"result\":\"ok\"}\n"},
        "stderr": {"encoding": "utf8", "value": ""},
        "exit_code": 0,
        "delay_ms": 0
    }
}"#;

/// ACM-FR-04, ACM-FR-10, ACM-FR-18, ACM-FR-20
#[test]
fn a_claude_invocation_emits_its_configured_structured_json() {
    let fixture = Fixture::new(OK_CLAUDE);
    let output = fixture.run("claude", &["-p", "summarise the diff"]);

    assert_eq!(code(&output), 0);
    assert_eq!(output.stdout, b"{\"result\":\"ok\"}\n");
    assert!(output.stderr.is_empty());
}

/// ACM-FR-18, ACM-FR-20, ACM-FR-22
#[test]
fn a_codex_invocation_emits_both_configured_streams() {
    let fixture = Fixture::new(
        r#"{
            "version": 1,
            "expected": {"args": ["exec", "run the suite"]},
            "response": {
                "stdout": "suite passed\n",
                "stderr": "warning: 2 tests skipped\n",
                "exit_code": 0
            }
        }"#,
    );
    let output = fixture.run("codex", &["exec", "run the suite"]);

    assert_eq!(code(&output), 0);
    assert_eq!(output.stdout, b"suite passed\n");
    assert_eq!(output.stderr, b"warning: 2 tests skipped\n");
}

/// ACM-FR-18, ACM-FR-26, ACM-FR-27
#[test]
fn a_wrong_headless_argument_never_emits_a_successful_response() {
    let fixture = Fixture::new(
        r#"{
            "version": 1,
            "expected": {"args": ["--print", "summarise the diff"]},
            "response": {"stdout": "SHOULD NOT APPEAR", "stderr": "", "exit_code": 0}
        }"#,
    );
    let output = fixture.run("claude", &["--print", "summarise the diff"]);

    assert_eq!(code(&output), 65);
    assert!(output.stdout.is_empty());
    let record = failure_record(&output);
    assert_eq!(record["kind"], "expectation_mismatch");
    assert_eq!(record["tool"], "claude");
    assert_eq!(record["check"], "adapter");
    assert_eq!(record["mismatch_type"], "missing_headless_argument");

    // The same vector fails for Codex too, for the absence of `exec`.
    let fixture = Fixture::new(
        r#"{
            "version": 1,
            "expected": {"args": ["--print", "x"]},
            "response": {"stdout": "SHOULD NOT APPEAR", "stderr": "", "exit_code": 0}
        }"#,
    );
    let output = fixture.run("codex", &["--print", "x"]);
    assert_eq!(code(&output), 65);
    assert!(output.stdout.is_empty());
    assert_eq!(failure_record(&output)["check"], "adapter");
}

/// ACM-FR-24, ACM-FR-25 — the sensitive-value case.
#[test]
fn an_argument_mismatch_locates_without_disclosing() {
    let secret = "sk-ant-oat01-REDACTEDVALUE";
    let fixture = Fixture::new(&format!(
        r#"{{
            "version": 1,
            "expected": {{"args": ["-p", "{secret}"]}},
            "response": {{"stdout": "o", "stderr": "", "exit_code": 0}}
        }}"#
    ));
    let output = fixture.run("claude", &["-p", "wrong"]);

    assert_eq!(code(&output), 65);
    assert!(output.stdout.is_empty());

    let stderr = String::from_utf8(output.stderr.clone()).unwrap();
    assert!(!stderr.contains(secret), "leaked the expected value");
    assert!(!stderr.contains("wrong"), "leaked the received value");
    assert!(!stderr.contains("scenario.json"), "leaked the path");
    assert!(!stderr.contains('/'), "leaked part of a path");

    let record = failure_record(&output);
    assert_eq!(record["check"], "args");
    assert_eq!(record["index"], 1);
    assert_eq!(record["expected_length"], 26);
    assert_eq!(record["actual_length"], 5);
    assert_eq!(record["mismatch_type"], "value");
}

/// ACM-FR-13, ACM-FR-20, ACM-FR-27
#[test]
fn a_configured_non_zero_exit_code_reaches_the_caller_unchanged() {
    let fixture = Fixture::new(
        r#"{
            "version": 1,
            "expected": {"args": ["-p"]},
            "response": {"stdout": "partial output\n", "stderr": "boom\n", "exit_code": 42}
        }"#,
    );
    let output = fixture.run("claude", &["-p"]);

    assert_eq!(code(&output), 42);
    assert_eq!(output.stdout, b"partial output\n");
    assert_eq!(output.stderr, b"boom\n");
}

/// ACM-FR-13, ACM-FR-20, ACM-FR-27 — the boundaries of the portable range.
#[test]
fn the_extremes_of_the_portable_range_survive_the_process_boundary() {
    for configured in [0u8, 1, 63, 66, 254, 255] {
        let fixture = Fixture::new(&format!(
            r#"{{"version":1,"expected":{{}},"response":{{"stdout":"x","stderr":"","exit_code":{configured}}}}}"#
        ));
        let output = fixture.run("claude", &["-p"]);
        assert_eq!(code(&output), i32::from(configured));
        assert_eq!(output.stdout, b"x");
    }
}

/// ACM-FR-21, ACM-FR-27 — the mock stays alive through the delay and can be terminated.
#[test]
fn a_configured_delay_keeps_the_process_alive_and_silent() {
    let fixture = Fixture::new(
        r#"{
            "version": 1,
            "expected": {"args": ["-p"]},
            "response": {"stdout": "TOO LATE", "stderr": "", "exit_code": 0, "delay_ms": 5000}
        }"#,
    );

    let mut child = fixture
        .command("claude", &["-p"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("launch the mock");

    // Poll for the caller's own 500 ms budget; the process must still be
    // running when it expires.
    let deadline = Instant::now() + Duration::from_millis(500);
    let mut exited_early = false;
    while Instant::now() < deadline {
        if child.try_wait().expect("poll").is_some() {
            exited_early = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(!exited_early, "the mock must outlive the caller's timeout");

    // The caller terminates it and classifies the run from its own termination
    // status — the mock produced no classification of its own (ACM-FR-27).
    child.kill().expect("terminate");
    let output = child.wait_with_output().expect("collect");

    assert!(output.stdout.is_empty(), "no response before the delay ended");
    assert!(output.stderr.is_empty());

    // The mock contributed no exit code of its own: it was killed, which on
    // Unix means no code at all and a signal instead. Asserting only
    // `code() != Some(0)` would pass for a process that had exited normally
    // with 1, which is the outcome this test exists to rule out.
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        assert_eq!(output.status.code(), None, "a signalled process reports no exit code");
        assert_eq!(output.status.signal(), Some(libc_sigkill()));
    }
    #[cfg(not(unix))]
    assert_ne!(output.status.code(), Some(0));
}

#[cfg(unix)]
fn libc_sigkill() -> i32 {
    // SIGKILL is 9 on every Unix this project builds for, and naming it here
    // avoids a `libc` dependency in a crate specified to have three.
    9
}

/// ACM-FR-21, ACM-FR-27 — and left alone, the response arrives only after the delay.
#[test]
fn without_a_timeout_the_response_arrives_after_the_delay_elapses() {
    let fixture = Fixture::new(
        r#"{
            "version": 1,
            "expected": {"args": ["-p"]},
            "response": {"stdout": "late\n", "stderr": "", "exit_code": 0, "delay_ms": 300}
        }"#,
    );

    let started = Instant::now();
    let output = fixture.run("claude", &["-p"]);
    let elapsed = started.elapsed();

    assert_eq!(code(&output), 0);
    assert_eq!(output.stdout, b"late\n");
    assert!(
        elapsed >= Duration::from_millis(300),
        "returned after {elapsed:?}, before the configured delay"
    );
}

/// ACM-FR-08, ACM-FR-15, ACM-FR-16, ACM-FR-23, ACM-FR-27
#[test]
fn malformed_duplicate_and_invalid_scenarios_produce_deterministic_errors() {
    let cases = [
        ("{ not json", "malformed_json"),
        (
            r#"{"version":1,"version":1,"expected":{},"response":{"stdout":"","stderr":"","exit_code":0}}"#,
            "duplicate_key",
        ),
        (
            r#"{"version":2,"expected":{},"response":{"stdout":"","stderr":"","exit_code":0}}"#,
            "bad_version",
        ),
        (
            r#"{"version":1,"timeout_ms":5,"expected":{},"response":{"stdout":"","stderr":"","exit_code":0}}"#,
            "unknown_field",
        ),
        (
            r#"{"version":1,"expected":{},"response":{"stdout":"","stderr":"","exit_code":64}}"#,
            "bad_exit_code",
        ),
        (
            r#"{"version":1,"expected":{},"response":{"stdout":"","stderr":"","exit_code":0,"delay_ms":10001}}"#,
            "bad_delay",
        ),
        (
            r#"{"version":1,"expected":{"stdin":{"encoding":"hex","value":"ff"}},"response":{"stdout":"","stderr":"","exit_code":0}}"#,
            "bad_encoding",
        ),
    ];

    for (text, expected) in cases {
        let fixture = Fixture::new(text);
        let output = fixture.run("claude", &["-p"]);

        assert_eq!(code(&output), 64, "for {expected}");
        assert!(output.stdout.is_empty(), "for {expected}");
        let record = failure_record(&output);
        assert_eq!(record["kind"], "configuration_error");
        assert_eq!(record["code"], 64);
        assert_eq!(record["tool"], "claude");
        assert_eq!(record["check"], "scenario");
        assert_eq!(record["mismatch_type"], expected);
    }
}

/// ACM-FR-08, ACM-FR-15, ACM-FR-16, ACM-FR-23, ACM-FR-27 — an unreadable scenario, and no path in the record.
#[test]
fn an_unreadable_scenario_is_a_configuration_error_without_the_path() {
    let output = Command::new(MOCK)
        .args([
            "--tool",
            "claude",
            "--scenario",
            "/nonexistent/secret-dir/scenario.json",
            "--",
            "-p",
        ])
        .output()
        .expect("launch");

    assert_eq!(code(&output), 64);
    let stderr = String::from_utf8(output.stderr.clone()).unwrap();
    assert!(!stderr.contains("secret-dir"));
    assert!(!stderr.contains('/'));
    assert_eq!(failure_record(&output)["mismatch_type"], "unreadable");
}

/// ACM-FR-09, ACM-FR-20 — exact byte preservation across the process boundary.
#[test]
fn payloads_survive_byte_for_byte_in_every_encoding() {
    // A bare JSON string with a trailing newline, multi-byte UTF-8, base64
    // bytes that are not valid UTF-8, and an empty payload.
    let fixture = Fixture::new(
        r#"{
            "version": 1,
            "expected": {"args": ["-p"]},
            "response": {
                "stdout": {"encoding": "base64", "value": "//7hIA=="},
                "stderr": "héllo — wörld\n\n",
                "exit_code": 0
            }
        }"#,
    );
    let output = fixture.run("claude", &["-p"]);

    assert_eq!(code(&output), 0);
    assert_eq!(output.stdout, vec![0xff, 0xfe, 0xe1, 0x20]);
    assert_eq!(output.stderr, "héllo — wörld\n\n".as_bytes());

    // An empty payload writes nothing at all — not a blank line.
    let fixture = Fixture::new(
        r#"{"version":1,"expected":{},"response":{"stdout":"","stderr":"","exit_code":0}}"#,
    );
    let output = fixture.run("claude", &["-p"]);
    assert!(output.stdout.is_empty());
    assert!(output.stderr.is_empty());

    // A payload with no trailing newline gets none added.
    let fixture = Fixture::new(
        r#"{"version":1,"expected":{},"response":{"stdout":"no newline here","stderr":"","exit_code":0}}"#,
    );
    let output = fixture.run("claude", &["-p"]);
    assert_eq!(output.stdout, b"no newline here");

    // The explicit `utf8` object form, carrying multi-byte characters and a
    // trailing newline, on stdout — and an explicitly empty `utf8` object on
    // stderr, which must still write nothing.
    let fixture = Fixture::new(
        r#"{
            "version": 1,
            "expected": {},
            "response": {
                "stdout": {"encoding": "utf8", "value": "héllo — wörld 🌍\n"},
                "stderr": {"encoding": "utf8", "value": ""},
                "exit_code": 0
            }
        }"#,
    );
    let output = fixture.run("claude", &["-p"]);
    assert_eq!(output.stdout, "héllo — wörld 🌍\n".as_bytes());
    assert!(output.stderr.is_empty());
}

/// ACM-FR-09, ACM-FR-20 — and stdin bytes are compared exactly.
#[test]
fn stdin_payloads_are_compared_byte_for_byte() {
    let fixture = Fixture::new(
        r#"{
            "version": 1,
            "expected": {"args": ["-p"], "stdin": {"encoding": "base64", "value": "AAH/"}},
            "response": {"stdout": "matched", "stderr": "", "exit_code": 0}
        }"#,
    );

    let output = fixture.run_with_stdin("claude", &["-p"], &[0x00, 0x01, 0xff]);
    assert_eq!(code(&output), 0);
    assert_eq!(output.stdout, b"matched");

    // One byte different, same length: a content mismatch.
    let output = fixture.run_with_stdin("claude", &["-p"], &[0x00, 0x01, 0xfe]);
    assert_eq!(code(&output), 65);
    let record = failure_record(&output);
    assert_eq!(record["check"], "stdin");
    assert_eq!(record["mismatch_type"], "content");
    assert_eq!(record["expected_length"], 3);
    assert_eq!(record["actual_length"], 3);

    // A trailing newline is a byte like any other.
    let output = fixture.run_with_stdin("claude", &["-p"], &[0x00, 0x01, 0xff, b'\n']);
    assert_eq!(code(&output), 65);
    assert_eq!(failure_record(&output)["mismatch_type"], "length");
}

/// ACM-FR-28
#[test]
fn one_scenario_file_drives_both_registered_tools() {
    let fixture = Fixture::new(
        r#"{
            "version": 1,
            "expected": {"required_args": [{"name": "prompt", "value": "shared prompt"}]},
            "response": {"stdout": "same for both\n", "stderr": "", "exit_code": 0}
        }"#,
    );

    let claude = fixture.run("claude", &["-p", "shared prompt"]);
    let codex = fixture.run("codex", &["exec", "shared prompt"]);

    assert_eq!(code(&claude), 0);
    assert_eq!(code(&codex), 0);
    assert_eq!(claude.stdout, codex.stdout);
    assert_eq!(claude.stdout, b"same for both\n");
}

/// ACM-FR-04 — the terminator preserves the vector exactly.
#[test]
fn the_received_vector_survives_the_operating_system_intact() {
    let fixture = Fixture::new(
        r#"{
            "version": 1,
            "expected": {"args": ["-p", "", "--tool", "-p", "--"]},
            "response": {"stdout": "preserved", "stderr": "", "exit_code": 0}
        }"#,
    );
    let output = fixture.run("claude", &["-p", "", "--tool", "-p", "--"]);

    assert_eq!(code(&output), 0, "stderr was {:?}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(output.stdout, b"preserved");
}

/// ACM-FR-04 — quoting boundaries and repeats.
#[test]
fn embedded_spaces_quotes_and_repeats_are_preserved() {
    let fixture = Fixture::new(
        r#"{
            "version": 1,
            "expected": {"args": ["-p", "two  spaces and \"quotes\"", "-p", "-p"]},
            "response": {"stdout": "ok", "stderr": "", "exit_code": 0}
        }"#,
    );
    let output = fixture.run("claude", &["-p", "two  spaces and \"quotes\"", "-p", "-p"]);
    assert_eq!(code(&output), 0);
    assert_eq!(output.stdout, b"ok");
}

/// ACM-FR-03, ACM-FR-05, ACM-FR-23, ACM-FR-25
#[test]
fn each_invocation_error_has_its_own_category_and_tool_presence() {
    let fixture = Fixture::new(OK_CLAUDE);
    let path = fixture.scenario.to_str().unwrap();

    let cases: [(Vec<&str>, &str, bool); 4] = [
        (vec!["--scenario", path], "missing_tool_option", false),
        (vec!["--tool", "opencode", "--scenario", path], "unknown_tool", false),
        (vec!["--tool", "claude"], "missing_scenario_option", true),
        (vec!["--tool", "claude", "--scenario", path, "--verbose"], "unknown_option", true),
    ];

    for (args, expected, carries_tool) in cases {
        let output = Command::new(MOCK).args(&args).output().expect("launch");

        assert_eq!(code(&output), 64, "for {args:?}");
        assert!(output.stdout.is_empty(), "for {args:?}");
        let record = failure_record(&output);
        assert_eq!(record["mismatch_type"], expected, "for {args:?}");
        assert_eq!(record.get("tool").is_some(), carries_tool, "tool presence for {args:?}");
    }
}

/// ACM-FR-07, ACM-FR-12 — the three stdin states, over real pipes.
#[test]
fn absent_null_and_exact_stdin_differ_over_a_real_pipe() {
    let absent = Fixture::new(
        r#"{"version":1,"expected":{"args":["-p"]},"response":{"stdout":"o","stderr":"","exit_code":0}}"#,
    );
    let null = Fixture::new(
        r#"{"version":1,"expected":{"args":["-p"],"stdin":null},"response":{"stdout":"o","stderr":"","exit_code":0}}"#,
    );
    let exact = Fixture::new(
        r#"{"version":1,"expected":{"args":["-p"],"stdin":"payload"},"response":{"stdout":"o","stderr":"","exit_code":0}}"#,
    );

    // A caller that writes bytes and closes.
    assert_eq!(code(&absent.run_with_stdin("claude", &["-p"], b"payload")), 0);
    let output = null.run_with_stdin("claude", &["-p"], b"payload");
    assert_eq!(code(&output), 65);
    assert_eq!(failure_record(&output)["mismatch_type"], "length");
    assert_eq!(code(&exact.run_with_stdin("claude", &["-p"], b"payload")), 0);

    // A caller that writes nothing and closes.
    assert_eq!(code(&absent.run_with_stdin("claude", &["-p"], b"")), 0);
    assert_eq!(code(&null.run_with_stdin("claude", &["-p"], b"")), 0);
    assert_eq!(code(&exact.run_with_stdin("claude", &["-p"], b"")), 65);

    // A stdin already at EOF when the process starts — here `/dev/null`, which
    // is what `Command::output` attaches — is the same state as an empty pipe.
    assert_eq!(code(&null.run("claude", &["-p"])), 0);
    assert_eq!(code(&exact.run("claude", &["-p"])), 65);
}

/// ACM-FR-11, ACM-FR-25
#[test]
fn required_args_are_positional_independent_and_names_are_never_matched() {
    let fixture = Fixture::new(
        r#"{
            "version": 1,
            "expected": {"required_args": [{"value": "-p"}, {"name": "prompt", "value": "hello"}]},
            "response": {"stdout": "ok", "stderr": "", "exit_code": 0}
        }"#,
    );

    // Position does not matter.
    let output = fixture.run("claude", &["hello", "--model", "opus", "-p"]);
    assert_eq!(code(&output), 0);
    assert_eq!(output.stdout, b"ok");

    // An unsatisfied named requirement reports index, name and expected length
    // — and no actual length, because nothing was found to measure.
    let output = fixture.run("claude", &["-p", "goodbye"]);
    assert_eq!(code(&output), 65);
    let record = failure_record(&output);
    assert_eq!(record["check"], "required_args");
    assert_eq!(record["index"], 1);
    assert_eq!(record["name"], "prompt");
    assert_eq!(record["expected_length"], 5);
    assert!(record.get("actual_length").is_none());
    assert_eq!(record["mismatch_type"], "absent");

    // A name is metadata: a vector carrying the *name* satisfies nothing.
    let fixture = Fixture::new(
        r#"{
            "version": 1,
            "expected": {"required_args": [{"name": "prompt", "value": "hello"}]},
            "response": {"stdout": "ok", "stderr": "", "exit_code": 0}
        }"#,
    );
    let output = fixture.run("claude", &["-p", "prompt"]);
    assert_eq!(code(&output), 65);
    // And it failed for the right reason: the requirement went unsatisfied,
    // rather than the run tripping over some other check.
    let record = failure_record(&output);
    assert_eq!(record["check"], "required_args");
    assert_eq!(record["mismatch_type"], "absent");
    assert_eq!(record["name"], "prompt");
}

/// ACM-FR-10, ACM-FR-11, ACM-FR-17
#[test]
fn args_and_required_args_both_apply() {
    let fixture = Fixture::new(
        r#"{
            "version": 1,
            "expected": {
                "args": ["-p", "hello"],
                "required_args": [{"value": "not in the vector"}]
            },
            "response": {"stdout": "ok", "stderr": "", "exit_code": 0}
        }"#,
    );
    // The vector matches `args` exactly and the run still fails.
    let output = fixture.run("claude", &["-p", "hello"]);
    assert_eq!(code(&output), 65);
    assert_eq!(failure_record(&output)["check"], "required_args");

    // An empty requirement list alongside matching args passes.
    let fixture = Fixture::new(
        r#"{
            "version": 1,
            "expected": {"args": ["-p", "hello"], "required_args": []},
            "response": {"stdout": "ok", "stderr": "", "exit_code": 0}
        }"#,
    );
    assert_eq!(code(&fixture.run("claude", &["-p", "hello"])), 0);
}

/// ACM-FR-17, ACM-FR-19 — exactly one record, and the first failing check wins.
#[test]
fn exactly_one_record_is_written_whatever_else_would_also_have_failed() {
    let all_would_fail = r#"{
        "version": 1,
        "expected": {
            "args": ["-p", "right"],
            "required_args": [{"name": "needle", "value": "absent"}],
            "stdin": "expected-input"
        },
        "response": {"stdout": "o", "stderr": "", "exit_code": 0}
    }"#;
    let fixture = Fixture::new(all_would_fail);

    let output = fixture.run_with_stdin("claude", &["wrong"], b"different");
    assert_eq!(failure_record(&output)["check"], "adapter");

    let output = fixture.run_with_stdin("claude", &["-p", "wrong"], b"different");
    let record = failure_record(&output);
    assert_eq!(record["check"], "args");
    assert_eq!(record["index"], 1);

    let output = fixture.run_with_stdin("claude", &["-p", "right"], b"different");
    assert_eq!(failure_record(&output)["check"], "required_args");
}

/// ACM-FR-26
#[test]
fn a_mismatch_suppresses_the_configured_response_entirely() {
    let fixture = Fixture::new(
        r#"{
            "version": 1,
            "expected": {"args": ["-p", "right"]},
            "response": {
                "stdout": "CONFIGURED-STDOUT",
                "stderr": "CONFIGURED-STDERR",
                "exit_code": 9
            }
        }"#,
    );
    let output = fixture.run("claude", &["-p", "wrong"]);

    assert_eq!(code(&output), 65, "the configured code is not used");
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr.clone()).unwrap();
    assert!(!stderr.contains("CONFIGURED-STDERR"));
    assert_eq!(failure_record(&output)["kind"], "expectation_mismatch");
}

/// ACM-FR-22 — streams stay separate and whole at size, and the process ends
/// on its own.
#[test]
fn large_payloads_are_neither_merged_nor_truncated() {
    let out_payload = "a".repeat(1024 * 1024);
    let err_payload = "b".repeat(1024 * 1024);
    let fixture = Fixture::new(&format!(
        r#"{{"version":1,"expected":{{}},"response":{{"stdout":"{out_payload}","stderr":"{err_payload}","exit_code":0}}}}"#
    ));

    let output = fixture.run("claude", &["-p"]);

    assert_eq!(code(&output), 0);
    assert_eq!(output.stdout.len(), 1024 * 1024);
    assert_eq!(output.stderr.len(), 1024 * 1024);
    assert!(output.stdout.iter().all(|b| *b == b'a'));
    assert!(output.stderr.iter().all(|b| *b == b'b'));
}

/// ACM-FR-23 — byte-identical diagnostics across repeated runs.
#[test]
fn a_failing_invocation_is_byte_identical_every_time() {
    let fixture = Fixture::new(
        r#"{
            "version": 1,
            "expected": {"args": ["-p", "right"]},
            "response": {"stdout": "o", "stderr": "", "exit_code": 0}
        }"#,
    );

    let first = fixture.run("claude", &["-p", "wrong"]);
    let baseline = first.stderr.clone();
    assert!(!baseline.is_empty());

    for _ in 0..9 {
        let output = fixture.run("claude", &["-p", "wrong"]);
        assert_eq!(output.stderr, baseline);
        assert_eq!(code(&output), 65);
    }

    // And the documented field order.
    let text = String::from_utf8(baseline).unwrap();
    assert_eq!(
        text,
        "{\"kind\":\"expectation_mismatch\",\"code\":65,\"tool\":\"claude\",\"check\":\"args\",\"index\":1,\"expected_length\":5,\"actual_length\":5,\"mismatch_type\":\"value\"}\n"
    );
}
