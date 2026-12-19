//! The terminals of an ACP turn (EAP-FR-RBXQ, EAP-FR-JHGK, EAP-FR-OMXF).
//!
//! A command runs in a container of the terminal image: the agent's own
//! container for `acp_stdio`, or one terminal container that the first
//! `terminal/create` of a remote turn starts. Each terminal keeps the end of
//! its output, at most its byte limit, and its exit status.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};
use tokio::sync::watch;

use crate::protocol_exec::acp::exec::{
    valid_variable_name, ContainerExec, ExecCommand, TerminalContainer, TerminalContainerLauncher,
    TerminalContainerSpec,
};
use crate::terminals::process::ProcessControl;

/// EAP-FR-OMXF: the output a terminal keeps where the agent names no limit.
pub(super) const DEFAULT_OUTPUT_LIMIT: usize = 1024 * 1024;

/// Where the commands of a turn run.
pub(super) enum TerminalPlace {
    /// No terminal image is known: the client declared no terminal.
    None,
    /// EAP-FR-JHGK: the agent's own container.
    Agent(Arc<dyn ContainerExec>),
    /// EAP-FR-JHGK: one terminal container, started on the first command.
    Remote {
        launcher: Box<dyn TerminalContainerLauncher>,
        spec: TerminalContainerSpec,
        started: Option<Arc<dyn TerminalContainer>>,
    },
}

/// The kept end of one terminal's output.
#[derive(Default)]
struct Output {
    bytes: Vec<u8>,
    truncated: bool,
}

impl Output {
    /// EAP-FR-OMXF: keep at most `limit` bytes from the end, cut on a
    /// character boundary.
    fn push(&mut self, chunk: &[u8], limit: usize) {
        self.bytes.extend_from_slice(chunk);
        if self.bytes.len() > limit {
            let mut cut = self.bytes.len() - limit;
            while cut < self.bytes.len() && (self.bytes[cut] & 0b1100_0000) == 0b1000_0000 {
                cut += 1;
            }
            self.bytes.drain(..cut);
            self.truncated = true;
        }
    }
}

/// The exit of a terminal: `None` while it runs.
type Exit = Option<Option<i32>>;

struct Terminal {
    output: Arc<Mutex<Output>>,
    exit: watch::Receiver<Exit>,
    control: Arc<dyn ProcessControl>,
}

/// The terminals of one turn.
pub(super) struct Terminals {
    place: TerminalPlace,
    terminals: HashMap<String, Terminal>,
    next_id: u64,
}

/// What a `terminal/create` asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CreateRequest {
    pub command: ExecCommand,
    pub output_limit: usize,
}

/// Read `terminal/create` params. `cwd` defaults to the workspace root.
pub(super) fn create_request(params: &Value, root: &str) -> Result<CreateRequest, String> {
    let program = params
        .get("command")
        .and_then(Value::as_str)
        .filter(|c| !c.is_empty())
        .ok_or("the command is missing")?;
    let args = params
        .get("args")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect())
        .unwrap_or_default();
    let env: Vec<(String, String)> = params
        .get("env")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|v| {
                    let name = v.get("name")?.as_str()?;
                    let value = v.get("value")?.as_str()?;
                    (!name.is_empty()).then(|| (name.to_string(), value.to_string()))
                })
                .collect()
        })
        .unwrap_or_default();
    // EAP-FR-RBXQ: a variable goes into the container alone, as one line of
    // an env file, so its name must be a plain name and its value one line.
    if env.iter().any(|(name, _)| !valid_variable_name(name)) {
        return Err("a variable name is not valid".to_string());
    }
    if env.iter().any(|(_, value)| value.contains(['\n', '\r', '\0'])) {
        return Err("a variable value holds a line break".to_string());
    }
    let cwd = params
        .get("cwd")
        .and_then(Value::as_str)
        .filter(|c| c.starts_with('/'))
        .unwrap_or(root)
        .to_string();
    let output_limit = params
        .get("outputByteLimit")
        .and_then(Value::as_u64)
        .map(|l| l as usize)
        .unwrap_or(DEFAULT_OUTPUT_LIMIT);
    Ok(CreateRequest {
        command: ExecCommand { program: program.to_string(), args, env, cwd },
        output_limit,
    })
}

/// The command line of a request, for the `command` activity.
pub(super) fn command_line(command: &ExecCommand) -> String {
    std::iter::once(command.program.as_str())
        .chain(command.args.iter().map(String::as_str))
        .collect::<Vec<_>>()
        .join(" ")
}

fn exit_status(exit: &Exit) -> Value {
    match exit {
        None => Value::Null,
        Some(code) => json!({ "exitCode": code, "signal": Value::Null }),
    }
}

impl Terminals {
    pub(super) fn new(place: TerminalPlace) -> Self {
        Terminals { place, terminals: HashMap::new(), next_id: 0 }
    }

    /// Whether a terminal image is known (EAP-FR-DOAB).
    pub(super) fn available(&self) -> bool {
        !matches!(self.place, TerminalPlace::None)
    }

    /// The runner of the next command. A remote turn starts its terminal
    /// container here, once.
    async fn runner(&mut self) -> Result<Arc<dyn ContainerExec>, String> {
        match &mut self.place {
            TerminalPlace::None => Err("no terminal is available".to_string()),
            TerminalPlace::Agent(exec) => Ok(exec.clone()),
            TerminalPlace::Remote { launcher, spec, started } => {
                if let Some(container) = started {
                    let runner: Arc<dyn ContainerExec> = container.clone();
                    return Ok(runner);
                }
                let container = launcher.start(spec.clone()).await?;
                *started = Some(container.clone());
                let runner: Arc<dyn ContainerExec> = container;
                Ok(runner)
            }
        }
    }

    /// EAP-FR-RBXQ: run one command. The answer is the terminal id.
    pub(super) async fn create(&mut self, request: CreateRequest) -> Result<String, String> {
        let runner = self.runner().await?;
        let mut process = runner.exec(request.command).await?;
        let id = format!("term-{}", self.next_id);
        self.next_id += 1;
        let output = Arc::new(Mutex::new(Output::default()));
        let (exit_tx, exit_rx) = watch::channel::<Exit>(None);
        let kept = output.clone();
        let limit = request.output_limit;
        tokio::spawn(async move {
            while let Some(chunk) = process.output.recv().await {
                kept.lock().unwrap_or_else(|e| e.into_inner()).push(&chunk, limit);
            }
            let code = process.exit.await.ok().flatten();
            let _ = exit_tx.send(Some(code));
        });
        self.terminals
            .insert(id.clone(), Terminal { output, exit: exit_rx, control: process.control });
        Ok(id)
    }

    fn terminal(&self, id: &str) -> Result<&Terminal, String> {
        self.terminals.get(id).ok_or_else(|| "the terminal is not known".to_string())
    }

    /// EAP-FR-OMXF: `terminal/output`.
    pub(super) fn output(&self, id: &str) -> Result<Value, String> {
        let terminal = self.terminal(id)?;
        let held = terminal.output.lock().unwrap_or_else(|e| e.into_inner());
        let exit = *terminal.exit.borrow();
        Ok(json!({
            "output": String::from_utf8_lossy(&held.bytes),
            "truncated": held.truncated,
            "exitStatus": exit_status(&exit),
        }))
    }

    /// EAP-FR-OMXF: the receiver `terminal/wait_for_exit` waits on.
    pub(super) fn exit_of(&self, id: &str) -> Result<watch::Receiver<Exit>, String> {
        Ok(self.terminal(id)?.exit.clone())
    }

    /// EAP-FR-OMXF: `terminal/kill`. The terminal stays, so its output can
    /// still be read.
    pub(super) fn kill(&self, id: &str) -> Result<(), String> {
        let terminal = self.terminal(id)?;
        if terminal.exit.borrow().is_none() {
            terminal.control.terminate();
        }
        Ok(())
    }

    /// EAP-FR-OMXF: `terminal/release` kills the command where it runs, and
    /// forgets the terminal.
    pub(super) fn release(&mut self, id: &str) -> Result<(), String> {
        self.kill(id)?;
        self.terminals.remove(id);
        Ok(())
    }

    /// EAP-FR-OMXF: every terminal is killed when the turn ends, and the
    /// terminal container of a remote turn is removed.
    pub(super) async fn close(&mut self) {
        for terminal in self.terminals.values() {
            if terminal.exit.borrow().is_none() {
                terminal.control.terminate();
            }
        }
        self.terminals.clear();
        if let TerminalPlace::Remote { started, .. } = &mut self.place {
            if let Some(container) = started.take() {
                container.remove().await;
            }
        }
    }
}

/// The wait for an exit: the answer of `terminal/wait_for_exit`.
pub(super) async fn wait_for_exit(mut exit: watch::Receiver<Exit>) -> Value {
    let _ = exit.wait_for(Option::is_some).await;
    let held = *exit.borrow();
    match held {
        Some(code) => json!({ "exitCode": code, "signal": Value::Null }),
        None => json!({ "exitCode": Value::Null, "signal": Value::Null }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // EAP-FR-OMXF: the output keeps at most the limit, from the end, and says
    // that it was cut.
    #[test]
    fn output_keeps_the_end_within_the_limit() {
        let mut output = Output::default();
        output.push(b"hello ", 8);
        assert!(!output.truncated);
        output.push(b"world", 8);
        assert_eq!(output.bytes, b"lo world");
        assert!(output.truncated);
        // A cut inside a character moves to the next character.
        let mut wide = Output::default();
        wide.push("aé€".as_bytes(), 4);
        assert_eq!(String::from_utf8(wide.bytes).unwrap(), "€");
    }

    // EAP-FR-RBXQ, EAP-FR-OMXF: a create request reads the command, its
    // arguments and variables, the working directory, and the limit, with
    // the workspace root and 1 MiB as defaults.
    #[test]
    fn a_create_request_reads_its_params_with_defaults() {
        let request = create_request(
            &json!({"sessionId":"s","command":"pnpm","args":["test","--run"],"env":[{"name":"CI","value":"1"}],"cwd":"/workspace/app","outputByteLimit":100}),
            "/workspace",
        )
        .unwrap();
        assert_eq!(request.command.program, "pnpm");
        assert_eq!(request.command.args, ["test", "--run"]);
        assert_eq!(request.command.env, [("CI".to_string(), "1".to_string())]);
        assert_eq!(request.command.cwd, "/workspace/app");
        assert_eq!(request.output_limit, 100);
        let plain = create_request(&json!({"command":"ls"}), "/workspace").unwrap();
        assert_eq!(plain.command.cwd, "/workspace");
        assert_eq!(plain.output_limit, DEFAULT_OUTPUT_LIMIT);
        assert!(create_request(&json!({"args":[]}), "/workspace").is_err());
        assert_eq!(command_line(&request.command), "pnpm test --run");
    }

    // EAP-FR-RBXQ, EAP-FR-OMXF: a variable name that is not a plain name, and
    // a value with a line break, are refused before anything runs.
    #[test]
    fn a_create_request_refuses_a_bad_variable() {
        let with = |env: Value| create_request(&json!({"command":"ls","env":env}), "/w");
        assert!(with(json!([{"name":"DOCKER_HOST","value":"tcp://x"}])).is_ok());
        assert!(with(json!([{"name":"_A1","value":"v"}])).is_ok());
        for name in ["1A", "A-B", "A B", "A=B", "A\nB", "Ä"] {
            assert!(with(json!([{"name":name,"value":"v"}])).is_err(), "{name}");
        }
        for value in ["a\nLD_PRELOAD=/x.so", "a\rb", "a\u{0}b"] {
            assert!(with(json!([{"name":"A","value":value}])).is_err(), "{value:?}");
        }
    }
}
