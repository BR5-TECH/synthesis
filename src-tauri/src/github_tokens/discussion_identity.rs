//! Discussion write-identity resolution and the token-change event.
//!
//! Split from `github_tokens.rs` to keep that file under the line limit. The
//! parent re-exports the public items, so callers name them as before.

use std::sync::PoisonError;

use tauri::Manager;

use super::{
    resolve_binding, resolve_github_identity, GithubIdentity, GithubTokens, VerifyError,
    ERR_GITHUB_UNREACHABLE, ERR_IDENTITY_UNRESOLVED, ERR_INVALID_TOKEN, ERR_KEYCHAIN_UNAVAILABLE,
    ERR_TOKEN_MISSING, ERR_UNKNOWN_TOKEN,
};
use crate::global_settings::GlobalSettingsStore;
use crate::log_fields;
use crate::logging::{log_info, log_warn, Domain, BUFFER};
use crate::project_scope::events::EmitToProject;

/// GTS-FR-AEQO: the event emitted after the token registry or a project's token
/// binding changed. It carries no payload.
pub const GITHUB_TOKENS_CHANGED: &str = "github-tokens-changed";

/// GTS-FR-ZKOD: like [`resolve_github_identity`], except that a registry with no
/// token at all answers `Ok(None)` instead of a refusal.
///
/// `None` is the only extra answer: a single token, a bound token, and the
/// several-tokens-without-a-binding refusal all come back exactly as
/// `resolve_github_identity` returns them, so no state is ever resolved to an
/// arbitrary or a latest token. `CMS-comments-storage.md` (CMS-FR-12) reads
/// `None` as "write as the local participant".
pub fn resolve_github_identity_if_stored(
    store: &GlobalSettingsStore,
    project_key: &str,
) -> Result<Option<GithubIdentity>, String> {
    match resolve_github_identity(store, project_key) {
        Ok(identity) => Ok(Some(identity)),
        Err(e) if e == ERR_TOKEN_MISSING => Ok(None),
        Err(e) => Err(e),
    }
}

/// GTS-FR-UDYC: the token of the project, where its record has no account number and
/// nobody asked for it in this run. The answer counts as the ask.
pub(super) fn unnumbered(
    store: &GlobalSettingsStore,
    tokens: &GithubTokens,
    project_key: &str,
) -> Option<String> {
    let records = store.load_github_token_registry().ok()?;
    let bound = match project_key {
        "" => None,
        key => store.load_github_token_binding(key).ok()?,
    };
    let id = resolve_binding(&records, bound.as_deref()).token_id?;
    records.iter().find(|record| record.id == id && record.account_number.is_none())?;
    let mut asked = tokens.asked_for_number.lock().unwrap_or_else(PoisonError::into_inner);
    asked.insert(id.clone()).then_some(id)
}

/// GTS-FR-UDYC: write the account number of the token `id`, and nothing else. Whether the
/// token is good is not the question here, so a refusal changes no record.
pub(super) fn read_account_number(
    store: &GlobalSettingsStore,
    tokens: &GithubTokens,
    id: &str,
) -> Result<(), String> {
    let _guard = tokens.write_lock.lock().unwrap_or_else(PoisonError::into_inner);
    let mut records = store.load_github_token_registry()?;
    let record = records.iter_mut().find(|record| record.id == id).ok_or(ERR_UNKNOWN_TOKEN)?;
    let secret = tokens.secrets.get(id).ok().flatten().ok_or(ERR_KEYCHAIN_UNAVAILABLE)?;
    let identity =
        tokens.verifier.verify(&record.effective_host(), &secret).map_err(|e| match e {
            VerifyError::Rejected => ERR_INVALID_TOKEN.to_string(),
            VerifyError::Unreachable(_) => ERR_GITHUB_UNREACHABLE.to_string(),
            VerifyError::Limited(until) => crate::github_gate::limited_wire(until),
            VerifyError::TlsUntrusted(failure) => failure.wire(),
        })?;
    // The number of another account must not come under this login.
    if record.account_login.as_deref() != Some(identity.login.as_str()) {
        return Err(ERR_IDENTITY_UNRESOLVED.to_string());
    }
    record.account_number = identity.account_number;
    store.save_github_token_registry(records)
}

/// GTS-FR-UDYC: ask GitHub for the account number of a record of an earlier build, one
/// time in a run. The caller does not wait.
pub fn number_account_later<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    store: &GlobalSettingsStore,
    project_key: &str,
) {
    let Some(tokens) = app.try_state::<GithubTokens>() else { return };
    let Some(id) = unnumbered(store, &tokens, project_key) else { return };
    let app = app.clone();
    std::thread::spawn(move || {
        let (store, tokens) = (app.state::<GlobalSettingsStore>(), app.state::<GithubTokens>());
        let domains = [Domain::Backend, Domain::Remote];
        let fields = log_fields! { "token_id" => &id };
        match read_account_number(&store, &tokens, &id) {
            Ok(()) => {
                log_info(&app, &BUFFER, &domains, "github account number read", fields);
                // A surface that shows the person reads the identity again.
                let _ = app.emit_project(GITHUB_TOKENS_CHANGED, ());
            }
            Err(code) => log_warn(
                &app,
                &BUFFER,
                &domains,
                "github account number not read",
                log_fields! { "token_id" => &id, "error" => code },
            ),
        }
    });
}

/// GTS-FR-AEQO: tell every consumer of a resolved identity that it may be stale.
///
/// The emit result is discarded on purpose: an event must never fail the
/// operation it reports on, and a dropped event costs one stale label.
pub(super) fn emit_tokens_changed(app: &crate::runtime::AppHandle) {
    // RPR-FR-FZRA: a refusal of the token before says nothing about this one.
    crate::graduation::forget_pull_request_refusals();
    let _ = app.emit_project(GITHUB_TOKENS_CHANGED, ());
}
