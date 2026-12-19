//! The push and the fetch of the exchange branch (GBX-FR-LXZE, GBX-FR-NOQC).
//!
//! Both go through an anonymous remote of the endpoint's URL, so the
//! project's own remote configuration is not changed. The secret goes to
//! libgit2 through the credential callback of `crate::git` alone.

use std::cell::RefCell;

use super::{ExchangeEndpoint, ExchangeError, ERR_FETCH_FAILED, ERR_PUSH_REJECTED};

/// The secret of an endpoint, as text to mask.
fn secrets(endpoint: &ExchangeEndpoint) -> Vec<&str> {
    endpoint.token.iter().map(|t| t.expose()).filter(|t| !t.is_empty()).collect()
}

/// GBX-FR-MRUE, GBX-FR-PZLR, GBX-FR-NOQC: push one refspec. A transport
/// failure or a refused ref gives `exchange_push_rejected` with the remote's
/// message. libgit2 sends only the objects the remote does not hold.
pub(super) fn push(
    repo: &git2::Repository,
    endpoint: &ExchangeEndpoint,
    refspec: &str,
) -> Result<(), ExchangeError> {
    let masked = secrets(endpoint);
    let mut remote = repo
        .remote_anonymous(&endpoint.transfer_url)
        .map_err(|_| ExchangeError::new(ERR_PUSH_REJECTED))?;
    let rejection = RefCell::new(None::<String>);
    let mut callbacks = git2::RemoteCallbacks::new();
    crate::git::install_credentials(&mut callbacks, endpoint.token.as_ref().map(|t| t.expose()));
    callbacks.push_update_reference(|_reference, status| {
        if let Some(reason) = status {
            *rejection.borrow_mut() = Some(reason.to_string());
        }
        Ok(())
    });
    let mut options = git2::PushOptions::new();
    options.remote_callbacks(callbacks);
    if let Err(error) = remote.push(&[refspec], Some(&mut options)) {
        let class = crate::git::classify_transfer_error(&error);
        return Err(ExchangeError::with_message(ERR_PUSH_REJECTED, &class, &masked));
    }
    if let Some(reason) = rejection.borrow().as_deref() {
        return Err(ExchangeError::with_message(ERR_PUSH_REJECTED, reason, &masked));
    }
    Ok(())
}

/// GBX-FR-YTPA, GBX-FR-JTIA: fetch `branch` into the private ref `into`.
/// `Ok(None)` where the remote does not hold the branch.
pub(super) fn fetch(
    repo: &git2::Repository,
    endpoint: &ExchangeEndpoint,
    branch: &str,
    into: &str,
) -> Result<Option<git2::Oid>, ExchangeError> {
    let masked = secrets(endpoint);
    // A ref left from an earlier fetch must not read as this fetch's tip.
    if let Ok(mut held) = repo.find_reference(into) {
        let _ = held.delete();
    }
    let mut remote = repo
        .remote_anonymous(&endpoint.transfer_url)
        .map_err(|_| ExchangeError::new(ERR_FETCH_FAILED))?;
    let mut callbacks = git2::RemoteCallbacks::new();
    crate::git::install_credentials(&mut callbacks, endpoint.token.as_ref().map(|t| t.expose()));
    let mut options = git2::FetchOptions::new();
    options.remote_callbacks(callbacks);
    options.download_tags(git2::AutotagOption::None);
    let refspec = format!("+refs/heads/{branch}:{into}");
    if let Err(error) = remote.fetch(&[refspec.as_str()], Some(&mut options), None) {
        let class = crate::git::classify_transfer_error(&error);
        return Err(ExchangeError::with_message(ERR_FETCH_FAILED, &class, &masked));
    }
    Ok(repo.find_reference(into).ok().and_then(|r| r.target()))
}
