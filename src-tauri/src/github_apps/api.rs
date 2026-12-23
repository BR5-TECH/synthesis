//! The requests of an App to GitHub (GAC-FR-IDRH, GAC-FR-RXDK, GAC-FR-GPFS).

use std::collections::BTreeMap;
use std::time::Duration;

use serde_json::{json, Value};

use crate::agentic::SecretString;
use crate::github_tokens::{github_api_base, GITHUB_API_VERSION};
use crate::http::{HttpError, Request};

const TIMEOUT: Duration = Duration::from_secs(15);

/// What `GET /app` says about an App.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AppFacts {
    pub slug: String,
    pub name: String,
    pub permissions: BTreeMap<String, String>,
    /// The organization that owns the App, or `None` for a user.
    pub organization: Option<String>,
}

/// One entry of `GET /app/installations`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InstalledOn {
    pub account: String,
    pub url: String,
    pub suspended: bool,
    pub permissions: BTreeMap<String, String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Installation {
    pub id: u64,
    pub suspended: bool,
}

pub struct MintedToken {
    pub secret: SecretString,
    /// Unix seconds.
    pub expires_at: i64,
}

#[derive(Clone, Debug)]
pub enum AppApiError {
    /// GitHub refused the App ID and the key.
    Rejected,
    /// The installation is suspended.
    Suspended,
    TlsUntrusted(crate::tls::TlsFailure),
    /// GitHub limits the App until this Unix second (GTC-FR-HZXW).
    Limited(u64),
    Unreachable,
}

pub trait GithubAppApi: Send + Sync {
    fn app(&self, host: &str, jwt: &SecretString) -> Result<AppFacts, AppApiError>;
    /// The accounts that installed the App, up to 100.
    fn installations(
        &self,
        host: &str,
        jwt: &SecretString,
    ) -> Result<Vec<InstalledOn>, AppApiError>;
    /// `Ok(None)` where the App is not installed on the repository.
    fn installation(
        &self,
        host: &str,
        jwt: &SecretString,
        owner: &str,
        repo: &str,
    ) -> Result<Option<Installation>, AppApiError>;
    /// A token for the one repository `repo`.
    fn mint(
        &self,
        host: &str,
        jwt: &SecretString,
        installation: u64,
        repo: &str,
    ) -> Result<MintedToken, AppApiError>;
}

pub struct HttpGithubAppApi;

impl GithubAppApi for HttpGithubAppApi {
    fn app(&self, host: &str, jwt: &SecretString) -> Result<AppFacts, AppApiError> {
        app_at(&github_api_base(host), jwt)
    }

    fn installations(
        &self,
        host: &str,
        jwt: &SecretString,
    ) -> Result<Vec<InstalledOn>, AppApiError> {
        installations_at(&github_api_base(host), jwt)
    }

    fn installation(
        &self,
        host: &str,
        jwt: &SecretString,
        owner: &str,
        repo: &str,
    ) -> Result<Option<Installation>, AppApiError> {
        installation_at(&github_api_base(host), jwt, owner, repo)
    }

    fn mint(
        &self,
        host: &str,
        jwt: &SecretString,
        installation: u64,
        repo: &str,
    ) -> Result<MintedToken, AppApiError> {
        mint_at(&github_api_base(host), jwt, installation, repo)
    }
}

/// GTC-FR-YESM: who signed `jwt`. Each request has a new JWT, so the App names
/// the credential at the request gate. A text that is no JWT names itself.
fn issuer_of(jwt: &str) -> String {
    use base64::Engine as _;
    let claims = jwt.split('.').nth(1).and_then(|part| {
        let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(part).ok()?;
        serde_json::from_slice::<Value>(&bytes).ok()
    });
    let issuer = claims.as_ref().and_then(|claims| claims.get("iss")).and_then(Value::as_str);
    issuer.unwrap_or(jwt).to_string()
}

/// One read as the App `app_id`, with a JWT that no other call has.
#[cfg(test)]
pub(crate) fn app_facts_at(api: &str, app_id: u64, issued: u64) -> Result<AppFacts, AppApiError> {
    use base64::Engine as _;
    let claims = json!({ "iss": app_id.to_string(), "iat": issued }).to_string();
    let claims = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(claims);
    app_at(api, &SecretString::new(format!("e30.{claims}.x")))
}

/// One request. The status classes come back as they are; the text of a
/// failure never does, because it can echo the request.
fn send(request: Request, jwt: &SecretString) -> Result<(u16, Value), AppApiError> {
    let request = request
        .bearer(jwt.expose())
        // GitHub redirects a repository that was renamed or moved.
        .credential_to_same_host()
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", GITHUB_API_VERSION)
        .header("User-Agent", "synthesis")
        .statuses_as_responses();
    let mark = crate::github_gate::mark_of(issuer_of(jwt.expose()).as_bytes());
    let response = crate::github_gate::send_marked(request, mark).map_err(|error| match error {
        HttpError::Tls(failure) => AppApiError::TlsUntrusted(failure),
        HttpError::GithubLimited(until) => AppApiError::Limited(until),
        _ => AppApiError::Unreachable,
    })?;
    let body = response.text().ok().and_then(|text| serde_json::from_str(text).ok());
    match response.status {
        401 => Err(AppApiError::Rejected),
        status @ 200..=299 => Ok((status, body.ok_or(AppApiError::Unreachable)?)),
        status => Ok((status, body.unwrap_or(Value::Null))),
    }
}

pub(super) fn app_at(api: &str, jwt: &SecretString) -> Result<AppFacts, AppApiError> {
    let (status, body) = send(Request::get(&format!("{api}/app"), TIMEOUT), jwt)?;
    if !(200..300).contains(&status) {
        return Err(AppApiError::Unreachable);
    }
    facts_from(&body).ok_or(AppApiError::Unreachable)
}

pub(super) fn installations_at(
    api: &str,
    jwt: &SecretString,
) -> Result<Vec<InstalledOn>, AppApiError> {
    let url = format!("{api}/app/installations?per_page=100");
    let (status, body) = send(Request::get(&url, TIMEOUT), jwt)?;
    let rows = body.as_array().filter(|_| (200..300).contains(&status));
    let text = |row: &Value, path: &str| {
        row.pointer(path).and_then(Value::as_str).unwrap_or_default().to_string()
    };
    Ok(rows
        .ok_or(AppApiError::Unreachable)?
        .iter()
        .map(|row| InstalledOn {
            account: text(row, "/account/login"),
            url: text(row, "/html_url"),
            suspended: row.get("suspended_at").is_some_and(|at| !at.is_null()),
            permissions: permissions_of(row),
        })
        .collect())
}

pub(super) fn installation_at(
    api: &str,
    jwt: &SecretString,
    owner: &str,
    repo: &str,
) -> Result<Option<Installation>, AppApiError> {
    let url = format!("{api}/repos/{owner}/{repo}/installation");
    let (status, body) = send(Request::get(&url, TIMEOUT), jwt)?;
    match status {
        404 => Ok(None),
        200..=299 => Ok(Some(Installation {
            id: body.get("id").and_then(Value::as_u64).ok_or(AppApiError::Unreachable)?,
            suspended: body.get("suspended_at").is_some_and(|at| !at.is_null()),
        })),
        _ => Err(AppApiError::Unreachable),
    }
}

pub(super) fn mint_at(
    api: &str,
    jwt: &SecretString,
    installation: u64,
    repo: &str,
) -> Result<MintedToken, AppApiError> {
    let url = format!("{api}/app/installations/{installation}/access_tokens");
    let request = Request::post(&url, TIMEOUT).json(&json!({ "repositories": [repo] }));
    let (status, body) = send(request, jwt)?;
    match status {
        200..=299 => {
            let text = |key: &str| body.get(key).and_then(Value::as_str);
            let secret = text("token").filter(|t| !t.is_empty()).ok_or(AppApiError::Unreachable)?;
            Ok(MintedToken {
                secret: SecretString::new(secret.to_string()),
                // A time that cannot be read makes the token one that is not kept.
                expires_at: text("expires_at").and_then(unix_seconds).unwrap_or(0),
            })
        }
        403 => Err(AppApiError::Suspended),
        _ => Err(AppApiError::Unreachable),
    }
}

fn facts_from(body: &Value) -> Option<AppFacts> {
    let slug = body.get("slug")?.as_str()?.to_string();
    let name = body.get("name").and_then(Value::as_str).unwrap_or(&slug).to_string();
    let organization = (body.pointer("/owner/type").and_then(Value::as_str)
        == Some("Organization"))
    .then(|| body.pointer("/owner/login").and_then(Value::as_str).map(str::to_string))
    .flatten();
    Some(AppFacts { slug, name, permissions: permissions_of(body), organization })
}

fn permissions_of(value: &Value) -> BTreeMap<String, String> {
    value
        .get("permissions")
        .and_then(Value::as_object)
        .map(|all| {
            all.iter()
                .filter_map(|(name, level)| Some((name.clone(), level.as_str()?.to_string())))
                .collect()
        })
        .unwrap_or_default()
}

/// The Unix time of `YYYY-MM-DDThh:mm:ssZ`, the one form GitHub writes.
pub(crate) fn unix_seconds(text: &str) -> Option<i64> {
    let (date, time) = text.strip_suffix('Z')?.split_once('T')?;
    let three = |text: &str, by: char| -> Option<[i64; 3]> {
        let mut parts = text.split(by).map(|part| part.parse::<i64>().ok());
        let found = [parts.next()??, parts.next()??, parts.next()??];
        parts.next().is_none().then_some(found)
    };
    let [year, month, day] = three(date, '-')?;
    let [hour, minute, second] = three(time.split('.').next()?, ':')?;
    let valid = (1970..=9999).contains(&year)
        && (1..=12).contains(&month)
        && (1..=31).contains(&day)
        && (0..24).contains(&hour)
        && (0..60).contains(&minute)
        && (0..=60).contains(&second);
    if !valid {
        return None;
    }
    // The days since 1970-01-01, with a year that starts in March.
    let shifted = if month <= 2 { year - 1 } else { year };
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let days = 365 * shifted + shifted / 4 - shifted / 100 + shifted / 400 + day_of_year - 719_468;
    Some(days * 86_400 + hour * 3600 + minute * 60 + second)
}
