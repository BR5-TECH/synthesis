//! The body of a turn: the rounds, the bound, and how a turn ends.
//!
//! One pass of the tool loop per round, under the whole-turn deadline of
//! CVL-FR-16, up to the round bound of CVL-FR-13.

use super::*;
use crate::project_scope::ProjectStores;

pub(super) enum TurnEnd {
    Cancelled,
    /// A defect in this module rather than anything the call did.
    ///
    /// Reported as `unreachable`, the failure vocabulary of AGC-FR-15 having no
    /// word for it — every value there names something an author could correct.
    /// Offered **no** retry all the same: CVL-FR-18's recoverable three are the
    /// failures where repeating the same call could plausibly succeed, and a
    /// deterministic fault repeats deterministically. Offering one would invite
    /// the author to press Retry against a defect until they gave up.
    Panicked,
    /// CVL-FR-16: the **whole-turn** deadline expired.
    ///
    /// Held apart from `Failed(FAIL_TIMED_OUT)` although the two report the same
    /// value, because they differ in the one thing the author can act on: the
    /// per-call deadline of CVL-FR-17 is recoverable and this is not (CVL-FR-18).
    /// A turn whose budget is spent by definition is not one repeating the call
    /// would help, and deriving that from the failure string alone is exactly the
    /// mistake the two spellings invite.
    TimedOut,
    Failed(&'static str),
    /// AGC-FR-RWPT: the provider's certificate was refused. Recoverable, and
    /// carries the host and the cause the turn reports.
    TlsUntrusted(crate::tls::TlsFailure),
    /// CVL-FR-15: the turn asked the author something and ended on it.
    ///
    /// Not a failure and not a delivery: the conversation gained the agent's
    /// question, which is this turn's one contribution (AGC-FR-01), and the
    /// answer will be a turn of its own (AGC-FR-29). It carries no thread
    /// because the tool announced the one it posted into itself — the loop's own
    /// announcement is for an answer this turn now never delivers.
    Asked,
    /// CVL-FR-CKMJ, AGC-FR-JWMZ: the turn showed a surface that asks nothing,
    /// such as a report. Nobody waits, so the turn ends `delivered`.
    Shown,
    /// CVL-FR-15: the turn proposed a change and ended on it — to a task's
    /// prompt, or to a prompt artifact the project holds, whichever its origin
    /// kind gave it the tool for (CVL-FR-08).
    ///
    /// The same terminal state as [`TurnEnd::Asked`] and told apart from it only
    /// so the record the turn ends with says which of its two contributions it
    /// made. What the agent is owed differs — an answer there, a decision here —
    /// but not how the wait is held: both release everything and survive as a
    /// registration alone (AGC-FR-28).
    Proposed,
    /// CVL-FR-15: the turn recorded a **question set** against its discussion
    /// and ended on it (ADQ-FR-FQPA).
    ///
    /// The same terminal state as the two above, and told apart from them
    /// because what it left behind is unlike either: no comment was appended at
    /// all (ADQ-FR-DHZK), so this is the one `awaiting_reply` carrying no
    /// ordinary conversation contribution (AGC-FR-VRHM). The durable pending set
    /// is the whole of the user-facing question state the turn leaves.
    AskedQuestions,
    /// AGC-FR-GNMP: an advisor turn returned its advice to its group. Terminal
    /// and `delivered`, and no comment was appended.
    Advised,
}

/// CVL-FR-15: whether a tool ends the turn on its call — a posted question, a
/// recorded question set, a proposal, a new task, a prompt change, an export
/// request, or a change action request. The artifact origins' proposal tool is
/// never attached with the two task tools (CVL-FR-08). `propose_plan_changes`
/// is not among them: it posts the plan card of the turn, and the turn goes on
/// (CVL-FR-FCWM, CVL-FR-KYBE).
pub(super) fn ends_turn(name: &str) -> bool {
    [
        crate::tools::ask_user_comment::NAME,
        crate::tools::ask_discussion_questions::NAME,
        crate::tools::propose_task_changes::NAME,
        crate::tools::propose_new_task::NAME,
        crate::tools::propose_prompt_changes::NAME,
        crate::tools::propose_diagram_changes::NAME,
        crate::tools::propose_change_edits::NAME,
        crate::tools::propose_new_change::NAME,
        crate::tools::request_document_export::NAME,
        crate::tools::show_surface::NAME,
        crate::tools::request_change_action::NAME,
        crate::tools::factory_tools::PROPOSE_QUEUE_CHANGE,
        crate::tools::factory_tools::PROPOSE_RUN_START,
        crate::tools::factory_tools::PROPOSE_FOCUS,
        crate::tools::factory_tools::SHOW_DECISIONS,
    ]
    .contains(&name)
}

/// Returns the thread the answer landed in, so the caller can announce it
/// (CMS-FR-51). A turn that fails or is cancelled returns no thread, because it
/// appended nothing there is anything to announce about (AGC-FR-18).
pub(super) fn run_turn_body<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    store: &GlobalSettingsStore,
    ai: &AiApiIntegrations,
    turns: &TurnRegistry,
    plan: &TurnPlan,
) -> Result<comments::Discussion, TurnEnd> {
    // DLG-FR-VAXG: a sub-agent waits for a slot of the delegation and not for
    // one of AGC-FR-25, which its waiting parent gave up.
    let (_slot, _sub_agent_slot, limit_ends) = match &plan.sub_agent {
        Some(task) => {
            let (slot, ends) = task.start_work(app, store, &plan.project_key, &plan.cancelled)?;
            (None, Some(slot), Some(ends))
        }
        None => (Some(wait_for_call_slot(app, turns, plan)?), None, None),
    };

    // AGC-FR-14: the provider the project resolved to at dispatch, with the
    // agent's own model and reasoning. The provider's stored model and
    // reasoning selections are never used for an agent.
    // AAP-FR-VKMX: the worktree holds the project-local store, which keeps
    // the image check of a Custom model.
    let endpoint = ai_api::resolve_ai_api_endpoint(
        store,
        ai,
        Some(&plan.roots.worktree),
        &plan.provider,
        &plan.agent.model_id,
        plan.agent.reasoning.clone(),
    )
    .map_err(|e| {
        let failure = classify_endpoint_error(&e);
        // The turn's own failure vocabulary collapses several refusals into
        // `agent_unavailable`, so the record carries `crate::ai_api`'s typed
        // reason as well — the distinction between a provider that was never
        // verified, a model it no longer serves, and a keychain that would not
        // open is the whole of what the author has to correct. Every one of
        // those values is a constant of that module and none is a payload
        // (AGC-FR-26).
        logging::log_warn(
            app,
            turns.buffer(),
            &[Domain::Ai],
            "ai endpoint did not resolve",
            log_fields! {
                "turnId" => &plan.turn_id,
                "provider" => &plan.provider,
                "model" => &plan.agent.model_id,
                "reason" => &e,
                "failure" => failure,
            },
        );
        TurnEnd::Failed(failure)
    })?;
    // The endpoint a call is about to be made against: everything but the key,
    // which exists here only for the duration of the call and is reported as a
    // presence and nothing more (AGC-FR-26 / AAP-FR-07).
    logging::log_debug(
        app,
        turns.buffer(),
        &[Domain::Ai, Domain::Remote],
        "ai endpoint resolved",
        log_fields! {
            "turnId" => &plan.turn_id,
            "agent" => &plan.agent.nickname,
            "provider" => &endpoint.provider,
            "baseUrl" => crate::ai_shared::loggable_base_url(&endpoint.base_url),
            "model" => endpoint.model_id.as_deref().unwrap_or("<provider default>"),
            "reasoning" => reasoning_label(endpoint.reasoning.as_ref()),
            // AAP-FR-RTMZ: the route metadata of the model, `both` where it has none.
            "mode" => endpoint.model_mode.map(|m| m.label()).unwrap_or("both"),
            "keyPresent" => endpoint.api_key.is_some(),
        },
    );

    check_cancelled(plan)?;
    // CVL-FR-IDBZ: with no tools, no model call is made.
    plan.tool_server.connect(app, turns, &plan.turn_id)?;

    // AGC-FR-36: whether a turn may carry image content is decided **here**,
    // before the request is constructed, from the resolved endpoint's own
    // capability (AGC-FR-14, per `AAP-ai-api-integrations.md` AAP-FR-35) — and
    // it is **all or nothing for the turn**. A turn whose endpoint accepts image
    // content carries every image its material holds; one whose endpoint does
    // not carries none of them. A capability the provider declares nothing about
    // counts as absent, so the fallback is what an unknown endpoint gets.
    let image_count = request_image_count(&plan.request);
    let carries_images = image_count > 0;
    let with_images = carries_images && endpoint.accepts_image_input;
    // VIM-FR-JJOB, DIM-FR-DXSM: the tools of the turn read it.
    plan.images.set_accepts(endpoint.accepts_image_input);
    // AGC-FR-37: recorded on the turn from the moment the decision is taken, so
    // every payload the turn appears in from here on carries it.
    let images_omitted = carries_images && !endpoint.accepts_image_input;
    turns.note_images_omitted(&plan.turn_id, images_omitted);
    if carries_images {
        // The count and the decision, and nothing of the pictures themselves:
        // no filename, no media type beyond the count, and above all no payload
        // (AGC-FR-40, CVL-FR-26).
        logging::log_info(
            app,
            turns.buffer(),
            &[Domain::Ai],
            if images_omitted {
                "agent turn sending image metadata in place of its images"
            } else {
                "agent turn carrying image content"
            },
            log_fields! {
                "turnId" => &plan.turn_id,
                "provider" => &endpoint.provider,
                "model" => endpoint.model_id.as_deref().unwrap_or("<provider default>"),
                "images" => image_count,
                "acceptsImageInput" => endpoint.accepts_image_input,
            },
        );
    }

    // CVL-FR-16: one deadline for the whole turn — every model call, every tool
    // call, and the waiting between them. Applied per call it would let a turn
    // that keeps reaching for tools run without limit while no single call ever
    // exceeded it.
    // CVL-FR-PDXK: the bounds are read before the turn and bound it whole, so a
    // provider or a project that raised its turn timeout raises this turn's.
    let mut bounds = turns.bounds_for_turn(app, endpoint.turn_timeout_ms);
    // DLG-FR-GIZG: the time limit of the task bounds a sub-agent turn. It counts from
    // the start of the work, so the turn never outlives the clock of the record.
    if let Some(ends) = limit_ends {
        bounds.timeout = ends.saturating_duration_since(std::time::Instant::now());
    }
    // AGC-FR-URXV: the deadline starts here, once the turn holds its slot, and
    // the turn record carries it. CVL-FR-SZDM: a steering message restarts it,
    // so every read below takes it as it stands now.
    let started_deadline = turns.start_deadline(app, &plan.turn_id, bounds.timeout);
    let deadline_now = || turns.deadline_of(&plan.turn_id, started_deadline);
    // CVL-FR-12: the exchange opens with the input as its single first message
    // and grows by one entry per reply and one per tool result. CVL-FR-20: a
    // retry presents this exchange byte-for-byte as it stands — nothing
    // downstream inspects a provider, strips a part, downgrades a request, or
    // repairs one, so a request refused for any reason is never re-issued with
    // fewer of its images or with some of them turned into text (CVL-FR-38).
    let mut conversation = compaction::Conversation {
        compacted: None,
        exchange: opening_exchange(&plan.request, with_images),
        with_images,
        stamps: Vec::new(),
        replayable: true,
    };
    let mut model_calls = 0usize;
    // CVL-FR-LQDM: a turn recovers from a context overflow at most once.
    let mut recovered = false;
    let mut corrections = diagram_corrections::DiagramCorrections::default();
    // CVL-FR-OOOL: whether a tool result of this turn stands in the exchange.
    let mut gathered = false;

    let answer = loop {
        // AGC-FR-YLJW: an idle speech ends here too, so a turn that it
        // registered stops at its next round.
        expire_idle_speeches(app);
        check_cancelled(plan)?;
        // AGC-FR-HVQD: a turn that freed its slot for a call of the advisors tool
        // takes a slot again before its next model call.
        if turns.ensure_slot(&plan.turn_id) {
            check_cancelled(plan)?;
        }
        // CVL-FR-EZKC / CVL-FR-YNOE: the steering messages the turn took go into
        // the exchange before the next call. Before the last call under the
        // logical bound, the turn first stops taking more.
        let closing = closing_time(bounds.timeout, gathered);
        let is_over = || deadline_now() <= std::time::Instant::now();
        let last_call = model_calls + 1 >= plan.max_model_calls || (gathered && is_over());
        if append_steering(app, turns, plan, &mut conversation, last_call) > 0 {
            corrections.forget();
        }
        let deadline = deadline_now();
        if (deadline + closing).saturating_duration_since(std::time::Instant::now()).is_zero() {
            log_turn_out_of_time(app, turns, plan, model_calls);
            // CVL-FR-PFIN: a reply that waits for its correction is the answer.
            match corrections.answer_for(turns, plan, &TurnEnd::TimedOut) {
                Some(kept) => break final_text(app, turns, plan, kept),
                None => return Err(TurnEnd::TimedOut),
            }
        }

        // CVL-FR-LCXM .. CVL-FR-HFRL: a turn whose next call is over its
        // budget compacts its older history first. Never between two attempts
        // of one invocation, so a retry still presents its exchange unchanged.
        let compacted = compaction::compact_if_over_budget(
            app,
            turns,
            plan,
            &endpoint,
            &mut conversation,
            ModelCall {
                policy: bounds.retry,
                deadline,
                closing,
                answer_waits: false,
                model_calls: model_calls + 1,
                at_bound: false,
                compaction: true,
                speech_open: false,
                recovery: false,
            },
        );
        if let Err(end) = compacted {
            // CVL-FR-PFIN.
            match corrections.answer_for(turns, plan, &end) {
                Some(kept) => break final_text(app, turns, plan, kept),
                None => return Err(end),
            }
        }

        // CVL-FR-FSAY: the last invocation under the bound is told so, after the
        // steering messages and after any compaction, so the line stays in the
        // exchange that call carries.
        // CVL-FR-YLCI: so is the one of a turn whose time is over.
        let time_over = gathered && is_over();
        if model_calls + 1 == plan.max_model_calls {
            conversation.exchange.push(rig::completion::Message::user(LAST_CALL_LINE));
        } else if time_over {
            conversation.exchange.push(rig::completion::Message::user(TIME_OVER_LINE));
            log_closing(app, turns, plan, model_calls, closing);
        }

        model_calls += 1;
        plan.model_calls.store(model_calls, Ordering::SeqCst);
        // CVL-FR-13: whether this is the invocation the logical bound falls on,
        // which is what decides whether a reply asking for tools carries usable
        // content. At the bound those calls are never dispatched, so prose is
        // the whole of what such a reply could still contribute.
        let at_bound = model_calls >= plan.max_model_calls || time_over;
        // CVL-FR-KPOY, CVL-FR-WHEY: a call below the bound, made while the turn
        // is bound to an open speech, can return a placeholder.
        let speech_open = !at_bound && turns.bound_to_open_speech(&plan.turn_id);
        let model_call = ModelCall {
            policy: bounds.retry,
            deadline,
            closing,
            answer_waits: corrections.answer_waits(),
            model_calls,
            at_bound,
            compaction: false,
            speech_open,
            recovery: false,
        };
        let outcome = complete_with_retries(
            app,
            turns,
            plan,
            &endpoint,
            conversation.request(plan),
            &conversation.exchange,
            model_call,
        );
        // CVL-FR-QJLU / CVL-FR-LQDM: a context overflow is recovered one time
        // in a turn. The recovery changes the exchange, so it is no retry of
        // CVL-FR-20, and the call it makes is one further physical attempt.
        let overflowed = plan.overflowed.swap(false, Ordering::SeqCst);
        let outcome = match outcome {
            Err(TurnEnd::Failed(failure)) if overflowed && !recovered => {
                recovered = true;
                conversation.replayable = false;
                match overflow::recover(app, turns, plan, &endpoint, &mut conversation, model_call)
                {
                    Ok(true) => {
                        let once = RetryPolicy { max_attempts: 1, ..model_call.policy };
                        let outcome = complete_with_retries(
                            app,
                            turns,
                            plan,
                            &endpoint,
                            conversation.request(plan),
                            &conversation.exchange,
                            ModelCall { policy: once, ..model_call },
                        );
                        plan.overflowed.store(false, Ordering::SeqCst);
                        outcome
                    }
                    Ok(false) => Err(TurnEnd::Failed(failure)),
                    Err(end) => Err(end),
                }
            }
            outcome => outcome,
        };
        let reply = match outcome {
            Ok(reply) => reply,
            // CVL-FR-PFIN: a correction that fails does not cost the answer.
            Err(end) => match corrections.answer_for(turns, plan, &end) {
                Some(kept) => break final_text(app, turns, plan, kept),
                None => return Err(end),
            },
        };

        // TPL-FR-WSFI: the next comment of this turn takes the topic of the reply.
        topic_reply::keep_for_comment(plan, &reply);

        // CVL-FR-31: what the provider ran for itself is reported and recorded
        // here, and goes no further. It was carried out inside the call that has
        // just returned, and the model composed this reply with every result of
        // it already read — so there is nothing to dispatch, nothing to append,
        // and no round of the loop is owed to it.
        report_native_calls(app, turns, plan, &endpoint, model_calls, &reply);

        // CVL-FR-12: a reply that asks for no tool ends the loop and its prose
        // is the answer, whether or not the provider searched or fetched on its
        // way to composing it.
        // CVL-FR-KPOY: a placeholder is held and never delivered.
        if speech_open && is_placeholder(&reply, &conversation.request(plan).tools) {
            hold_placeholder(app, turns, plan, &mut conversation, &reply, model_calls)?;
            continue;
        }

        // CVL-FR-KMMA: the provider goes on with its search in the next call.
        if reply.paused && !at_bound {
            conversation.exchange.push(assistant_message(&reply));
            gathered = true;
            continue;
        }

        if reply.tool_calls.is_empty() {
            // CVL-FR-SZKK: a turn bound to an open speech holds the reply until
            // it takes a steering message or the speech ends. CVL-FR-WHEY: the
            // reply of the last call under the bound is not held.
            let held = !at_bound
                && !turns.has_steering(&plan.turn_id)
                && turns.wait_for_speech(app, &plan.turn_id, HoldUntil::AnyMessage);
            // AGC-FR-NFYK: a speech with no comment cancels the turn it
            // registered, and its output goes with it.
            if held {
                check_cancelled(plan)?;
            }
            // CVL-FR-XXKL: a steering message waits, so the reply answers a
            // question the author has since changed. The loop keeps the reply
            // in the exchange and calls again with the message.
            // CVL-FR-AEJO: a held reply whose wait ended with no steering
            // message to append is delivered as it stands.
            if !at_bound && turns.has_steering(&plan.turn_id) {
                logging::log_debug(
                    app,
                    turns.buffer(),
                    &[Domain::Ai, Domain::Backend],
                    "agent reply set aside for a steering message",
                    log_fields! {
                        "turnId" => &plan.turn_id,
                        "agent" => &plan.agent.nickname,
                        "agentId" => &plan.agent.id,
                        "provider" => &plan.provider,
                        "model" => &plan.agent.model_id,
                        "modelCalls" => model_calls,
                        "replyChars" => reply.text.chars().count(),
                        "held" => held,
                    },
                );
                conversation.exchange.push(assistant_message(&reply));
                continue;
            }
            // CVL-FR-KGDP: a diagram that does not draw goes back to the agent.
            let can_call = !at_bound && !is_over();
            if corrections.set_aside(app, turns, plan, &mut conversation, &reply, can_call) {
                continue;
            }
            // CVL-FR-RLOV: a reply cut at the output limit says so.
            break final_text(app, turns, plan, reply);
        }

        // CVL-FR-13: at the bound the turn delivers whatever prose this reply
        // carried and dispatches no tool it asked for, so an agent that spent
        // its budget searching still contributes what it had concluded.
        if at_bound {
            logging::log_warn(
                app,
                turns.buffer(),
                &[Domain::Ai],
                "agent turn reached its model-call bound",
                log_fields! {
                    "turnId" => &plan.turn_id,
                    "agent" => &plan.agent.nickname,
                    "modelCalls" => model_calls,
                    "undispatchedToolCalls" => reply.tool_calls.len(),
                    "replyChars" => reply.text.chars().count(),
                },
            );
            break anthropic_search::text_with_sources(&reply);
        }

        conversation.exchange.push(assistant_message(&reply));
        corrections.keep_beside(&reply);
        gathered = true;
        // CVL-FR-OOOL: a reply that arrives after the bound starts no new work.
        let closing = closing_time(bounds.timeout, gathered);

        // CVL-FR-33: every call this reply asked for is reported begun here —
        // in the order the reply asked for them and before any of their results
        // is appended — so calls made in one round carry an order of their own
        // rather than arriving as a set, and the status a card reads is the one
        // the agent turned to last (CTA-FR-IWOJ).
        let mut activity = ToolActivity::begin(app, turns, &plan.turn_id, &reply.tool_calls);
        plan.live.tool_calls(&reply.tool_calls);

        // CVL-FR-15: a reply asking for either turn-ending tool ends the turn on
        // that call. Whichever comes first is dispatched first — before anything
        // else the reply asked for — because if it lands, every other call in the
        // reply is left undispatched: their results would be read by nobody, this
        // turn being over, and an agent that has asked something or offered
        // something has said its piece.
        //
        // A reply asking for *both* is this same case rather than a new one: the
        // first is dispatched and the second falls to the one-at-a-time result
        // below, a turn having one contribution and not two (AGC-FR-01).
        //
        // A call that *refused* ends nothing. The loop falls through, the rest
        // of the reply is dispatched as usual, and the refusal goes back to the
        // model like any other (CVL-FR-14) — which also keeps the exchange
        // well-formed, every tool call in it answered by a result before the
        // next model call carries it.
        let synthesis_needs_text = needs_synthesis_text(plan, &reply.text);
        // CVL-FR-WJKS: after the turn posted its plan card, a call that would
        // end the turn is refused, and the loop goes on. CVL-FR-LQDW: an edit of
        // a document is not.
        let card_posted = plan.plan_card.has_card();
        let names: Vec<&str> = reply.tool_calls.iter().map(|c| c.function.name.as_str()).collect();
        let ending_first =
            plan_card::ending_first(&names, card_posted).filter(|_| !synthesis_needs_text);
        // CVL-FR-LQDW: then no call of this reply ends the turn, so that the turn
        // has no contribution beside its plan card.
        let plan_went_first = !card_posted && ending_first.is_none();
        if let Some(index) = ending_first {
            // CVL-FR-33: a call abandoned by cancellation is reported finished
            // like any other, so the turn holds none of this round's calls
            // active once the loop has stopped working on them.
            if let Err(end) = check_cancelled(plan) {
                activity.finish_all(app, turns, &plan.turn_id);
                return Err(end);
            }
            let call = &reply.tool_calls[index];
            let remaining =
                (deadline_now() + closing).saturating_duration_since(std::time::Instant::now());
            // AGC-FR-YBJC: a comment this call appends saves it as done.
            turns.set_dispatching(&plan.turn_id, activity.ids.get(index).cloned().flatten());
            let (result, outcome) = dispatch_tool(app, turns, plan, call, remaining);
            turns.set_dispatching(&plan.turn_id, None);
            activity.finish(app, turns, &plan.turn_id, index, outcome);
            // Read from the result rather than inferred from the call's name:
            // the name says what the model asked for, and only the result says
            // whether it actually went out (CVL-FR-15).
            let ended = plan.tool_server.ended().then(|| end_of(&call.function.name, &result));
            if let Some((end, message)) = ended {
                logging::log_info(
                    app,
                    turns.buffer(),
                    &[Domain::Ai],
                    message,
                    log_fields! {
                        "turnId" => &plan.turn_id,
                        "agent" => &plan.agent.nickname,
                        "originKind" => plan.origin.kind().as_str(),
                        "discussionId" => plan.origin.discussion_id(),
                        "modelCalls" => model_calls,
                        // What was left on the table, so a reader can tell this
                        // turn from one that ended on its first move. Never the
                        // question or the proposed text, which are about to be a
                        // comment and a candidate anyone can read, and never an
                        // argument (CVL-FR-26).
                        "undispatchedToolCalls" => reply.tool_calls.len() - 1,
                        "discardedReplyChars" => reply.text.chars().count(),
                    },
                );
                // CVL-FR-33: the turn ends on this call, so every other call the
                // reply asked for is abandoned — reported finished rather than
                // left active behind a turn that has stopped working on them.
                activity.finish_all(app, turns, &plan.turn_id);
                // AGC-FR-WZUL: a synthesis turn still posts its Synthesis.
                post_synthesis_after_contribution(app, turns, plan, &reply.text);
                let ending = CaptureEnd::Contribution {
                    calls: &reply.tool_calls,
                    ending: index,
                    result: &result,
                };
                capture_exchange(app, turns.buffer(), plan, &conversation, ending);
                return Err(end);
            }
            // CVL-FR-EKHH: every result carries the id of its call, unchanged,
            // and the name of the tool. The Responses route matches a result to
            // its call by `call_id`, which is that id.
            result_cap::push_tool_result(
                app,
                turns,
                plan,
                endpoint.context_size,
                &mut conversation,
                call,
                result,
            );
        }

        for (index, call) in reply.tool_calls.iter().enumerate() {
            // Already dispatched above, and its result already in the exchange.
            if Some(index) == ending_first {
                continue;
            }
            // Reached only where the ending call above *refused*, since one that
            // landed ended the turn. A second is never carried out: were it
            // dispatched here it would land, and the loop — already past its
            // check — would carry on to answer as well, leaving one turn with
            // two contributions (AGC-FR-01). The model is told so rather than
            // left with an unanswered call. This is also what a reply asking for
            // one of each reaches, the first having been dispatched above.
            let edits = plan_card::edits_document(&call.function.name);
            let refusal = if card_posted && ends_turn(&call.function.name) && !edits {
                Some(CARD_POSTED_ASK_IN_REPLY)
            } else if synthesis_needs_text && ends_turn(&call.function.name) {
                // AGC-FR-WZUL: the call waits for the text of the Synthesis.
                Some(SYNTHESIS_NEEDS_TEXT)
            } else if plan_went_first && ends_turn(&call.function.name) {
                Some(PLAN_FIRST)
            } else if is_over() && !runs_in_closing_time(&call.function.name) {
                // CVL-FR-OOOL
                Some(TIME_OVER_NOT_RUN)
            } else {
                one_at_a_time(&call.function.name)
            };
            if let Some(message) = refusal {
                result_cap::push_tool_result(
                    app,
                    turns,
                    plan,
                    endpoint.context_size,
                    &mut conversation,
                    call,
                    message.to_string(),
                );
                // CVL-FR-33: a refusal is a result produced, so the call leaves
                // the active list exactly as a successful one does.
                activity.finish(app, turns, &plan.turn_id, index, ToolCallState::Failed);
                continue;
            }
            // CVL-FR-25: cancellation reaches the loop wherever it stands, and a
            // result that arrives afterwards is discarded rather than appended.
            if let Err(end) = check_cancelled(plan) {
                activity.finish_all(app, turns, &plan.turn_id);
                return Err(end);
            }
            // CVL-FR-OOOL: a call that gives the answer has the closing time too.
            let extra = match runs_in_closing_time(&call.function.name) {
                true => closing,
                false => Duration::ZERO,
            };
            let remaining =
                (deadline_now() + extra).saturating_duration_since(std::time::Instant::now());
            // AGC-FR-YBJC: a comment this call appends saves it as done.
            turns.set_dispatching(&plan.turn_id, activity.ids.get(index).cloned().flatten());
            let (result, outcome) = dispatch_tool(app, turns, plan, call, remaining);
            turns.set_dispatching(&plan.turn_id, None);
            activity.finish(app, turns, &plan.turn_id, index, outcome);
            result_cap::push_tool_result(
                app,
                turns,
                plan,
                endpoint.context_size,
                &mut conversation,
                call,
                result,
            );
        }
        // Every call of this round has been reported finished by now; this is
        // the backstop that keeps that true whatever is added above.
        activity.finish_all(app, turns, &plan.turn_id);
        viewed_images::append(&plan.images, &mut conversation.exchange);
    };

    // CVL-FR-KYBE: a turn that posted its plan card ends on it. Its answer is
    // a closing comment or is discarded, and an empty answer is no failure.
    if plan.plan_card.has_card() {
        capture_exchange(app, turns.buffer(), plan, &conversation, CaptureEnd::Card);
        return end_with_card(app, turns, plan, answer, model_calls);
    }

    // AGC-FR-15 / CVL-FR-13: a model that answered with nothing at all — whether
    // it simply had nothing to say or spent its last call asking for tools it
    // will not get — leaves nothing to deliver, and a conversation gains a line
    // only when an agent actually answered (AGC-FR-18).
    //
    // A backstop rather than the path that ordinarily reports it: emptiness is
    // decided inside the invocation, where it is retried three times before the
    // turn is failed for it (CVL-FR-19), so every reply reaching here already
    // carried usable content for the position it broke the loop at. This stands
    // because the invariant is worth asserting rather than assuming — a future
    // break out of the loop that forgot it would otherwise append an empty
    // comment to somebody's conversation.
    if answer.trim().is_empty() {
        logging::log_warn(
            app,
            turns.buffer(),
            &[Domain::Ai],
            "model answered with no text",
            log_fields! {
                "turnId" => &plan.turn_id,
                "agent" => &plan.agent.nickname,
                "modelCalls" => model_calls,
                "physicalCalls" => plan.physical_calls.load(Ordering::SeqCst),
                "failure" => FAIL_EMPTY_REPLY,
            },
        );
        return Err(TurnEnd::Failed(FAIL_EMPTY_REPLY));
    }

    // DLG-FR-APWG: a sub-agent's reply is its result, and never a comment.
    if let Some(task) = &plan.sub_agent {
        task.keep_answer(&answer);
        return Err(TurnEnd::Advised);
    }

    // AGC-FR-20: a cancellation that arrived while the model was answering
    // contributes nothing. The claim is what makes that a decision rather than a
    // race: past it, no cancellation can terminate this turn, so the state the
    // author is shown always agrees with what is in the thread.
    if !turns.begin_delivery(&plan.turn_id) {
        logging::log_debug(
            app,
            turns.buffer(),
            &[Domain::Ai],
            "agent answer discarded: the turn was cancelled",
            log_fields! { "turnId" => &plan.turn_id },
        );
        return Err(TurnEnd::Cancelled);
    }

    // AGC-FR-16: the reply is appended through the agent write path, stamped
    // with an agent participant carrying the agent's id, its nickname as the
    // handle, and the model that produced the answer. The result is a comment
    // the fold, the rail, and the Comments panel read exactly as a human's.
    //
    // AGC-FR-19: a conversation resolved at any moment while the turn was in
    // flight takes nothing from it, also where the author reopened it since. The
    // append path refuses only a conversation resolved *now*, so the resolution
    // that came and went is checked here and refused on the same terms.
    // AGC-FR-GNMP: an advisor's reply is advice for its Meta turn. It is never a
    // comment, so nothing is appended and the turn ends delivered.
    if role_of(plan) == Some(GroupRole::Advisor) {
        record_advice(plan, &answer);
        return Err(TurnEnd::Advised);
    }
    let delivered = if resolved_during_turn(plan) {
        Err(comments::ERR_DISCUSSION_RESOLVED.to_string())
    } else {
        let kept = (role_of(plan) == Some(GroupRole::Participant)).then(|| answer.clone());
        // AGC-FR-WNQE: the tool list of this turn goes in the append of the answer.
        let content = comments::AnswerContent {
            body: answer,
            attachments: reply_attachments(plan),
            tool_calls: saved_tool_calls(&turns.tool_calls_of(&plan.turn_id)),
        };
        let appended = deliver_with(plan.roots.borrowed(), &plan.origin, &plan.author, content);
        // AGC-FR-CZCU: the group keeps what the member said, for the synthesis.
        if let (Ok(_), Some(reply)) = (&appended, kept) {
            record_reply(plan, &reply);
        }
        // ERP-FR-FEAD: the delivered exchange is kept for the next turns.
        if let Some(id) = appended.as_ref().ok().and_then(|d| answer_comment_of(d, &plan.agent.id))
        {
            capture_exchange(app, turns.buffer(), plan, &conversation, CaptureEnd::Answer(id));
        }
        appended
    };
    delivered.map_err(|e| {
        let failure = if e == comments::ERR_DISCUSSION_RESOLVED {
            // AGC-FR-19: resolved while the turn was in flight.
            FAIL_DISCUSSION_RESOLVED
        } else {
            FAIL_CONTEXT_UNAVAILABLE
        };
        // The most expensive failure there is: the model answered, the tokens
        // were spent, and the conversation gained nothing (AGC-FR-18). Without
        // this record the turn reads as though it never got that far.
        logging::log_error(
            app,
            turns.buffer(),
            &[Domain::Ai],
            "agent answer could not be appended",
            log_fields! {
                "turnId" => &plan.turn_id,
                "originKind" => plan.origin.kind().as_str(),
                "discussionId" => plan.origin.discussion_id(),
                "reason" => &e,
                "failure" => failure,
            },
        );
        TurnEnd::Failed(failure)
    })
}

/// AGC-FR-25: take a call slot, and report the turn as running.
fn wait_for_call_slot<'a, R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    turns: &'a TurnRegistry,
    plan: &TurnPlan,
) -> Result<slots::TurnSlot<'a>, TurnEnd> {
    // AGC-FR-25: a slot, not a refusal. The turn is already `running` and
    // already reported by the time this waits. Recorded because the wait is
    // otherwise indistinguishable from a slow model: a turn that sat behind
    // three others explains a latency the provider had nothing to do with.
    if turns.permits_available() == 0 {
        logging::log_debug(
            app,
            turns.buffer(),
            &[Domain::Ai],
            "agent turn waiting for a call slot",
            log_fields! { "turnId" => &plan.turn_id, "concurrency" => turns.concurrency() },
        );
    }
    let slot = turns.take_slot(&plan.turn_id);
    check_cancelled(plan)?;

    // AGC-FR-24: the turn holds a slot, so it is running and is reported. The
    // operation names the discussion it belongs to (PRG-FR-KXQW), so the status
    // bar reveals the conversation through `revealDiscussion`.
    report_turn_running(app, turns, plan);

    // AGC-FR-12: a turn for which neither `artifact` nor `discussion_history`
    // could be produced fails `context_unavailable` and contributes nothing.
    if !has_material(&plan.request.input) {
        logging::log_warn(
            app,
            turns.buffer(),
            &[Domain::Ai],
            "agent turn has no material to send",
            log_fields! {
                "turnId" => &plan.turn_id,
                "originKind" => plan.origin.kind().as_str(),
                "discussionId" => plan.origin.discussion_id(),
            },
        );
        return Err(TurnEnd::Failed(FAIL_CONTEXT_UNAVAILABLE));
    }
    Ok(slot)
}

/// CVL-FR-16: the whole-turn deadline expired. One record, wherever the loop
/// noticed.
pub(super) fn log_turn_out_of_time<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    turns: &TurnRegistry,
    plan: &TurnPlan,
    model_calls: usize,
) {
    logging::log_error(
        app,
        turns.buffer(),
        &[Domain::Ai, Domain::Remote],
        "agent turn ran out of time",
        log_fields! {
            "turnId" => &plan.turn_id,
            "agent" => &plan.agent.nickname,
            "modelCalls" => model_calls,
            "physicalCalls" => plan.physical_calls.load(Ordering::SeqCst),
            "failure" => FAIL_TIMED_OUT,
            // CVL-FR-18: the whole-turn deadline, which is never repeated. The
            // spelling it shares with the per-call one is exactly why the record
            // says which it was.
            "deadline" => "whole_turn",
        },
    );
}

/// CVL-FR-13 / CVL-FR-18: whether a reply supplies anything the turn can use.
///
/// An empty reply is a completion outcome that supplies neither usable prose nor
/// a tool request. At the logical bound a tool request is not usable either —
/// CVL-FR-13 dispatches none of them there — so prose is the whole of what such
/// a reply could still contribute, which is what makes the bound's own
/// `empty_reply` the same outcome as any other rather than a special case.
///
/// CVL-FR-UJXD: a reply that asks for no tool and whose whole text is a tool
/// call written as prose supplies no usable prose either, so it is retried as
/// the same logical call rather than delivered as raw JSON.
pub(super) fn reply_is_usable(
    reply: &ModelReply,
    at_bound: bool,
    tools: &[rig::completion::ToolDefinition],
) -> bool {
    // CVL-FR-KMMA.
    if reply.paused && !at_bound {
        return true;
    }
    if reply.tool_calls.is_empty() && tool_written_as_prose(&reply.text, tools).is_some() {
        return false;
    }
    !reply.text.trim().is_empty() || (!reply.tool_calls.is_empty() && !at_bound)
    // CVL-FR-31: provider-native calls do not make a reply usable. The provider
    // ran them inside this same call and gave their results to the model before
    // it composed this reply, so a reply that searched and then said nothing has
    // said nothing — there is no round that follows in which it would say what
    // it made of the result, and calling again with an unchanged exchange would
    // only ask the same question twice.
}

/// CVL-FR-NEXN, CVL-FR-JJRH, CVL-FR-APIT: hold a placeholder until the turn
/// takes a comment, the speech ends, or the turn is cancelled. The loop never
/// delivers it. A placeholder with text goes into the exchange, and one with
/// empty text adds nothing. A hold that ends with no steering message to
/// append adds the withdrawn line, so the next call answers the comment that
/// addressed the turn.
fn hold_placeholder<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    turns: &TurnRegistry,
    plan: &TurnPlan,
    conversation: &mut compaction::Conversation,
    reply: &ModelReply,
    model_calls: usize,
) -> Result<(), TurnEnd> {
    let held = turns.wait_for_speech(app, &plan.turn_id, HoldUntil::FinalMessage);
    // AGC-FR-NFYK: a speech with no comment cancels the turn it registered,
    // and its output goes with it.
    check_cancelled(plan)?;
    if !reply.text.trim().is_empty() {
        conversation.exchange.push(assistant_message(reply));
    }
    let withdrawn = !turns.has_steering(&plan.turn_id);
    if withdrawn {
        conversation.exchange.push(rig::completion::Message::user(SPEECH_WITHDRAWN_LINE));
    }
    logging::log_debug(
        app,
        turns.buffer(),
        &[Domain::Ai, Domain::Backend],
        "agent placeholder set aside for a speech",
        log_fields! {
            "turnId" => &plan.turn_id,
            "agent" => &plan.agent.nickname,
            "agentId" => &plan.agent.id,
            "modelCalls" => model_calls,
            "replyChars" => reply.text.chars().count(),
            "held" => held,
            "withdrawn" => withdrawn,
        },
    );
    Ok(())
}

/// CVL-FR-KPOY, CVL-FR-QXHL: whether a reply to an open speech is a
/// placeholder — it asks for no tool and has no spoken part. A tool call
/// written as prose and a reply that the framework refused stay
/// `empty_reply`. The caller checks the speech and the bound.
pub(super) fn is_placeholder(
    reply: &ModelReply,
    tools: &[rig::completion::ToolDefinition],
) -> bool {
    !reply.refused
        // CVL-FR-KMMA
        && !reply.paused
        && reply.tool_calls.is_empty()
        && tool_written_as_prose(&reply.text, tools).is_none()
        && crate::comments::spoken_part(&reply.text).is_none()
}

/// CVL-FR-NOHO: whether this reply becomes a comment, so it needs a spoken part.
///
/// A compaction reply is a summary. A reply that asks for tools below the bound
/// goes into the exchange, and so does one that a steering message sets aside
/// (CVL-FR-XXKL). At the bound the turn delivers what the reply says, whatever
/// it asks for (CVL-FR-13).
pub(super) fn reply_is_final(
    reply: &ModelReply,
    at_bound: bool,
    compaction: bool,
    steering_waits: bool,
) -> bool {
    !compaction && (at_bound || (reply.tool_calls.is_empty() && !reply.paused && !steering_waits))
}

/// AGC-FR-24: register the progress operation of a turn that holds a slot.
///
/// A cancellation that terminated the turn between the slot being taken and
/// this call leaves no live turn to attach to, so the operation is ended at
/// once as cancelled and is never left in flight (PRG-FR-09).
fn report_turn_running<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    turns: &TurnRegistry,
    plan: &TurnPlan,
) {
    let progress_registry = app.project_store::<ProgressRegistry>();
    let operation = progress::register_and_publish_with_activation(
        app,
        &progress_registry,
        "agent",
        &plan.progress_label,
        Some(plan.roots.worktree.to_path_buf()),
        None,
        Some(progress::Activation::Discussion {
            discussion_id: plan.origin.discussion_id().to_string(),
        }),
    );
    if !turns.attach_operation(&plan.turn_id, operation) {
        progress::terminate_and_publish(
            app,
            &progress_registry,
            operation,
            OperationState::Cancelled,
        );
    }
}
