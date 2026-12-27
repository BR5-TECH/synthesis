//! A client of a scratch service, for tests of the agents with no window
//! (`tools/agent-test/host.sh`). It does what the laptop application does: it
//! unlocks the settings of the service, and calls commands of the backend.
//!
//! `agent_setup <program> <home> [--key-file <file>] [--project <path>]`
//!
//! Each line of the standard input is one call, `{"cmd": …, "args": {…}}`, and
//! each line of the output is its answer. The text `$KEY` in a call is the key of
//! `--key-file`. The key is never in the output.

use std::path::{Path, PathBuf};
use std::process::{ExitCode, Stdio};
use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};
use synthesis_lib::environment::link::{greet, Link, Sink};
use synthesis_lib::environment::protocol::{Laptop, Message};

/// How long the connection to the service can take.
const LIMIT: Duration = Duration::from_secs(30);

/// Keeps the key of the settings that the service gives, as the laptop does.
struct Keeper(PathBuf);

impl Sink for Keeper {
    fn event(&self, _name: &str, _project: Option<&str>, _body: Vec<u8>) {}
    fn channel(&self, _window: &str, _channel: u32, _raw: bool, _body: Vec<u8>) {}
    fn resync(&self) {}
    fn taken(&self, _window: &str, _by: &str) {}
    fn vault_key(&self, key: &str) {
        if let Err(error) = write_private(&self.0, key) {
            eprintln!("agent_setup: the key of the settings could not be kept: {error}");
        }
    }
    fn port_data(&self, _stream: u64, _body: Vec<u8>) {}
    fn port_closed(&self, _stream: u64) {}
}

/// Only the user can read the file, from its first byte on.
fn write_private(path: &Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)?.write_all(text.as_bytes())
}

struct Arguments {
    program: String,
    home: PathBuf,
    key: Option<String>,
    project: Option<String>,
}

fn arguments() -> Result<Arguments, String> {
    let mut words = std::env::args().skip(1);
    let program = words.next().ok_or("the program of the service is missing")?;
    let home = words.next().ok_or("the home folder of the service is missing")?;
    let (mut key, mut project) = (None, None);
    while let Some(name) = words.next() {
        let value = words.next().ok_or_else(|| format!("{name} needs a value"))?;
        match name.as_str() {
            "--key-file" => {
                let text = std::fs::read_to_string(&value).map_err(|e| format!("{value}: {e}"))?;
                key = Some(text.trim().to_string()).filter(|key| !key.is_empty());
            }
            "--project" => project = Some(value),
            _ => return Err(format!("{name} is no option")),
        }
    }
    Ok(Arguments { program, home: home.into(), key, project })
}

async fn work(given: Arguments) -> Result<bool, String> {
    let Arguments { program, home, key, project } = given;
    let vault = home.with_extension("vaultkey");
    let kept = std::fs::read_to_string(&vault).ok();
    let mut tunnel = tokio::process::Command::new(program)
        .arg("connect")
        .env("SYNTHESIS_HOST_HOME", &home)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| format!("the service program does not start: {e}"))?;
    let (Some(reader), Some(writer)) = (tunnel.stdout.take(), tunnel.stdin.take()) else {
        return Err("the service program has no streams".into());
    };
    let laptop = Laptop { id: "agent-test-0000".into(), name: "agent-test".into() };
    let link = Arc::<Link>::default();
    let greeted =
        tokio::time::timeout(LIMIT, greet(reader, writer, &laptop, None, link.comes_back()))
            .await
            .map_err(|_| "the service does not answer")?
            .map_err(|e| format!("the service refused the connection: {e:?}"))?;
    if greeted.host.locked {
        if let Some(key) = kept {
            greeted.outbox.send(Message::Unlock { key }, Vec::new());
        }
    }
    let served = link.clone();
    tokio::spawn(async move { served.serve(greeted, &Keeper(vault)).await });
    let up = async {
        while !link.is_up() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    tokio::time::timeout(LIMIT, up).await.map_err(|_| "the connection does not come up")?;

    let mut all_worked = true;
    for line in std::io::stdin().lines() {
        let line = line.map_err(|e| e.to_string())?;
        if line.trim().is_empty() {
            continue;
        }
        let call: Value =
            serde_json::from_str(&line).map_err(|e| format!("a call is wrong: {e}"))?;
        let command = call["cmd"].as_str().ok_or("a call needs `cmd`")?.to_string();
        let mut args = call.get("args").cloned().unwrap_or_else(|| json!({}));
        if !args.is_object() {
            return Err(format!("the `args` of {command} are no object"));
        }
        if let Some(key) = &key {
            each_text(&mut args, &|text| {
                if text == "$KEY" {
                    *text = key.clone();
                }
            });
        }
        if let Some(project) = &project {
            args["projectId"] = json!(project);
        }
        let body = args.to_string().into_bytes();
        let mut answer = match link.request("main", &command, Vec::new(), false, body).await {
            Ok(reply) => {
                let body = serde_json::from_slice::<Value>(&reply.body).unwrap_or(Value::Null);
                json!({ "cmd": command, "ok": reply.ok, "body": body })
            }
            Err(error) => json!({ "cmd": command, "ok": false, "body": error.wire() }),
        };
        if let Some(key) = &key {
            each_text(&mut answer, &|text| *text = text.replace(key.as_str(), "<key>"));
        }
        all_worked &= answer["ok"] == true;
        println!("{answer}");
    }
    Ok(all_worked)
}

/// Change each text in `value`.
fn each_text(value: &mut Value, change: &dyn Fn(&mut String)) {
    match value {
        Value::String(text) => change(text),
        Value::Array(items) => items.iter_mut().for_each(|item| each_text(item, change)),
        Value::Object(fields) => fields.values_mut().for_each(|field| each_text(field, change)),
        _ => {}
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    let worked = match arguments() {
        Ok(given) => work(given).await,
        Err(error) => Err(error),
    };
    match worked {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(error) => {
            eprintln!("agent_setup: {error}");
            ExitCode::from(2)
        }
    }
}
