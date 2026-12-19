//! The Anthropic carrier (`CVL-conversation-loop.md` CVL-FR-KXTQ, CVL-FR-HBNW).
//!
//! The model-level tests assert what the carrier configures without a network
//! call. The wire test makes one call through the production seam to a loopback
//! server and reads the body that the Messages API would receive.

use super::*;
use crate::ai_api::ReasoningChoice;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};

const SECRET: &str = "sk-ant-not-real-QWER1234";

fn anthropic_endpoint(
    base_url: &str,
    model: &str,
    reasoning: Option<ReasoningChoice>,
) -> AiApiCall {
    AiApiCall {
        max_output_tokens: None,
        context_size: crate::ai_api::DEFAULT_CONTEXT_SIZE,
        turn_timeout_ms: None,
        provider: "anthropic".into(),
        base_url: base_url.into(),
        api_key: Some(SECRET.into()),
        model_id: Some(model.into()),
        reasoning,
        accepts_image_input: false,
        model_mode: None,
    }
}

// CVL-FR-KXTQ: every model gets the limit of this module, also a model id that
// `rig` has no default for and a model id that it has a different default for.
#[test]
fn every_anthropic_model_carries_the_fixed_output_token_limit() {
    let client = rig::providers::anthropic::AnthropicConfig::new("not-a-real-key")
        .connect(rig_reqwest::ReqwestClient::from(reqwest013::Client::new()));
    for model_id in [
        "claude-opus-5-5",
        "claude-sonnet-5-5",
        "claude-fable-5-1",
        "claude-haiku-5-5",
        "claude-haiku-4-5",
        "m",
        "",
    ] {
        let endpoint = anthropic_endpoint("https://example.invalid", model_id, None);
        let model = anthropic_model(&client, &endpoint);
        assert_eq!(model.wire.default_max_tokens, Some(32_000), "{model_id:?}");
    }
}

// CVL-FR-23: an Anthropic request asks for the provider's long cache
// retention, which the provider applies at the boundary it advances itself.
// The limit of CVL-FR-KXTQ does not remove it.
#[test]
fn an_anthropic_request_asks_for_the_long_cache_retention() {
    let request = AgentRequest::default();
    let exchange = opening_exchange(&request, false);
    let endpoint = anthropic_endpoint("https://example.invalid", "claude-opus-5-5", None);
    let built = anthropic_request(build_completion_request(&request, &exchange, &endpoint));
    assert_eq!(built.options.cache, Some(rig::completion::CacheRetention::Long));
}

// CVL-FR-HBNW: no reasoning choice puts a parameter on an Anthropic request.
// The choice goes to the framework as its typed reasoning option, which writes
// the fields of the model. The same choices still reach an OpenAI-compatible
// request as parameters, so the rule is about the provider and not the choice.
#[test]
fn an_anthropic_request_carries_its_reasoning_as_the_typed_option() {
    use rig::completion::{Effort, Reasoning};
    let request = AgentRequest::default();
    let exchange = opening_exchange(&request, false);
    for (choice, typed) in [
        (None, None),
        (Some(ReasoningChoice::Off), Some(Reasoning::Off)),
        (Some(ReasoningChoice::On), None),
        (
            Some(ReasoningChoice::Effort { effort: "high".into() }),
            Some(Reasoning::Effort(Effort::High)),
        ),
        (Some(ReasoningChoice::Effort { effort: "unheard-of".into() }), None),
    ] {
        let endpoint =
            anthropic_endpoint("https://example.invalid", "claude-opus-5-5", choice.clone());
        let built = build_completion_request(&request, &exchange, &endpoint);
        assert_eq!(built.additional_params, None, "{choice:?}");
        assert_eq!(built.options.reasoning, typed, "{choice:?}");
        assert_eq!(
            built.max_tokens, None,
            "the limit belongs to the model, not to the shared request"
        );

        let mut openai = endpoint.clone();
        openai.provider = "openai".into();
        let built = build_completion_request(&request, &exchange, &openai);
        assert_eq!(built.options.reasoning, None, "{choice:?}");
    }
}

/// Serve exactly one HTTP request on loopback with a refusal, and hand back the
/// whole request: the request line, the headers, and the body. A connection
/// that sends nothing gives an empty string.
fn refuse_once() -> (
    std::net::SocketAddr,
    std::thread::JoinHandle<String>,
    std::sync::Arc<std::sync::atomic::AtomicBool>,
) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let accepted = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let flag = accepted.clone();
    let handle = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        flag.store(true, std::sync::atomic::Ordering::SeqCst);
        stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        let mut received = Vec::new();
        let mut buffer = [0u8; 4096];
        loop {
            let n = stream.read(&mut buffer).unwrap_or(0);
            if n == 0 {
                break;
            }
            received.extend_from_slice(&buffer[..n]);
            let Some(end) = received.windows(4).position(|w| w == b"\r\n\r\n") else {
                continue;
            };
            let head = String::from_utf8_lossy(&received[..end]).to_lowercase();
            let length = head
                .lines()
                .find_map(|line| line.strip_prefix("content-length:"))
                .and_then(|value| value.trim().parse::<usize>().ok())
                .unwrap_or(0);
            if received.len() >= end + 4 + length {
                break;
            }
        }
        let body =
            r#"{"type":"error","error":{"type":"invalid_request_error","message":"refused"}}"#;
        let _ = write!(
            stream,
            "HTTP/1.1 400 Bad Request\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
            body.len()
        );
        String::from_utf8_lossy(&received).to_string()
    });
    (addr, handle, accepted)
}

// CVL-FR-KXTQ, CVL-FR-HBNW: a turn with an effort choice reaches the Messages
// API. The body states the limit and the effort in the field of the model, and
// holds no `reasoning` field. The base URL is the provider default shape, which
// ends in `/v1`.
#[test]
fn an_anthropic_call_reaches_the_messages_api_with_the_limit_and_its_effort() {
    let (addr, server, accepted) = refuse_once();
    let endpoint = anthropic_endpoint(
        &format!("http://{addr}/v1"),
        "claude-opus-5-5",
        Some(ReasoningChoice::Effort { effort: "high".into() }),
    );
    let request = wire_request();
    let exchange = opening_exchange(&request, false);
    let outcome = RigCompletion.complete(&request, &exchange, &endpoint, Duration::from_secs(20));
    // A call refused before it is sent leaves the server waiting for a
    // connection. This empty one releases it, so that case fails below and does
    // not hang. It is made only while the server still waits, so it cannot reach
    // a listener another test bound to the same port after this one closed.
    if !accepted.load(std::sync::atomic::Ordering::SeqCst) {
        drop(TcpStream::connect(addr));
    }
    let seen = server.join().unwrap();

    let first = seen.lines().next().unwrap_or_default();
    assert!(first.starts_with("POST /v1/messages "), "no request reached the server: {outcome:?}");
    assert!(
        seen.to_lowercase().contains(&format!("x-api-key: {}", SECRET.to_lowercase())),
        "the key travels in the Anthropic header",
    );
    let body = seen.split("\r\n\r\n").nth(1).unwrap_or_default();
    let json: serde_json::Value = serde_json::from_str(body).expect("the body is JSON");
    assert_eq!(json["model"], "claude-opus-5-5");
    assert_eq!(json["max_tokens"], 32_000);
    assert!(json.get("reasoning").is_none(), "{body}");
    // CVL-FR-HBNW: the effort reaches the wire in the field the framework
    // writes for the model.
    assert_eq!(json["output_config"]["effort"], "high", "{body}");
    // CVL-FR-23: the long retention, at the boundary the provider advances.
    assert_eq!(
        json["cache_control"],
        serde_json::json!({ "type": "ephemeral", "ttl": "1h" }),
        "{body}"
    );
    // CVL-FR-TUBB: the end of the compiled prompt is a fixed place with the
    // same lifetime.
    let system = json["system"].as_array().expect("system blocks");
    assert_eq!(
        system.last().expect("a system block")["cache_control"],
        serde_json::json!({ "type": "ephemeral", "ttl": "1h" }),
        "{body}"
    );
    // CVL-FR-HBNW: the framework's default for a model its catalog marks for
    // it is adaptive thinking.
    assert_eq!(json["thinking"]["type"], "adaptive", "{body}");

    // CVL-FR-35: the refusal is recorded in the provider's own terms.
    let failure = outcome.expect_err("the loopback server refuses");
    assert_eq!(failure.status, Some(400));
    assert_eq!(failure.provider_code.as_deref(), Some("invalid_request_error"));
    assert_eq!(failure.provider_message.as_deref(), Some("refused"));
    assert!(!format!("{failure:?}").contains(SECRET), "no secret in the failure");
}

// CVL-FR-HBNW: an off choice reaches the Messages API as disabled thinking on a
// model that `rig` does not list, and no `reasoning` field.
#[test]
fn an_anthropic_off_choice_reaches_the_messages_api_as_disabled_thinking() {
    let (addr, server, accepted) = refuse_once();
    let endpoint = anthropic_endpoint(
        &format!("http://{addr}/v1"),
        "not-a-listed-model",
        Some(ReasoningChoice::Off),
    );
    let request = wire_request();
    let exchange = opening_exchange(&request, false);
    let outcome = RigCompletion.complete(&request, &exchange, &endpoint, Duration::from_secs(20));
    if !accepted.load(std::sync::atomic::Ordering::SeqCst) {
        drop(TcpStream::connect(addr));
    }
    let seen = server.join().unwrap();
    let first = seen.lines().next().unwrap_or_default();
    assert!(first.starts_with("POST /v1/messages "), "no request reached the server: {outcome:?}");
    let body = seen.split("\r\n\r\n").nth(1).unwrap_or_default();
    let json: serde_json::Value = serde_json::from_str(body).expect("the body is JSON");
    assert_eq!(json["thinking"]["type"], "disabled", "{body}");
    assert!(json.get("reasoning").is_none(), "{body}");
}

// CVL-FR-QWNB: OpenAI turns reasoning off with the `none` level and has no on
// switch, so the off choice sends that level and the on choice sends nothing.
#[test]
fn an_openai_off_choice_sends_the_none_level_and_an_on_choice_sends_nothing() {
    let request = AgentRequest::default();
    let exchange = opening_exchange(&request, false);
    let mut endpoint =
        anthropic_endpoint("https://example.invalid", "gpt-5.1", Some(ReasoningChoice::Off));
    endpoint.provider = "openai".into();
    let built = build_completion_request(&request, &exchange, &endpoint);
    assert_eq!(
        built.additional_params,
        Some(serde_json::json!({ "reasoning": { "effort": "none" } }))
    );
    endpoint.reasoning = Some(ReasoningChoice::On);
    let built = build_completion_request(&request, &exchange, &endpoint);
    assert_eq!(built.additional_params, None);
}

// CVL-FR-HBNW: an effort that the framework refuses for the model, here an
// effort for a model that takes a thinking budget, ends the call with a failure
// before any request is sent. The failure carries no part of the key.
#[test]
fn an_anthropic_effort_that_the_framework_refuses_ends_the_call_without_a_request() {
    let (addr, server, accepted) = refuse_once();
    let endpoint = anthropic_endpoint(
        &format!("http://{addr}/v1"),
        "claude-haiku-4-5",
        Some(ReasoningChoice::Effort { effort: "high".into() }),
    );
    let request = wire_request();
    let exchange = opening_exchange(&request, false);
    let outcome = RigCompletion.complete(&request, &exchange, &endpoint, Duration::from_secs(20));
    let reached = accepted.load(std::sync::atomic::Ordering::SeqCst);
    if !reached {
        drop(TcpStream::connect(addr));
    }
    let seen = server.join().unwrap();
    assert!(!reached && seen.is_empty(), "a request was sent: {seen}");
    let failure = outcome.expect_err("the framework refuses the effort");
    assert!(!format!("{failure:?}").contains(SECRET));
}

// CVL-FR-HBNW: the level names of the framework are the only ones that become a
// typed option. Case, `none`, and the empty string give none, so nothing is sent.
#[test]
fn only_the_level_names_of_the_framework_become_a_typed_anthropic_option() {
    use rig::completion::{Effort, Reasoning};
    let request = AgentRequest::default();
    let exchange = opening_exchange(&request, false);
    for (name, typed) in [
        ("minimal", Some(Reasoning::Effort(Effort::Minimal))),
        ("xhigh", Some(Reasoning::Effort(Effort::XHigh))),
        ("max", Some(Reasoning::Effort(Effort::Max))),
        ("High", None),
        ("none", None),
        ("", None),
    ] {
        let endpoint = anthropic_endpoint(
            "https://example.invalid",
            "claude-opus-5-5",
            Some(ReasoningChoice::Effort { effort: name.into() }),
        );
        let built = build_completion_request(&request, &exchange, &endpoint);
        assert_eq!(built.options.reasoning, typed, "{name:?}");
    }
}

// CVL-FR-QWNB: an OpenAI call sends an effort as `reasoning.effort`.
#[test]
fn an_openai_effort_choice_is_sent_as_the_reasoning_effort() {
    let request = AgentRequest::default();
    let exchange = opening_exchange(&request, false);
    let mut endpoint = anthropic_endpoint(
        "https://example.invalid",
        "gpt-5",
        Some(ReasoningChoice::Effort { effort: "low".into() }),
    );
    endpoint.provider = "openai".into();
    let built = build_completion_request(&request, &exchange, &endpoint);
    assert_eq!(
        built.additional_params,
        Some(serde_json::json!({ "reasoning": { "effort": "low" } }))
    );
    endpoint.reasoning = None;
    assert_eq!(build_completion_request(&request, &exchange, &endpoint).additional_params, None);
}
