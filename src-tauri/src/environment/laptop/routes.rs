//! Where each command of a window runs (RNC-FR-CLAS, RNC-FR-ROUT).
//!
//! The commands of the application know nothing of environments. This function
//! stands before them: it sends a command of a window of an environment to the
//! service, and hands each other one on.

use std::sync::Arc;

use serde_json::{json, Value};
use tauri::ipc::{Invoke, InvokeBody, InvokeError, InvokeResponseBody};
use tauri::Manager;

use super::keep::Environment;
use super::{address, export, sink, Environments, Shown};
use crate::command_names::{class_of, is_service_command, keeps_order, Class};
use crate::environment::link::Waiting;
use crate::global_settings::GlobalSettingsStore;
use crate::project_scope::PROJECT_ID_FIELD;
use crate::runtime::AppRuntime;

const ERR_ON_THE_HOST: &str = "on_the_host: The files of this project are on its host.";

/// After these, the record and the state of the environment can be others.
const CHANGES_THE_ENVIRONMENT: &[&str] = &[
    "set_direct_connections",
    "pair_connected_laptop",
    "remove_paired_laptop",
    "set_environment_secret_mode",
    "reset_environment_secrets",
];

#[derive(Clone, Debug, PartialEq, Eq)]
enum Way {
    Here,
    To(String),
}

fn environment_of(args: &Value, field: &str) -> Option<String> {
    let text = args.get(field)?.as_str()?;
    address::parse(text).map(|(environment, _)| environment.to_string())
}

/// Decide the side of one command. `args` is `Null` for a command that sends
/// bytes. `shown` is the environment of the window.
fn way(cmd: &str, args: &Value, shown: Option<&str>) -> Way {
    let here_or = |found: Option<String>| found.map_or(Way::Here, Way::To);
    let of_window = || shown.map(str::to_string);
    if is_service_command(cmd) {
        let named = args.get("environment").and_then(Value::as_str).map(str::to_string);
        return here_or(named.or_else(of_window));
    }
    // A cloud host belongs to the laptop, so its surfaces use the providers there.
    if args.get("onLaptop").and_then(Value::as_bool) == Some(true) {
        return Way::Here;
    }
    let class = class_of(cmd).unwrap_or(Class::Laptop);
    match cmd {
        _ if class == Class::Laptop => Way::Here,
        // A project is where its path says, and not where the window was before.
        "open_project_at_path"
        | "resolve_project_at_path"
        | "open_project_from_git_url"
        | "resolve_project_from_git_url"
        | "create_project"
        | "resolve_new_project" => {
            let fields = ["path", "targetPath", "folder"];
            here_or(fields.iter().find_map(|field| environment_of(args, field)))
        }
        // A window can end a call of the project that it showed before.
        _ => match args.get(PROJECT_ID_FIELD).and_then(Value::as_str) {
            Some(project) if !project.is_empty() => here_or(environment_of(args, PROJECT_ID_FIELD)),
            _ => here_or(of_window()),
        },
    }
}

type Answer = Result<InvokeResponseBody, Value>;

fn text(message: impl Into<String>) -> Value {
    Value::String(message.into())
}

fn json_answer(value: &Value) -> Answer {
    Ok(InvokeResponseBody::Json(value.to_string()))
}

/// Give the project of a handle its address.
fn address_handle(environment: &str, handle: &mut Value) {
    address::to_laptop(environment, handle, "path");
}

/// Stand before the commands of the application.
pub fn route<L>(local: L) -> impl Fn(Invoke<AppRuntime>) -> bool + Send + Sync + 'static
where
    L: Fn(Invoke<AppRuntime>) -> bool + Send + Sync + 'static,
{
    move |invoke| {
        let message = &invoke.message;
        let label = message.webview_ref().label().to_string();
        let app = message.webview_ref().app_handle().clone();
        let all = super::of(&app);
        let cmd = message.command().to_string();
        let shown = all.shown_in(&label);
        let nothing = Value::Null;
        let args = match message.payload() {
            InvokeBody::Json(args) => args,
            InvokeBody::Raw(_) => &nothing,
        };
        let mut to = way(&cmd, args, shown.as_ref().map(|shown| shown.environment.as_str()));
        if cmd == "append_log_records" {
            if let Way::To(id) = &to {
                if !all.environment(id).link.is_up() {
                    to = Way::Here;
                }
            }
        }
        let to = match to {
            Way::Here => {
                // RNC-FR-ADDR: a window that opens a local project leaves its
                // environment.
                if shown.is_some() && matches!(cmd.as_str(), "open_project_at_path") {
                    all.release(&label);
                }
                return local(invoke);
            }
            Way::To(environment) => environment,
        };
        let call = Call {
            label,
            cmd,
            headers: message
                .headers()
                .iter()
                .filter_map(|(name, value)| {
                    Some((name.to_string(), value.to_str().ok()?.to_string()))
                })
                .collect(),
            body: message.payload().clone(),
        };
        let resolver = invoke.resolver;
        // RNC-FR-OZKD: it is on its way before the window sends the next one.
        let sent = keeps_order(&call.cmd).then(|| call.begin(&all, &to));
        tauri::async_runtime::spawn(async move {
            let answer = match sent {
                Some(waiting) => reply_to(&all.environment(&to), &to, waiting).await,
                None => call.run(&all, &to).await,
            };
            match answer {
                Ok(body) => resolver.respond(Ok(body)),
                Err(error) => resolver.respond::<InvokeResponseBody>(Err(InvokeError(error))),
            }
        });
        true
    }
}

struct Call {
    label: String,
    cmd: String,
    headers: Vec<(String, String)>,
    body: InvokeBody,
}

impl Call {
    async fn run(mut self, all: &Arc<Environments>, to: &str) -> Answer {
        if let InvokeBody::Json(args) = &mut self.body {
            address::to_host(to, args);
        }
        let args = match &self.body {
            InvokeBody::Json(args) => args.clone(),
            InvokeBody::Raw(_) => Value::Null,
        };
        match self.cmd.as_str() {
            "open_project_at_path" => self.open(all, to, &args).await,
            "create_project" | "open_project_from_git_url" => {
                let environment = self.reach(all, to).await?;
                let made = environment.ask_for(&self.label, &self.cmd, args).await.map_err(text)?;
                self.open(all, to, &made).await
            }
            "resolve_project_at_path" | "resolve_project_from_git_url" | "resolve_new_project" => {
                let environment = self.reach(all, to).await?;
                let mut handle =
                    environment.ask_for(&self.label, &self.cmd, args).await.map_err(text)?;
                address_handle(to, &mut handle);
                json_answer(&handle)
            }
            // The records of the page go where the Logs panel of the window reads
            // them. With no link they stay here.
            "append_log_records" => self.pass(all, to).await,
            // RNV-FR-DTCH, PWN-FR-RMCL.
            "close_project" => {
                all.release(&self.label);
                json_answer(&Value::Null)
            }
            "open_in_system_terminal" | "reveal_in_file_manager" => Err(text(ERR_ON_THE_HOST)),
            "export_document" | "export_agent_memory" | "save_remote_file" => {
                export::run(all, to, &self.label, &self.cmd, args, "destination").await
            }
            "export_logs" => {
                export::run(all, to, &self.label, &self.cmd, args, "destinationPath").await
            }
            _ => self.pass(all, to).await,
        }
    }

    async fn reach(&self, all: &Arc<Environments>, to: &str) -> Result<Arc<Environment>, Value> {
        all.connect(to)
            .await
            .map_err(|failure| text(format!("{}: {}", failure.code, failure.message)))
    }

    /// RNC-FR-ROUT: the service runs the command as it is.
    async fn pass(self, all: &Arc<Environments>, to: &str) -> Answer {
        let environment = all.environment(to);
        if matches!(self.cmd.as_str(), "start_mcp_sign_in" | "start_compute_sign_in") {
            environment.expect_sign_in();
        }
        let changes = CHANGES_THE_ENVIRONMENT.contains(&self.cmd.as_str());
        let answer = reply_to(&environment, to, self.send(&environment)).await;
        if answer.is_ok() && changes {
            environment.look_again(all).await;
        }
        answer
    }

    /// Send a command that keeps its order.
    fn begin(&self, all: &Arc<Environments>, to: &str) -> Waiting {
        let mut body = self.body.clone();
        if let InvokeBody::Json(args) = &mut body {
            address::to_host(to, args);
        }
        let (label, cmd, headers) = (self.label.clone(), self.cmd.clone(), self.headers.clone());
        Call { label, cmd, headers, body }.send(&all.environment(to))
    }

    fn send(self, environment: &Environment) -> Waiting {
        let (raw, body) = match self.body {
            InvokeBody::Json(args) => (false, args.to_string().into_bytes()),
            InvokeBody::Raw(bytes) => (true, bytes),
        };
        environment.link.begin(&self.label, &self.cmd, self.headers, raw, body)
    }

    /// Open a project of an environment in this window. The window counts as one
    /// of the environment from the start, so the tries go on while it waits.
    async fn open(&self, all: &Arc<Environments>, to: &str, args: &Value) -> Answer {
        let path = args["path"].as_str().unwrap_or_default().to_string();
        let before = all.shown_in(&self.label);
        if before.as_ref().is_some_and(|before| before.environment != to) {
            all.release(&self.label);
        }
        sink::forget_channels(&self.label);
        all.show(&self.label, Shown { environment: to.to_string(), ..Default::default() });
        let opened = async {
            let environment = self.reach(all, to).await?;
            let args = json!({ "path": path });
            environment.ask_for(&self.label, "open_project_at_path", args).await.map_err(text)
        }
        .await;
        let mut handle = match opened {
            Ok(handle) => handle,
            Err(error) => {
                all.release(&self.label);
                return Err(error);
            }
        };
        let project = handle["path"].as_str().map(str::to_string);
        all.show(&self.label, Shown { environment: to.to_string(), project, taken_by: None });
        address_handle(to, &mut handle);
        // GSS-FR-10: the recent projects are those of this laptop.
        let (name, path) = (handle["name"].as_str(), handle["path"].as_str());
        if let (Some(name), Some(path)) = (name, path) {
            let app = all.app();
            let _ = app.state::<GlobalSettingsStore>().record_recent_project(name, path);
        }
        json_answer(&handle)
    }
}

/// The answer of the service, as the window reads it.
async fn reply_to(environment: &Environment, to: &str, waiting: Waiting) -> Answer {
    let reply = environment.link.wait(waiting).await.map_err(|error| text(error.wire()))?;
    if !reply.ok {
        return Err(serde_json::from_slice(&reply.body).unwrap_or(Value::Null));
    }
    if reply.raw {
        return Ok(InvokeResponseBody::Raw(reply.body));
    }
    // Most answers name no project, and a large document must not be read for that.
    if memchr_project(&reply.body) {
        if let Ok(mut value) = serde_json::from_slice(&reply.body) {
            sink::address_projects(to, &mut value);
            return json_answer(&value);
        }
    }
    String::from_utf8(reply.body)
        .map(InvokeResponseBody::Json)
        .map_err(|_| text("environment_failed: The answer cannot be read."))
}

fn memchr_project(body: &[u8]) -> bool {
    let wanted = br#""projectId""#;
    body.windows(wanted.len()).any(|part| part == wanted)
}

#[cfg(test)]
mod tests {
    use super::*;

    // RNC-FR-CLAS, RNC-FR-ROUT, RNC-FR-TRST: the side of a command, by its class,
    // its project, and its window.
    #[test]
    fn each_command_finds_its_side() {
        let remote = json!({ "projectId": "remote://ab/work/a" });
        let local = json!({ "projectId": "/work/a" });
        let none = json!({});
        let to = |id: &str| Way::To(id.to_string());
        for (cmd, args, shown, expected) in [
            ("list_tasks", &remote, Some("ab"), to("ab")),
            ("list_tasks", &local, None, Way::Here),
            // The window showed an environment before it showed this project.
            ("list_tasks", &local, Some("ab"), Way::Here),
            // The Settings window names no project.
            ("list_compute_providers", &none, Some("ab"), to("ab")),
            ("list_compute_providers", &none, None, Way::Here),
            // CLH-FR-ZFCF: the dialog of a cloud host uses those of the laptop.
            ("list_compute_providers", &json!({ "onLaptop": true }), Some("ab"), Way::Here),
            // Bytes have no arguments.
            ("feed_voice_activity", &Value::Null, Some("ab"), to("ab")),
            // The laptop keeps what is its own.
            ("list_recent_projects", &remote, Some("ab"), Way::Here),
            ("connect_environment", &json!({ "environment": "ab" }), Some("ab"), Way::Here),
            // DXP-FR-KQWT: an export goes to a folder of the laptop.
            ("load_export_preference", &remote, Some("ab"), Way::Here),
            ("save_export_preference", &remote, Some("ab"), Way::Here),
            ("check_export_destination", &remote, Some("ab"), Way::Here),
            ("no_such_command", &remote, Some("ab"), Way::Here),
            // A project opens where its path is.
            ("open_project_at_path", &json!({ "path": "remote://cd/x" }), Some("ab"), to("cd")),
            ("open_project_at_path", &json!({ "path": "/x" }), Some("ab"), Way::Here),
            ("create_project", &json!({ "targetPath": "remote://ab/x" }), None, to("ab")),
            ("resolve_project_from_git_url", &json!({ "folder": "remote://ab/x" }), None, to("ab")),
            ("close_project", &remote, Some("ab"), to("ab")),
            ("close_project", &local, None, Way::Here),
            // The commands of the service name their environment.
            ("environment_status", &json!({ "environment": "cd" }), Some("ab"), to("cd")),
            ("environment_status", &none, Some("ab"), to("ab")),
        ] {
            assert_eq!(way(cmd, args, shown), expected, "{cmd} {args} {shown:?}");
        }
    }
}
