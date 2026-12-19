//! The client side of an ACP turn: the requests and notifications of the
//! agent (EAP-FR-PNWU, EAP-FR-SPMT, EAP-FR-TZJK, EAP-FR-RBXQ, EAP-FR-OMXF,
//! EAP-FR-WNTS, EAP-FR-CBQE).
//!
//! Every wait in here ends when the turn stops: a pending permission is then
//! answered `cancelled`, and a wait for a terminal ends with an error.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use super::super::descriptor::ActivityKind;
use super::super::live_turn::{
    PermissionAsk, PermissionDesk, PermissionOption, PermissionToolCall,
};
use super::emit::{TurnEmitter, CHANNEL_AGENT, CHANNEL_EXECUTOR};
use super::served_fs::{ServedWorkspace, INTERNAL_ERROR, INVALID_PARAMS};
use super::stop::Stop;
use super::terminals::{self, Terminals};
use super::updates::read_update;
use crate::agent_protocols::PermissionPolicy;
use crate::log_fields;
use crate::logging::{LogLevel, LogSink};
use crate::protocol_exec::acp::jsonrpc::{IncomingHandler, METHOD_NOT_FOUND};
use crate::protocol_exec::acp::BoxFuture;
use crate::tools::agent_exec::protocol::LIMIT_STDOUT;

/// The answer text of the live prompt (EAP-FR-FKAI), bounded by the stdout
/// limit of EAC-FR-08.
#[derive(Default)]
pub(super) struct Answer {
    pub text: String,
    pub truncated: bool,
}

/// What the handler shares with the turn.
pub(super) struct TurnState<S: LogSink + Clone + Send + Sync + 'static> {
    pub emitter: Arc<TurnEmitter<S>>,
    pub stop: Stop,
    pub workspace: ServedWorkspace,
    pub terminals: tokio::sync::Mutex<Terminals>,
    /// The workspace root, the default working directory of a command.
    pub root: String,
    pub policy: PermissionPolicy,
    pub desk: Option<Arc<dyn PermissionDesk>>,
    pub answer: Mutex<Answer>,
    /// EAP-FR-NLZD: set while `session/load` replays the session.
    pub replaying: AtomicBool,
    /// EAP-FR-DOAB: whether the turn serves files and terminals. A
    /// `git_branch` turn serves neither.
    pub served: bool,
}

impl<S: LogSink + Clone + Send + Sync + 'static> TurnState<S> {
    /// EAP-FR-FKAI: a new prompt begins, so the answer begins again.
    pub(super) fn begin_prompt(&self) {
        *self.answer.lock().unwrap_or_else(|e| e.into_inner()) = Answer::default();
    }

    pub(super) fn take_answer(&self) -> Answer {
        std::mem::take(&mut *self.answer.lock().unwrap_or_else(|e| e.into_inner()))
    }

    fn served(&self, method: &str) {
        self.emitter.record(
            LogLevel::Debug,
            "agent request served",
            method,
            "served",
            log_fields! {},
        );
    }

    fn refused(&self, method: &str, code: &str) {
        self.emitter.record(
            LogLevel::Warn,
            "agent request refused",
            method,
            "refused",
            log_fields! { "code" => code },
        );
    }
}

/// The [`IncomingHandler`] of an ACP turn.
pub(super) struct AcpClient<S: LogSink + Clone + Send + Sync + 'static> {
    pub state: Arc<TurnState<S>>,
}

type RpcAnswer = Result<Value, (i64, String)>;

fn text<'a>(params: &'a Value, key: &str) -> Option<&'a str> {
    params.get(key).and_then(Value::as_str)
}

fn terminal_id(params: &Value) -> Result<&str, (i64, String)> {
    text(params, "terminalId").ok_or((INVALID_PARAMS, "the terminal id is missing".to_string()))
}

impl<S: LogSink + Clone + Send + Sync + 'static> AcpClient<S> {
    /// EAP-FR-SPMT, EAP-FR-TZJK: `fs/read_text_file`.
    fn read_file(&self, params: &Value) -> RpcAnswer {
        let state = &self.state;
        let path = text(params, "path").unwrap_or_default();
        let line = params.get("line").and_then(Value::as_u64);
        let limit = params.get("limit").and_then(Value::as_u64);
        match state.workspace.read(path, line, limit) {
            Ok(content) => {
                state.served("fs/read_text_file");
                Ok(json!({ "content": content }))
            }
            Err(refusal) => Err(self.fs_refused("fs/read_text_file", &refusal)),
        }
    }

    /// EAP-FR-TZJK: `fs/write_text_file`, and its `file_change` activity.
    fn write_file(&self, params: &Value) -> RpcAnswer {
        let state = &self.state;
        let path = text(params, "path").unwrap_or_default();
        let Some(content) = text(params, "content") else {
            return Err((INVALID_PARAMS, "the content is missing".to_string()));
        };
        match state.workspace.write(path, content) {
            Ok(relative) => {
                state.served("fs/write_text_file");
                state.emitter.emit(CHANNEL_AGENT, ActivityKind::FileChange, &relative, &relative);
                Ok(json!({}))
            }
            Err(refusal) => Err(self.fs_refused("fs/write_text_file", &refusal)),
        }
    }

    fn fs_refused(&self, method: &str, refusal: &super::served_fs::FsRefusal) -> (i64, String) {
        let state = &self.state;
        state.refused(method, refusal.code());
        let (code, message) = refusal.rpc();
        if refusal.is_path_rule() {
            // EAP-FR-SPMT: the activity names the rule, never the path.
            let summary = format!("{method} refused: {message}");
            state.emitter.emit(CHANNEL_EXECUTOR, ActivityKind::Diagnostic, &summary, &summary);
        }
        (code, message)
    }

    /// EAP-FR-RBXQ: `terminal/create`, and its `command` activity.
    async fn create_terminal(&self, params: &Value) -> RpcAnswer {
        let state = &self.state;
        let mut terminals = state.terminals.lock().await;
        if !terminals.available() {
            state.refused("terminal/create", "no_terminal");
            return Err((METHOD_NOT_FOUND, "no terminal is available".to_string()));
        }
        let request = terminals::create_request(params, &state.root)
            .map_err(|message| (INVALID_PARAMS, message))?;
        let line = terminals::command_line(&request.command);
        state.emitter.emit(CHANNEL_AGENT, ActivityKind::Command, &line, &line);
        let created = tokio::select! {
            created = terminals.create(request) => created,
            _ = state.stop.stopped() => Err("the turn stopped".to_string()),
        };
        match created {
            Ok(id) => {
                state.served("terminal/create");
                Ok(json!({ "terminalId": id }))
            }
            Err(cause) => {
                // The runtime's words can name host paths: the activity and
                // the answer give a fixed text, and the log record keeps the
                // cause on one line, with every secret masked.
                let cause = state.emitter.mask(&crate::protocol_exec::acp::one_line(&cause, 300));
                state.emitter.record(
                    LogLevel::Warn,
                    "agent request refused",
                    "terminal/create",
                    "refused",
                    log_fields! { "code" => "start_failed", "cause" => cause },
                );
                let summary = "terminal/create failed: the command could not start";
                state.emitter.emit(CHANNEL_EXECUTOR, ActivityKind::Diagnostic, summary, summary);
                Err((INTERNAL_ERROR, "the command could not start".to_string()))
            }
        }
    }

    /// EAP-FR-OMXF: the other terminal methods.
    async fn terminal(&self, method: &str, params: &Value) -> RpcAnswer {
        let state = &self.state;
        let id = terminal_id(params)?;
        let unknown = |message: String| (INVALID_PARAMS, message);
        let answer = match method {
            "terminal/output" => state.terminals.lock().await.output(id).map_err(unknown),
            "terminal/kill" => {
                state.terminals.lock().await.kill(id).map(|()| json!({})).map_err(unknown)
            }
            "terminal/release" => {
                state.terminals.lock().await.release(id).map(|()| json!({})).map_err(unknown)
            }
            _ => {
                let exit = state.terminals.lock().await.exit_of(id).map_err(unknown)?;
                tokio::select! {
                    status = terminals::wait_for_exit(exit) => Ok(status),
                    _ = state.stop.stopped() => {
                        Err((INTERNAL_ERROR, "the turn stopped".to_string()))
                    }
                }
            }
        };
        match &answer {
            Ok(_) => state.served(method),
            Err(_) => state.refused(method, "terminal_error"),
        }
        answer
    }

    /// EAP-FR-WNTS, EAP-FR-CBQE: `session/request_permission`.
    async fn permission(&self, params: &Value) -> RpcAnswer {
        let state = &self.state;
        let mut ask = read_permission(params);
        ask.tool_call.paths =
            ask.tool_call.paths.iter().map(|p| relative(p, &state.root)).collect();
        let summary = permission_summary(&ask.tool_call);
        state.emitter.emit(CHANNEL_AGENT, ActivityKind::PermissionRequest, &summary, &summary);
        let chosen = match state.policy {
            PermissionPolicy::AllowInScope => allow_option(&ask.options),
            PermissionPolicy::AskAuthor => self.ask_author(ask.clone()).await,
        };
        let chosen = chosen.and_then(|id| ask.options.iter().find(|o| o.option_id == id));
        let (decision, outcome) = match chosen {
            Some(option) => (
                format!("selected: {}", option.name),
                json!({ "outcome": { "outcome": "selected", "optionId": option.option_id } }),
            ),
            None => ("cancelled".to_string(), json!({ "outcome": { "outcome": "cancelled" } })),
        };
        state.emitter.emit(
            CHANNEL_EXECUTOR,
            ActivityKind::PermissionDecision,
            &decision,
            &decision,
        );
        state.emitter.record(
            LogLevel::Info,
            "agent permission answered",
            "session/request_permission",
            if chosen.is_some() { "selected" } else { "cancelled" },
            log_fields! {
                "policy" => match state.policy {
                    PermissionPolicy::AllowInScope => "allow_in_scope",
                    PermissionPolicy::AskAuthor => "ask_author",
                },
            },
        );
        Ok(outcome)
    }

    /// EAP-FR-CBQE: the request waits on the desk until the author chooses or
    /// the turn stops. A turn without a desk cannot ask, so it answers
    /// `cancelled`.
    async fn ask_author(&self, ask: PermissionAsk) -> Option<String> {
        let state = &self.state;
        let desk = state.desk.as_ref()?;
        if state.stop.cause().is_some() {
            return None;
        }
        let request_id = ask.request_id.clone();
        let answer = desk.ask(ask);
        // EAP-FR-CBQE: a request whose wait ends without an answer of the
        // author (a stop, or a connection that closes and drops the wait) is
        // no longer pending.
        let pending = Withdraw { desk: desk.as_ref(), request_id: Some(request_id) };
        let chosen = tokio::select! {
            chosen = answer => chosen,
            _ = state.stop.stopped() => None,
        };
        match chosen {
            Some(chosen) => {
                pending.answered();
                Some(chosen)
            }
            None => None,
        }
    }

    /// EAP-FR-PNWU, EAP-FR-FKAI: one `session/update`.
    fn update(&self, params: &Value) {
        let state = &self.state;
        // EAP-FR-NLZD: what `session/load` replays gives no activity.
        if state.replaying.load(Ordering::SeqCst) {
            return;
        }
        let read = read_update(params);
        let payload = match read.kind {
            // A tool call can carry a file's content or a command's output,
            // which no activity may hold (EAP-FR-QWOG).
            ActivityKind::ToolCall | ActivityKind::ToolResult => read.summary.clone(),
            _ => params.get("update").map(Value::to_string).unwrap_or_default(),
        };
        state.emitter.emit(CHANNEL_AGENT, read.kind, &read.summary, &payload);
        if let Some(message) = read.message_text {
            {
                let mut answer = state.answer.lock().unwrap_or_else(|e| e.into_inner());
                if answer.text.len() + message.len() > LIMIT_STDOUT {
                    answer.truncated = true;
                } else {
                    answer.text.push_str(&message);
                }
            }
            state.emitter.scan_message(&message);
        }
    }
}

/// Withdraws a pending permission from the desk unless the author answered
/// it.
struct Withdraw<'a> {
    desk: &'a dyn PermissionDesk,
    request_id: Option<String>,
}

impl Withdraw<'_> {
    fn answered(mut self) {
        self.request_id = None;
    }
}

impl Drop for Withdraw<'_> {
    fn drop(&mut self) {
        if let Some(request_id) = self.request_id.take() {
            self.desk.withdraw(&request_id);
        }
    }
}

/// EAP-FR-WNTS: the first `allow_once` option, else the first
/// `allow_always`.
pub(super) fn allow_option(options: &[PermissionOption]) -> Option<String> {
    ["allow_once", "allow_always"]
        .iter()
        .find_map(|kind| options.iter().find(|o| o.kind == *kind))
        .map(|o| o.option_id.clone())
}

/// Read the params of `session/request_permission`.
pub(super) fn read_permission(params: &Value) -> PermissionAsk {
    let call = params.get("toolCall").unwrap_or(&Value::Null);
    let paths = call
        .get("locations")
        .and_then(Value::as_array)
        .map(|l| l.iter().filter_map(|x| x.get("path")?.as_str()).map(str::to_string).collect())
        .unwrap_or_default();
    let raw = call.get("rawInput");
    let command = raw.and_then(|r| r.get("command")).and_then(|c| match c {
        Value::String(text) => Some(text.clone()),
        Value::Array(parts) => {
            Some(parts.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" "))
        }
        _ => None,
    });
    let options = params
        .get("options")
        .and_then(Value::as_array)
        .map(|o| {
            o.iter()
                .filter_map(|x| {
                    Some(PermissionOption {
                        option_id: x.get("optionId")?.as_str()?.to_string(),
                        name: x.get("name").and_then(Value::as_str).unwrap_or_default().to_string(),
                        kind: x.get("kind").and_then(Value::as_str).unwrap_or_default().to_string(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    PermissionAsk {
        request_id: crate::notes::new_note_id(),
        tool_call: PermissionToolCall {
            title: call.get("title").and_then(Value::as_str).unwrap_or_default().to_string(),
            kind: call.get("kind").and_then(Value::as_str).unwrap_or_default().to_string(),
            paths,
            command,
        },
        options,
    }
}

/// GXD-FR-PQRM: the path of `path` relative to the workspace root, where it
/// is under it.
pub(super) fn relative(path: &str, root: &str) -> String {
    let root = root.trim_end_matches('/');
    match path.strip_prefix(root) {
        Some("") => ".".to_string(),
        Some(rest) if rest.starts_with('/') => rest.trim_start_matches('/').to_string(),
        _ => path.to_string(),
    }
}

fn permission_summary(call: &PermissionToolCall) -> String {
    let mut parts: Vec<&str> = Vec::new();
    if !call.title.is_empty() {
        parts.push(&call.title);
    }
    if !call.kind.is_empty() {
        parts.push(&call.kind);
    }
    if parts.is_empty() {
        "permission".to_string()
    } else {
        parts.join(" · ")
    }
}

impl<S: LogSink + Clone + Send + Sync + 'static> AcpClient<S> {
    /// Answer one request of the agent.
    async fn serve(&self, method: &str, params: &Value) -> RpcAnswer {
        if !self.state.served && (method.starts_with("fs/") || method.starts_with("terminal/")) {
            // EAP-FR-DOAB: a `git_branch` turn declared no such capability.
            self.state.refused(method, "not_served");
            return Err((METHOD_NOT_FOUND, "method not found".to_string()));
        }
        match method {
            "fs/read_text_file" => self.read_file(params),
            "fs/write_text_file" => self.write_file(params),
            "terminal/create" => self.create_terminal(params).await,
            "terminal/output" | "terminal/wait_for_exit" | "terminal/kill" | "terminal/release" => {
                self.terminal(method, params).await
            }
            "session/request_permission" => self.permission(params).await,
            _ => {
                // The wire list of EAP: any other request is -32601.
                self.state.refused(method, "method_not_found");
                Err((METHOD_NOT_FOUND, "method not found".to_string()))
            }
        }
    }
}

impl<S: LogSink + Clone + Send + Sync + 'static> IncomingHandler for AcpClient<S> {
    fn on_request(&self, method: &str, params: Value) -> BoxFuture<'static, RpcAnswer> {
        // The answer can wait (a permission, a wait for an exit), so the
        // future owns its share of the turn (RST-FR-HQZO, EAP-FR-OMXF).
        let client = AcpClient { state: self.state.clone() };
        let method = method.to_string();
        Box::pin(async move { client.serve(&method, &params).await })
    }

    fn on_notification<'a>(&'a self, method: &'a str, params: &'a Value) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            if method == "session/update" {
                self.update(params);
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // GXD-FR-PQRM: a path the agent names is kept relative to the workspace
    // root.
    #[test]
    fn a_path_is_relative_to_the_workspace_root() {
        assert_eq!(relative("/workspace/src/a.rs", "/workspace"), "src/a.rs");
        assert_eq!(relative("/workspace", "/workspace/"), ".");
        assert_eq!(relative("/workspaces/x", "/workspace"), "/workspaces/x");
        assert_eq!(relative("/etc/hosts", "/workspace"), "/etc/hosts");
    }

    // EAP-FR-WNTS: the first `allow_once`, else the first `allow_always`.
    #[test]
    fn the_allow_option_prefers_allow_once() {
        let option = |id: &str, kind: &str| PermissionOption {
            option_id: id.into(),
            name: id.into(),
            kind: kind.into(),
        };
        let options = [option("a", "allow_always"), option("b", "allow_once")];
        assert_eq!(allow_option(&options).as_deref(), Some("b"));
        assert_eq!(allow_option(&options[..1]).as_deref(), Some("a"));
        assert_eq!(allow_option(&[option("r", "reject_once")]), None);
    }
}
