//! Helpers of the executable-level tests of the CLI mode: launch the real
//! binary with a scenario, feed its stdin, and read its exit status and its
//! failure record.

// Each test file uses a different part of these helpers.
#![allow(dead_code)]

use std::io::Write;
use std::process::{Child, Command, Output, Stdio};

use serde_json::Value;

/// Cargo builds the binary for the integration-test target and hands us its
/// path, which is also the path ACM-FR-02 documents.
pub const MOCK: &str = env!("CARGO_BIN_EXE_agentic-cli-mock");

pub struct Fixture {
    pub _directory: tempfile::TempDir,
    pub scenario: std::path::PathBuf,
}

impl Fixture {
    pub fn new(scenario_text: &str) -> Self {
        let directory = tempfile::tempdir().expect("temp dir");
        let scenario = directory.path().join("scenario.json");
        std::fs::write(&scenario, scenario_text).expect("write scenario");
        Fixture { _directory: directory, scenario }
    }

    pub fn command(&self, tool: &str, tool_args: &[&str]) -> Command {
        let mut command = Command::new(MOCK);
        command.arg("--tool").arg(tool);
        command.arg("--scenario").arg(&self.scenario);
        if !tool_args.is_empty() {
            command.arg("--");
            command.args(tool_args);
        }
        command
    }

    /// Run with stdin closed immediately. `Command::output` attaches a null
    /// stdin, which the mock sees as instant EOF, and drains both pipes
    /// concurrently so a large payload on one cannot deadlock the other.
    pub fn run(&self, tool: &str, tool_args: &[&str]) -> Output {
        self.command(tool, tool_args).output().expect("launch the mock")
    }

    /// Run with bytes written to stdin, then closed.
    pub fn run_with_stdin(&self, tool: &str, tool_args: &[&str], input: &[u8]) -> Output {
        let mut child = self
            .command(tool, tool_args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("launch the mock");

        write_stdin_and_close(&mut child, input);
        child.wait_with_output().expect("collect output")
    }
}

pub fn write_stdin_and_close(child: &mut Child, input: &[u8]) {
    let mut stdin = child.stdin.take().expect("stdin is piped");
    // A large payload can exceed the pipe buffer, so the write has to happen off
    // the thread that will later wait on the child.
    let payload = input.to_vec();
    std::thread::spawn(move || {
        let _ = stdin.write_all(&payload);
        // Dropping the handle closes the pipe, which is the EOF the mock waits
        // for (ACM-FR-07).
    });
}

pub fn code(output: &Output) -> i32 {
    output.status.code().expect("the mock exits, never signals")
}

/// The failure record, parsed — and asserted to be exactly one object followed
/// by exactly one newline (ACM-FR-23).
pub fn failure_record(output: &Output) -> Value {
    let text = String::from_utf8(output.stderr.clone()).expect("record is utf8");
    assert!(text.ends_with('\n'), "record must end with one newline");
    assert_eq!(text.matches('\n').count(), 1, "record must be one line");
    serde_json::from_str(text.trim_end()).expect("record is one JSON object")
}

/// Run the mock against a scenario that already exists on disk, writing `input`
/// to stdin and closing it. The `Fixture` helper writes its own scenario, which
/// is the wrong shape for the examples the crate ships.
pub fn run_at(scenario: &std::path::Path, tool: &str, tool_args: &[&str], input: &[u8]) -> Output {
    let mut command = Command::new(MOCK);
    command.arg("--tool").arg(tool);
    command.arg("--scenario").arg(scenario);
    command.arg("--").args(tool_args);

    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("launch the mock");

    write_stdin_and_close(&mut child, input);
    child.wait_with_output().expect("collect output")
}
