//! What verification, selection and clearing write to the log
//! (`AIC-agentic-integration-config.md`).

use super::*;

// ---------------------------------------------------------------------------
// Diagnostics
// ---------------------------------------------------------------------------
//
// Verification is the one operation here that runs another program or leaves the
// machine, and clearing is the one that destroys a credential, so both are worth
// a record in the Logs panel — a Claude Code verification that keeps failing is
// otherwise indistinguishable, from the outside, from one that was never
// attempted.
//
// **Nothing below carries credential material** (AIC-FR-20, LGC-FR-16). No token
// or key reaches a message or a field, not even as a masked hint: the facility
// redacts nothing, and a record travels to the panel, the clipboard, and any
// exported file verbatim. What is logged instead is the *shape* of the
// submission — which vendor, whether a new credential came with it — which is
// what actually distinguishes the interesting cases from each other.

pub(super) fn log_verify_attempt<S: LogSink + Clone + Send + 'static>(
    sink: &S,
    buffer: &'static LogBuffer,
    vendor: &str,
    config: &VerifyConfig,
) {
    logging::log_info(
        sink,
        buffer,
        &[Domain::Ai],
        "verifying agentic integration",
        log_fields! {
            "vendor" => vendor,
            // Booleans, not values: which shape arrived is the whole of what a
            // reader needs to tell a new-credential submission from one reusing
            // what is stored, and a boolean cannot leak.
            "hasPath" => config.path.is_some(),
            "newOauthToken" => config.oauth_token.is_some(),
            // AIC-FR-WNQR / AIC-FR-SXVA: the mode, whether a new gateway token
            // came with it, and how many author entries — never a value.
            //
            // AIC-FR-UFYH: Codex names its own modes, so the absent default
            // and the recognised spellings depend on the vendor.
            "authMode" => match (vendor_descriptor(vendor).map(|d| d.credential), config.auth_mode.as_deref()) {
                (Some(CredentialKind::ApiKey { .. }), None) => "api_key",
                (Some(CredentialKind::CodexToken { .. }), None) => "login_folder",
                (_, None) => "subscription",
                (Some(CredentialKind::CodexToken { .. }), Some(raw)) => {
                    CodexAuthMode::parse(raw).map_or("unrecognised", |m| m.as_str())
                }
                (_, Some(raw)) => AuthMode::parse(raw).map_or("unrecognised", |_| raw),
            },
            // AIC-FR-20: whether a new access token or a new API key came,
            // never its value.
            "newAccessToken" => config.access_token.is_some(),
            "newApiKey" => config.api_key.is_some(),
            "newGatewayToken" => config.gateway_token.is_some(),
            "envVars" => config.env_vars.as_ref().map_or(0, Vec::len),
        },
    );
}

pub(super) fn log_verify_outcome<S: LogSink + Clone + Send + 'static>(
    sink: &S,
    buffer: &'static LogBuffer,
    vendor: &str,
    result: &Result<AgenticIntegration, String>,
    duration_ms: u64,
) {
    match result {
        Ok(integration) => logging::log_info(
            sink,
            buffer,
            &[Domain::Ai],
            "agentic integration verified",
            log_fields! {
                "vendor" => vendor,
                "state" => format!("{:?}", integration.state),
                "keyState" => format!("{:?}", integration.key_state),
                "version" => integration.version.clone().unwrap_or_else(|| "none".into()),
                "models" => integration.models.len(),
                // AIC-FR-08: says whether the list came from the probe or from
                // the bundled catalog, so a stale list can be explained.
                "modelsOrigin" => format!("{:?}", integration.models_origin),
                "authMode" => format!("{:?}", integration.auth_mode),
                "codexAuthMode" => integration.codex_auth_mode.map_or("none", |m| m.as_str()),
                "durationMs" => duration_ms,
            },
        ),
        Err(error) => logging::log_error(
            sink,
            buffer,
            &[Domain::Ai],
            "agentic verification failed",
            log_fields! {
                "vendor" => vendor,
                // One of this module's own typed errors, which are fixed strings
                // chosen here (AIC-FR-05 / AIC-FR-26 / AIC-FR-27). No CLI output
                // is carried through: it can echo an argument, and `token_malformed` in
                // particular must never be able to quote the value that provoked
                // it.
                "error" => error.as_str(),
                "durationMs" => duration_ms,
            },
        ),
    }
}

/// A selection this module refused, which the author sees inline beside the row
/// they were changing and a reader of the Logs panel would otherwise not see at
/// all (AIC-FR-10).
///
/// A refusal is the one interesting half of a selection: an accepted one is
/// already legible from the record, while a refused one leaves the record
/// exactly as it was and is invisible from the outside. The value refused is
/// **not** carried — a model identifier the record does not offer is still the
/// author's text, and the typed error names what was wrong with it.
pub(super) fn log_selection_refused<S: LogSink + Clone + Send + 'static>(
    sink: &S,
    buffer: &'static LogBuffer,
    vendor: &str,
    selection: &'static str,
    turn_kind: Option<&str>,
    error: &str,
) {
    logging::log_warn(
        sink,
        buffer,
        &[Domain::Ai],
        "agentic selection refused",
        log_fields! {
            "vendor" => vendor,
            "selection" => selection,
            // The kind the caller named, or "default" where it named none.
            // It is an identifier the surface chooses from a closed set rather
            // than anything the author typed, so it is safe to carry even on
            // the `unknown_turn_kind` path — which is the one path where the
            // value is worth having, because it names what was wrong.
            "turnKind" => turn_kind.unwrap_or("default"),
            "error" => error,
        },
    );
}

pub(super) fn log_clear_outcome<S: LogSink + Clone + Send + 'static>(
    sink: &S,
    buffer: &'static LogBuffer,
    vendor: &str,
    result: &Result<Vec<AgenticIntegration>, String>,
) {
    match result {
        Ok(_) => logging::log_info(
            sink,
            buffer,
            &[Domain::Ai],
            "agentic integration cleared",
            log_fields! {
                "vendor" => vendor,
                // Whether this clear had a keychain entry to destroy, which is
                // what separates a real revocation from an idempotent no-op.
                "hadCredential" => vendor_descriptor(vendor)
                    .is_some_and(AgenticVendor::holds_credential),
            },
        ),
        Err(error) => logging::log_error(
            sink,
            buffer,
            &[Domain::Ai],
            "clearing agentic integration failed",
            // AIC-FR-GBLX: a code, never a store error text that can name a path.
            log_fields! { "vendor" => vendor, "error" => outcome_code(error.as_str()) },
        ),
    }
}

/// AIC-FR-GBLX: the outcome code of a refusal of this module. A code of this
/// module passes as it is. Any other text is a store error, which can name a
/// path, so it is the code `store_failed` and never its text.
pub(super) fn outcome_code(error: &str) -> &str {
    const CODES: &[&str] = &[
        ERR_UNKNOWN_VENDOR,
        ERR_NOT_VERIFIED,
        ERR_NOT_A_CLI_INTEGRATION,
        ERR_KEYCHAIN_UNAVAILABLE,
        ERR_NO_PROJECT,
        ERR_UNKNOWN_STAGE,
        ERR_UNKNOWN_BACKEND,
        ERR_STAGE_NOT_SERVED,
    ];
    if CODES.contains(&error) {
        error
    } else {
        "store_failed"
    }
}

/// AIC-FR-GBLX: one record for the outcome of a selection — the active
/// integration (`scope = "active"`) or the override of a project
/// (`scope = "project"`). `vendor` is `None` for a project override that was
/// cleared.
pub(super) fn log_selection_outcome<S: LogSink + Clone + Send + 'static, T>(
    sink: &S,
    buffer: &'static LogBuffer,
    scope: &str,
    vendor: Option<&str>,
    result: &Result<T, String>,
) {
    match result {
        Ok(_) => logging::log_info(
            sink,
            buffer,
            &[Domain::Ai],
            "agentic integration selected",
            log_fields! { "scope" => scope, "vendor" => vendor, "outcome" => "ok" },
        ),
        Err(error) => logging::log_warn(
            sink,
            buffer,
            &[Domain::Ai],
            "agentic integration selection refused",
            log_fields! { "scope" => scope, "vendor" => vendor, "outcome" => outcome_code(error) },
        ),
    }
}

/// AIC-FR-GBLX: one record for the outcome of a detection. Whether a binary
/// was found, and never its path.
pub(super) fn log_detect_outcome<S: LogSink + Clone + Send + 'static>(
    sink: &S,
    buffer: &'static LogBuffer,
    vendor: &str,
    result: &Result<DetectedBinary, String>,
) {
    match result {
        Ok(detected) => logging::log_info(
            sink,
            buffer,
            &[Domain::Ai],
            "agentic cli binary detection finished",
            log_fields! { "vendor" => vendor, "outcome" => "ok", "found" => detected.path.is_some() },
        ),
        Err(error) => logging::log_warn(
            sink,
            buffer,
            &[Domain::Ai],
            "agentic cli binary detection refused",
            log_fields! { "vendor" => vendor, "outcome" => outcome_code(error) },
        ),
    }
}
