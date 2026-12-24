//! The sign-in through AWS IAM Identity Center and the credentials that come
//! from it (AWP-FR-BUQT .. AWP-FR-NKZY).

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::agentic::SecretString;
use crate::compute::manager::system_now_ms;
use crate::compute::{
    ComputeError, ERR_LOGIN, ERR_PROVIDER_INVALID, ERR_PROVISIONING_FAILED, ERR_TOKEN_REJECTED,
    ERR_VAULT,
};
use crate::github_tokens::SecretStore;
use crate::http::{Request, Response};
use crate::oauth_redirect::{answer, bind_callback, next_redirect, redirect_uri_of, Redirect};

/// AWP-FR-AQWX.
const CALLBACK_PATH: &str = "/oauth/callback";
/// The right to read the accounts and the roles of the user.
const SCOPE: &str = "sso:account:access";
const TIMEOUT: Duration = Duration::from_secs(30);
/// AWP-FR-SIIM: how long before its end a credential is replaced.
const MARGIN_MS: u64 = 5 * 60_000;

/// The two services of IAM Identity Center in one region.
#[derive(Clone, Debug, PartialEq)]
pub struct Endpoints {
    pub oidc: String,
    pub portal: String,
}

impl Endpoints {
    pub fn of(region: &str) -> Self {
        Self {
            oidc: format!("https://oidc.{region}.amazonaws.com"),
            portal: format!("https://portal.sso.{region}.amazonaws.com"),
        }
    }
}

/// The credentials of one role for a short time.
#[derive(Clone)]
pub struct RoleCredentials {
    pub access_key: String,
    pub secret_key: Arc<SecretString>,
    /// Empty where the credentials have none.
    pub session_token: Arc<SecretString>,
}

/// AWP-FR-WXNB: what the vault holds of a sign-in, as one JSON string.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Stored {
    start_url: String,
    region: String,
    client_id: String,
    client_secret: String,
    refresh_token: Option<String>,
}

/// One AWS account of the user (AWP-FR-RIIF).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Account {
    pub id: String,
    pub name: String,
}

struct Timed<T> {
    value: T,
    ends_at_ms: u64,
}

impl<T> Timed<T> {
    fn fresh(&self) -> bool {
        system_now_ms() + MARGIN_MS < self.ends_at_ms
    }
}

/// The vault entry of a saved login.
type Place = (Arc<dyn SecretStore>, String);

/// What the vault holds, and where. Its lock is never held during a request, so
/// a save or a removal of the provider does not wait for AWS.
struct Kept {
    stored: Stored,
    /// `None` until the author saves the provider, and after another login has
    /// the place.
    place: Option<Place>,
}

struct State {
    access: Option<Timed<Arc<SecretString>>>,
    roles: HashMap<(String, String), Timed<RoleCredentials>>,
}

/// One sign-in. Each call blocks, and one call at a time asks AWS.
pub struct Login {
    endpoints: Endpoints,
    kept: Mutex<Kept>,
    state: Mutex<State>,
    /// AWP-FR-QVEK. Apart from the state, so that a reader never waits.
    refused: AtomicBool,
}

pub fn login_required() -> ComputeError {
    ComputeError::new(
        ERR_LOGIN,
        "The AWS sign-in is not valid any more. Sign in again in Global settings, in the Compute section.",
    )
}

fn not_complete() -> ComputeError {
    ComputeError::new(ERR_LOGIN, "The AWS sign-in did not complete. Try to sign in again.")
}

fn no_answer(error: impl std::fmt::Display) -> ComputeError {
    ComputeError::new(
        ERR_PROVISIONING_FAILED,
        format!("The AWS sign-in service did not answer: {error}."),
    )
}

fn body_of(response: &Response) -> Value {
    serde_json::from_slice(&response.body).unwrap_or(Value::Null)
}

fn is_ok(response: &Response) -> bool {
    (200..300).contains(&response.status)
}

/// The JSON body of a `POST` to the sign-in service, or its refusal.
fn post(endpoints: &Endpoints, path: &str, body: &Value) -> Result<Response, ComputeError> {
    Request::post(&format!("{}{path}", endpoints.oidc), TIMEOUT)
        .json(body)
        .max_redirects(0)
        .statuses_as_responses()
        .send()
        .map_err(no_answer)
}

/// Whether the service refuses the request itself, and not only now. A refusal
/// names its error, and a proxy or a fault between does not.
fn is_refusal(response: &Response) -> bool {
    let body = body_of(response);
    let error = body["error"].as_str().unwrap_or_default();
    (400..=403).contains(&response.status) && !matches!(error, "" | "slow_down")
}

fn access_of(body: &Value) -> Option<Timed<Arc<SecretString>>> {
    let seconds = body["expiresIn"].as_u64()?;
    Some(Timed {
        value: Arc::new(SecretString::new(body["accessToken"].as_str()?.to_string())),
        ends_at_ms: system_now_ms() + seconds * 1000,
    })
}

fn random_text() -> Result<String, ComputeError> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|_| not_complete())?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

/// The start URL and the region as the author entered them, checked.
pub fn checked(start_url: &str, region: &str) -> Result<(String, String), ComputeError> {
    let invalid = |message: &str| ComputeError::new(ERR_PROVIDER_INVALID, message);
    let region = region.trim();
    if !super::is_region(region) {
        return Err(invalid("Enter the region of IAM Identity Center, for example us-east-1."));
    }
    let mut url = url::Url::parse(start_url.trim())
        .ok()
        .filter(|url| url.scheme() == "https" && url.host_str().is_some())
        .ok_or_else(|| {
            invalid("Enter the start URL of IAM Identity Center. It starts with https://.")
        })?;
    // The portal shows its address with a fragment, which the service refuses.
    url.set_fragment(None);
    url.set_query(None);
    Ok((url.as_str().trim_end_matches('/').to_string(), region.to_string()))
}

/// AWP-FR-BUQT, AWP-FR-AQWX: one sign-in to its end. `open` shows the page in
/// the system browser. The caller bounds the time and cancels by a drop.
pub async fn sign_in(
    endpoints: Endpoints,
    start_url: &str,
    region: &str,
    open: impl FnOnce(&str) -> Result<(), ()>,
) -> Result<Login, ComputeError> {
    let (start_url, region) = checked(start_url, region)?;
    let register = json!({
        "clientName": "Synthesis",
        "clientType": "public",
        "grantTypes": ["authorization_code", "refresh_token"],
        // A loopback redirect is registered with no port.
        "redirectUris": [format!("http://127.0.0.1{CALLBACK_PATH}")],
        "issuerUrl": start_url,
        "scopes": [SCOPE],
    });
    let client = ask(&endpoints, "/client/register", register).await?;
    if !is_ok(&client) {
        return Err(match is_refusal(&client) {
            true => ComputeError::new(
                ERR_PROVIDER_INVALID,
                "AWS refused the sign-in. Check the start URL and the region of IAM Identity Center.",
            ),
            false => no_answer(format!("status {}", client.status)),
        });
    }
    let client = body_of(&client);
    let (Some(client_id), Some(client_secret)) =
        (client["clientId"].as_str(), client["clientSecret"].as_str())
    else {
        return Err(not_complete());
    };

    let listener = bind_callback(None).await.map_err(|_| not_complete())?;
    let redirect_uri = redirect_uri_of(&listener, CALLBACK_PATH).map_err(|_| not_complete())?;
    let (state, verifier) = (random_text()?, random_text()?);
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let mut page =
        url::Url::parse(&format!("{}/authorize", endpoints.oidc)).map_err(|_| not_complete())?;
    page.query_pairs_mut()
        .append_pair("response_type", "code")
        .append_pair("client_id", client_id)
        .append_pair("redirect_uri", &redirect_uri)
        .append_pair("state", &state)
        .append_pair("code_challenge_method", "S256")
        .append_pair("code_challenge", &challenge)
        .append_pair("scopes", SCOPE);
    open(page.as_str()).map_err(|()| {
        ComputeError::new(ERR_LOGIN, "The browser did not open. Try to sign in again.")
    })?;

    let (stream, redirect) = next_redirect(listener, &redirect_uri, &state).await;
    let code = match &redirect {
        Redirect::Code { url, .. } => url::Url::parse(url).ok().and_then(|url| {
            url.query_pairs().find(|(key, _)| key == "code").map(|(_, code)| code.into_owned())
        }),
        Redirect::Error { .. } => None,
    };
    let Some(code) = code else {
        answer(stream, false).await;
        return Err(not_complete());
    };
    let token = json!({
        "clientId": client_id,
        "clientSecret": client_secret,
        "grantType": "authorization_code",
        "code": code,
        "codeVerifier": verifier,
        "redirectUri": redirect_uri,
    });
    let token = ask(&endpoints, "/token", token).await;
    let body = token.as_ref().ok().filter(|token| is_ok(token)).map(body_of);
    let access = body.as_ref().and_then(access_of);
    answer(stream, access.is_some()).await;
    let access = match (access, token) {
        (Some(access), _) => access,
        (None, Err(error)) => return Err(error),
        (None, Ok(_)) => return Err(not_complete()),
    };
    let refresh = body.and_then(|body| body["refreshToken"].as_str().map(str::to_string));
    let stored = Stored {
        start_url,
        region,
        client_id: client_id.to_string(),
        client_secret: client_secret.to_string(),
        refresh_token: refresh,
    };
    Ok(Login::new(endpoints, stored, Some(access), None))
}

/// A `POST` from an async caller.
async fn ask(endpoints: &Endpoints, path: &str, body: Value) -> Result<Response, ComputeError> {
    let (endpoints, path) = (endpoints.clone(), path.to_string());
    tokio::task::spawn_blocking(move || post(&endpoints, &path, &body))
        .await
        .map_err(|_| not_complete())?
}

impl Login {
    fn new(
        endpoints: Endpoints,
        stored: Stored,
        access: Option<Timed<Arc<SecretString>>>,
        place: Option<Place>,
    ) -> Self {
        Self {
            endpoints,
            kept: Mutex::new(Kept { stored, place }),
            state: Mutex::new(State { access, roles: HashMap::new() }),
            refused: AtomicBool::new(false),
        }
    }

    /// The saved login of a provider, from the text of its vault entry. A login
    /// whose entry is gone or damaged is a refused one, so that the author hears
    /// of it. A test gives other `endpoints`.
    pub fn open(place: Place, text: Option<&str>, endpoints: Option<Endpoints>) -> Self {
        let stored: Option<Stored> = text.and_then(|text| serde_json::from_str(text).ok());
        let lost = stored.is_none();
        let stored = stored.unwrap_or_default();
        let endpoints = endpoints.unwrap_or_else(|| Endpoints::of(&stored.region));
        let login = Self::new(endpoints, stored, None, Some(place));
        if lost {
            login.refuse();
        }
        login
    }

    fn kept(&self) -> MutexGuard<'_, Kept> {
        self.kept.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// AWP-FR-QVEK: whether AWS refused this login.
    pub fn is_refused(&self) -> bool {
        self.refused.load(Ordering::SeqCst)
    }

    fn refuse(&self) -> ComputeError {
        if !self.refused.swap(true, Ordering::SeqCst) {
            crate::logging::log_warn(
                &crate::logging::Unpublished,
                &crate::logging::BUFFER,
                &[crate::logging::Domain::Backend, crate::logging::Domain::Remote],
                "compute sign-in is not valid any more",
                crate::log_fields! { "outcome" => ERR_LOGIN },
            );
        }
        login_required()
    }

    /// The start URL and the region that the author signed in with.
    pub fn origin(&self) -> (String, String) {
        let kept = self.kept();
        (kept.stored.start_url.clone(), kept.stored.region.clone())
    }

    /// Another login has the place in the vault now, so this one writes no more.
    pub fn release(&self) {
        self.kept().place = None;
    }

    /// AWP-FR-WXNB: put the login in the vault. Each later change goes there.
    pub fn keep(&self, place: Place) -> Result<(), ComputeError> {
        let mut kept = self.kept();
        write(&place, &kept.stored)?;
        kept.place = Some(place);
        Ok(())
    }

    /// The access token, from a refresh where the held one ends soon
    /// (AWP-FR-SIIM).
    fn access(&self, state: &mut State) -> Result<Arc<SecretString>, ComputeError> {
        if let Some(access) = state.access.as_ref().filter(|access| access.fresh()) {
            return Ok(access.value.clone());
        }
        let stored = self.kept().stored.clone();
        let Some(refresh) = stored.refresh_token else { return Err(self.refuse()) };
        let body = json!({
            "clientId": stored.client_id,
            "clientSecret": stored.client_secret,
            "grantType": "refresh_token",
            "refreshToken": refresh,
        });
        let response = post(&self.endpoints, "/token", &body)?;
        if !is_ok(&response) {
            return Err(match is_refusal(&response) {
                true => self.refuse(),
                false => no_answer(format!("status {}", response.status)),
            });
        }
        let body = body_of(&response);
        let access = access_of(&body).ok_or_else(|| no_answer("the answer has no token"))?;
        let token = access.value.clone();
        state.access = Some(access);
        if let Some(next) = body["refreshToken"].as_str() {
            let mut kept = self.kept();
            kept.stored.refresh_token = Some(next.to_string());
            // A provider that is removed has no entry, and gets none again.
            let place =
                kept.place.as_ref().filter(|(store, id)| !matches!(store.get(id), Ok(None)));
            if let Some(place) = place {
                // The new token works from memory also where the vault fails.
                if let Err(error) = write(place, &kept.stored) {
                    crate::logging::log_warn(
                        &crate::logging::Unpublished,
                        &crate::logging::BUFFER,
                        &[crate::logging::Domain::Backend],
                        "compute sign-in not stored",
                        crate::log_fields! { "outcome" => error.code },
                    );
                }
            }
        }
        Ok(token)
    }

    /// One read of the portal, with one new access token after a 401.
    fn portal(
        &self,
        state: &mut State,
        path: &str,
        query: &[(&str, &str)],
    ) -> Result<Value, ComputeError> {
        if self.is_refused() {
            return Err(login_required());
        }
        let mut url = url::Url::parse(&format!("{}{path}", self.endpoints.portal))
            .map_err(|_| no_answer("the address is not valid"))?;
        url.query_pairs_mut().extend_pairs(query);
        for last in [false, true] {
            let token = self.access(state)?;
            let response = Request::get(url.as_str(), TIMEOUT)
                .credential("x-amz-sso_bearer_token", token.expose())
                .statuses_as_responses()
                .send()
                .map_err(no_answer)?;
            match response.status {
                200..=299 => return Ok(body_of(&response)),
                401 if last => return Err(self.refuse()),
                401 => state.access = None,
                // AWP-FR-NKZY.
                403 | 404 => {
                    return Err(ComputeError::new(
                        ERR_TOKEN_REJECTED,
                        "AWS refuses this account and role. Sign in again and choose another role.",
                    ))
                }
                status => return Err(no_answer(format!("status {status}"))),
            }
        }
        Err(self.refuse())
    }

    /// Every entry of one list of the portal, over its pages.
    fn all(
        &self,
        path: &str,
        list: &str,
        query: &[(&str, &str)],
    ) -> Result<Vec<Value>, ComputeError> {
        let mut state = self.lock();
        let mut entries = Vec::new();
        let mut next = String::new();
        loop {
            let mut query = query.to_vec();
            query.push(("max_result", "100"));
            if !next.is_empty() {
                query.push(("next_token", &next));
            }
            let body = self.portal(&mut state, path, &query)?;
            entries.extend(body[list].as_array().cloned().unwrap_or_default());
            match body["nextToken"].as_str() {
                Some(token) if !token.is_empty() && token != next => next = token.to_string(),
                _ => return Ok(entries),
            }
        }
    }

    /// AWP-FR-RIIF.
    pub fn accounts(&self) -> Result<Vec<Account>, ComputeError> {
        let text = |value: &Value| value.as_str().unwrap_or_default().to_string();
        let mut accounts: Vec<Account> = self
            .all("/assignment/accounts", "accountList", &[])?
            .iter()
            .map(|a| Account { id: text(&a["accountId"]), name: text(&a["accountName"]) })
            .collect();
        accounts.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
        Ok(accounts)
    }

    pub fn roles(&self, account: &str) -> Result<Vec<String>, ComputeError> {
        let listed = self.all("/assignment/roles", "roleList", &[("account_id", account)])?;
        let mut roles: Vec<String> =
            listed.iter().filter_map(|r| Some(r["roleName"].as_str()?.to_string())).collect();
        roles.sort();
        Ok(roles)
    }

    /// Forget the role credentials, so that the next call gets new ones.
    pub fn forget_credentials(&self) {
        self.lock().roles.clear();
    }

    /// The credentials of one role.
    pub fn credentials(&self, account: &str, role: &str) -> Result<RoleCredentials, ComputeError> {
        let mut state = self.lock();
        let key = (account.to_string(), role.to_string());
        if let Some(held) = state.roles.get(&key).filter(|held| held.fresh()) {
            return Ok(held.value.clone());
        }
        let query = [("account_id", account), ("role_name", role)];
        let body = self.portal(&mut state, "/federation/credentials", &query)?;
        let role = &body["roleCredentials"];
        let text = |name: &str| role[name].as_str().map(str::to_string);
        let (Some(access_key), Some(secret), Some(token), Some(ends_at_ms)) = (
            text("accessKeyId"),
            text("secretAccessKey"),
            text("sessionToken"),
            role["expiration"].as_u64(),
        ) else {
            return Err(no_answer("the answer has no credentials"));
        };
        let value = RoleCredentials {
            access_key,
            secret_key: Arc::new(SecretString::new(secret)),
            session_token: Arc::new(SecretString::new(token)),
        };
        state.roles.insert(key, Timed { value: value.clone(), ends_at_ms });
        Ok(value)
    }
}

fn write((store, id): &Place, stored: &Stored) -> Result<(), ComputeError> {
    let vault = || ComputeError::new(ERR_VAULT, "The system keychain is not available.");
    let text = serde_json::to_string(stored).map_err(|_| vault())?;
    store.set(id, &text).map_err(|_| vault())
}
