//! Executable-level tests of the `acp-stdio` mode: each test starts the real
//! binary and talks to it one request at a time over its stdin and stdout,
//! the way the application's ACP client does.

mod common;

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use common::{record, MOCK};
use serde_json::{json, Value};

/// One running mock in the `acp-stdio` mode.
struct Agent {
    child: Child,
    stdin: Option<ChildStdin>,
    stdout: BufReader<ChildStdout>,
    _directory: tempfile::TempDir,
}

impl Agent {
    fn start(scenario: &Value) -> Agent {
        let directory = tempfile::tempdir().expect("temp dir");
        let path = directory.path().join("scenario.json");
        std::fs::write(&path, scenario.to_string()).expect("write scenario");
        let mut child = Command::new(MOCK)
            .args(["--protocol", "acp-stdio", "--scenario"])
            .arg(&path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("launch the mock");
        let stdin = child.stdin.take();
        let stdout = BufReader::new(child.stdout.take().expect("stdout"));
        Agent { child, stdin, stdout, _directory: directory }
    }

    fn write(&mut self, message: Value) {
        let stdin = self.stdin.as_mut().expect("stdin open");
        writeln!(stdin, "{message}").expect("write");
        stdin.flush().expect("flush");
    }

    /// The next message of the agent. `None` at the end of stdout.
    fn read(&mut self) -> Option<Value> {
        let mut line = String::new();
        match self.stdout.read_line(&mut line).expect("read") {
            0 => None,
            _ => Some(serde_json::from_str(&line).expect("json line")),
        }
    }

    /// Wait for the exit, with stdin still open where `close` is false.
    fn finish(mut self, close: bool) -> (i32, String) {
        if close {
            drop(self.stdin.take());
        }
        let output = self.child.wait_with_output().expect("wait");
        drop(self.stdin);
        (output.status.code().expect("exit code"), String::from_utf8(output.stderr).unwrap())
    }
}

fn request(id: u64, method: &str, params: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })
}

fn prompt(id: u64, text: &str) -> Value {
    request(
        id,
        "session/prompt",
        json!({ "sessionId": "mock-session", "prompt": [{ "type": "text", "text": text }] }),
    )
}

fn handshake(agent: &mut Agent) {
    agent.write(request(1, "initialize", json!({ "protocolVersion": 1 })));
    assert_eq!(agent.read().expect("initialize")["result"]["protocolVersion"], json!(1));
    agent.write(request(2, "session/new", json!({ "cwd": "/w", "mcpServers": [] })));
    assert_eq!(agent.read().expect("session/new")["result"]["sessionId"], json!("mock-session"));
}

fn text(message: &Value) -> &str {
    message["params"]["update"]["content"]["text"].as_str().unwrap_or_default()
}

// ACM-FR-TKDQ, ACM-FR-PHBX, ACM-FR-ISWY: the executable reads one request at
// a time and answers each before the next comes: an interrupt (a cancel, then
// a prompt that holds the steering text), a permission answer, and an
// after-step prompt.
#[test]
fn acp_stdio_answers_request_by_request() {
    let scenario = json!({
        "version": 1,
        "prompts": [
            { "steps": [{ "say": "working" }, { "expect": { "method": "session/cancel" } }] },
            { "steps": [
                { "expect": { "method": "session/prompt", "holds": "STEER" } },
                { "request": {
                    "method": "session/request_permission",
                    "params": { "toolCall": { "toolCallId": "t1" }, "options": [] },
                    "holds": "allow-once",
                } },
                { "say": "steered" },
            ] },
            { "steps": [
                { "expect": { "method": "session/prompt", "holds": "AFTER" } },
                { "say": "after" },
            ] },
        ],
    });
    let mut agent = Agent::start(&scenario);
    handshake(&mut agent);

    agent.write(prompt(3, "the task"));
    assert_eq!(text(&agent.read().expect("update")), "working");
    agent.write(json!({ "jsonrpc": "2.0", "method": "session/cancel", "params": {} }));
    let done = agent.read().expect("answer");
    assert_eq!(
        (done["id"].clone(), done["result"]["stopReason"].clone()),
        (json!(3), json!("cancelled"))
    );

    agent.write(prompt(4, "Author: STEER to the parser"));
    let ask = agent.read().expect("permission request");
    assert_eq!(ask["method"], json!("session/request_permission"));
    let chosen = json!({ "outcome": { "outcome": "selected", "optionId": "allow-once" } });
    agent.write(json!({ "jsonrpc": "2.0", "id": ask["id"], "result": chosen }));
    assert_eq!(text(&agent.read().expect("update")), "steered");
    assert_eq!(agent.read().expect("answer")["result"]["stopReason"], json!("end_turn"));

    agent.write(prompt(5, "AFTER the step"));
    assert_eq!(text(&agent.read().expect("update")), "after");
    assert_eq!(agent.read().expect("answer")["result"]["stopReason"], json!("end_turn"));
    assert_eq!(agent.finish(true), (0, String::new()));
}

// ACM-FR-UOIL: a failed step ends the run at once with 65, while stdin is
// still open. The prompt gets a JSON-RPC error before the exit.
#[test]
fn acp_stdio_exits_at_once_on_a_failed_step() {
    let scenario = json!({
        "version": 1,
        "prompts": [{ "steps": [{ "expect": { "method": "session/prompt", "holds": "STEER" } }] }],
    });
    let mut agent = Agent::start(&scenario);
    handshake(&mut agent);
    agent.write(prompt(3, "no steering here"));
    let refused = agent.read().expect("error");
    assert_eq!(refused["id"], json!(3));
    assert_eq!(refused["error"]["code"], json!(-32600));
    assert!(agent.read().is_none(), "stdout ends");
    let (code, stderr) = agent.finish(false);
    assert_eq!(code, 65);
    assert_eq!(record(&stderr)["mismatch_type"], json!("unexpected_request"));
}
