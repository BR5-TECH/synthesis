//! A model call of a turn, with the two recoveries of the loop: a context
//! overflow (CVL-FR-QJLU, CVL-FR-LQDM) and an image refusal (CVL-FR-UONV,
//! CVL-FR-AECA, CVL-FR-NSSA, CVL-FR-QWIB).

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

/// CVL-FR-UONV: whether a failure of a call that presented `exchange` is an image
/// refusal. A context overflow is told apart by the caller.
pub(super) fn is_image_refusal(status: Option<u16>, exchange: &[Message]) -> bool {
    status.is_some_and(|s| IMAGE_REFUSAL_STATUSES.contains(&s))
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
            remove_images(turns, plan, endpoint, conversation);
            outcome = complete(app, turns, plan, endpoint, conversation, call);
            // CVL-FR-NSSA: only an answer shows that the pictures were the cause.
            let found = match &outcome {
                Ok(_) => check_images(turns, plan, endpoint, call.deadline),
                Err(_) => "not checked",
            };
            log_refusal(app, turns, plan, endpoint, refused, found);
        } else {
            break;
        }
    }
    plan.overflowed.store(false, Ordering::SeqCst);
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
    exchange.push(Message::user(PICTURES_REFUSED_LINE));
    conversation.exchange = exchange;
    conversation.with_images = false;
    plan.images.set_accepts(false);
    turns.note_images_omitted(&plan.turn_id, true);
}

/// CVL-FR-NSSA: ask the model for the picture of the image check, which is good, and
/// record a refusal of it. Answers what the check found, for the log.
fn check_images(
    turns: &TurnRegistry,
    plan: &TurnPlan,
    endpoint: &AiApiCall,
    deadline: std::time::Instant,
) -> &'static str {
    let request = image_probe::image_check_request();
    let exchange = opening_exchange(&request, true);
    let remaining = turns
        .deadline_of(&plan.turn_id, deadline)
        .saturating_duration_since(std::time::Instant::now());
    let limit = remaining.min(image_probe::IMAGE_CHECK_TIMEOUT);
    // Reason: `CallFailure` is the error of the whole completion seam.
    #[allow(clippy::result_large_err)]
    let outcome = with_call_cancel(&plan.cancelled, || {
        turns.seam.complete(&request, &exchange, endpoint, limit)
    });
    match outcome {
        Ok(_) => "supported",
        Err(failure) if is_image_refusal(failure.status, &exchange) => {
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
