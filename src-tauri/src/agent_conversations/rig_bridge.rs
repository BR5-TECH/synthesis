//! The `rig`-driven half of the completion seam.
//!
//! The dependency's blast radius is this file and `rig_messages`: the request
//! assembly, the shipped [`RigCompletion`] client, and the per-provider
//! carriers that choose which of `rig`'s clients answers a call.

use super::*;

pub(super) mod rig_seam {
    //! The `rig`-driven half of the seam, kept in one place so the dependency's
    //! blast radius is exactly this module (the same containment
    //! `crate::ai_openrouter` gives the OpenRouter SDK).

    use super::*;
    use rig::completion::message::{StopReason, ToolCall};
    use rig::completion::{
        AssistantContent, CacheCost, CompletionRequest, CompletionResponse, FinishReason, Message,
        Usage,
    };
    use rig::operation::Completion;
    use rig::{DynModel, ProviderError};

    /// CVL-FR-10: message construction and the completion request are `rig`'s,
    /// whichever provider ends up carrying the call — which is what makes the
    /// shape of a turn the same everywhere.
    pub fn build_completion_request(
        request: &AgentRequest,
        exchange: &[Message],
        endpoint: &AiApiCall,
    ) -> CompletionRequest {
        // The exchange always opens with the rendered input (CVL-FR-12), so an
        // empty slice can only mean a caller assembled one wrongly; falling back
        // to the input keeps `rig`'s non-empty rule without inventing a message
        // the model has not seen.
        let history = if exchange.is_empty() {
            vec![Message::user(render_input(request))]
        } else {
            exchange.to_vec()
        };
        let searches = endpoint.provider == crate::tools::web_search::ANTHROPIC;
        // CVL-FR-AZQE.
        let history = match searches {
            true => anthropic_search::accepted(history),
            false => history,
        };
        let mut built = CompletionRequest::from(history)
            .model::<String>(endpoint.model_id.clone())
            // CVL-FR-10 / CVL-FR-08: the origin kind's tools, reaching the
            // provider as its own tool definitions. What differs between two
            // providers is the wire format the framework produces, never which
            // tools an agent was offered.
            .tools(request.tools.clone())
            .additional_params(call_params(request, endpoint))
            // AGC-FR-26: content telemetry would put the assembled context — and
            // in principle anything in it — on a span attribute.
            .record_content_telemetry(false)
            // CVL-FR-UALC: a finish reason the framework does not know ends a
            // reply normally. Without this, a gateway that sends a reason of its
            // own would lose every answer.
            .accept_unknown_finish_reasons(true);
        // CVL-FR-HBNW: an Anthropic call gives its reasoning to the framework as
        // the typed option, and the framework writes the fields the model takes.
        if let Some(reasoning) = anthropic_reasoning(endpoint) {
            built = built.reasoning(reasoning);
        }
        // CVL-FR-30, WST-FR-IZIW: after the definitions, in the same array.
        if searches {
            built = built.provider_tools(anthropic_search::provider_tools(request));
        }
        // CVL-FR-10: the compiled prompt occupies the request's instruction
        // position, which is `rig`'s system instruction, and the input occupies
        // its first user message. No provider receives the two in any other
        // arrangement and none receives them merged into one.
        if !request.instructions.is_empty() {
            built = built.preamble(request.instructions.clone());
        }
        built
    }

    /// The provider parameters of a call: the reasoning of [`reasoning_params`],
    /// and for an `openai` call its `prompt_cache_key` (CVL-FR-DNCX).
    fn call_params(request: &AgentRequest, endpoint: &AiApiCall) -> Option<serde_json::Value> {
        let reasoning = reasoning_params(endpoint);
        let key = request.cache_key.as_ref().filter(|_| endpoint.provider == "openai");
        let Some(key) = key else { return reasoning };
        let mut params = reasoning.unwrap_or_else(|| serde_json::json!({}));
        if let Some(object) = params.as_object_mut() {
            object.insert("prompt_cache_key".to_string(), serde_json::json!(key));
        }
        Some(params)
    }

    /// The reasoning the agent asked for, in the shape an OpenAI-compatible
    /// endpoint takes it. `None` sends nothing at all, leaving the model to its
    /// own default (AAP-FR-31).
    ///
    /// CVL-FR-HBNW: an Anthropic call carries no `reasoning` object. The
    /// Messages API refuses an unknown top-level field, and `rig` flattens these
    /// params into the top level of the body. Its reasoning is the typed option
    /// of [`anthropic_reasoning`].
    ///
    /// CVL-FR-ZPGW: a Custom call carries its effective reasoning in the field
    /// of its route — `reasoning_effort` on Chat Completions, and
    /// `reasoning.effort` on Responses, which is also the route an unrestricted
    /// model takes.
    fn reasoning_params(endpoint: &AiApiCall) -> Option<serde_json::Value> {
        use ai_api::ReasoningChoice;
        if endpoint.provider == "anthropic" {
            return None;
        }
        if endpoint.provider == ai_api::custom_limits::CUSTOM {
            let ReasoningChoice::Effort { effort } = endpoint.reasoning.as_ref()? else {
                return None;
            };
            return Some(match openai_adapter_config(endpoint).route {
                OpenAiRoute::ChatCompletions => serde_json::json!({ "reasoning_effort": effort }),
                OpenAiRoute::Unrestricted | OpenAiRoute::Responses => {
                    serde_json::json!({ "reasoning": { "effort": effort } })
                }
            });
        }
        match endpoint.reasoning.as_ref()? {
            // CVL-FR-QWNB: OpenAI turns reasoning off with the `none` level and
            // has no on switch, so `on` leaves the model at its own default.
            ReasoningChoice::Off if endpoint.provider == "openai" => {
                Some(serde_json::json!({ "reasoning": { "effort": "none" } }))
            }
            ReasoningChoice::On if endpoint.provider == "openai" => None,
            ReasoningChoice::Off => Some(serde_json::json!({ "reasoning": { "enabled": false } })),
            ReasoningChoice::On => Some(serde_json::json!({ "reasoning": { "enabled": true } })),
            ReasoningChoice::Effort { effort } => {
                Some(serde_json::json!({ "reasoning": { "effort": effort } }))
            }
        }
    }

    /// CVL-FR-HBNW: the typed reasoning option of an Anthropic call. A null
    /// choice, and any provider but `anthropic`, gives none. A level that the
    /// framework does not know gives none either, so nothing is sent for it.
    pub fn anthropic_reasoning(endpoint: &AiApiCall) -> Option<rig::completion::Reasoning> {
        use ai_api::ReasoningChoice;
        use rig::completion::{Effort, Reasoning};
        if endpoint.provider != "anthropic" {
            return None;
        }
        match endpoint.reasoning.as_ref()? {
            ReasoningChoice::Off => Some(Reasoning::Off),
            ReasoningChoice::On => None,
            ReasoningChoice::Effort { effort } => {
                let effort = match effort.as_str() {
                    "minimal" => Effort::Minimal,
                    "low" => Effort::Low,
                    "medium" => Effort::Medium,
                    "high" => Effort::High,
                    "xhigh" => Effort::XHigh,
                    "max" => Effort::Max,
                    _ => return None,
                };
                Some(Reasoning::Effort(effort))
            }
        }
    }

    /// The prose a reply carried. Reasoning blocks and images are not a
    /// contribution to a conversation, so only text counts towards it.
    pub fn text_of(choice: &[AssistantContent]) -> String {
        let mut out = String::new();
        let mut apart = false;
        for content in choice {
            match content {
                AssistantContent::Text(text) => {
                    // CVL-FR-XQOY: a note before a search is no part of the
                    // sentence after it.
                    if std::mem::take(&mut apart) && !out.trim().is_empty() {
                        out.push_str("\n\n");
                    }
                    out.push_str(&text.text);
                }
                AssistantContent::Opaque(_) => apart = true,
                _ => {}
            }
        }
        out
    }

    /// The tools a reply asked for, in the order it asked (CVL-FR-12).
    pub fn tool_calls_of(choice: &[AssistantContent]) -> Vec<ToolCall> {
        choice
            .iter()
            .filter_map(|content| match content {
                AssistantContent::ToolCall(call) => Some(call.clone()),
                _ => None,
            })
            .collect()
    }

    /// Drive any `rig` completion model through one round of the loop.
    ///
    /// Erased rather than monomorphised at each call site so the production
    /// clients and the scripted model of CVL-FR-11 travel exactly the same code
    /// path — a test that took a different path would be testing a different
    /// thing.
    ///
    /// An empty reply is *not* rejected here: a reply carrying tool calls and no
    /// prose is the ordinary middle of a loop, and whether emptiness ends the
    /// turn as `empty_reply` is the loop's decision (CVL-FR-13), not this
    /// function's.
    // Reason: `CallFailure` is the error of the whole completion seam; a box would change about 26 signatures.
    #[allow(clippy::result_large_err)]
    pub async fn run_model(
        model: impl Into<DynModel<Completion>>,
        request: CompletionRequest,
    ) -> Result<ModelReply, CallFailure> {
        let model = model.into();
        match model.call(request).await {
            Ok(response) => Ok(reply_of(&response)),
            Err(e) => Err(classify_completion_error(&e)),
        }
    }

    /// LVT-FR-NVWR: [`run_model`], with each text of the reply given to `sink` when it
    /// comes.
    // Reason: `CallFailure` is the error of the whole completion seam; a box would change about 26 signatures.
    #[allow(clippy::result_large_err)]
    pub async fn stream_model(
        model: impl Into<DynModel<Completion>>,
        request: CompletionRequest,
        sink: &live_text::stream::TextSink,
    ) -> Result<ModelReply, CallFailure> {
        use futures_util::StreamExt as _;
        use rig::streaming::{Item, StreamEvent};
        let failed = |e: ProviderError| classify_completion_error(&e);
        let mut reply = model.into().stream(request).map_err(failed)?;
        while let Some(item) = reply.next().await {
            if let Item::Event(StreamEvent::Text { text, .. }) = item.map_err(failed)? {
                sink(live_text::stream::Said::Text(&text));
            }
        }
        Ok(reply_of(&reply.finish().await.map_err(failed)?))
    }

    /// [`run_model`], or [`stream_model`] where a reader waits for the text.
    // Reason: `CallFailure` is the error of the whole completion seam; a box would change about 26 signatures.
    #[allow(clippy::result_large_err)]
    pub async fn run_or_stream(
        model: impl Into<DynModel<Completion>>,
        request: CompletionRequest,
        sink: Option<live_text::stream::TextSink>,
    ) -> Result<ModelReply, CallFailure> {
        match sink {
            Some(sink) => stream_model(model, request, &sink).await,
            None => run_model(model, request).await,
        }
    }

    /// One reply, read out of what the framework returned.
    fn reply_of(response: &CompletionResponse) -> ModelReply {
        // CVL-FR-UALC: a reply the framework reports as failed — a refusal,
        // filtered content, or a failure the provider reported — supplies
        // neither usable prose nor a tool request, whatever it holds. It
        // reaches the loop as a reply with neither, which is `empty_reply`, so
        // none of its tools is dispatched and none of it is appended.
        let failed = matches!(response.stop(), StopReason::Error(_)) && !unstated_finish(response);
        let (text, tool_calls, turn) = if failed {
            (String::new(), Vec::new(), None)
        } else {
            (
                text_of(&response.choice),
                tool_calls_of(&response.choice),
                // CVL-FR-ETAH: the reply as the framework returned it, so the
                // next round presents its thinking and its identifiers back to
                // the provider unchanged.
                (!response.choice.is_empty())
                    .then(|| response.head().with_content(response.choice.clone())),
            )
        };
        let usage = &response.usage;
        ModelReply {
            text,
            tool_calls,
            turn,
            refused: failed,
            topic: Default::default(),
            // CVL-FR-40: these providers are reached directly, so no upstream
            // stands between the call and the model that served it.
            served_by: None,
            // CVL-FR-28 / CVL-FR-WQZD: what this one call presented, as the
            // provider counted it — every prompt token, cache reads and cache
            // writes included. Absent where the provider reported none.
            prompt_tokens: usage.input_tokens,
            output_tokens: usage.output_tokens,
            cache_write_tokens: usage.cache_creation_input_tokens,
            reasoning_tokens: usage.reasoning_tokens,
            // SPL-FR-MKSC: rig fills its cost from a price catalog where the
            // provider reports none, which is an estimate. No cost is taken
            // from it.
            reported_money: None,
            // CVL-FR-XQOY: the arm of Anthropic reads its searches. No other
            // provider that the framework reaches has a native entry.
            native_calls: Vec::new(),
            paused: false,
            native_usage: None,
            native_entries_dropped: 0,
            input_tokens: input_tokens_of(usage),
            // CVL-FR-28: the provider's own identifiers for the response and the
            // request, the model it says answered, and why the reply ended.
            response_id: response.origin.response_id.clone(),
            provider_request_id: response.provider_request_id.clone(),
            response_model: response.origin.response_model.clone(),
            finish_reason: response.finish_reason().as_ref().map(finish_reason_name),
            // The carrier sets this where it repaired the reply.
            reply_repairs: Default::default(),
        }
    }

    /// The text the framework gives a reply whose wire stated no finish reason.
    pub const NO_FINISH_REASON: &str = "the provider ended the reply without a finish reason";

    /// CVL-FR-UALC: whether the only failure the framework reports for a reply
    /// is that the wire stated no finish reason. That is no refusal, no
    /// filtered content, and no failure the provider reported: a gateway that
    /// leaves the field out keeps its answer.
    fn unstated_finish(response: &CompletionResponse) -> bool {
        response.finish_reason().is_none()
            && response.aborted.is_none()
            && response.error.as_deref() == Some(NO_FINISH_REASON)
    }

    /// CVL-FR-28: the reason a reply ended, in the framework's own vocabulary,
    /// or the provider's own word for one outside it.
    fn finish_reason_name(reason: &FinishReason) -> String {
        match reason {
            FinishReason::Stop => "stop".to_string(),
            FinishReason::Length => "length".to_string(),
            FinishReason::ToolCalls => "tool_calls".to_string(),
            FinishReason::ContentFilter => "content_filter".to_string(),
            FinishReason::Other(other) => other.clone(),
            _ => "other".to_string(),
        }
    }

    /// CVL-FR-21: classify a framework error by its kind before any text of it
    /// is read.
    ///
    /// A body the framework could not decode is `decode`: the provider answered,
    /// so it is not `unreachable`. A request the framework refused to build, or
    /// an option the model cannot honour, is `request`: nothing was sent, so it
    /// is not `unreachable` either. A credential the provider refused is
    /// `rejected`. A response the provider returned with an error status is a
    /// structured error (CVL-FR-35). Only an error whose kind does not settle
    /// its class goes to the text classification. No text of the error goes
    /// into the failure.
    pub fn classify_completion_error(error: &ProviderError) -> CallFailure {
        match error {
            ProviderError::Json(_) | ProviderError::Response(_) => {
                CallFailure::new(FAIL_INVALID_RESPONSE, class::DECODE)
            }
            // CVL-FR-21: the framework refused to build the request, so nothing
            // reached the provider. Its text can carry part of the request, so
            // it is not read.
            ProviderError::Request(_) | ProviderError::UnsupportedOption(_) => {
                CallFailure::new(FAIL_INVALID_REQUEST, class::REQUEST)
            }
            // CVL-FR-21: a reply that ended before the provider ended it is the
            // connection reset in flight.
            ProviderError::Truncated => CallFailure::unreachable(class::RESET),
            ProviderError::InvalidAuthentication(response) => {
                structured_failure(response, FAIL_REJECTED, class::AUTH)
            }
            ProviderError::ProviderResponse(response) => match response.status {
                // CVL-FR-ACWU: the status decides the failure. Only 408, 429,
                // and 5xx are repeated; another 4xx refuses this request.
                Some(status) if !status.is_success() => {
                    let (failure, class) = failure_for_status(status.as_u16());
                    structured_failure(response, failure, class)
                }
                // An error envelope the provider returned without a failure
                // status: a structured refusal all the same, so its code, its
                // request id, and its message are carried, and no status is
                // named that did not fail.
                _ => CallFailure {
                    status: None,
                    ..structured_failure(response, FAIL_UNREACHABLE, class::TRANSPORT_OTHER)
                },
            },
            other => classify_provider_error(&other.to_string()),
        }
    }

    /// CVL-FR-35: a structured provider error, recorded in the provider's own
    /// terms — its status, its own error code as text, its own identifier for
    /// the request, and its own message, bounded.
    ///
    /// The message is read from the parsed body's `error.message` alone, never
    /// from the rendered error, which names the route the request took, and it
    /// is cut by character on the terms the OpenRouter carrier cuts its own.
    fn structured_failure(
        response: &rig::ProviderResponseError,
        failure: &'static str,
        class: &'static str,
    ) -> CallFailure {
        let message = provider_message_of(&response.body)
            .map(|message| truncated(&message, PROVIDER_MESSAGE_LIMIT));
        CallFailure {
            failure,
            class,
            status: response.status.map(|status| status.as_u16()),
            provider_code: response.machine_code(),
            provider_request_id: response.provider_request_id.clone(),
            provider_message: message,
            tls: None,
            reply_repairs: Default::default(),
        }
    }

    /// The provider's own message in an error body: `error.message` of the
    /// envelope Anthropic and OpenAI both use, or a top-level `message`.
    pub(in super::super) fn provider_message_of(body: &str) -> Option<String> {
        let value: serde_json::Value = serde_json::from_str(body).ok()?;
        value
            .pointer("/error/message")
            .or_else(|| value.get("message"))
            .and_then(|message| message.as_str())
            .filter(|message| !message.is_empty())
            .map(str::to_string)
    }

    /// CVL-FR-28 / CVL-FR-WQZD: one call's input tokens as the provider
    /// reported them, split into what it read from its cache and what it billed
    /// at the full rate, or `None` where it reported no input total.
    ///
    /// The input total counts every prompt token, cache reads and cache writes
    /// included, on every provider. The uncached part is that total less the
    /// cache reads and the cache writes.
    pub fn input_tokens_of(usage: &Usage) -> Option<InputTokens> {
        usage.input_tokens?;
        let cost = CacheCost::from_usage(usage);
        Some(InputTokens { cached: cost.cache_reads, uncached: cost.uncached_input })
    }
}

pub use rig_seam::build_completion_request;
/// Exported so that a scripted seam belonging to another loop — the graduation
/// judgement of `../ai/GRL-graduation-loop.md` (GRL-FR-UVJP) — drives its replies
/// through the same assembly and the same extraction the production clients
/// use, rather than constructing a [`ModelReply`] beside them.
pub use rig_seam::run_model;

/// AGC-FR-KXTB: how often a call in flight reads the cancel of its turn.
pub(super) const CANCEL_POLL: Duration = Duration::from_millis(20);

thread_local! {
    /// AGC-FR-KXTB: the cancel flag of the turn whose call runs on this thread,
    /// set by [`with_call_cancel`]. A seam implementation takes no flag, so the
    /// turn lends its flag to every call it makes through this scope.
    static CALL_CANCEL: std::cell::RefCell<Option<Arc<AtomicBool>>> =
        const { std::cell::RefCell::new(None) };
}

/// AGC-FR-KXTB: run `work` with `flag` as the cancel flag of every call that
/// [`block_on_with_timeout`] makes on this thread. The flag that was set
/// before is set again when `work` returns or panics.
pub(super) fn with_call_cancel<T>(flag: &Arc<AtomicBool>, work: impl FnOnce() -> T) -> T {
    struct Restore(Option<Arc<AtomicBool>>);
    impl Drop for Restore {
        fn drop(&mut self) {
            let earlier = self.0.take();
            CALL_CANCEL.with(|cell| *cell.borrow_mut() = earlier);
        }
    }
    let earlier = CALL_CANCEL.with(|cell| cell.replace(Some(Arc::clone(flag))));
    let _restore = Restore(earlier);
    work()
}

/// AGC-FR-KXTB: the outcome of a call that a cancel abandoned. The loop reads
/// the cancel flag of the turn after the call and ends the turn `cancelled`,
/// so no surface reports this failure.
pub(super) fn cancelled_call() -> CallFailure {
    CallFailure::new(FAIL_UNREACHABLE, class::CANCELLED)
}

/// Run one future to completion on a thread this call owns, under a deadline.
///
/// A dedicated thread rather than a bare `block_on` for the reason
/// `crate::ai_openrouter` documents: a Tauri command may already be executing
/// inside a Tokio worker, and driving a nested runtime from there panics at
/// runtime — a failure no test without the full Tauri runtime would catch.
///
/// AGC-FR-KXTB: the call also ends when the cancel flag of
/// [`with_call_cancel`] is set on the calling thread.
// Reason: `CallFailure` is the error of the whole completion seam; a box would change about 26 signatures.
#[allow(clippy::result_large_err)]
pub(super) fn block_on_with_timeout<F, T>(future: F, timeout: Duration) -> Result<T, CallFailure>
where
    F: std::future::Future<Output = Result<T, CallFailure>> + Send + 'static,
    T: Send + 'static,
{
    let cancel = CALL_CANCEL.with(|cell| cell.borrow().clone());
    block_on_cancellable(future, timeout, cancel)
}

/// [`block_on_with_timeout`] with the cancel flag given, `None` for a call that
/// no cancel ends.
// Reason: `CallFailure` is the error of the whole completion seam; a box would change about 26 signatures.
#[allow(clippy::result_large_err)]
pub(super) fn block_on_cancellable<F, T>(
    future: F,
    timeout: Duration,
    cancel: Option<Arc<AtomicBool>>,
) -> Result<T, CallFailure>
where
    F: std::future::Future<Output = Result<T, CallFailure>> + Send + 'static,
    T: Send + 'static,
{
    let handle = crate::project_scope::context::thread_spawn(move || {
        let runtime = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
            Ok(runtime) => runtime,
            Err(_) => return Err(CallFailure::unreachable(class::TRANSPORT_OTHER)),
        };
        // CVL-FR-16: the request is abandoned rather than waited on, so an
        // unanswering provider cannot leave a conversation waiting indefinitely.
        let result = runtime.block_on(async move {
            let call = tokio::time::timeout(timeout, future);
            let Some(cancel) = cancel else {
                return call
                    .await
                    .unwrap_or(Err(CallFailure::new(FAIL_TIMED_OUT, class::PROVIDER_TIMEOUT)));
            };
            tokio::pin!(call);
            loop {
                // AGC-FR-KXTB: dropping the call future drops its request.
                if cancel.load(Ordering::SeqCst) {
                    return Err(cancelled_call());
                }
                tokio::select! {
                    outcome = &mut call => {
                        return outcome.unwrap_or(Err(CallFailure::new(
                            FAIL_TIMED_OUT,
                            class::PROVIDER_TIMEOUT,
                        )));
                    }
                    _ = tokio::time::sleep(CANCEL_POLL) => {}
                }
            }
        });
        // CVL-FR-HQZD: work the call left behind, such as a name lookup that
        // hangs on a blocking thread of this runtime, is not waited on.
        runtime.shutdown_background();
        result
    });
    handle.join().unwrap_or(Err(CallFailure::unreachable(class::TRANSPORT_OTHER)))
}

/// The production seam: `rig` composes every request, and the provider decides
/// only which client carries it (CVL-FR-10).
pub struct RigCompletion;

impl CompletionSeam for RigCompletion {
    // Reason: `CallFailure` is the error of the whole completion seam; a box would change about 26 signatures.
    #[allow(clippy::result_large_err)]
    fn complete(
        &self,
        request: &AgentRequest,
        exchange: &[rig::completion::Message],
        endpoint: &AiApiCall,
        timeout: Duration,
    ) -> Result<ModelReply, CallFailure> {
        match endpoint.provider.as_str() {
            // AAP-FR-23 / CVL-FR-10: OpenRouter alone is reached through its own
            // SDK, because it is the provider whose interface this application
            // already depends on that client for.
            //
            // CVL-FR-30: this arm assembles from the `AgentRequest` itself rather
            // than from what `rig` produced, and the native entries reach the wire
            // in the same `tools` array the function definitions do.
            "openrouter" => carry_narrowing(request, endpoint, |request| {
                let built = openrouter_request(request, exchange, endpoint)?;
                live_text::stream::streamed_or_whole(endpoint, timeout, |sink, timeout| {
                    let (built, endpoint) = (built.clone(), endpoint.clone());
                    block_on_with_timeout(
                        async move { carry_openrouter(built, endpoint, sink).await },
                        timeout,
                    )
                })
            }),
            // CVL-FR-36: Anthropic too can refuse the entry of its search, where an
            // administrator turned the search off.
            "anthropic" => carry_narrowing(request, endpoint, |request| {
                let built = build_completion_request(request, exchange, endpoint);
                let marks = (!request.one_off).then(|| {
                    live_part::cache_marks(request, exchange, live_part::BlockText::Apart)
                });
                live_text::stream::streamed_or_whole(endpoint, timeout, |sink, timeout| {
                    let (built, endpoint) = (built.clone(), endpoint.clone());
                    let marks = marks.clone();
                    block_on_with_timeout(
                        async move { carry_anthropic(built, endpoint, marks, sink).await },
                        timeout,
                    )
                })
                .map(|reply| anthropic_search::read_searches(reply, exchange))
            }),
            // OpenAI, and a custom endpoint, which is an OpenAI-compatible one by
            // construction (AAP-FR-01).
            _ => {
                let built = build_completion_request(request, exchange, endpoint);
                live_text::stream::streamed_or_whole(endpoint, timeout, |sink, timeout| {
                    let (built, endpoint) = (built.clone(), endpoint.clone());
                    block_on_with_timeout(
                        async move { carry_openai(built, endpoint, sink).await },
                        timeout,
                    )
                })
            }
        }
    }
}

// Reason: `CallFailure` is the error of the whole completion seam; a box would change about 26 signatures.
#[allow(clippy::result_large_err)]
async fn carry_anthropic(
    request: rig::completion::CompletionRequest,
    endpoint: AiApiCall,
    marks: Option<live_part::CacheMarks>,
    sink: Option<live_text::stream::TextSink>,
) -> Result<ModelReply, CallFailure> {
    // AAP-FR-WMCX: the client is given the shared HTTP client, so it keeps no
    // trust setup of its own.
    let (http_client, tls_record) =
        crate::tls::rig_http_client().map_err(|_| CallFailure::unreachable(class::CONNECT))?;
    let client = rig::providers::anthropic::AnthropicConfig::new(
        endpoint.api_key.clone().unwrap_or_default(),
    )
    .with_base_url(&endpoint.base_url)
    // CVL-FR-TUBB: the marks that the framework can not place.
    .connect(cache_marking::CacheMarking::new(
        rig_reqwest::ReqwestClient::from(http_client),
        marks.clone().unwrap_or_default(),
    ));
    let mut model = anthropic_model(&client, &endpoint);
    let request = match marks {
        Some(_) => anthropic_request(request),
        None => {
            model.wire.static_prefix_cache_ttl = None;
            request
        }
    };
    rig_seam::run_or_stream(model, request, sink)
        .await
        .map_err(|failure| with_recorded_tls(failure, &tls_record))
}

/// CVL-FR-23: the request an Anthropic call carries, with caching asked for.
///
/// This provider caches only what it is told to cache, so it is told on every
/// call. The request's own retention rather than a breakpoint placed here,
/// because the breakpoint has to *move*: the exchange only grows (CVL-FR-12),
/// so what the next call presents again is the whole of what this one
/// presented, and the provider advancing its own breakpoint as the conversation
/// grows is exactly that rule expressed on its side.
///
/// The lifetime is the long one — one hour, which spans the wait between two
/// turns of a conversation as well as a whole loop. Asked for on Anthropic alone: a
/// retention option on another provider's request switches on the framework's
/// refusal of options a model cannot honour, and those providers cache a
/// repeated prefix of their own accord.
pub(super) fn anthropic_request(
    request: rig::completion::CompletionRequest,
) -> rig::completion::CompletionRequest {
    request.cache(rig::completion::CacheRetention::Long)
}

/// The Anthropic completion model a turn's calls are carried by.
///
/// CVL-FR-KXTQ: the output-token limit is set here on every model. `rig` knows
/// a default only for the model ids in its own catalog, and without a limit it
/// refuses the call before it sends a request.
///
/// CVL-FR-TUBB: the wire also marks the end of the tool definitions and of the
/// compiled prompt as a fixed place with the one-hour lifetime, so a later turn
/// reuses them whatever its messages are.
///
/// CVL-FR-HBNW: nothing here chooses thinking. The framework applies its own
/// default for the model, which is adaptive thinking where its catalog marks
/// the model for it.
///
/// Separated from [`carry_anthropic`] so what is asked for is readable without a
/// network call: a test asserts the model directly rather than inferring it
/// from a response.
pub(super) fn anthropic_model(
    client: &rig::providers::anthropic::Anthropic,
    endpoint: &AiApiCall,
) -> rig::Model<rig::providers::anthropic::Messages> {
    let mut model = client.completion(endpoint.model_id.clone().unwrap_or_default());
    model.wire = model
        .wire
        .with_default_max_tokens(ANTHROPIC_MAX_OUTPUT_TOKENS)
        .with_static_prefix_cache_ttl(rig::providers::anthropic::completion::CacheTtl::OneHour);
    model
}

/// CVL-FR-KXTQ: the output-token limit of every Anthropic call. All current
/// Anthropic models accept it.
pub(super) const ANTHROPIC_MAX_OUTPUT_TOKENS: u64 = 32_000;

/// CVL-FR-FHFM: the output-token limit of a Custom call whose provider sets no
/// max output tokens. Current Claude 5, GPT-5.6, GPT-6, and GPT-6.1 models
/// accept it.
pub(super) const CUSTOM_MAX_OUTPUT_TOKENS: u64 = 128_000;

/// Which conversation route the OpenAI-compatible adapter takes (CVL-FR-ZPGW).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum OpenAiRoute {
    /// No restriction: the adapter selects the route as it does for any
    /// unrestricted model, with the fallback behaviour it already has. This
    /// layer adds no preference.
    Unrestricted,
    /// Chat Completions only.
    ChatCompletions,
    /// Responses only.
    Responses,
}

/// What the OpenAI-compatible adapter is configured with for one call
/// (AAP-FR-ADPX), apart from the secret, which is handed to the client builder
/// alone and kept out of this value so it cannot be formatted by accident.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct OpenAiAdapterConfig {
    pub base_url: String,
    pub route: OpenAiRoute,
    /// CVL-FR-TQRD: whether a Responses reply gets the tolerances of the Custom
    /// gateway (`text.format` and `output_text` parts without text). Set for
    /// the Custom gateway alone.
    pub repair_replies: bool,
    /// CVL-FR-FHFM / CVL-FR-KXTQ: the output-token limit every call states.
    /// Set for the Custom gateway alone.
    pub max_output_tokens: Option<u64>,
}

/// AAP-FR-ADPX / CVL-FR-ZPGW: the adapter configuration an endpoint calls for.
///
/// The Custom gateway's root carries no `/v1`, which the framework's route paths
/// hang from, so it is added here. The model's `mode` restricts the route; a
/// missing mode leaves the adapter unrestricted. Every other provider reaches
/// the adapter exactly as before.
pub(super) fn openai_adapter_config(endpoint: &AiApiCall) -> OpenAiAdapterConfig {
    if endpoint.provider != "custom" {
        return OpenAiAdapterConfig {
            base_url: endpoint.base_url.clone(),
            route: OpenAiRoute::Unrestricted,
            repair_replies: false,
            max_output_tokens: None,
        };
    }
    OpenAiAdapterConfig {
        base_url: ai_api::custom_gateway::adapter_base_url(&endpoint.base_url),
        route: match endpoint.model_mode {
            Some(crate::ai_shared::ModelMode::Chat) => OpenAiRoute::ChatCompletions,
            Some(crate::ai_shared::ModelMode::Responses) => OpenAiRoute::Responses,
            None => OpenAiRoute::Unrestricted,
        },
        repair_replies: true,
        // CVL-FR-FHFM: the provider's max output tokens, else the default.
        max_output_tokens: Some(endpoint.max_output_tokens.unwrap_or(CUSTOM_MAX_OUTPUT_TOKENS)),
    }
}

/// CVL-FR-FHFM: the request an OpenAI-compatible call carries, with the limit
/// of its adapter configuration.
///
/// The framework writes the limit in the field of the route: `max_output_tokens`
/// on Responses, and `max_tokens` or `max_completion_tokens` on Chat
/// Completions, as the model id calls for. A configuration without a limit
/// leaves the request as it is.
pub(super) fn openai_request(
    request: rig::completion::CompletionRequest,
    config: &OpenAiAdapterConfig,
) -> rig::completion::CompletionRequest {
    match config.max_output_tokens {
        Some(limit) => request.max_tokens(limit),
        None => request,
    }
}

/// CVL-FR-23: nothing here marks anything for caching, and that is the whole of
/// this provider's implementation of it. An OpenAI-compatible endpoint caches a
/// repeated prefix of its own accord and offers no way to be told to, so it is
/// relied on to do it — the exchange growing only at its end (CVL-FR-12) is what
/// makes the prefix it matches on the whole of the previous call.
///
/// Carries `openai` and `custom` alike (CVL-FR-ZPGW): the secret is presented as
/// a bearer token by the client.
// Reason: `CallFailure` is the error of the whole completion seam; a box would change about 26 signatures.
#[allow(clippy::result_large_err)]
async fn carry_openai(
    request: rig::completion::CompletionRequest,
    endpoint: AiApiCall,
    sink: Option<live_text::stream::TextSink>,
) -> Result<ModelReply, CallFailure> {
    let config = openai_adapter_config(&endpoint);
    let request = openai_request(request, &config);
    // AAP-FR-WMCX: the client is given the shared HTTP client, so it keeps no
    // trust setup of its own.
    let (http_client, tls_record) =
        crate::tls::rig_http_client().map_err(|_| CallFailure::unreachable(class::CONNECT))?;
    // CVL-FR-TQRD: the Custom gateway's replies are repaired before `rig` reads
    // them. Every other provider's client passes its replies unchanged.
    let http_client = super::responses_repair::ResponsesRepair::new(
        rig_reqwest::ReqwestClient::from(http_client),
        config.repair_replies,
    );
    let repair = http_client.clone();
    let client =
        rig::providers::openai::OpenAIConfig::new(endpoint.api_key.clone().unwrap_or_default())
            .with_base_url(&config.base_url)
            .connect(http_client);
    let model_id = endpoint.model_id.clone().unwrap_or_default();
    // LVT-FR-TMRC: the repair reads whole replies alone.
    let of_responses = config.route != OpenAiRoute::ChatCompletions;
    let sink = sink.filter(|_| !(config.repair_replies && of_responses));
    let result = match config.route {
        // The client's own route is Responses, which is also the only route a
        // `responses` model permits, so one arm serves both.
        OpenAiRoute::Unrestricted | OpenAiRoute::Responses => {
            rig_seam::run_or_stream(client.responses(model_id), request, sink).await
        }
        OpenAiRoute::ChatCompletions => {
            rig_seam::run_or_stream(client.chat(model_id), request, sink).await
        }
    };
    result
        .map(|mut reply| {
            reply.reply_repairs = repair.repairs();
            reply
        })
        .map_err(|mut failure| {
            // A repaired reply the framework still refused is recorded too.
            failure.reply_repairs = repair.repairs();
            with_recorded_tls(failure, &tls_record)
        })
}

/// CVL-FR-36: make the call, and narrow the provider-native entries it carries
/// until the provider stops refusing them.
///
/// A provider refuses a whole request with a `400` when it cannot serve one of
/// the server tools that request offers, and it refuses it *before* the model
/// sees anything — so the graceful path of CVL-FR-32, where a provider's own
/// tool failure is material the model reads, never opens. One entry the model
/// never used is enough to cost a turn everything.
///
/// Which entries a model can be offered is not knowable in advance: the model
/// listing declares nothing about server tools, and two models whose declared
/// parameters are identical differ in what they will serve. So it is learned
/// from the refusal, and remembered for the model it was learned from, and the
/// narrowing keeps the entries whose capability the model has not refused.
///
/// The order is deliberate. `web_fetch` is dropped first because a provider that
/// serves neither will not serve it, and a provider that serves one serves
/// search: search alone leaves an agent able to reach the web, while fetch alone
/// leaves it able to read only pages whose address it already has.
// Reason: `CallFailure` is the error of the whole completion seam; a box would change about 26 signatures.
#[allow(clippy::result_large_err)]
fn carry_narrowing(
    request: &AgentRequest,
    endpoint: &AiApiCall,
    carry: impl Fn(&AgentRequest) -> Result<ModelReply, CallFailure>,
) -> Result<ModelReply, CallFailure> {
    let model = endpoint.model_id.clone().unwrap_or_default();
    let mut narrowed = request.clone();
    // What this model is already known to refuse, so a turn pays for the lesson
    // once rather than on every call.
    let mut dropped = native_entries_refused_by(&model).min(narrowed.native_tools.len());

    loop {
        narrowed.native_tools =
            request.native_tools[..request.native_tools.len() - dropped].to_vec();
        let carried = carry(&narrowed);
        let refused = carried.as_ref().is_err_and(refuses_a_server_tool);
        // Nothing left to give up, so the refusal is the answer. A 400 that
        // outlives every entry was never about them.
        if !refused || narrowed.native_tools.is_empty() {
            return carried.map(|mut reply| {
                reply.native_entries_dropped = dropped;
                reply
            });
        }
        dropped += 1;
        remember_native_entries_refused(&model, dropped);
    }
}
