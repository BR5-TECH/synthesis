//! The seam of the pull request end to Git and GitHub (`RPR-run-pull-request.md`
//! RPR-NFR, `GTC-git.md` GTC-FR-YHDU, GTC-FR-MMFM).
//!
//! The end reaches the remote only through this trait. Production binds the
//! push primitive and the pull request operations of `crate::git`, with the
//! HTTPS client of GitHub. A test binds a scripted gateway through
//! `TestGateway`, so no test needs a network or a credential.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;

use tauri::Manager;

use crate::git::pull_requests::client::HttpGithubPullRequests;
use crate::git::pull_requests::create::NewPullRequest;
use crate::git::pull_requests::{
    get_pull_request_detail_reported, list_pull_requests_reported, PullRequestAccess,
};
use crate::git::{CreatedPullRequest, GithubAccess, PullRequestDetail, PullRequestSummary};
use crate::logging::BUFFER;
use crate::project_scope::ProjectStores;

/// The reason a push cannot be attempted at all, as in the standing-work step.
const ERR_PUSH_UNAVAILABLE: &str = "push_unavailable";

/// The push did not answer inside the bound.
const ERR_PUSH_DID_NOT_FINISH: &str = "push_did_not_finish";

/// How long the end waits for one push. The end runs on a thread of its own, so
/// the wait holds no queue. A transfer that stops answering must still end the
/// end, because libgit2 offers no way to stop it.
const PUSH_BOUND: Duration = Duration::from_secs(300);

/// Where the end works: the project's own repository and the project whose
/// token it presents.
#[derive(Clone, Debug)]
pub(crate) struct Site {
    pub(crate) root: PathBuf,
    pub(crate) project_key: String,
}

/// The remote operations of the pull request end.
pub(crate) trait PullRequestGateway<R: tauri::Runtime>: Send + Sync {
    /// GTC-FR-YHDU: push the local branch `branch` to the primary remote. Never
    /// forces.
    fn push(&self, app: &tauri::AppHandle<R>, site: &Site, branch: &str) -> Result<(), String>;

    /// GTC-FR-GXUB: the open pull requests of the repository.
    fn open_pull_requests(
        &self,
        app: &tauri::AppHandle<R>,
        site: &Site,
    ) -> Result<Vec<PullRequestSummary>, String>;

    /// GTC-FR-ZIHE: one pull request.
    fn pull_request(
        &self,
        app: &tauri::AppHandle<R>,
        site: &Site,
        number: u64,
    ) -> Result<PullRequestDetail, String>;

    /// GTC-FR-MMFM: open one pull request.
    fn create(
        &self,
        app: &tauri::AppHandle<R>,
        site: &Site,
        request: &NewPullRequest<'_>,
    ) -> Result<CreatedPullRequest, String>;
}

/// The production gateway.
pub(crate) struct LiveGateway;

/// Run `work` with the token source of the application and the GitHub client.
fn with_access<R: tauri::Runtime, T>(
    app: &tauri::AppHandle<R>,
    site: &Site,
    work: impl FnOnce(&PullRequestAccess<'_>) -> T,
) -> Result<T, String> {
    let (Some(store), Some(tokens)) = (
        app.try_state::<crate::global_settings::GlobalSettingsStore>(),
        app.try_state::<crate::github_tokens::GithubTokens>(),
    ) else {
        return Err(ERR_PUSH_UNAVAILABLE.to_string());
    };
    let access = PullRequestAccess {
        project: GithubAccess {
            root: &site.root,
            store: &store,
            tokens: &tokens,
            project_key: &site.project_key,
        },
        client: &HttpGithubPullRequests,
    };
    Ok(work(&access))
}

/// The transfer itself. It reports nothing to the Git panel: a push that the
/// author did not start must not read as one they did (as in `standing.rs`).
fn push_now<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    root: &Path,
    project_key: &str,
    branch: &str,
) -> Result<(), String> {
    let (Some(store), Some(tokens), Some(registry)) = (
        app.try_state::<crate::global_settings::GlobalSettingsStore>(),
        app.try_state::<crate::github_tokens::GithubTokens>(),
        app.try_project_store::<crate::progress::ProgressRegistry>(),
    ) else {
        return Err(ERR_PUSH_UNAVAILABLE.to_string());
    };
    let emit = |_name: &str, _payload: serde_json::Value| {};
    crate::git::push_named_branch_at(
        app,
        &BUFFER,
        &emit,
        &registry,
        GithubAccess { root, store: &store, tokens: &tokens, project_key },
        branch,
    )
}

impl<R: tauri::Runtime> PullRequestGateway<R> for LiveGateway {
    fn push(&self, app: &tauri::AppHandle<R>, site: &Site, branch: &str) -> Result<(), String> {
        let (report, answered) = mpsc::channel();
        let handle = app.clone();
        let (root, key, branch) = (site.root.clone(), site.project_key.clone(), branch.to_string());
        crate::project_scope::context::thread_spawn(move || {
            let _ = report.send(push_now(&handle, &root, &key, &branch));
        });
        match answered.recv_timeout(PUSH_BOUND) {
            Ok(outcome) => outcome,
            // Only a panic inside the thread ends it with no report.
            Err(RecvTimeoutError::Disconnected) => Err(ERR_PUSH_UNAVAILABLE.to_string()),
            Err(RecvTimeoutError::Timeout) => Err(ERR_PUSH_DID_NOT_FINISH.to_string()),
        }
    }

    fn open_pull_requests(
        &self,
        app: &tauri::AppHandle<R>,
        site: &Site,
    ) -> Result<Vec<PullRequestSummary>, String> {
        with_access(app, site, |access| list_pull_requests_reported(app, &BUFFER, access, "open"))?
    }

    fn pull_request(
        &self,
        app: &tauri::AppHandle<R>,
        site: &Site,
        number: u64,
    ) -> Result<PullRequestDetail, String> {
        with_access(app, site, |access| {
            get_pull_request_detail_reported(app, &BUFFER, access, number)
        })?
    }

    fn create(
        &self,
        app: &tauri::AppHandle<R>,
        site: &Site,
        request: &NewPullRequest<'_>,
    ) -> Result<CreatedPullRequest, String> {
        with_access(app, site, |access| {
            crate::git::pull_requests::create::create_pull_request_reported(
                app, &BUFFER, access, request,
            )
        })?
    }
}

/// A test binds its scripted gateway by managing this on the application. An
/// application that holds none runs no end in a test, so a test that does not
/// concern the end is not touched by it.
#[cfg(test)]
pub(crate) struct TestGateway<R: tauri::Runtime>(
    pub(crate) std::sync::Arc<dyn PullRequestGateway<R>>,
);

/// The gateway the end of `app` works through.
pub(crate) fn resolve<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
) -> std::sync::Arc<dyn PullRequestGateway<R>> {
    #[cfg(test)]
    if let Some(bound) = app.try_state::<TestGateway<R>>() {
        return bound.0.clone();
    }
    #[cfg(not(test))]
    let _ = app;
    std::sync::Arc::new(LiveGateway)
}

/// Whether a test bound a gateway to `app`.
#[cfg(test)]
pub(crate) fn is_bound<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> bool {
    app.try_state::<TestGateway<R>>().is_some()
}
