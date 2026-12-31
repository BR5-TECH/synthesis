//! Delivery of the answer, the record of the turn, and the finish.
//!
//! What a turn produced reaches the surface it came from as an ordinary
//! contribution, and what the turn cost is written to the log as shape
//! alone (AGC-FR-26).

use super::*;

/// AGC-FR-15 / AGC-FR-26: an endpoint that will not resolve terminates the turn
/// with the failure that names what to correct. No part of a key can appear
/// here: the values mapped are `crate::ai_api`'s typed refusals, never a payload.
pub(super) fn classify_endpoint_error(err: &str) -> &'static str {
    match err {
        ai_api::ERR_KEYCHAIN_UNAVAILABLE | ai_api::ERR_KEY_UNAVAILABLE => FAIL_KEYCHAIN_UNAVAILABLE,
        _ => FAIL_AGENT_UNAVAILABLE,
    }
}

/// Append an agent's answer, with the attachments of an agent group when it has
/// any — the `synthesis` mark of AGC-FR-CZCU or the `advisors` list of
/// AGC-FR-VDOO — and the tool list of the turn (AGC-FR-WNQE).
pub(super) fn deliver_with(
    roots: Roots<'_>,
    origin: &ConversationOrigin,
    author: &Participant,
    content: comments::AnswerContent,
) -> Result<comments::Discussion, String> {
    let at = now_rfc3339();
    let discussion = resolve_origin(roots, origin).ok_or(comments::ERR_DISCUSSION_NOT_FOUND)?;
    // CMS-FR-54 / AGC-FR-16: an agent writes into a discussion on exactly the
    // terms an author does, whatever its owner and whether or not it has a
    // fragment — the same append path, the same lock, the same event, stamped with
    // an agent participant. The tool list goes in the same append (CMS-FR-HRDN).
    comments::append_agent_answer_with(
        roots.store,
        discussion.log_ref(),
        origin.discussion_id(),
        crate::notes::new_note_id(),
        content,
        comments::Stamp { by: author, at: &at },
    )
}

/// AGC-FR-WNQE: the tool list that a delivered answer saves, from the calls of
/// its turn in activation order. A call that has not finished is saved as
/// failed, because the turn has ended when the comment is written.
pub(super) fn saved_tool_calls(calls: &[TurnToolCall]) -> Vec<comments::SavedToolCall> {
    let mut ordered: Vec<&TurnToolCall> = calls.iter().collect();
    ordered.sort_by_key(|call| call.activation_seq);
    ordered
        .into_iter()
        .map(|call| comments::SavedToolCall {
            tool: call.tool.clone(),
            key_input: call.key_input.clone(),
            state: match call.state {
                ToolCallState::Done => comments::SavedToolState::Done,
                ToolCallState::Running | ToolCallState::Failed => comments::SavedToolState::Failed,
            },
            advisor: call.advisor.clone(),
        })
        .collect()
}

/// AGC-FR-WNQE, AGC-FR-YBJC: the tool list of a comment that a tool of the
/// turn appends. `appending` is the call the loop runs now: the comment is its
/// result, so it is saved as `done`. Every other running call, a call of the
/// same reply that did not run yet included, is saved as `failed`, as on an
/// answer.
pub(super) fn contribution_tool_calls(
    calls: &[TurnToolCall],
    appending: Option<&str>,
) -> Vec<comments::SavedToolCall> {
    let mut saved = saved_tool_calls(calls);
    let mut ordered: Vec<&TurnToolCall> = calls.iter().collect();
    ordered.sort_by_key(|call| call.activation_seq);
    if let Some(index) = ordered.iter().position(|call| Some(call.id.as_str()) == appending) {
        saved[index].state = comments::SavedToolState::Done;
    }
    saved
}

/// AGC-FR-21: one record per turn, wherever it terminated — the run's own exit
/// below, or a cancellation that got there first.
///
/// Emitted beside the terminal event so the panel can be read as a list of
/// conversations and their outcomes. `ERROR` only for a failure: a cancellation
/// is a decision the author made rather than a fault, and a delivery is the
/// ordinary end of a turn.
pub(super) fn log_turn_ended<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    buffer: &'static LogBuffer,
    turn: &AgentTurn,
    counts: TurnCounts,
) {
    let level = match turn.state {
        AgentTurnState::Failed => logging::LogLevel::Error,
        _ => logging::LogLevel::Info,
    };
    let mut fields = log_fields! {
            "turnId" => &turn.id,
            "agent" => &turn.nickname,
            "agentId" => &turn.agent_id,
            "state" => turn.state.as_str(),
            // One of AGC-FR-15's own values, never a provider's message.
            "failure" => turn.failure.as_deref().unwrap_or("none"),
            "retryPermitted" => turn.retry_permitted,
            // AGC-FR-RWPT: the host and the cause of a refused certificate.
            "tlsHost" => turn.tls_failure.as_ref().map(|t| t.host.as_str()),
            "tlsCause" => turn.tls_failure.as_ref().map(|t| t.cause.as_str()),
            "originKind" => turn.origin.kind().as_str(),
            "discussionId" => turn.origin.discussion_id(),
            // CVL-FR-28: the two counts separately, because a turn that made
            // four calls and one that made four calls across nine attempts are
            // the same turn to the loop and very different ones to the endpoint.
            // Counts and nothing drawn from the exchange — no input section, no
            // tool argument, no tool result, and no part of the answer.
            "modelCalls" => counts.logical,
            "physicalCalls" => counts.physical,
            // CVL-FR-28: how long the whole turn took, which is the number that
            // tells a slow provider from a turn that spent its time in tools.
            "elapsedMs" => counts.elapsed_ms,
    };
    // CVL-FR-28: named only where a provider actually reported the split, so a
    // record carrying no cached total says the provider would not say rather
    // than claiming a confident zero. Counts alone — nothing drawn from the
    // exchange and nothing of any key (CVL-FR-26, AGC-FR-26).
    if let Some(tokens) = counts.input_tokens {
        fields.insert("cachedInputTokens".to_string(), serde_json::json!(tokens.cached));
        fields.insert("uncachedInputTokens".to_string(), serde_json::json!(tokens.uncached));
    }
    logging::log(app, buffer, level, &[Domain::Ai, Domain::Backend], "agent turn ended", fields);
}

/// CVL-FR-28: what the terminal record reports about a turn's cost.
///
/// `None` throughout where the terminating path did not run the loop and so
/// cannot know, rather than zeroes that would read as "made no calls".
#[derive(Clone, Copy, Default)]
pub(super) struct TurnCounts {
    pub(super) logical: Option<usize>,
    pub(super) physical: Option<usize>,
    pub(super) elapsed_ms: Option<u64>,
    /// CVL-FR-28: the turn's input tokens split by whether the provider had them
    /// cached (CVL-FR-23), or `None` where no call reported the split — which is
    /// the same record a turn that never cached anything leaves, and is meant to
    /// be: both mean the turn paid full price.
    pub(super) input_tokens: Option<InputTokens>,
}

/// SPL-FR-QAOP: the usage of one call for a Factory discussion, as its spend.
/// A reply with no reported tokens records nothing.
pub(super) fn record_factory_usage<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    discussion_id: &str,
    reply: &ModelReply,
) where
    tauri::AppHandle<R>: crate::logging::LogSink + Clone + Send + 'static,
{
    let (input, output) = (reply.prompt_tokens, reply.output_tokens);
    if input.is_none() && output.is_none() {
        return;
    }
    crate::factory::spend::turn::record_discussion_turn(
        app,
        discussion_id,
        input.unwrap_or(0),
        output.unwrap_or(0),
        // SPL-FR-MKSC: money only where the provider reported it.
        reply.reported_money,
    );
}

/// AGC-FR-BVNT: one reliable provider-reported usage record, recorded against
/// the task this turn belongs to.
///
/// A turn whose origin kind is `artifact_comment`, `artifact_discussion`, or
/// `note_discussion` records nothing anywhere: it has no task to record
/// against, so no statistics log gains a line because of it (AGC-FR-LHRC).
///
/// The record's identity is the turn, the logical round, and the physical
/// attempt together, which is stable across a replay and unique within the
/// application — the providers this loop reaches name no usage identity of
/// their own, and CVL-FR-WQZD asks for one derived deterministically from the
/// call where they do not. Nothing here is estimated: a direction the provider
/// did not report is simply absent from the record.
pub(super) fn record_refinement_usage<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    plan: &TurnPlan,
    round: usize,
    attempt: u32,
    (compaction, recovery): (bool, bool),
    reply: &ModelReply,
) where
    tauri::AppHandle<R>: crate::logging::LogSink + Clone + Send + 'static,
{
    // AGC-FR-YFPY, SPL-FR-QAOP: a Factory turn records no task statistics.
    // Its usage goes to the spend ledger as the spend of a Factory discussion.
    if plan.origin.is_factory() {
        record_factory_usage(app, plan.origin.discussion_id(), reply);
        return;
    }
    let owner = StatisticsOwner::of(&plan.origin);
    if owner.is_none() {
        return;
    }
    let tokens = crate::statistics::ReportedTokens {
        input_tokens: reply.prompt_tokens,
        cached_input_tokens: reply.input_tokens.map(|split| split.cached),
        uncached_input_tokens: reply.input_tokens.map(|split| split.uncached),
        output_tokens: reply.output_tokens,
    };
    let record = crate::statistics::UsageRecord {
        // CVL-FR-CSLX: a compaction call comes before the invocation it is
        // numbered with, so its identity names it apart.
        // CVL-FR-QJLU: the compaction of a recovery comes before the same
        // invocation as a compaction before the call, so it names itself too.
        usage_id: if compaction && recovery {
            format!("{}:{round}:recovery-compaction:{attempt}", plan.turn_id)
        } else if compaction {
            format!("{}:{round}:compaction:{attempt}", plan.turn_id)
        } else {
            format!("{}:{round}:{attempt}", plan.turn_id)
        },
        round: round as u32,
        attempt,
        // CVL-FR-WQZD: every provider this loop reaches reports against one
        // call, so nothing here is a turn-level aggregate.
        representation: crate::statistics::Representation::PerCall,
        tokens,
    };
    let events = crate::statistics::usage_events(
        &crate::notes::now_rfc3339_millis(),
        crate::statistics::UsageScope::Conversation,
        crate::statistics::Bucket::Refinement,
        &plan.turn_id,
        std::slice::from_ref(&record),
    );
    match owner {
        Some(StatisticsOwner::Task(task_id)) => {
            crate::statistics::record_statistics_events(app, task_id, events)
        }
        // AGC-FR-YFLJ: a change turn's usage goes to the change's own log.
        Some(StatisticsOwner::Change(stream_id, change)) => {
            crate::change_statistics::record_change_statistics_events(
                app, stream_id, change, events,
            )
        }
        None => {}
    }
}

/// Whose statistics log a turn's events go to: a task's (AGC-FR-YQMD) or a
/// change's (AGC-FR-YFLJ). A turn of any other target records none.
enum StatisticsOwner<'a> {
    Task(&'a str),
    Change(&'a str, &'a str),
}

impl<'a> StatisticsOwner<'a> {
    fn of(origin: &'a ConversationOrigin) -> Option<StatisticsOwner<'a>> {
        if let Some(task_id) = origin.task_id() {
            return Some(StatisticsOwner::Task(task_id));
        }
        origin
            .target
            .change_owner()
            .map(|(stream_id, change)| StatisticsOwner::Change(stream_id, change))
    }
}

/// AGC-FR-YQMD: the one durable line a task-scoped turn leaves behind.
///
/// Composed when the turn reaches a terminal state and appended once, keyed by
/// the origin's task id. It carries the turn's own id as its stable identity,
/// the task, the thread, the origin kind, the instants execution began and
/// ended, the terminal outcome, and whether the turn ever reached the model —
/// and nothing else: no request, no context, no exchange, no active tool call,
/// no failure diagnostic, no comment body, and no word the agent wrote
/// (AGC-FR-LHRC).
///
/// The interval is the turn's **own execution**, so a turn ending in
/// `awaiting_reply` ends it at the question or the proposal it asked with and
/// the wait for the author's reply is outside the record entirely. The whole
/// interval is reported and no telemetry boundary is applied here: the clip is
/// the fold's (per `DSS-task-statistics-storage.md` DSS-FR-KYTB), so one rule
/// decides it for every producer.
pub(super) fn record_refinement_lifecycle<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    turn: &AgentTurn,
    reached_model: bool,
) where
    tauri::AppHandle<R>: crate::logging::LogSink + Clone + Send + 'static,
{
    let Some(owner) = StatisticsOwner::of(&turn.origin) else {
        return;
    };
    let Some(ended_at) = turn.ended_at.clone() else {
        return;
    };
    let event = crate::statistics::EventBody::ConversationTurn {
        turn_id: turn.id.clone(),
        discussion_id: turn.origin.discussion_id().to_string(),
        fragment_targeted: turn.origin.fragment_target.is_some(),
        origin_kind: None,
        reached_model,
        started_at: turn.started_at.clone(),
        ended_at,
        outcome: turn.state.as_str().to_string(),
    };
    match owner {
        StatisticsOwner::Task(task_id) => {
            crate::statistics::record_statistics_event(app, task_id, event)
        }
        // AGC-FR-YFLJ: keyed by the stream id and the change name of the target.
        StatisticsOwner::Change(stream_id, change) => {
            crate::change_statistics::record_change_statistics_event(app, stream_id, change, event)
        }
    }
}

/// How a turn ended: the terminal state that [`finish`] stamps, and what the
/// path that ended the turn knows about it.
#[derive(Clone, Copy)]
pub(super) struct TurnEnding {
    pub(super) state: AgentTurnState,
    pub(super) failure: Option<&'static str>,
    /// AGC-FR-31: whether this failure is one the author may ask again. Passed
    /// rather than derived from `failure`, because `timed_out` names both the
    /// retryable per-call deadline and the whole-turn one that is not
    /// (CVL-FR-17, CVL-FR-18) — only the path that terminated the turn knows
    /// which it was.
    pub(super) recoverable: bool,
}

/// The one exit every path takes: stamp the terminal state, publish it exactly
/// once, and release the progress operation (AGC-FR-21, AGC-FR-24).
pub(super) fn finish<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    turns: &TurnRegistry,
    progress_registry: &ProgressRegistry,
    turn_id: &str,
    ending: TurnEnding,
    counts: TurnCounts,
) {
    let TurnEnding { state, failure, recoverable } = ending;
    // AGC-FR-BIPE: the calls of an advisor that its Meta turn mirrors end with it.
    turns.end_mirrored_calls(app, turn_id);
    let Some((mut turn, operation, project_key, reached_model)) =
        turns.terminate(turn_id, state, failure)
    else {
        // Already terminated by another path. Publishing again would be a second
        // terminal event for one turn.
        return;
    };
    // DLG-FR-OAMJ: the turn of a sub-agent settles nothing of its discussion.
    // Its parent reads how it ended from the delegation.
    if turn.hidden {
        log_turn_ended(app, turns.buffer(), &turn, counts);
        return;
    }
    // AGC-FR-31: entered before the terminal event is published, so the event
    // carrying `retry_permitted` and the query a remounted surface reads cannot
    // disagree about whether an offer stands.
    // AGC-FR-39: a turn that reached its model and answered settles this
    // conversation's notice entry — entering or replacing one where it omitted
    // its images, retiring one where it carried them successfully or carried
    // none at all. A turn that failed or was cancelled reached no model, so it
    // says nothing about the pictures and leaves the entry as it stood.
    //
    // Entered before the terminal event is published, so the event carrying
    // `images_omitted` and the query a remounted surface reads cannot disagree.
    if matches!(state, AgentTurnState::Delivered | AgentTurnState::AwaitingReply) {
        turns.record_image_notice(&turn, &project_key);
    }
    // AGC-FR-ANBX: a turn that a speech registered has no trigger comment until
    // its speech ends with one, so it has nothing to retry and no entry.
    if state == AgentTurnState::Failed && recoverable && turn.trigger_comment_id.is_some() {
        turn = turns.remember_recoverable(turn, project_key);
        logging::log_info(
            app,
            turns.buffer(),
            &[Domain::Ai, Domain::Backend],
            "agent turn failure can be retried",
            log_fields! {
                "turnId" => &turn.id,
                "agent" => &turn.nickname,
                "failure" => turn.failure.as_deref().unwrap_or("none"),
                "originKind" => turn.origin.kind().as_str(),
                "discussionId" => turn.origin.discussion_id(),
            },
        );
    }
    // AGC-FR-RGIX: the same agent answered the comment whose turn failed, so
    // the offer to retry it goes. Removed before the terminal event, which is
    // what the surface retires its offer on (CTA-FR-RUVS).
    if state == AgentTurnState::Delivered && turns.retire_recoverable_for_delivery(&turn) {
        logging::log_info(
            app,
            turns.buffer(),
            &[Domain::Ai, Domain::Backend],
            "agent turn failure retired by a delivery",
            log_fields! {
                "turnId" => &turn.id,
                "agent" => &turn.nickname,
                "agentId" => &turn.agent_id,
                "discussionId" => turn.origin.discussion_id(),
            },
        );
    }
    log_turn_ended(app, turns.buffer(), &turn, counts);
    // AGC-FR-YQMD: `reached_model` is true once one `complete` invocation has
    // been made for the turn, and false where it terminated before any — a
    // refused dispatch, a context the builder could not read, a cancellation
    // before the first call.
    record_refinement_lifecycle(app, &turn, reached_model);
    tell_factory(app, &turn);
    // RDG-FR-VOSD: a turn that gave its answer reported the jobs that it read.
    if let Some(jobs) = app.try_project_store::<crate::remote_delegation::RemoteJobs>() {
        jobs.turn_ended(
            &turn.id,
            matches!(state, AgentTurnState::Delivered | AgentTurnState::AwaitingReply),
        );
    }
    if let Some(operation) = operation {
        progress::terminate_and_publish(
            app,
            progress_registry,
            operation,
            match state {
                AgentTurnState::Delivered => OperationState::Finished,
                AgentTurnState::Cancelled => OperationState::Cancelled,
                _ => OperationState::Failed,
            },
        );
    }
    publish(app, &turn);
}

impl TurnRegistry {
    /// AGC-FR-RGIX: remove the recovery entry of the conversation of `turn`
    /// when that entry is another turn of the same agent with the same
    /// trigger comment. Answers whether it removed one.
    pub(super) fn retire_recoverable_for_delivery(&self, turn: &AgentTurn) -> bool {
        let Some(trigger) = turn.trigger_comment_id.as_deref() else { return false };
        let key = turn.origin.discussion_id();
        let mut inner = self.lock();
        let same = inner.recoverable.get(key).is_some_and(|entry| {
            entry.turn.id != turn.id
                && entry.turn.agent_id == turn.agent_id
                && entry.turn.trigger_comment_id.as_deref() == Some(trigger)
        });
        if same {
            inner.recoverable.remove(key);
        }
        same
    }
}

/// AGC-FR-YBJC: register the tool list source of `plan`. An advisor turn
/// appends no comment, so it registers none.
pub(super) fn register_tool_source<R: tauri::Runtime>(app: &tauri::AppHandle<R>, plan: &TurnPlan) {
    if role_of(plan) == Some(GroupRole::Advisor) || plan.sub_agent.is_some() {
        return;
    }
    let captured = crate::project_scope::context::current();
    let app = app.clone();
    let turn_id = plan.turn_id.clone();
    let source: comments::ToolListSource = Arc::new(move || {
        crate::project_scope::context::run_captured(captured.clone(), || {
            let turns = app.project_store::<TurnRegistry>();
            let (calls, appending) = turns.contribution_calls_of(&turn_id);
            contribution_tool_calls(&calls, appending.as_deref())
        })
    });
    comments::set_turn_tool_source(
        plan.origin.discussion_id(),
        &plan.author,
        &plan.turn_id,
        source,
    );
}

/// The end of a turn on a Factory surface, for the parts of the Factory that wait
/// for it. A turn that the close of the project cancels tells nothing, because the
/// work of a request starts again when the project opens (FIN-FR-DIMN).
pub(super) fn tell_factory<R: tauri::Runtime>(app: &tauri::AppHandle<R>, turn: &AgentTurn) {
    let Some((surface, _)) = turn.origin.factory_target() else { return };
    // RCN-FR-SSRC: the end of the turn of a reconcile pass ends the pass.
    let reconcile = surface == comments::FactorySurface::Reconcile;
    crate::factory::reconcile::on_turn_ended(app, &turn.id, turn.state, reconcile);
    crate::factory::intake::turns::on_turn_ended(app, turn);
    // DRF-FR-CWCD: the end of the turn that plans the work of a drift check.
    crate::factory::drift::planning::on_turn_ended(app, turn);
    // DRF-FR-QEZN: the end of the turn that compares the documents.
    crate::factory::drift::report::on_turn_ended(app, turn);
    // DRF-FR-CXFU: the end of the turn that writes a new text.
    crate::factory::drift::rewriting::on_turn_ended(app, turn);
    // MNT-FR-DSGE: the end of an event turn lets the next one start.
    let trigger = turn.trigger_comment_id.as_deref();
    let failure = turn.failure.as_deref();
    crate::factory::maintainer::wake::on_turn_ended(app, &turn.id, trigger, turn.state, failure);
}
