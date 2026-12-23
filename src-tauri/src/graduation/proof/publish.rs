//! The publish of a saved proof page to the GitHub Pages site of the
//! repository (`POD-proof-of-delivery.md` POD-FR-PPPU, POD-FR-DSXH,
//! POD-FR-FQXQ).
//!
//! The page is written as one commit on the Pages source branch through the
//! GitHub contents API, which commits and pushes the branch in one request. So
//! no local branch is checked out, and the working copy of the author is not
//! touched. Nothing here runs unless the author asks for the publish.

use std::sync::Arc;
use std::time::Duration;

use base64::Engine as _;
use tauri::Manager;

use super::*;

/// POD-FR-PPPU: where the Pages site of a repository is built from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PagesSource {
    pub branch: String,
    /// `/` or `/docs`, as GitHub names it.
    pub folder: String,
    /// The address of the site, where GitHub reports one.
    pub html_url: Option<String>,
}

/// The repository a publish writes to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PagesRepository {
    pub host: String,
    pub owner: String,
    pub repo: String,
}

/// POD-FR-PPPU, POD-FR-DSXH: the three GitHub calls of a publish. A seam, so a
/// test answers them with no network.
pub trait PagesApi: Send + Sync {
    /// The Pages source, or `None` where the repository has no Pages site.
    fn source(&self, secret: &str, target: &PagesRepository)
        -> Result<Option<PagesSource>, String>;
    /// The blob id of `path` on `branch`, or `None` where the branch holds no
    /// such file.
    fn file_sha(
        &self,
        secret: &str,
        target: &PagesRepository,
        branch: &str,
        path: &str,
    ) -> Result<Option<String>, String>;
    /// Commit `bytes` at `path` on `branch`, under `message`.
    fn put_file(
        &self,
        secret: &str,
        target: &PagesRepository,
        write: &PagesWrite<'_>,
    ) -> Result<(), String>;
}

/// POD-FR-DSXH: one write of the page.
pub struct PagesWrite<'a> {
    pub branch: &'a str,
    pub path: &'a str,
    pub message: &'a str,
    pub bytes: &'a [u8],
    /// The blob the write replaces, where the branch holds the file already.
    pub sha: Option<&'a str>,
}

/// The managed seam of the publish. Production manages none and uses the
/// HTTP client.
pub struct PagesSeam(pub Arc<dyn PagesApi>);

/// POD-FR-DSXH: the path of the page on the Pages source branch.
pub fn pages_path(folder: &str, run_id: &str) -> String {
    let folder = folder.trim_matches('/');
    if folder.is_empty() {
        format!("proofs/{run_id}.html")
    } else {
        format!("{folder}/proofs/{run_id}.html")
    }
}

/// POD-FR-DSXH: the URL of the published page.
pub fn page_url(source: &PagesSource, target: &PagesRepository, run_id: &str) -> String {
    let base = source.html_url.clone().unwrap_or_else(|| {
        format!("https://{}.github.io/{}/", target.owner.to_lowercase(), target.repo)
    });
    format!("{}/proofs/{run_id}.html", base.trim_end_matches('/'))
}

/// POD-FR-PPPU / POD-FR-DSXH: publish `bytes`, the saved page of `run`, and
/// answer the URL of the page.
pub fn publish<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &GraduationRun,
    bytes: &[u8],
) -> Result<String, String> {
    use crate::project::OpenProject as _;
    let root = app
        .open_project_state()
        .and_then(|state| state.require_root().ok())
        .ok_or_else(|| ERR_NO_PROJECT_OPEN.to_string())?;
    let target = origin_repository(app, &root)?;
    let secret = token_for(app, &run.project_key, &target.host)?;
    let api = match app.try_state::<PagesSeam>() {
        Some(seam) => seam.0.clone(),
        None => Arc::new(HttpPages::for_host(&target.host)) as Arc<dyn PagesApi>,
    };
    let source =
        api.source(&secret, &target)?.ok_or_else(|| ERR_PAGES_NOT_CONFIGURED.to_string())?;
    // POD-FR-DSXH / GTC-FR-JWOL: the check runs before the first write.
    crate::git::write_guard::commands::require_branch_write(
        app,
        &root,
        Some(&source.branch),
        "publish_proof",
    )?;
    let path = pages_path(&source.folder, &run.id);
    let sha = api.file_sha(&secret, &target, &source.branch, &path)?;
    let message = proof_message(run);
    let write = PagesWrite {
        branch: &source.branch,
        path: &path,
        message: &message,
        bytes,
        sha: sha.as_deref(),
    };
    api.put_file(&secret, &target, &write)?;
    Ok(page_url(&source, &target, &run.id))
}

/// GTC: the GitHub repository of the `origin` remote of the project.
fn origin_repository<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    root: &crate::fs::RootFs,
) -> Result<PagesRepository, String> {
    let remotes = crate::github_publication::configured_remotes(root);
    let origin = remotes
        .iter()
        .find(|remote| remote.name == "origin")
        .or_else(|| remotes.first())
        .ok_or_else(|| crate::git::fetch::ERR_NO_REMOTE_CONFIGURED.to_string())?;
    let repository = crate::github_publication::remotes::parse_remote_repository(&origin.url)
        .ok_or_else(|| crate::git::pull_requests::ERR_NOT_A_GITHUB_REMOTE.to_string())?;
    let known = app
        .try_state::<crate::global_settings::GlobalSettingsStore>()
        .map(|store| crate::github_tokens::known_github_hosts(&store))
        .unwrap_or_default();
    if !crate::github_tokens::is_github_host(&repository.host, &known) {
        return Err(crate::git::pull_requests::ERR_NOT_A_GITHUB_REMOTE.to_string());
    }
    Ok(PagesRepository { host: repository.host, owner: repository.owner, repo: repository.repo })
}

/// GTS-FR-13: the token of the project for `host`. The secret is held for this
/// one publish and never logged.
fn token_for<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    project_key: &str,
    host: &str,
) -> Result<String, String> {
    let store = app
        .try_state::<crate::global_settings::GlobalSettingsStore>()
        .ok_or_else(|| crate::github_tokens::ERR_GITHUB_UNREACHABLE.to_string())?;
    let tokens = app
        .try_state::<crate::github_tokens::GithubTokens>()
        .ok_or_else(|| crate::github_tokens::ERR_GITHUB_UNREACHABLE.to_string())?;
    crate::github_tokens::resolve_github_token_secret(&store, &tokens, project_key, host)
}

/// The production client of the publish.
pub struct HttpPages {
    api: String,
}

/// The whole budget of one call.
const TIMEOUT: Duration = Duration::from_secs(30);

impl HttpPages {
    /// The client for the API base `api`, so a test can answer from a local server.
    #[cfg(test)]
    pub(crate) fn at(api: &str) -> Self {
        HttpPages { api: api.to_string() }
    }

    pub fn for_host(host: &str) -> Self {
        HttpPages { api: crate::github_tokens::github_api_base(host) }
    }

    fn call(&self, secret: &str, call: crate::http::Request) -> crate::http::Request {
        call.bearer(secret)
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", crate::github_tokens::GITHUB_API_VERSION)
            .header("User-Agent", "synthesis")
            .statuses_as_responses()
    }
}

/// GTC-FR-YESM: one request through the gate of GitHub.
fn send(request: crate::http::Request) -> Result<crate::http::Response, String> {
    crate::github_gate::send(request).map_err(|error| match error {
        crate::http::HttpError::GithubLimited(until) => crate::github_gate::limited_wire(until),
        _ => crate::github_tokens::ERR_GITHUB_UNREACHABLE.to_string(),
    })
}

/// GTC: a GitHub answer as one of the typed errors, never the text of the
/// transport, which can echo the request.
fn status_error(status: Option<u16>) -> String {
    match status {
        Some(401 | 403) => crate::git::pull_requests::ERR_GITHUB_TOKEN_REJECTED.to_string(),
        _ => crate::github_tokens::ERR_GITHUB_UNREACHABLE.to_string(),
    }
}

fn json_of(response: &crate::http::Response) -> Result<serde_json::Value, String> {
    let body = response.text().map_err(|_| crate::github_tokens::ERR_GITHUB_UNREACHABLE)?;
    serde_json::from_str(body).map_err(|_| crate::github_tokens::ERR_GITHUB_UNREACHABLE.to_string())
}

/// POD-FR-PPPU: the source of a Pages record of the GitHub API.
pub fn source_of(value: &serde_json::Value) -> Option<PagesSource> {
    let source = value.get("source")?;
    Some(PagesSource {
        branch: source.get("branch")?.as_str()?.to_string(),
        folder: source.get("path").and_then(|v| v.as_str()).unwrap_or("/").to_string(),
        html_url: value.get("html_url").and_then(|v| v.as_str()).map(str::to_string),
    })
}

impl PagesApi for HttpPages {
    fn source(
        &self,
        secret: &str,
        target: &PagesRepository,
    ) -> Result<Option<PagesSource>, String> {
        let url = format!("{}/repos/{}/{}/pages", self.api, target.owner, target.repo);
        let response = send(self.call(secret, crate::http::Request::get(&url, TIMEOUT)))?;
        match Some(response.status) {
            Some(404) => Ok(None),
            Some(200) => Ok(source_of(&json_of(&response)?)),
            other => Err(status_error(other)),
        }
    }

    fn file_sha(
        &self,
        secret: &str,
        target: &PagesRepository,
        branch: &str,
        path: &str,
    ) -> Result<Option<String>, String> {
        let url = format!(
            "{}/repos/{}/{}/contents/{path}?ref={}",
            self.api,
            target.owner,
            target.repo,
            crate::github_publication::client::urlencode(branch)
        );
        let response = send(self.call(secret, crate::http::Request::get(&url, TIMEOUT)))?;
        match Some(response.status) {
            Some(404) => Ok(None),
            Some(200) => {
                Ok(json_of(&response)?.get("sha").and_then(|v| v.as_str()).map(str::to_string))
            }
            other => Err(status_error(other)),
        }
    }

    fn put_file(
        &self,
        secret: &str,
        target: &PagesRepository,
        write: &PagesWrite<'_>,
    ) -> Result<(), String> {
        let url =
            format!("{}/repos/{}/{}/contents/{}", self.api, target.owner, target.repo, write.path);
        let mut payload = serde_json::json!({
            "message": write.message,
            "content": base64::engine::general_purpose::STANDARD.encode(write.bytes),
            "branch": write.branch,
        });
        if let Some(sha) = write.sha {
            payload["sha"] = serde_json::Value::String(sha.to_string());
        }
        let call = self.call(secret, crate::http::Request::put(&url, TIMEOUT));
        let response = send(call.json(&payload))?;
        match Some(response.status) {
            Some(200 | 201) => Ok(()),
            // GTC-FR-JWOL: GitHub refuses a write to a protected branch on its
            // own, and its reason is returned in its words.
            Some(409 | 422) => {
                let reason = json_of(&response)
                    .ok()
                    .and_then(|v| v.get("message").and_then(|m| m.as_str()).map(str::to_string))
                    .unwrap_or_default();
                Err(format!("pages_write_rejected: {reason}"))
            }
            other => Err(status_error(other)),
        }
    }
}
