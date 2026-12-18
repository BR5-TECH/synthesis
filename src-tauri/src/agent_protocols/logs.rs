//! The outcome records of the four commands (PAB-FR-EVWB).

use super::*;
use crate::log_fields;
use crate::logging::{self, Domain, LogBuffer, LogSink};

/// Every code a refusal can carry. A text outside this list is an error of
/// the store, which can name a path, so it is logged as `store_failed`.
const CODES: &[&str] = &[
    ERR_URL_EMPTY,
    ERR_URL_INVALID,
    ERR_IMAGE_EMPTY,
    ERR_COMMAND_EMPTY,
    ERR_AUTH_UNSUPPORTED,
    ERR_TOKEN_MALFORMED,
    ERR_TOKEN_MISSING,
    ERR_WRONG_CONFIG_KIND,
    ERR_UNKNOWN_SKILL,
    ERR_NOT_AN_A2A_AGENT,
    ERR_PROTOCOL_VERSION_UNSUPPORTED,
    ERR_IMAGE_UNAVAILABLE,
    ERR_UNREACHABLE,
    ERR_REJECTED,
    ERR_TIMED_OUT,
    ERR_KEYCHAIN_UNAVAILABLE,
    ERR_NOT_FOUND,
    ERR_NAME_EMPTY,
    ERR_NAME_TAKEN,
    ERR_NOT_VERIFIED,
    ERR_PROTOCOL_ERROR,
    "tls_untrusted",
    "env_var_invalid",
    "env_var_reserved",
];

/// PAB-FR-EVWB: the outcome code of an error. The part after the first colon
/// (a TLS host, a runtime message, an env name) is never logged.
pub fn outcome_code(error: &str) -> &'static str {
    let head = error.split(':').next().unwrap_or_default();
    CODES.iter().find(|code| **code == head).copied().unwrap_or("store_failed")
}

/// What a log record names about the backend. No URL, image, command, env
/// value, card text, or secret.
#[derive(Clone, Copy, Debug, Default)]
pub struct LogSubject<'a> {
    pub backend_id: Option<&'a str>,
    pub protocol: Option<Protocol>,
    pub transport: Option<Transport>,
}

/// PAB-FR-EVWB: one `ai` record for the outcome of `command`: `INFO` on
/// success, `WARN` on a refusal.
pub fn log_outcome<S: LogSink + Clone + Send + 'static, T>(
    sink: &S,
    buffer: &'static LogBuffer,
    command: &str,
    subject: LogSubject<'_>,
    result: &Result<T, String>,
) {
    let fields = |outcome: &str| {
        log_fields! {
            "command" => command,
            "backendId" => subject.backend_id,
            "protocol" => subject.protocol.map(Protocol::as_str),
            "transport" => subject.transport.map(Transport::as_str),
            "outcome" => outcome,
        }
    };
    match result {
        Ok(_) => logging::log_info(
            sink,
            buffer,
            &[Domain::Ai],
            "protocol backend command succeeded",
            fields("ok"),
        ),
        Err(error) => logging::log_warn(
            sink,
            buffer,
            &[Domain::Ai],
            "protocol backend command refused",
            fields(outcome_code(error)),
        ),
    }
}
