//! LVT-FR-NVWR, LVT-FR-PLBB: a call to a provider whose text goes to a reader while it
//! comes. The reply is the one that a call with no stream gives.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::Instant;

use super::super::*;

/// What a call tells its reader.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) enum Said<'a> {
    Text(&'a str),
    /// LVT-FR-CYTT: reasoning that a remote agent sends.
    Reasoning(&'a str),
    /// LVT-FR-CYTT: one piece of activity of a remote agent.
    Activity(&'a str),
    /// The call is made again, so what it said before does not count.
    Again,
}

/// Where the text of a call goes, piece by piece.
pub(in super::super) type TextSink = Arc<dyn Fn(Said<'_>) + Send + Sync>;

/// LVT-FR-PLBB.
const REST: Duration = Duration::from_secs(60 * 60);

thread_local! {
    /// The sink of the call that this thread makes. A seam takes none, so the turn
    /// lends it through this scope, as it lends its cancel flag.
    static SINK: RefCell<Option<TextSink>> = const { RefCell::new(None) };
}

/// Run `work`, whose calls send their text to `sink`.
pub(in super::super) fn with_text_sink<T>(sink: Option<TextSink>, work: impl FnOnce() -> T) -> T {
    struct Restore(Option<TextSink>);
    impl Drop for Restore {
        fn drop(&mut self) {
            let earlier = self.0.take();
            SINK.with(|cell| *cell.borrow_mut() = earlier);
        }
    }
    let _restore = Restore(SINK.with(|cell| cell.replace(sink)));
    work()
}

pub(in super::super) fn text_sink() -> Option<TextSink> {
    SINK.with(|cell| cell.borrow().clone())
}

/// The models that refused or broke a stream, and when.
static NO_STREAM: LazyLock<Mutex<HashMap<String, Instant>>> = LazyLock::new(Mutex::default);

fn key_of(endpoint: &AiApiCall) -> String {
    format!("{} {}", endpoint.base_url, endpoint.model_id.as_deref().unwrap_or_default())
}

fn rests(key: &str) -> bool {
    let held = NO_STREAM.lock().unwrap_or_else(PoisonError::into_inner);
    held.get(key).is_some_and(|since| since.elapsed() < REST)
}

/// LVT-FR-PLBB: whether the stream is the reason of a failure, and not the key, a
/// limit, the time, or the server.
fn is_of_the_stream(failure: &CallFailure) -> bool {
    match failure.status {
        // 501 says that the server does not know how to do this.
        Some(501) => true,
        Some(status) => (400..500).contains(&status) && ![401, 403, 408, 429].contains(&status),
        // `TRANSPORT_OTHER` is also an answer that is no stream and no reply.
        None => [class::DECODE, class::REQUEST, class::RESET, class::TRANSPORT_OTHER]
            .contains(&failure.class),
    }
}

/// Make one call: with a stream where the turn shows its text and the model can, and
/// else, or where the stream is the fault, in one piece. `call` gets the sink and the
/// time that is left.
// Reason: `CallFailure` is the error of the whole completion seam; a box would change about 26 signatures.
#[allow(clippy::result_large_err)]
pub(in super::super) fn streamed_or_whole(
    endpoint: &AiApiCall,
    timeout: Duration,
    call: impl Fn(Option<TextSink>, Duration) -> Result<ModelReply, CallFailure>,
) -> Result<ModelReply, CallFailure> {
    let key = key_of(endpoint);
    let started = Instant::now();
    let Some(sink) = text_sink().filter(|_| !rests(&key)) else { return call(None, timeout) };
    let streamed = call(Some(Arc::clone(&sink)), timeout);
    let Err(failure) = &streamed else { return streamed };
    let left = timeout.saturating_sub(started.elapsed());
    if !is_of_the_stream(failure) || left.is_zero() {
        return streamed;
    }
    // LVT-FR-EYUC.
    sink(Said::Again);
    let whole = call(None, left);
    // Where the call fails in one piece too, the stream was not the fault.
    if whole.is_ok() {
        let mut held = NO_STREAM.lock().unwrap_or_else(PoisonError::into_inner);
        held.insert(key, Instant::now());
    }
    whole
}

#[cfg(test)]
mod tests {
    use super::*;

    fn endpoint(model: &str) -> AiApiCall {
        AiApiCall {
            provider: "openai".into(),
            base_url: "https://a.example".into(),
            api_key: None,
            model_id: Some(model.into()),
            reasoning: None,
            accepts_image_input: false,
            model_mode: None,
            turn_timeout_ms: None,
            max_output_tokens: None,
            context_size: 1000,
        }
    }

    // LVT-FR-PLBB.
    // Reason: `CallFailure` is the error of the whole completion seam; a box would change about 26 signatures.
    #[allow(clippy::result_large_err)]
    #[test]
    fn a_broken_stream_gives_the_reply_in_one_piece_and_is_not_tried_again() {
        let status = |status| CallFailure {
            status: Some(status),
            ..CallFailure::new(FAIL_REFUSED_REQUEST, class::HTTP_STATUS)
        };
        for (name, failure, falls_back) in [
            ("refused", status(400), true),
            ("cut", CallFailure::unreachable(class::RESET), true),
            ("not read", CallFailure::new(FAIL_INVALID_RESPONSE, class::DECODE), true),
            ("no stream at all", CallFailure::unreachable(class::TRANSPORT_OTHER), true),
            ("no connection", CallFailure::unreachable(class::CONNECT), false),
            ("a refused key", status(401), false),
            ("a limit", status(429), false),
            ("not implemented", status(501), true),
            ("the server", status(503), false),
            ("the time", CallFailure::new(FAIL_TIMED_OUT, class::PROVIDER_TIMEOUT), false),
            ("stopped", cancelled_call(), false),
        ] {
            let endpoint = endpoint(name);
            let modes = Mutex::new(Vec::new());
            let limit = Duration::from_secs(60);
            let spent = Duration::from_millis(5);
            let call = |sink: Option<TextSink>, left: Duration| {
                modes.lock().unwrap().push(sink.is_some());
                if let Some(sink) = sink {
                    sink(Said::Text("Sixty "));
                    std::thread::sleep(spent);
                    Err(failure.clone())
                } else {
                    // The first call without a stream is the second one of its attempt.
                    let again = modes.lock().unwrap().len() == 2;
                    assert_eq!(left <= limit - spent, again, "{name}: inside the time");
                    Ok(ModelReply::default())
                }
            };
            let read = Arc::<Mutex<String>>::default();
            let kept = Arc::clone(&read);
            let sink: TextSink = Arc::new(move |said| match said {
                Said::Text(text) => kept.lock().unwrap().push_str(text),
                Said::Again => kept.lock().unwrap().clear(),
                Said::Reasoning(_) | Said::Activity(_) => {}
            });
            let made = with_text_sink(Some(sink), || {
                let first = streamed_or_whole(&endpoint, limit, call).is_ok();
                (first, streamed_or_whole(&endpoint, limit, call).is_ok())
            });
            assert_eq!(made, (falls_back, falls_back), "{name}");
            let expected: &[bool] = if falls_back { &[true, false, false] } else { &[true, true] };
            assert_eq!(*modes.lock().unwrap(), expected, "{name}");
            assert_eq!(read.lock().unwrap().is_empty(), falls_back, "{name}");
        }
        assert!(text_sink().is_none(), "the sink goes with its scope");
    }
}
