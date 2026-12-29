//! A model call of a turn, with the two recoveries of the loop: a context
//! overflow (CVL-FR-QJLU, CVL-FR-LQDM) and an image refusal (CVL-FR-UONV,
//! CVL-FR-AECA, CVL-FR-NSSA, CVL-FR-QWIB).

use std::time::Duration;

use rig::completion::message::UserContent;
use rig::completion::Message;

use super::live_part::holds_image;
use super::*;

/// CVL-FR-UONV: the statuses with which an endpoint refuses a picture. OpenRouter
/// answers 404 where no upstream of the model takes images.
const IMAGE_REFUSAL_STATUSES: [u16; 5] = [400, 404, 413, 415, 422];

/// CVL-FR-UONV: the line in the place of a picture whose metadata the exchange
/// does not hold. The line that names the picture stands before it.
pub(super) const IMAGE_REFUSED_LINE: &str =
    "[The model did not accept this picture, so it is not here.]";

/// CVL-FR-AECA: what the agent is told, so that it does not guess at a picture.
pub(super) const PICTURES_REFUSED_LINE: &str = "The model did not accept the pictures, so you see none of them in this turn. Do not call view_image. Answer from the text. Where your answer needs a picture, say that you could not see it.";

/// CVL-FR-UONV: what a server says of a picture that it can not read. llama.cpp says
/// it with the status 500.
const IMAGE_REFUSAL_MARKERS: [&str; 4] =
    ["image input", "support image", "image content", "mmproj"];

/// CVL-FR-UONV: the time that the check of a turn can take. The answer waits for it.
const CHECK_LIMIT: Duration = Duration::from_secs(15);

/// CVL-FR-UONV: whether the message of a failure names the picture as its cause.
pub(crate) fn names_the_image(failure: &CallFailure) -> bool {
    [failure.provider_code.as_deref(), failure.provider_message.as_deref()]
        .into_iter()
        .flatten()
        .map(str::to_lowercase)
        .any(|text| IMAGE_REFUSAL_MARKERS.iter().any(|marker| text.contains(marker)))
}

/// CVL-FR-UONV: whether the failure of a call that presented `exchange` is an image
/// refusal.
pub(super) fn is_image_refusal(failure: &CallFailure, exchange: &[Message]) -> bool {
    let Some(status) = failure.status else { return false };
    let refused =
        IMAGE_REFUSAL_STATUSES.contains(&status) || (status >= 500 && names_the_image(failure));
    refused
        && !overflow::is_context_overflow(failure)
        && exchange.iter().any(|message| holds_image(Some(message)))
}

/// One call of the turn. `overflow_recovered` is whether the turn recovered from a
/// context overflow before.
pub(super) fn complete_with_recovery<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    turns: &TurnRegistry,
    plan: &TurnPlan,
    endpoint: &AiApiCall,
    conversation: &mut compaction::Conversation,
    call: ModelCall,
    overflow_recovered: &mut bool,
) -> Result<ModelReply, TurnEnd> {
    let mut outcome = complete(app, turns, plan, endpoint, conversation, call);
    let mut image_refusal = None;
    // The first of the two can uncover the other one: a request without its pictures
    // can still be too long, and the other way round.
    for _ in 0..2 {
        let Err(TurnEnd::Failed(failure)) = &outcome else { break };
        let failure = *failure;
        let overflowed = plan.overflowed.swap(false, Ordering::SeqCst);
        let refused = plan.image_refusal.swap(0, Ordering::SeqCst);
        if overflowed && !*overflow_recovered {
            // CVL-FR-QJLU / CVL-FR-LQDM: a context overflow is recovered one time
            // in a turn. The recovery changes the exchange, so it is no retry of
            // CVL-FR-20, and the call it makes is one further physical attempt.
            *overflow_recovered = true;
            conversation.replayable = false;
            if !overflow::recover(app, turns, plan, endpoint, conversation, call)? {
                return Err(TurnEnd::Failed(failure));
            }
            let once = RetryPolicy { max_attempts: 1, ..call.policy };
            let call = ModelCall { policy: once, ..call };
            outcome = complete(app, turns, plan, endpoint, conversation, call);
        } else if refused != 0 {
            image_refusal = Some(refused);
            remove_images(turns, plan, endpoint, conversation);
            outcome = complete(app, turns, plan, endpoint, conversation, call);
        } else {
            break;
        }
    }
    plan.overflowed.store(false, Ordering::SeqCst);
    if let Some(status) = image_refusal {
        // CVL-FR-NSSA: only an answer shows that the pictures were the cause.
        let found = match &outcome {
            Ok(_) => check_images(app, turns, plan, endpoint, call),
            Err(_) => "not checked",
        };
        log_refusal(app, turns, plan, endpoint, status, found);
    }
    outcome
}

fn complete<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    turns: &TurnRegistry,
    plan: &TurnPlan,
    endpoint: &AiApiCall,
    conversation: &compaction::Conversation,
    call: ModelCall,
) -> Result<ModelReply, TurnEnd> {
    let request = conversation.request(plan);
    complete_with_retries(app, turns, plan, endpoint, request, &conversation.exchange, call)
}

/// CVL-FR-UONV, CVL-FR-AECA: take every image out of the exchange and out of the
/// rest of the turn.
fn remove_images(
    turns: &TurnRegistry,
    plan: &TurnPlan,
    endpoint: &AiApiCall,
    conversation: &mut compaction::Conversation,
) {
    let request = conversation.request(plan);
    let mut exchange = opening_exchange(request, false);
    let rounds = conversation.exchange.split_off(exchange.len().min(conversation.exchange.len()));
    // An Anthropic model binds its thinking to each byte before it (ERP-FR-GARD).
    let rounds = replay::without_bound_thinking(&endpoint.provider, rounds);
    exchange.extend(viewed_images::with_line_for_images(rounds, IMAGE_REFUSED_LINE));
    // Some chat templates refuse two messages of the author in a row, so the line goes
    // into the last one, but not into a message of tool results.
    match exchange.last_mut() {
        Some(Message::User { content }) if !content.iter().any(is_tool_result) => {
            content.push(UserContent::text(PICTURES_REFUSED_LINE))
        }
        _ => exchange.push(Message::user(PICTURES_REFUSED_LINE)),
    }
    conversation.exchange = exchange;
    conversation.with_images = false;
    plan.images.set_accepts(false);
    turns.note_images_omitted(&plan.turn_id, true);
}

fn is_tool_result(part: &UserContent) -> bool {
    matches!(part, UserContent::ToolResult(_))
}

/// CVL-FR-AECA: the messages without [`PICTURES_REFUSED_LINE`], for a replay.
pub(super) fn without_refused_line(mut messages: Vec<Message>) -> Vec<Message> {
    messages.retain_mut(|message| {
        let Message::User { content } = message else { return true };
        content.retain(
            |part| !matches!(part, UserContent::Text(text) if text.text == PICTURES_REFUSED_LINE),
        );
        !content.is_empty()
    });
    messages
}

/// CVL-FR-NSSA: ask the model for the picture of the image check, which is good, and
/// record a refusal of it. Answers what the check found, for the log.
fn check_images<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    turns: &TurnRegistry,
    plan: &TurnPlan,
    endpoint: &AiApiCall,
    call: ModelCall,
) -> &'static str {
    let request = image_probe::image_check_request();
    let exchange = opening_exchange(&request, true);
    let remaining = turns
        .deadline_of(&plan.turn_id, call.deadline)
        .saturating_duration_since(std::time::Instant::now());
    let limit = remaining.min(CHECK_LIMIT);
    plan.physical_calls.fetch_add(1, Ordering::SeqCst);
    // Reason: `CallFailure` is the error of the whole completion seam.
    #[allow(clippy::result_large_err)]
    let outcome = with_call_cancel(&plan.cancelled, || {
        turns.seam.complete(&request, &exchange, endpoint, limit)
    });
    match outcome {
        Ok(reply) => {
            // CVL-FR-WQZD: the provider bills this call too. No attempt of a call has
            // the number 0.
            count_answered_call(app, plan, call.model_calls, 0, (false, false), &reply);
            "supported"
        }
        Err(failure) if is_image_refusal(&failure, &exchange) => {
            crate::ai_api::note_image_refusal(
                Some(&plan.roots.worktree),
                &endpoint.provider,
                &endpoint.base_url,
                endpoint.model_id.as_deref().unwrap_or_default(),
            );
            "unsupported"
        }
        Err(_) => "not known",
    }
}

/// CVL-FR-QWIB.
fn log_refusal<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    turns: &TurnRegistry,
    plan: &TurnPlan,
    endpoint: &AiApiCall,
    status: u16,
    found: &str,
) {
    logging::log_warn(
        app,
        turns.buffer(),
        &[Domain::Ai, Domain::Backend],
        "the model refused the pictures of a turn; the turn went on without them",
        log_fields! {
            "turnId" => &plan.turn_id,
            "agent" => &plan.agent.nickname,
            "agentId" => &plan.agent.id,
            "provider" => &endpoint.provider,
            "model" => endpoint.model_id.as_deref().unwrap_or("<provider default>"),
            "status" => status,
            "imageCheck" => found,
        },
    );
}
