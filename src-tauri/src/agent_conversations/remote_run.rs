//! A turn of a remote agent (`../../specifications/core/RAC-remote-agent-conversations.md`).
//!
//! The turn is the conversation loop, and one model call of it is one AG-UI run:
//! a `POST` to the agent, answered with server-sent events. So a tool call of the
//! agent goes through the dispatch of the loop, and a question, a panel, or a
//! proposal ends the turn as for a local agent. No record of this module holds a
//! token, an address, or content (RAC-FR-JHXA).

mod assembly;
mod interrupts;
mod levels;
mod wire;

pub(super) use levels::{allows, describe_for_remote, instructions, logged_name, without_ignored};

use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::{json, Map, Value};

use self::assembly::{Assembly, Fault, Heard, Interrupted, Run};
use super::live_text::stream::{Said, TextSink};
use super::*;
use crate::remote_agents::conversation::{Callee, Unavailable};
use crate::remote_agents::operations::NoToken;
use crate::tools::ask_user_comment::NAME as ASK_USER_COMMENT;
use crate::tools::factory_tools::READ_HLD_FEATURE;
use crate::tools::show_surface::NAME as SHOW_SURFACE;

/// RAC-FR-KBVW: the most bytes that a turn receives from the agent.
const MAX_TURN_BYTES: usize = 8 * 1024 * 1024;
/// The non-functional limit of one event.
const MAX_EVENT_BYTES: usize = 2 * 1024 * 1024;
/// The provider name of the endpoint that a remote turn shows in its records.
pub(super) const PROVIDER: &str = "agui";
const CONTEXT_SIZE: u64 = 200_000;

/// The endpoint that stands in the records of a remote turn. It holds no
/// address and no key: each run reads them again (RAC-FR-TNJV).
pub(super) fn endpoint() -> AiApiCall {
    AiApiCall {
        provider: PROVIDER.to_string(),
        base_url: String::new(),
        api_key: None,
        model_id: None,
        reasoning: None,
        accepts_image_input: false,
        model_mode: None,
        turn_timeout_ms: None,
        max_output_tokens: None,
        // What bounds the result of a tool for this turn (CVL-FR-EBJG).
        context_size: CONTEXT_SIZE,
    }
}

/// What a remote turn holds across its runs.
pub(super) struct RemoteRun {
    /// The agent, read again before each run and each tool request.
    pub(super) agent_id: String,
    /// The same for each run of one agent in one discussion.
    thread: String,
    /// The comment that started the turn, which answers an interrupt.
    answer: String,
    received: Arc<AtomicUsize>,
}

/// What the next run goes to.
struct Target {
    url: String,
    version: String,
    token: Option<String>,
}

fn unavailable(reason: &str) -> CallFailure {
    CallFailure {
        provider_message: Some(reason.to_string()),
        ..CallFailure::new(FAIL_REMOTE_UNAVAILABLE, class::REQUEST)
    }
}

impl RemoteRun {
    pub(super) fn new(callee: &Callee, discussion_id: &str, answer: String) -> Self {
        Self {
            agent_id: callee.agent_id.clone(),
            thread: thread_of(&callee.agent_id, discussion_id),
            answer,
            received: Arc::default(),
        }
    }

    /// The remote agent as it stands now, or `None` where it is turned off.
    pub(super) fn callee<R: tauri::Runtime>(
        &self,
        app: &tauri::AppHandle<R>,
    ) -> Result<Option<Callee>, String> {
        let context = crate::remote_agents::commands::context(app)?;
        context.callee(&self.agent_id)
    }

    /// RAC-FR-TNJV: the address and the token, checked before each request.
    // Reason: `CallFailure` is the error of the whole completion seam.
    #[allow(clippy::result_large_err)]
    fn target<R: tauri::Runtime>(&self, app: &tauri::AppHandle<R>) -> Result<Target, CallFailure> {
        let callee = self
            .callee(app)
            .map_err(|_| unavailable(Unavailable::NotListed.code()))?
            .ok_or_else(|| unavailable(Unavailable::NotListed.code()))?;
        if let Some(reason) = callee.reason {
            return Err(unavailable(reason.code()));
        }
        let interface = callee.interface.clone().ok_or_else(|| unavailable("no_agui"))?;
        let context = crate::remote_agents::commands::context(app)
            .map_err(|_| unavailable(Unavailable::NotListed.code()))?;
        let token = context.run_token(&callee, &interface.url).map_err(|error| match error {
            NoToken::Untrusted => unavailable(Unavailable::UntrustedHost.code()),
            NoToken::Unreadable => CallFailure::from(FAIL_KEYCHAIN_UNAVAILABLE),
        })?;
        Ok(Target { url: interface.url, version: interface.version, token })
    }

    /// One run, as one model call of the turn (CVL-FR-12).
    // Reason: `CallFailure` is the error of the whole completion seam; a box would change about 26 signatures.
    #[allow(clippy::result_large_err)]
    pub(super) fn complete<R: tauri::Runtime>(
        &self,
        app: &tauri::AppHandle<R>,
        store: &crate::fs::RootFs,
        request: &AgentRequest,
        exchange: &[rig::completion::Message],
        timeout: Duration,
    ) -> Result<ModelReply, CallFailure> {
        let target = self.target(app)?;
        let waiting = interrupts::load(store, &self.thread);
        let asked = waiting.asked.iter().map(|id| self.resume_entry(id));
        let unasked =
            waiting.unasked.iter().map(|id| json!({ "interruptId": id, "status": "cancelled" }));
        let resume: Vec<Value> = asked.chain(unasked).collect();
        let run_id = format!("run-{}", crate::notes::new_note_id());
        let ids = wire::RunIds { thread: &self.thread, run: &run_id, version: &target.version };
        let body = wire::run_input(&ids, request, exchange, &resume).to_string();
        // The sink belongs to the thread of the turn, and the stream is read on
        // another one.
        let sink = live_text::stream::text_sink();
        let received = Arc::clone(&self.received);
        let run = match block_on_with_timeout(post(target, body, sink, received), timeout) {
            Ok(run) => run,
            Err(failure) => {
                // An agent that refuses a resume must not get it in each later turn.
                if failure.failure == FAIL_REMOTE_FAILED && !resume.is_empty() {
                    self.keep(app, store, &interrupts::Waiting::default());
                }
                return Err(failure);
            }
        };
        // RAC-FR-KNCT: the resume went, so the record holds what waits now. A
        // run with no content at all is repeated with the same resume.
        if !run.is_empty() {
            let unasked = run.interrupts.iter().map(|i| i.id.clone()).collect();
            self.keep(app, store, &interrupts::Waiting { asked: Vec::new(), unasked });
        }
        Ok(reply_of(run))
    }

    /// RAC-FR-KNCT: the question of the interrupts is posted, so the answer of
    /// the author resolves them.
    pub(super) fn asked<R: tauri::Runtime>(
        &self,
        app: &tauri::AppHandle<R>,
        store: &crate::fs::RootFs,
    ) {
        let asked = interrupts::load(store, &self.thread).unasked;
        self.keep(app, store, &interrupts::Waiting { asked, unasked: Vec::new() });
    }

    fn keep<R: tauri::Runtime>(
        &self,
        app: &tauri::AppHandle<R>,
        store: &crate::fs::RootFs,
        waiting: &interrupts::Waiting,
    ) {
        if let Err(error) = interrupts::save(store, &self.thread, waiting) {
            logging::log_warn(
                app,
                &logging::BUFFER,
                &[Domain::Ai, Domain::Backend],
                "interrupts of a remote agent not saved",
                log_fields! { "agentId" => &self.agent_id, "error" => error },
            );
        }
    }

    fn resume_entry(&self, id: &str) -> Value {
        // A panel answer and a choice can be JSON; a comment is a text.
        let payload = serde_json::from_str::<Value>(&self.answer)
            .ok()
            .filter(|v| v.is_object() || v.is_array())
            .unwrap_or_else(|| Value::String(self.answer.clone()));
        json!({ "interruptId": id, "status": "resolved", "payload": payload })
    }
}

/// The thread of one agent in one discussion (RAC-FR-RJDN).
fn thread_of(agent_id: &str, discussion_id: &str) -> String {
    format!("syn-{}", conversation_cache_key(agent_id, discussion_id))
}

/// The `POST` of one run and the read of its stream.
// Reason: `CallFailure` is the error of the whole completion seam.
#[allow(clippy::result_large_err)]
async fn post(
    target: Target,
    body: String,
    sink: Option<TextSink>,
    received: Arc<AtomicUsize>,
) -> Result<Run, CallFailure> {
    let lost = |class| CallFailure::unreachable(class);
    let (client, record) =
        crate::tls::rig_http_client().map_err(|_| lost(class::TRANSPORT_OTHER))?;
    let failed = |error: reqwest013::Error| match record.take() {
        Some(refusal) => CallFailure::tls_untrusted(refusal),
        None if error.is_connect() => CallFailure::unreachable(class::CONNECT),
        None => CallFailure::unreachable(class::RESET),
    };
    let mut request = client
        .post(&target.url)
        .header("accept", "text/event-stream")
        .header("content-type", "application/json")
        .body(body);
    if let Some(token) = &target.token {
        request = request.bearer_auth(token);
    }
    let mut response = request.send().await.map_err(failed)?;
    let status = response.status().as_u16();
    if !(200..300).contains(&status) {
        let (failure, class) = failure_for_status(status);
        return Err(CallFailure { status: Some(status), ..CallFailure::new(failure, class) });
    }
    let mut parser = crate::protocol_exec::acp::sse::SseParser::with_limit(MAX_EVENT_BYTES);
    let mut assembly = Assembly::default();
    let too_large = || CallFailure::new(FAIL_REMOTE_TOO_LARGE, class::DECODE);
    let mut hear = |heard: Heard<'_>| {
        if let Some(sink) = &sink {
            sink(match heard {
                Heard::Text(text) => Said::Text(text),
                Heard::Reasoning(text) => Said::Reasoning(text),
                Heard::Activity(text) => Said::Activity(text),
            });
        }
    };
    while let Some(chunk) = response.chunk().await.map_err(failed)? {
        if received.fetch_add(chunk.len(), Ordering::SeqCst) + chunk.len() > MAX_TURN_BYTES {
            return Err(too_large());
        }
        for data in parser.push(&chunk).map_err(|_| too_large())? {
            match assembly.read(&data, &mut hear) {
                Ok(Some(run)) => return Ok(run),
                Ok(None) => {}
                Err(Fault::Invalid(_)) => {
                    return Err(CallFailure::new(FAIL_INVALID_RESPONSE, class::DECODE));
                }
                Err(Fault::Failed(message)) => {
                    return Err(CallFailure {
                        provider_message: Some(message),
                        ..CallFailure::new(FAIL_REMOTE_FAILED, class::TRANSPORT_OTHER)
                    });
                }
            }
        }
    }
    // RAC-FR-GAQF: the stream ended with no final event.
    Err(lost(class::RESET))
}

/// The arguments of a call as an object. Text that is no object stays as text, so
/// the tool refuses it and says why.
fn tool_call(id: &str, name: &str, arguments: &str) -> Option<rig::completion::message::ToolCall> {
    use rig::completion::message::{CallId, ToolCall, ToolFunction, ToolName};
    let parsed: Value = match arguments.trim().is_empty() {
        true => Value::Object(Map::new()),
        false => {
            serde_json::from_str(arguments).unwrap_or_else(|_| Value::String(arguments.to_string()))
        }
    };
    let function = ToolFunction::new(ToolName::new(name).ok()?, parsed);
    Some(ToolCall::new(CallId::from_wire(id), function))
}

/// A text with a spoken part, which the question and panel tools require. A
/// remote agent is not asked again for one (RAC-FR-OHNI).
fn spoken(text: String, fallback: &str) -> String {
    match comments::spoken_part(&text).is_some() {
        true => text,
        false => format!("{text}\n\n<spoken>{fallback}</spoken>"),
    }
}

/// RAC-FR-NFFS: the `show_surface` call of the A2UI messages of a panel.
fn panel_call(
    index: usize,
    content: &Value,
    text: &str,
) -> Option<rig::completion::message::ToolCall> {
    let messages = content
        .get("a2ui_operations")
        .or_else(|| content.get("operations"))
        .or_else(|| content.get("messages"))?
        .as_array()?;
    let state = crate::agent_surfaces::log::fold(messages);
    let message = match text.trim().is_empty() {
        true => "The agent shows a panel.".to_string(),
        false => text.to_string(),
    };
    let arguments = json!({
        "message": spoken(message, "Look at the panel."),
        "components": state.components,
        "data_model": state.data_model,
    });
    tool_call(&format!("panel-{index}"), SHOW_SURFACE, &arguments.to_string())
}

/// RAC-FR-KNCT: the `ask_user_comment` call of the interrupts of a run.
fn question_call(
    interrupts: &[Interrupted],
    text: &str,
) -> Option<rig::completion::message::ToolCall> {
    let mut parts: Vec<&str> = Vec::new();
    parts.extend((!text.trim().is_empty()).then_some(text));
    parts.extend(interrupts.iter().map(|i| i.message.as_str()));
    let question = spoken(parts.join("\n\n"), "The agent asks you a question.");
    let options = &interrupts.first()?.options;
    let mut arguments = json!({ "question": question });
    if interrupts.len() == 1 && !options.is_empty() {
        arguments["options"] = json!(options);
    }
    tool_call(&format!("interrupt-{}", interrupts[0].id), ASK_USER_COMMENT, &arguments.to_string())
}

/// The reply that the loop reads from a run.
fn reply_of(run: Run) -> ModelReply {
    let mut reply = ModelReply { text: run.text, ..ModelReply::default() };
    // An interrupt that waits on a call: the agent runs that call after the
    // answer, so the application does not.
    let held: Vec<&str> = run.interrupts.iter().filter_map(|i| i.tool_call_id.as_deref()).collect();
    for call in &run.calls {
        match &call.result {
            // RAC-FR-BMXF: the work of the agent itself.
            Some(result) => reply.native_calls.push(NativeToolCall {
                id: call.id.clone(),
                name: call.name.clone(),
                arguments: call.arguments.clone(),
                result: result.clone(),
            }),
            None if held.contains(&call.id.as_str()) => {}
            None => reply.tool_calls.extend(tool_call(&call.id, &call.name, &call.arguments)),
        }
    }
    let panels = run.surfaces.iter().enumerate();
    reply.tool_calls.extend(panels.filter_map(|(at, c)| panel_call(at, c, &reply.text)));
    if !run.interrupts.is_empty() {
        reply.tool_calls.extend(question_call(&run.interrupts, &reply.text));
    }
    // RAC-FR-CUDB.
    if run.cancelled {
        reply.text.push_str("\n\n_The remote agent stopped before the answer was complete._");
        reply.text = reply.text.trim_start().to_string();
    }
    let usage = run.usage;
    reply.prompt_tokens = usage.input;
    reply.output_tokens = usage.output;
    reply.cache_write_tokens = usage.cache_write;
    reply.reasoning_tokens = usage.reasoning;
    reply.input_tokens = usage.input.map(|input| {
        let cached = usage.cached.unwrap_or(0);
        InputTokens { cached, uncached: input.saturating_sub(cached) }
    });
    reply
}

/// RAC-FR-GHVK: why a tool call of a remote turn does not run, or `None` where
/// it runs. The level is read again at each call.
pub(super) fn refusal_of<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    plan: &TurnPlan,
    run: &RemoteRun,
    call: &rig::completion::message::ToolCall,
) -> Option<String> {
    let name = call.function.name.to_string();
    let level = run.callee(app).ok().flatten().map(|callee| callee.effective);
    levels::refusal(level, &name).or_else(|| {
        let args = call.function.arguments_value();
        let argument = |key| args.get(key).and_then(Value::as_str).unwrap_or_default();
        // RAC-FR-AVBL, RAC-FR-QMVD: a read of one file, by the path of that file.
        let path = match name.as_str() {
            crate::tools::file_read::NAME => argument("path").to_string(),
            crate::tools::openspec_read_spec::NAME => {
                levels::capability_file(argument("capability"))
            }
            READ_HLD_FEATURE => hld_file(app, argument("feature_id"))?,
            _ => return None,
        };
        levels::file_refusal(plan.roots.worktree.path(), &path)
    })
}

/// The HLD file that holds the feature `id`, or `None` where no file holds it,
/// which the tool itself refuses.
fn hld_file<R: tauri::Runtime>(app: &tauri::AppHandle<R>, id: &str) -> Option<String> {
    let root = crate::factory::settings::project_root(app).ok()?;
    let record = crate::factory::settings::read_record(&root).ok()?;
    crate::factory::hld_text::feature_of(&root, &record, id.trim()).map(|feature| feature.path)
}

#[cfg(test)]
mod tests {
    use super::*;

    // RAC-FR-CUDB, RAC-FR-KNCT: a cancelled run says so in its comment, and a
    // call that an interrupt holds does not run here.
    #[test]
    fn a_reply_says_that_the_agent_stopped_and_holds_the_waiting_call() {
        let call = assembly::Call {
            id: "c1".into(),
            name: "read_file".into(),
            arguments: "{}".into(),
            result: None,
        };
        let interrupt = Interrupted {
            id: "i1".into(),
            message: "May I?".into(),
            options: Vec::new(),
            tool_call_id: Some("c1".into()),
        };
        let cancelled = reply_of(Run { text: "Half.".into(), cancelled: true, ..Run::default() });
        assert!(cancelled.text.ends_with("stopped before the answer was complete._"));
        let held =
            reply_of(Run { calls: vec![call], interrupts: vec![interrupt], ..Run::default() });
        let names: Vec<_> = held.tool_calls.iter().map(|c| c.function.name.as_str()).collect();
        assert_eq!(names, [ASK_USER_COMMENT]);
    }
}
