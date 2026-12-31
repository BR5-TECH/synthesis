//! One model call, repeated under the schedule of CVL-FR-17 .. CVL-FR-21.
//!
//! A recoverable failure is retried and nothing about the retry reaches a
//! surface (CVL-FR-20); an unrecoverable one ends the turn at the first
//! attempt.

use super::*;

/// One logical model call: the retry budget, the whole-turn deadline, the
/// call's ordinal in the turn, and whether the loop's bound falls on it
/// (CVL-FR-13, CVL-FR-19).
#[derive(Clone, Copy)]
pub(super) struct ModelCall {
    pub(super) policy: RetryPolicy,
    pub(super) deadline: std::time::Instant,
    /// CVL-FR-OOOL: the time after the deadline in which the call can still give the answer.
    pub(super) closing: Duration,
    /// CVL-FR-NMGL: an earlier reply of the turn waits, so an empty one is not repeated.
    pub(super) answer_waits: bool,
    pub(super) model_calls: usize,
    pub(super) at_bound: bool,
    /// CVL-FR-CMKS: at the bound, a contributing call of the reply still runs.
    pub(super) may_contribute: bool,
    /// CVL-FR-ZLSM: the call is the compaction call that comes before the
    /// invocation `model_calls`, so its usage record has an identity of its
    /// own (CVL-FR-CSLX).
    pub(super) compaction: bool,
    /// CVL-FR-KPOY: the turn is bound to an open speech when the call begins.
    pub(super) speech_open: bool,
    /// CVL-FR-QJLU: the call is the compaction call of a recovery, so its usage
    /// record has an identity apart from a compaction before the same
    /// invocation (CVL-FR-WQZD).
    pub(super) recovery: bool,
}

/// CVL-FR-17 / CVL-FR-19: one **logical** `complete` invocation, made as up to
/// three physical attempts under its own deadline and its own retry budget.
///
/// The exchange is passed by reference and never rebuilt, which is the whole of
/// CVL-FR-20: a retry is the same turn making the same request, so no tool is
/// dispatched a second time, no side effect is duplicated, no comment is
/// appended, no session is re-begun, and the input is not reassembled. Nothing
/// here reaches a surface either — the turn stays `running` throughout and emits
/// no event — so a turn that answered on its third attempt and one that answered
/// on its first are indistinguishable to whoever dispatched them.
pub(super) fn complete_with_retries<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    turns: &TurnRegistry,
    plan: &TurnPlan,
    endpoint: &AiApiCall,
    request: &AgentRequest,
    exchange: &[rig::completion::Message],
    call: ModelCall,
) -> Result<ModelReply, TurnEnd> {
    let ModelCall {
        policy,
        deadline,
        closing,
        answer_waits,
        model_calls,
        at_bound,
        may_contribute,
        compaction,
        speech_open,
        recovery,
    } = call;
    let model_label = endpoint.model_id.as_deref().unwrap_or("<provider default>");
    // CVL-FR-MOTF: the hashes of what this invocation presents. A compaction
    // call presents another request, so it has no record.
    let prefix = (!compaction).then(|| CallPrefix::of(request, exchange));
    for attempt in 1..=policy.max_attempts {
        check_cancelled(plan)?;
        // CVL-FR-SZDM: a steering message the turn took restarts the deadline,
        // so each attempt reads the deadline as it stands now.
        let remaining = (turns.deadline_of(&plan.turn_id, deadline) + closing)
            .saturating_duration_since(std::time::Instant::now());
        if remaining.is_zero() {
            log_turn_out_of_time(app, turns, plan, model_calls);
            return Err(TurnEnd::TimedOut);
        }
        // CVL-FR-17: five minutes, or the time remaining under the whole-turn
        // deadline, whichever is less — so no per-call deadline ever outlives
        // the turn it belongs to and no expiry is ambiguous about which bound it
        // was.
        // RAC-FR-KBVW: one run of a remote agent has the time that remains.
        let call_timeout = match plan.remote {
            Some(_) => remaining,
            None => remaining.min(policy.call_timeout),
        };
        let physical = plan.physical_calls.fetch_add(1, Ordering::SeqCst) + 1;
        // AGC-FR-YQMD: the turn has reached the model from here on, whatever
        // this attempt returns and whatever terminates the turn afterwards.
        turns.mark_reached_model(&plan.turn_id);

        // The external calls this module makes, so each is reported on both
        // sides: a model that is still thinking looks exactly like one that will
        // never answer until the second record lands.
        logging::log_info(
            app,
            turns.buffer(),
            &[Domain::Ai, Domain::Remote],
            "calling model",
            log_fields! {
                "turnId" => &plan.turn_id,
                "agent" => &plan.agent.nickname,
                "agentId" => &plan.agent.id,
                "provider" => &endpoint.provider,
                "model" => model_label,
                "modelCall" => model_calls,
                // CVL-FR-CSLX: a compaction call has the ordinal of the call it
                // comes before, so this field tells the two apart.
                "compaction" => compaction,
                "attempt" => attempt,
                "maxAttempts" => policy.max_attempts,
                "physicalCalls" => physical,
                "promptChars" => request.instructions.chars().count(),
                "inputChars" => request.input.iter().map(|s| s.body.chars().count()).sum::<usize>(),
                "exchangeMessages" => exchange.len(),
                "tools" => request.tools.len(),
                // CVL-FR-30: how many provider-native entries this request
                // carries, which is what says whether the provider was offered
                // the web on this call. A count and never anything a model
                // composed (CVL-FR-26).
                "nativeTools" => request.native_tools.len(),
                // CVL-FR-34: which of them, by entry type. Fixed text compiled
                // into the binary (TLC-FR-22), so naming it carries nothing of
                // the project, of the author, or of the conversation — and a
                // reader can tell a turn offered the web from one offered only
                // the search half of it.
                "nativeToolTypes" => request.native_tools
                    .iter()
                    .map(|tool| tool.tool_type.as_str())
                    .collect::<Vec<_>>()
                    .join(","),
                "timeoutMs" => call_timeout.as_millis() as u64,
            },
        );
        let started = std::time::Instant::now();
        // LVT-FR-ZHLL: a compaction is no answer, and the turn holds or discards these.
        let shows = !compaction && !speech_open && !answer_is_discarded(plan);
        let sink = plan.live.begin_call(shows);
        // AGC-FR-KXTB: the call ends when the turn is cancelled.
        // Reason: `CallFailure` is the error of the whole completion seam; a box would change about 26 signatures.
        #[allow(clippy::result_large_err)]
        let outcome = with_call_cancel(&plan.cancelled, || {
            live_text::stream::with_text_sink(sink, || match &plan.remote {
                Some(remote) => {
                    remote.complete(app, &plan.roots.store, request, exchange, call_timeout)
                }
                None => turns.seam.complete(request, exchange, endpoint, call_timeout),
            })
        })
        .map(|mut reply| {
            plan.live.end_call();
            // CVL-FR-VSSU: the markers go before anything reads the reply,
            // so a reply that held markers alone is empty (CVL-FR-POAR).
            let removed = strip_reply_citation_markers(&mut reply);
            topic_reply::take_reply_topic(&mut reply);
            if removed > 0 {
                // CVL-FR-POAR: how many characters, and nothing of the text.
                logging::log_debug(
                    app,
                    turns.buffer(),
                    &[Domain::Ai, Domain::Backend],
                    "removed citation markers from model reply",
                    log_fields! {
                        "turnId" => &plan.turn_id,
                        "agent" => &plan.agent.nickname,
                        "agentId" => &plan.agent.id,
                        "provider" => &endpoint.provider,
                        "model" => model_label,
                        "modelCall" => model_calls,
                        "attempt" => attempt,
                        "markerCharsRemoved" => removed,
                    },
                );
            }
            reply
        });
        // AGC-FR-KXTB: a call that the cancel abandoned is no failure of the
        // provider, so it gets no failure record.
        if matches!(&outcome, Err(failure) if failure.class == class::CANCELLED) {
            logging::log_info(
                app,
                turns.buffer(),
                &[Domain::Ai, Domain::Backend],
                "model call abandoned: the turn was cancelled",
                log_fields! {
                    "turnId" => &plan.turn_id,
                    "agent" => &plan.agent.nickname,
                    "agentId" => &plan.agent.id,
                    "provider" => &endpoint.provider,
                    "model" => model_label,
                    "modelCall" => model_calls,
                    "attempt" => attempt,
                    "durationMs" => started.elapsed().as_millis() as u64,
                },
            );
            return Err(TurnEnd::Cancelled);
        }
        // CVL-FR-MOTF, CVL-FR-XTMG: one record for the first attempt of each
        // invocation, with what the provider reported of its cache.
        if attempt == 1 {
            if let Some(prefix) = &prefix {
                emit_call_prefix(
                    app,
                    turns.buffer(),
                    plan,
                    endpoint,
                    model_calls,
                    prefix,
                    outcome.as_ref().ok(),
                );
            }
        }
        // CVL-FR-XBMT: every answered attempt, a compaction call included,
        // reports the model the response names.
        if let Ok(reply) = &outcome {
            report_served_model(app, turns, plan, endpoint, reply.response_model.as_deref());
        }
        // CVL-FR-TQRD: a reply the Custom gateway repair changed. Recorded for
        // every answered attempt, usable or not, and also when the framework
        // still refused the repaired reply, so a gateway that keeps returning
        // `"text": {}` or parts without text is visible in the log. The
        // provider, the model and what was repaired, never any part of the
        // reply.
        let repairs = match &outcome {
            Ok(reply) => reply.reply_repairs,
            Err(failure) => failure.reply_repairs,
        };
        if repairs.any() {
            logging::log_warn(
                app,
                turns.buffer(),
                &[Domain::Ai, Domain::Remote],
                "provider reply was repaired before it was read",
                log_fields! {
                    "turnId" => &plan.turn_id,
                    "agent" => &plan.agent.nickname,
                    "provider" => &endpoint.provider,
                    "model" => model_label,
                    "modelCall" => model_calls,
                    "attempt" => attempt,
                    "textFormat" => repairs.text_format,
                    "nullTextParts" => repairs.null_text_parts,
                },
            );
        }
        // CVL-FR-KPOY: a reply that holds back for an open speech. It is not
        // `empty_reply`, and the loop holds it (CVL-FR-NEXN).
        let placeholder = outcome.as_ref().is_ok_and(|reply| {
            speech_open && !at_bound && !compaction && is_placeholder(reply, &request.tools)
        });
        // CVL-FR-KYBE, CVL-FR-NUOY: the answer of a turn whose plan card takes
        // no closing comment is discarded, so it may be empty and needs no
        // spoken part.
        let discarded = !compaction
            && outcome
                .as_ref()
                .is_ok_and(|reply| reply.tool_calls.is_empty() && answer_is_discarded(plan));
        // CVL-FR-CMKS: a contributing call runs at the bound too, so such a reply
        // needs no text there and no spoken part.
        let at_bound =
            at_bound && !(may_contribute && outcome.as_ref().is_ok_and(holds_contribution));
        // CVL-FR-NOHO: an answer the provider wrote and billed, with no spoken part.
        // DLG-FR-APWG: a sub-agent's reply is read by no one aloud.
        let no_spoken_part = !placeholder
            && !discarded
            && plan.sub_agent.is_none()
            // RAC-FR-OHNI: a remote agent is not asked again for one.
            && plan.remote.is_none()
            && outcome.as_ref().is_ok_and(|reply| {
                reply_is_usable(reply, at_bound, &request.tools)
                    && reply_is_final(
                        reply,
                        at_bound,
                        compaction,
                        turns.has_steering(&plan.turn_id),
                    )
                    && crate::comments::spoken_part(&reply.text).is_none()
            });
        let failure = match outcome {
            Ok(reply)
                if placeholder
                    || discarded
                    || (!no_spoken_part && reply_is_usable(&reply, at_bound, &request.tools)) =>
            {
                count_answered_call(
                    app,
                    plan,
                    model_calls,
                    attempt as u32,
                    (compaction, recovery),
                    &reply,
                );
                // CVL-FR-OPTI: the context figures of this answered call, for
                // every target kind. A compaction call reports none.
                // A remote agent has no context window that this side knows.
                if !compaction && plan.remote.is_none() {
                    report_context(
                        app,
                        plan,
                        endpoint.context_size,
                        reply.prompt_tokens,
                        split_of_call(request, exchange),
                    );
                }
                logging::log_info(
                    app,
                    turns.buffer(),
                    &[Domain::Ai, Domain::Remote],
                    "model answered",
                    log_fields! {
                        "turnId" => &plan.turn_id,
                        "agent" => &plan.agent.nickname,
                        "provider" => &endpoint.provider,
                        "model" => model_label,
                        "modelCall" => model_calls,
                        // CVL-FR-CSLX: a compaction call has the ordinal of the call it
                        // comes before, so this field tells the two apart.
                        "compaction" => compaction,
                        "attempt" => attempt,
                        "durationMs" => started.elapsed().as_millis() as u64,
                        // The size of the reply and the number of tools it asked
                        // for, never the reply itself and never an argument: the
                        // prose is about to become a comment anyone can read, and
                        // an argument was composed by a model out of the
                        // conversation it is having (CVL-FR-26).
                        "replyChars" => reply.text.chars().count(),
                        "toolCalls" => reply.tool_calls.len(),
                        // CVL-FR-KPOY: the loop holds this reply for the speech.
                        "speechPlaceholder" => placeholder,
                        // CVL-FR-28 / CVL-FR-40: which upstream the provider
                        // routed this call to, and what the call presented. The
                        // two together are what says whether the caching of
                        // CVL-FR-23 is landing on a provider that reports no
                        // cached and uncached split of its own. An upstream the
                        // provider did not name is named as not reported rather
                        // than guessed at. The name of a service, never anything
                        // the model composed (CVL-FR-26).
                        "servedUpstream" => reply.served_by.as_deref().unwrap_or("not reported"),
                        "promptTokens" => reported(reply.prompt_tokens),
                        // CVL-FR-28: the rest of what the provider counted for
                        // this call, its own identifiers for the response and
                        // the request, the model it says answered, and why the
                        // reply ended. Counts and identifiers, never content
                        // (CVL-FR-26); what the provider did not give is named
                        // as not reported rather than guessed at.
                        "outputTokens" => reported(reply.output_tokens),
                        "cacheWriteTokens" => reported(reply.cache_write_tokens),
                        "reasoningTokens" => reported(reply.reasoning_tokens),
                        "responseId" => bounded_identifier(reply.response_id.as_deref()),
                        "providerRequestId" => bounded_identifier(reply.provider_request_id.as_deref()),
                        "responseModel" => bounded_identifier(reply.response_model.as_deref()),
                        "finishReason" => bounded_identifier(reply.finish_reason.as_deref()),
                        // CVL-FR-31 / TLC-FR-26: how much the provider ran for
                        // itself while carrying this call. Counts alone — no
                        // query, no address, and no part of what came back
                        // (WST-FR-14, WFT-FR-14). Each call is recorded on its
                        // own beside this (CVL-FR-34).
                        "nativeToolCalls" => reply.native_calls.len(),
                        // CVL-FR-36: how many entries this call had to give up
                        // before the provider would carry it. Non-zero says the
                        // agent reached the web with less than it was offered.
                        "nativeEntriesDropped" => reply.native_entries_dropped,
                        "nativeToolCallsRequested" => reply.native_usage.and_then(|usage| usage.requested),
                        "nativeToolCallsExecuted" => reply.native_usage.and_then(|usage| usage.executed),
                        "nativeWebSearches" => reply.native_usage.and_then(|usage| usage.web_searches),
                    },
                );
                return Ok(reply);
            }
            // CVL-FR-13: neither usable prose nor a tool request. A completion
            // outcome rather than a transport one, and recoverable on exactly
            // the same terms.
            Ok(rejected) => {
                // CVL-FR-34: the provider still ran whatever it ran, and this
                // is the reply that says so. It is *recorded* and not
                // *reported*: the turn is discarding it, so no surface should
                // ever show a call from it as activity — but a turn that spent
                // three attempts on a provider that searched and then said
                // nothing would otherwise leave no evidence that a search
                // happened at all, which is the one case these records exist
                // for.
                log_native_calls(app, turns, plan, endpoint, model_calls, &rejected);
                if no_spoken_part {
                    count_answered_call(
                        app,
                        plan,
                        model_calls,
                        attempt as u32,
                        (compaction, recovery),
                        &rejected,
                    );
                    // CVL-FR-NOHO: the size of the reply, and never its text.
                    logging::log_warn(
                        app,
                        turns.buffer(),
                        &[Domain::Ai, Domain::Backend],
                        "agent reply has no spoken part",
                        log_fields! {
                            "turnId" => &plan.turn_id,
                            "agent" => &plan.agent.nickname,
                            "agentId" => &plan.agent.id,
                            "provider" => &endpoint.provider,
                            "model" => model_label,
                            "modelCall" => model_calls,
                            "attempt" => attempt,
                            "replyChars" => rejected.text.chars().count(),
                        },
                    );
                }
                // CVL-FR-28 / CVL-FR-UALC: why the reply held nothing to
                // deliver, as far as the provider said — a refusal or filtered
                // content ends with its own reason — and the provider's own
                // identifiers for it. Identifiers and a reason, never content.
                // A reply with no spoken part did hold text, and has its own
                // record above.
                if !no_spoken_part {
                    logging::log_warn(
                        app,
                        turns.buffer(),
                        &[Domain::Ai, Domain::Backend],
                        "model reply held nothing to deliver",
                        log_fields! {
                            "turnId" => &plan.turn_id,
                            "agent" => &plan.agent.nickname,
                            "provider" => &endpoint.provider,
                            "model" => model_label,
                            "modelCall" => model_calls,
                            "attempt" => attempt,
                            "finishReason" => bounded_identifier(rejected.finish_reason.as_deref()),
                            "responseId" => bounded_identifier(rejected.response_id.as_deref()),
                            "providerRequestId" => bounded_identifier(rejected.provider_request_id.as_deref()),
                        },
                    );
                }
                if rejected.tool_calls.is_empty() {
                    if let Some(tool) = tool_written_as_prose(&rejected.text, &request.tools) {
                        // CVL-FR-UJXD: the tool it meant, and never the text.
                        logging::log_warn(
                            app,
                            turns.buffer(),
                            &[Domain::Ai, Domain::Backend],
                            "agent wrote a tool call as prose",
                            log_fields! {
                                "turnId" => &plan.turn_id,
                                "agent" => &plan.agent.nickname,
                                "agentId" => &plan.agent.id,
                                "provider" => &endpoint.provider,
                                "model" => model_label,
                                "modelCall" => model_calls,
                                "attempt" => attempt,
                                "tool" => tool,
                            },
                        );
                    }
                }
                if ended_at_output_limit(&rejected) && rejected.text.trim().is_empty() {
                    // CVL-FR-RLOV: the same budget is spent the same way again.
                    CallFailure::new(FAIL_OUTPUT_LIMIT, class::OUTPUT_LIMIT)
                } else {
                    CallFailure::new(FAIL_EMPTY_REPLY, class::EMPTY_REPLY)
                }
            }
            Err(failure) => failure,
        };

        // CVL-FR-19: no retry begins after the whole-turn deadline, after
        // cancellation, or after the conversation is resolved. Each is read
        // *before* the delay is planned, so a record never promises a retry that
        // will not be made.
        // CVL-FR-ZFMU: the same exchange is refused again for its size, so a
        // context overflow spends no further attempt.
        let overflow = overflow::is_context_overflow(&failure);
        // CVL-FR-NMGL: the kept reply is the answer in place of the empty one. It is not
        // while a message of the author waits.
        let answered = answer_waits
            && failure.failure == FAIL_EMPTY_REPLY
            && !turns.has_steering(&plan.turn_id);
        // CVL-FR-UONV: nor does an image refusal.
        let image_refusal = is_image_refusal(&failure, exchange);
        let budget_left = attempt < policy.max_attempts && !overflow && !image_refusal && !answered;
        let time_left = !(turns.deadline_of(&plan.turn_id, deadline) + closing)
            .saturating_duration_since(std::time::Instant::now())
            .is_zero();
        let cancelled = plan.cancelled.load(Ordering::SeqCst);
        // AGC-FR-19: a resolution is what stops a conversation taking further
        // contributions, so a turn whose thread was resolved while it was
        // failing has nowhere to deliver whatever a retry produced.
        let resolved = failure.repeatable()
            && budget_left
            && time_left
            && !cancelled
            && resolved_during_turn(plan);
        let will_retry =
            failure.repeatable() && budget_left && time_left && !cancelled && !resolved;
        let planned = if will_retry {
            backoff_delay(&policy, attempt + 1, turns.jitter.as_ref())
        } else {
            Duration::ZERO
        };

        // CVL-FR-28: one record per failed physical attempt, carrying the
        // correlation fields every record of this turn carries plus what is
        // particular to the attempt. `WARN` while a retry is still to come — the
        // application is recovering — and `ERROR` once it is not.
        logging::log(
            app,
            turns.buffer(),
            // CVL-FR-HFRL: a failed compaction call does not end the turn, so it
            // is a `WARN` too.
            if will_retry || compaction {
                logging::LogLevel::Warn
            } else {
                logging::LogLevel::Error
            },
            // CVL-FR-28: `ai` and `backend` together, as every record a turn
            // emits carries — and `remote` besides, because an attempt at
            // reaching a provider is exactly what that domain is for. A reader
            // filtering on `backend` gets the attempts as well as the terminal
            // record that summarises them, which is the whole point of
            // correlating them by turn id.
            &[Domain::Ai, Domain::Backend, Domain::Remote],
            "model call failed",
            log_fields! {
                "turnId" => &plan.turn_id,
                "agent" => &plan.agent.nickname,
                "agentId" => &plan.agent.id,
                "provider" => &endpoint.provider,
                "model" => model_label,
                "modelCall" => model_calls,
                // CVL-FR-CSLX: a compaction call has the ordinal of the call it
                // comes before, so this field tells the two apart.
                "compaction" => compaction,
                "attempt" => attempt,
                "maxAttempts" => policy.max_attempts,
                // CVL-FR-21: the normalized class, and — where the provider
                // answered — the status it chose. The HTTP client's error text
                // is not carried: it can echo the request it made, headers
                // included. The provider's own message is carried only as
                // `providerMessage` below, from a structured error alone.
                "failure" => failure.failure,
                "failureClass" => failure.class,
                "status" => failure.status,
                // CVL-FR-21: the host and the cause of a refused certificate,
                // and nothing else of the request.
                "tlsHost" => failure.tls.as_ref().map(|t| t.host.as_str()),
                "tlsCause" => failure.tls.as_ref().map(|t| t.cause.as_str()),
                // CVL-FR-35: the provider's own error code and its own id for
                // the request that failed, where it answered with a structured
                // error. Neither is anything it echoed back of what was sent,
                // and the id is what takes a refusal to the provider's own
                // record of it instead of to a reproduction attempt.
                "providerCode" => failure.provider_code.as_deref(),
                "providerRequestId" => failure.provider_request_id.as_deref(),
                // CVL-FR-35: why the provider refused, in its own words, from a
                // structured error alone.
                // RAC-FR-JHXA: the message of a remote agent is its content.
                "providerMessage" => failure.provider_message.as_deref()
                    .filter(|_| failure.failure != FAIL_REMOTE_FAILED),
                "retrying" => will_retry,
                // CVL-FR-19: the delay actually chosen, so a schedule is read
                // back from the log rather than inferred.
                "plannedBackoffMs" => if will_retry { Some(planned.as_millis() as u64) } else { None },
                "durationMs" => started.elapsed().as_millis() as u64,
            },
        );

        if !will_retry {
            if cancelled {
                return Err(TurnEnd::Cancelled);
            }
            if !time_left {
                log_turn_out_of_time(app, turns, plan, model_calls);
                return Err(TurnEnd::TimedOut);
            }
            if resolved {
                return Err(TurnEnd::Failed(FAIL_DISCUSSION_RESOLVED));
            }
            if let Some(tls) = failure.tls {
                return Err(TurnEnd::TlsUntrusted(tls));
            }
            // CVL-FR-PFNV: a context overflow of a turn's own invocation is
            // flagged, so the loop can recover (CVL-FR-QJLU). A compaction call
            // has nothing to recover with.
            if !compaction && overflow {
                plan.overflowed.store(true, Ordering::SeqCst);
            }
            // CVL-FR-UONV: so is an image refusal.
            if !compaction && image_refusal {
                plan.image_refusal.store(failure.status.unwrap_or_default(), Ordering::SeqCst);
            }
            // AGC-FR-MPWR: the provider's own message, which the turn carries
            // where it ends on this refusal.
            if carries_message(failure.failure) {
                *plan.refused_message.lock().unwrap_or_else(|e| e.into_inner()) =
                    failure.provider_message.clone();
            }
            return Err(TurnEnd::Failed(failure.failure));
        }

        // CVL-FR-19: the wait counts against the whole-turn deadline and is
        // cancellable where it stands.
        wait_before_retry(app, turns, plan, planned, (deadline, closing), model_calls)?;

        // CVL-FR-19: no retry *begins* after the conversation is resolved — and
        // a resolution set while the wait was running is the case the check
        // above could not have seen. Read once here rather than inside the wait:
        // the wait is sliced for cancellation, which is a flag in memory, and a
        // resolution is a read of the conversation's log that has no business on
        // that loop.
        if resolved_during_turn(plan) {
            logging::log_info(
                app,
                turns.buffer(),
                &[Domain::Ai, Domain::Backend],
                "a retry was abandoned: the conversation was resolved",
                log_fields! {
                    "turnId" => &plan.turn_id,
                    "agent" => &plan.agent.nickname,
                    "discussionId" => plan.origin.discussion_id(),
                    "attempt" => attempt,
                },
            );
            return Err(TurnEnd::Failed(FAIL_DISCUSSION_RESOLVED));
        }
    }
    // Unreachable: the loop returns on every path of its last iteration, the
    // attempt budget being spent there by construction.
    Err(TurnEnd::Failed(FAIL_UNREACHABLE))
}

/// CVL-FR-RLOV: the fixed line after the text of a reply that the output-token
/// limit cut.
pub(super) const OUTPUT_LIMIT_LINE: &str = "[This reply was cut at the output limit of the model.]";

/// CVL-FR-RLOV: whether the provider ended the reply at the output-token limit.
pub(super) fn ended_at_output_limit(reply: &ModelReply) -> bool {
    reply.finish_reason.as_deref() == Some("length")
}

/// CVL-FR-RLOV: the text a final reply delivers. A reply that the output-token
/// limit cut gets [`OUTPUT_LIMIT_LINE`] after a blank line and a `WARN` record
/// of its size alone. The pages that a reply cites stand after its text.
pub(super) fn final_text<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    turns: &TurnRegistry,
    plan: &TurnPlan,
    reply: ModelReply,
) -> String {
    let reply = ModelReply { text: anthropic_search::text_with_sources(&reply), ..reply };
    if !ended_at_output_limit(&reply) || reply.text.trim().is_empty() {
        return reply.text;
    }
    logging::log_warn(
        app,
        turns.buffer(),
        &[Domain::Ai, Domain::Backend],
        "agent reply cut at the output limit",
        log_fields! {
            "turnId" => &plan.turn_id,
            "agent" => &plan.agent.nickname,
            "agentId" => &plan.agent.id,
            "provider" => &plan.provider,
            "model" => &plan.agent.model_id,
            "replyChars" => reply.text.chars().count(),
            "outputTokens" => reported(reply.output_tokens),
        },
    );
    format!("{}\n\n{OUTPUT_LIMIT_LINE}", reply.text.trim_end())
}

/// CVL-FR-19: sleep out a planned backoff, abandoning it the moment the turn is
/// cancelled or the whole-turn deadline passes.
///
/// Sliced rather than slept in one go so a cancellation lands promptly: the wait
/// is short, but an author who pressed Cancel should not watch a card think for
/// a further second.
fn wait_before_retry<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    turns: &TurnRegistry,
    plan: &TurnPlan,
    planned: Duration,
    (deadline, closing): (std::time::Instant, Duration),
    model_calls: usize,
) -> Result<(), TurnEnd> {
    const SLICE: Duration = Duration::from_millis(20);
    let until = std::time::Instant::now() + planned;
    loop {
        check_cancelled(plan)?;
        let now = std::time::Instant::now();
        // CVL-FR-SZDM: the deadline as it stands now.
        let deadline = turns.deadline_of(&plan.turn_id, deadline) + closing;
        if now >= deadline {
            log_turn_out_of_time(app, turns, plan, model_calls);
            return Err(TurnEnd::TimedOut);
        }
        if now >= until {
            return Ok(());
        }
        std::thread::sleep(SLICE.min(until - now).min(deadline - now));
    }
}

/// CVL-FR-28, CVL-FR-WQZD: what one answered call cost, counted on the reply that
/// the loop kept and on a reply with no spoken part, which the provider also
/// billed (CVL-FR-NOHO). A failed attempt was never answered and an empty reply
/// was billed for nothing, so neither passes here: counting them would report a
/// turn as having paid for input it was not charged for.
pub(super) fn count_answered_call<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    plan: &TurnPlan,
    model_calls: usize,
    attempt: u32,
    compaction: (bool, bool),
    reply: &ModelReply,
) where
    tauri::AppHandle<R>: crate::logging::LogSink + Clone + Send + 'static,
{
    if let Some(tokens) = reply.input_tokens {
        plan.cached_input_tokens.fetch_add(tokens.cached, Ordering::SeqCst);
        plan.uncached_input_tokens.fetch_add(tokens.uncached, Ordering::SeqCst);
        plan.tokens_reported.store(true, Ordering::SeqCst);
    }
    plan.work.add_call(
        reply.prompt_tokens.unwrap_or(0),
        reply.input_tokens.map_or(0, |tokens| tokens.cached),
        reply.output_tokens.unwrap_or(0),
        reply.reported_money,
    );
    // CMS-FR-HBDL. A sub-agent answers in no comment, and an advisor counts for its own turn.
    if let (Some(input), None) = (reply.prompt_tokens, &plan.sub_agent) {
        let usage = comments::AnswerUsage {
            input,
            cached_input: reply.input_tokens.map_or(0, |tokens| tokens.cached),
            output: reply.output_tokens.unwrap_or(0),
        };
        comments::add_turn_usage(plan.origin.discussion_id(), &plan.author, &plan.turn_id, usage);
    }
    // CVL-FR-WQZD / AGC-FR-BVNT: the record this answered round reported leaves
    // the loop here, once per distinct record. A successful retry reports its
    // own record, which is a distinct reliable record of the same logical
    // invocation rather than a second turn.
    record_refinement_usage(app, plan, model_calls, attempt, compaction, reply);
}

/// The model's own reply, back in the exchange so the next call sees what it
/// said and what it asked for (CVL-FR-12).
///
/// A provider matches a result to the call it answers by the call's id, so the
/// calls have to go back exactly as they arrived; dropping them and sending only
/// the results would leave every result unattached.
///
/// CVL-FR-ETAH: the reply goes back as the framework returned it — its thinking
/// and the provider's own identifiers included — so the next round presents it
/// to the provider unchanged. A reply whose client returned no such turn is
/// rebuilt from its text and its calls.
pub(super) fn assistant_message(reply: &ModelReply) -> rig::completion::Message {
    use rig::completion::message::{AssistantContent, AssistantMessage};
    if let Some(turn) = &reply.turn {
        return rig::completion::Message::Assistant(turn.clone());
    }
    let mut parts = Vec::new();
    if !reply.text.is_empty() {
        parts.push(AssistantContent::text(&reply.text));
    }
    for call in &reply.tool_calls {
        parts.push(AssistantContent::ToolCall(call.clone()));
    }
    // Only called where the reply asked for at least one tool, so `parts` is
    // never empty; the fallback keeps `rig`'s non-empty rule without a panic if
    // that ever stops being true.
    if parts.is_empty() {
        parts.push(AssistantContent::text(&reply.text));
    }
    rig::completion::Message::Assistant(AssistantMessage::new(parts))
}

/// CVL-FR-28: an identifier or a reason the provider gave, or `not reported`
/// where it gave none. Bounded, because a provider chooses its length.
fn bounded_identifier(value: Option<&str>) -> String {
    match value {
        Some(value) => truncated(value, IDENTIFIER_LIMIT),
        None => "not reported".to_string(),
    }
}

/// The most characters of a provider's identifier or reason a record keeps.
pub(super) const IDENTIFIER_LIMIT: usize = 120;

/// CVL-FR-28: a count the provider gave, or `not reported` where it gave none.
fn reported(tokens: Option<u64>) -> String {
    tokens.map(|tokens| tokens.to_string()).unwrap_or_else(|| "not reported".to_string())
}
