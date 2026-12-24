//! The OAuth 2 sign-in of an `http` MCP server (MCS-FR-MGCJ to MCS-FR-QRIB).
//!
//! `rmcp`'s `auth` module does the protocol: discovery (RFC 9728, RFC 8414),
//! dynamic registration (RFC 7591), PKCE, the `resource` parameter (RFC 8707),
//! and refresh. This module gives it a credential store in the vault, listens
//! for the redirect on a loopback port, and answers the browser.

use std::sync::Arc;

use rmcp::transport::auth::{AuthorizationManager, AuthorizationRequest, AuthorizationSession};
use rmcp::transport::{AuthError, CredentialStore, StoredCredentials};
use serde::{Deserialize, Serialize};

use super::config::HttpTransport;
use super::connect::{is_loopback, ConnectError, ConnectRequest};
use super::secrets::{McpSecrets, SecretOwner, OAUTH_CLIENT_SECRET_SLOT, OAUTH_SLOT};
use super::status::McpFailure;
use crate::oauth_redirect::{
    answer, bind_callback, next_redirect, redirect_uri_of, state_of, Redirect,
};

/// MCS-FR-RBCD: the path of the redirect.
pub const CALLBACK_PATH: &str = "/callback";

/// The client a dynamic registration gave, kept for the next sign-in
/// (MCS-FR-PJNN, MCS-FR-SQWD, MCS-FR-QRIB).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Registration {
    pub client_id: String,
    pub redirect_uri: String,
}

/// MCS-FR-MGCJ: what the `oauth` slot holds, as one JSON string.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OAuthSlot {
    #[serde(default)]
    pub registration: Option<Registration>,
    #[serde(default)]
    pub credentials: Option<StoredCredentials>,
}

impl OAuthSlot {
    /// MCS-FR-MGCJ: a slot with a token is signed in.
    pub fn signed_in(&self) -> bool {
        self.credentials.as_ref().is_some_and(|c| c.token_response.is_some())
    }
}

/// Read the `oauth` slot. A value that does not decode reads as empty.
pub fn read_slot(
    secrets: &dyn McpSecrets,
    owner: &SecretOwner,
    server: &str,
) -> Result<OAuthSlot, AuthError> {
    let text = secrets
        .get(owner, server, OAUTH_SLOT)
        .map_err(|_| AuthError::CredentialStoreError("keychain_unavailable".into()))?;
    Ok(text.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default())
}

fn write_slot(
    secrets: &dyn McpSecrets,
    owner: &SecretOwner,
    server: &str,
    slot: &OAuthSlot,
) -> Result<(), AuthError> {
    let text = serde_json::to_string(slot)
        .map_err(|_| AuthError::CredentialStoreError("encode".into()))?;
    secrets
        .set(owner, server, OAUTH_SLOT, &text)
        .map_err(|_| AuthError::CredentialStoreError("keychain_unavailable".into()))
}

/// MCS-FR-SQWD, MCS-FR-QRIB: remove the tokens and keep the registered client.
pub fn drop_tokens(
    secrets: &dyn McpSecrets,
    owner: &SecretOwner,
    server: &str,
) -> Result<(), AuthError> {
    let mut slot = read_slot(secrets, owner, server)?;
    slot.credentials = None;
    write_slot(secrets, owner, server, &slot)
}

/// The credential store `rmcp` reads and writes the tokens through.
#[derive(Clone)]
pub struct VaultCredentialStore {
    pub secrets: Arc<dyn McpSecrets>,
    pub owner: SecretOwner,
    pub server: String,
}

#[async_trait::async_trait]
impl CredentialStore for VaultCredentialStore {
    async fn load(&self) -> Result<Option<StoredCredentials>, AuthError> {
        Ok(read_slot(self.secrets.as_ref(), &self.owner, &self.server)?.credentials)
    }

    async fn save(&self, credentials: StoredCredentials) -> Result<(), AuthError> {
        let mut slot = read_slot(self.secrets.as_ref(), &self.owner, &self.server)?;
        slot.credentials = Some(credentials);
        write_slot(self.secrets.as_ref(), &self.owner, &self.server, &slot)
    }

    async fn clear(&self) -> Result<(), AuthError> {
        drop_tokens(self.secrets.as_ref(), &self.owner, &self.server)
    }

    /// MCS-FR-SQWD: a refused refresh removes the tokens.
    async fn on_refresh_token_rejected(
        &self,
        _credentials: &StoredCredentials,
    ) -> Result<(), AuthError> {
        drop_tokens(self.secrets.as_ref(), &self.owner, &self.server)
    }
}

async fn new_manager(
    url: &str,
    client: reqwest013::Client,
    store: VaultCredentialStore,
) -> Result<AuthorizationManager, AuthError> {
    let mut manager = if is_loopback(url) {
        AuthorizationManager::new_allowing_private_addresses(url).await?
    } else {
        AuthorizationManager::new(url).await?
    };
    manager.with_client(client)?;
    manager.set_credential_store(store);
    Ok(manager)
}

/// MCS-FR-SZOY: the authorization of a connection, from the tokens in the vault.
/// `rmcp` refreshes a token that is about to expire, and refreshes one time
/// after a 401.
pub async fn authorized_manager(
    request: &ConnectRequest,
    http: &HttpTransport,
    client: reqwest013::Client,
) -> Result<AuthorizationManager, ConnectError> {
    let store = VaultCredentialStore {
        secrets: Arc::clone(&request.secrets),
        owner: request.owner.clone(),
        server: request.server.id.clone(),
    };
    let mut manager = new_manager(&http.url, client, store)
        .await
        .map_err(|_| ConnectError::Failure(McpFailure::OauthFailed))?;
    match manager.initialize_from_store().await {
        Ok(true) => {}
        Ok(false) => return Err(ConnectError::NeedsSignIn),
        Err(AuthError::HttpError(_)) => return Err(ConnectError::Failure(McpFailure::Unreachable)),
        Err(_) => return Err(ConnectError::Failure(McpFailure::OauthFailed)),
    }
    if let Some(client_id) = &http.client_id {
        let secret = request
            .secrets
            .get(&request.owner, &request.server.id, OAUTH_CLIENT_SECRET_SLOT)
            .map_err(|_| ConnectError::Failure(McpFailure::KeychainUnavailable))?;
        if let Some(secret) = secret {
            let redirect = read_slot(request.secrets.as_ref(), &request.owner, &request.server.id)
                .ok()
                .and_then(|slot| slot.registration.map(|r| r.redirect_uri))
                .unwrap_or_else(|| format!("http://127.0.0.1{CALLBACK_PATH}"));
            let config = rmcp::transport::auth::OAuthClientConfig::new(client_id.clone(), redirect)
                .with_client_secret(secret)
                .with_scopes(http.scopes.clone());
            manager
                .configure_client(config)
                .map_err(|_| ConnectError::Failure(McpFailure::OauthFailed))?;
        }
    }
    Ok(manager)
}

// ---------------------------------------------------------------------------
// The sign-in (MCS-FR-SAQY to MCS-FR-CMWV)
// ---------------------------------------------------------------------------

/// What one sign-in is given.
pub struct SignInRequest {
    /// Where the secrets of the server are (MCS-FR-SBND, MCS-FR-VHBK).
    pub owner: SecretOwner,
    pub server_id: String,
    pub http: HttpTransport,
    pub secrets: Arc<dyn McpSecrets>,
    /// MCS-FR-ZCPK: whether the record still has the trust fingerprint the
    /// sign-in started with.
    pub still_current: Box<dyn Fn() -> bool + Send + Sync>,
}

/// MCS-FR-SAQY to MCS-FR-GTTD: run one sign-in to its end. `open` shows the
/// authorization URL in the system browser. The caller bounds the whole sign-in
/// by [`SIGN_IN_LIMIT`] and by its cancel (MCS-FR-CMWV).
pub async fn sign_in(
    request: SignInRequest,
    open: impl FnOnce(&str) -> Result<(), ()>,
) -> Result<(), McpFailure> {
    let failed = |_| McpFailure::OauthFailed;
    let SignInRequest { owner, server_id, http, secrets, still_current } = request;
    let slot = read_slot(secrets.as_ref(), &owner, &server_id)
        .map_err(|_| McpFailure::KeychainUnavailable)?;

    // MCS-FR-PJNN: a registered client is reused on the port it was registered
    // with. When that port is taken, a new client is registered.
    let mut reuse = None;
    let listener = match (&http.client_id, http.callback_port, &slot.registration) {
        (None, None, Some(registration)) => {
            let port = url::Url::parse(&registration.redirect_uri).ok().and_then(|u| u.port());
            match bind_callback(port).await {
                Ok(listener) if port.is_some() => {
                    reuse = Some(registration.client_id.clone());
                    listener
                }
                _ => bind_callback(None).await.map_err(|_| McpFailure::OauthFailed)?,
            }
        }
        _ => bind_callback(http.callback_port).await.map_err(|_| McpFailure::OauthFailed)?,
    };
    let redirect_uri =
        redirect_uri_of(&listener, CALLBACK_PATH).map_err(|_| McpFailure::OauthFailed)?;

    let (client, _tls) = crate::tls::rig_http_client().map_err(|_| McpFailure::OauthFailed)?;
    let store = VaultCredentialStore {
        secrets: Arc::clone(&secrets),
        owner: owner.clone(),
        server: server_id.clone(),
    };
    let mut manager = new_manager(&http.url, client, store).await.map_err(|e| match e {
        AuthError::HttpError(_) => McpFailure::Unreachable,
        _ => McpFailure::OauthFailed,
    })?;
    let resolution = manager.resolve_metadata().await.map_err(|e| match e {
        AuthError::HttpError(_) => McpFailure::Unreachable,
        _ => McpFailure::OauthFailed,
    })?;
    manager.set_metadata(resolution.metadata);

    let mut authorization =
        AuthorizationRequest::new(redirect_uri.clone()).with_client_name("Synthesis");
    if !http.scopes.is_empty() {
        authorization = authorization.with_scopes(http.scopes.iter().cloned());
    }
    if let Some(client_id) = &http.client_id {
        authorization = authorization.with_preregistered_client(client_id.clone());
        let secret = secrets
            .get(&owner, &server_id, OAUTH_CLIENT_SECRET_SLOT)
            .map_err(|_| McpFailure::KeychainUnavailable)?;
        if let Some(secret) = secret {
            authorization = authorization.with_client_secret(secret);
        }
    } else if let Some(client_id) = &reuse {
        authorization = authorization.with_preregistered_client(client_id.clone());
    }
    let session =
        AuthorizationSession::new(manager, authorization).await.map_err(|(_, e)| failed(e))?;
    let expected_state = state_of(&session.auth_url).ok_or(McpFailure::OauthFailed)?;
    open(&session.auth_url).map_err(|_| McpFailure::OauthFailed)?;

    let (stream, redirect) = next_redirect(listener, &redirect_uri, &expected_state).await;
    let url = match redirect {
        Redirect::Code { url, .. } => url,
        Redirect::Error { .. } => {
            answer(stream, false).await;
            return Err(McpFailure::OauthFailed);
        }
    };
    // MCS-FR-ZCPK: a record that changed while the author signed in gets no
    // token. Checked before the exchange, and after it for a change during it.
    if !still_current() || session.handle_callback_url(&url).await.is_err() {
        answer(stream, false).await;
        return Err(McpFailure::OauthFailed);
    }
    if !still_current() {
        let _ = drop_tokens(secrets.as_ref(), &owner, &server_id);
        answer(stream, false).await;
        return Err(McpFailure::OauthFailed);
    }
    // MCS-FR-PJNN: keep the client for the next sign-in. A pre-registered
    // client is the record's, so nothing is kept for it.
    if http.client_id.is_none() {
        let client_id = session.get_credentials().await.map(|(client_id, _)| client_id).ok();
        let mut slot = read_slot(secrets.as_ref(), &owner, &server_id)
            .map_err(|_| McpFailure::KeychainUnavailable)?;
        if let Some(client_id) = client_id {
            slot.registration = Some(Registration { client_id, redirect_uri });
        }
        write_slot(secrets.as_ref(), &owner, &server_id, &slot)
            .map_err(|_| McpFailure::KeychainUnavailable)?;
    }
    answer(stream, true).await;
    Ok(())
}
