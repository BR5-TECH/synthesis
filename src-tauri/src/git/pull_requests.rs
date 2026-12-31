//! The pull requests of the project's GitHub repository
//! (`../../specifications/core/GTC-git.md`, GTC-FR-GXUB, GTC-FR-ZIHE,
//! GTC-FR-CKTM, GTC-FR-DWVY).
//!
//! Three read operations: the list of pull requests of one state, one pull
//! request's header and description, and one pull request's full timeline. Each
//! one finds the owner and the repository of the project's primary remote,
//! resolves the project's GitHub token (GTC-FR-09, GTC-FR-10) before any
//! request is made, and reads the API of the host of the remote through the
//! `GithubPullRequests` trait. None of them writes anything, and none of them keeps the token.
//!
//! Two write operations use the same path: `create` opens a pull request, and
//! `link` adds closing keywords to the description of one (GTC-FR-ZHVO).
//! `stack` reads the GitHub stack of a branch, records a branch on top of a
//! stack, and adds a created pull request to its stack (GTC-FR-SKDF).
//!
//! The commands are `async` and run their blocking reads on a worker thread, so
//! a slow GitHub never holds the thread that serves `invoke` calls.

pub(crate) mod client;
mod conditional;
pub(crate) mod create;
pub(crate) mod link;
pub(crate) mod merge;
mod model;
pub(crate) mod protection;
pub(crate) mod stack;
pub(crate) mod stack_model;
pub(crate) mod stack_record;
mod timeline;

use crate::project_scope::context::JoinLogged;
use std::time::Instant;

use tauri::Manager;

use crate::agentic::SecretString;
use crate::changes::{self};
use crate::github_publication::remotes::{parse_remote_repository, RemoteRepository};
use crate::github_tokens::{self, GithubTokens};
use crate::global_settings::GlobalSettingsStore;
use crate::log_fields;
use crate::logging::{self, Fields, LogBuffer, LogLevel, LogSink};
use crate::project::ProjectState;

use super::{duration_ms, GithubAccess, ERR_NO_REMOTE_CONFIGURED, TRANSFER};
use client::{read_pages, GithubFailure, GithubPullRequests, HttpGithubPullRequests};
pub use create::{
    PullRequestHeadState, ERR_PULL_REQUEST_EXISTS, ERR_PULL_REQUEST_REJECTED,
    ERR_PULL_REQUEST_TITLE_REQUIRED,
};
pub use link::{
    FailedPullRequestIssue, LinkedPullRequestIssue, PullRequestIssueRef, PullRequestLinkOutcome,
};
pub use model::{
    CreatedPullRequest, PullRequestDetail, PullRequestSummary, PullRequestTimeline,
    PullRequestTimelineItem,
};
pub use stack::{StackStep, StackedPullRequest};
pub use stack_model::{BranchStack, StackPullRequest};

/// The remote is not on a GitHub host, so there are no pull requests to read.
pub const ERR_NOT_A_GITHUB_REMOTE: &str = "not_a_github_remote";
/// GitHub has no pull request of that number.
pub const ERR_PULL_REQUEST_NOT_FOUND: &str = "pull_request_not_found";
/// GitHub refused the project's token.
pub const ERR_GITHUB_TOKEN_REJECTED: &str = "github_token_rejected";
/// `list_pull_requests` was asked for a state other than `open` or `closed`.
pub const ERR_INVALID_PULL_REQUEST_STATE: &str = "invalid_pull_request_state";

const MSG_READ_FAILED: &str = "pull request read failed";
const MSG_READ_DONE: &str = "pull request read finished";

/// The repository a read is about, and the credential it presents.
struct Target {
    host: String,
    owner: String,
    repo: String,
    secret: String,
}

/// What a pull request operation reads with: the project and the source of its
/// token, and the client that sends the requests.
#[derive(Clone, Copy)]
pub(crate) struct PullRequestAccess<'a> {
    pub(crate) project: GithubAccess<'a>,
    pub(crate) client: &'a dyn GithubPullRequests,
    /// GTC-FR-KDXK: the credential that takes the place of the project's token.
    pub(crate) given: Option<&'a GivenCredential>,
}

/// GTC-FR-KDXK: a credential of the caller, and the repository that it is for.
pub(crate) struct GivenCredential {
    pub(crate) repository: RemoteRepository,
    pub(crate) secret: SecretString,
}

/// Is `part` safe to place in a request path? GitHub names are letters, digits,
/// `-`, `_` and `.`. Anything else is not an owner or a repository of GitHub.
fn is_path_safe(part: &str) -> bool {
    !part.is_empty()
        && part.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// Find the repository of the primary remote and resolve the token.
///
/// The checks run in the order of what they cost: nothing leaves the machine
/// until the remote is known to be on GitHub and the token is known to exist
/// (GTC-FR-05, GTC-FR-10).
///
/// A given credential names its repository, so neither is read here.
fn resolve_target(access: &PullRequestAccess<'_>) -> Result<Target, String> {
    if let Some(GivenCredential { repository, secret }) = access.given {
        let RemoteRepository { host, owner, repo } = repository.clone();
        return Ok(Target { host, owner, repo, secret: secret.expose().to_string() });
    }
    let GithubAccess { root, store, tokens, project_key } = access.project;
    let parsed = locate_repository(root, store, &[])?;
    // The secret exists only for the length of this operation (GTC-FR-09). A
    // token of another host is refused before any request (GTC-FR-FSLC).
    let secret =
        github_tokens::resolve_github_token_secret(store, tokens, project_key, &parsed.host)?;
    Ok(Target { host: parsed.host, owner: parsed.owner, repo: parsed.repo, secret })
}

/// The GitHub repository of the primary remote of the checkout at `root`. It
/// reads no credential, so a caller can give its own (GTC-FR-KDXK).
/// `more_hosts` are GitHub hosts that no stored token names.
pub(crate) fn locate_repository(
    root: &std::path::Path,
    store: &GlobalSettingsStore,
    more_hosts: &[String],
) -> Result<RemoteRepository, String> {
    let repo = changes::open_repo(root)?;
    let remote_name =
        changes::primary_remote_name(&repo).ok_or_else(|| ERR_NO_REMOTE_CONFIGURED.to_string())?;
    let url = repo
        .find_remote(&remote_name)
        .map(|remote| remote.url().unwrap_or_default().to_string())
        .map_err(|_| ERR_NO_REMOTE_CONFIGURED.to_string())?;
    parse_remote_repository(&url)
        .filter(|parsed| is_path_safe(&parsed.owner) && is_path_safe(&parsed.repo))
        .filter(|parsed| {
            github_tokens::is_github_host(&parsed.host, more_hosts)
                || github_tokens::is_github_host(
                    &parsed.host,
                    &github_tokens::known_github_hosts(store),
                )
        })
        .ok_or_else(|| ERR_NOT_A_GITHUB_REMOTE.to_string())
}

/// The typed error of a failed request. `missing` is what a 404 means to the
/// operation that asked.
fn failure_error(failure: GithubFailure, missing: &str) -> String {
    match failure {
        GithubFailure::NotFound => missing.to_string(),
        GithubFailure::Rejected => ERR_GITHUB_TOKEN_REJECTED.to_string(),
        GithubFailure::RateLimited(until) => crate::github_gate::limited_wire(until),
        GithubFailure::Unreachable | GithubFailure::Unsupported => {
            github_tokens::ERR_GITHUB_UNREACHABLE.to_string()
        }
        GithubFailure::TlsUntrusted(failure) => failure.wire(),
    }
}

/// Whether an error is a refusal made before or without a request, or a failure
/// of the request itself. The first is a `WARN`, the second an `ERROR`.
fn is_refusal(error: &str) -> bool {
    super::is_refusal(error)
        || matches!(
            error,
            ERR_NOT_A_GITHUB_REMOTE
                | ERR_INVALID_PULL_REQUEST_STATE
                | ERR_PULL_REQUEST_NOT_FOUND
                | ERR_PULL_REQUEST_EXISTS
                | ERR_PULL_REQUEST_TITLE_REQUIRED
        )
        || error.starts_with(ERR_PULL_REQUEST_REJECTED)
}

/// Run one read and report it. The target is resolved from `access`, and `work`
/// gets it; `outcome` turns its result into the counts the record carries.
/// Records hold names, numbers, and counts only: never the token, never text of
/// a pull request.
fn run_reported<S, T>(
    sink: &S,
    buffer: &'static LogBuffer,
    operation: &str,
    mut fields: Fields,
    access: &PullRequestAccess<'_>,
    work: impl FnOnce(&Target, &dyn GithubPullRequests) -> Result<T, String>,
    outcome: impl FnOnce(&T) -> Fields,
) -> Result<T, String>
where
    S: LogSink + Clone + Send + 'static,
{
    let started = Instant::now();
    fields.insert("operation".to_string(), serde_json::json!(operation));
    // RPR-FR-BWQV: the kind of identity, and nothing of the credential.
    let acting_as = if access.given.is_some() { "app" } else { "author" };
    fields.insert("actingAs".to_string(), serde_json::json!(acting_as));
    logging::log_debug(sink, buffer, TRANSFER, "pull request read started", fields.clone());

    let client = access.client;
    let result = resolve_target(access).and_then(|target| {
        fields.insert("owner".to_string(), serde_json::json!(target.owner));
        fields.insert("repo".to_string(), serde_json::json!(target.repo));
        fields.insert("host".to_string(), serde_json::json!(target.host));
        // The client that sends the request is the one of the host of the
        // remote (GTC-FR-XUAC).
        let scoped = client.for_host(&target.host);
        work(&target, scoped.as_deref().unwrap_or(client))
    });
    fields.insert("durationMs".to_string(), serde_json::json!(duration_ms(started)));
    match &result {
        Ok(value) => {
            fields.extend(outcome(value));
            logging::log(sink, buffer, LogLevel::Info, TRANSFER, MSG_READ_DONE, fields);
        }
        Err(error) => {
            // The code alone. The words after it can quote what GitHub refused,
            // the title or the description of a pull request among them.
            fields.insert("error".to_string(), serde_json::json!(error_code(error)));
            let level = if is_refusal(error) { LogLevel::Warn } else { LogLevel::Error };
            logging::log(sink, buffer, level, TRANSFER, MSG_READ_FAILED, fields);
        }
    }
    result
}

/// The typed code of `error`: the text before its first `:`.
pub(crate) fn error_code(error: &str) -> &str {
    error.split(':').next().unwrap_or(error).trim()
}

/// GTC-FR-GXUB: the pull requests of `state`, newest update first.
pub(crate) fn list_pull_requests_reported<S>(
    sink: &S,
    buffer: &'static LogBuffer,
    access: &PullRequestAccess<'_>,
    state: &str,
) -> Result<Vec<PullRequestSummary>, String>
where
    S: LogSink + Clone + Send + 'static,
{
    // The state is checked first: a state GitHub would not take is no reason
    // to open the repository or the keychain.
    let state = match state {
        "open" | "closed" => state,
        other => {
            let error = ERR_INVALID_PULL_REQUEST_STATE;
            logging::log_warn(
                sink,
                buffer,
                TRANSFER,
                MSG_READ_FAILED,
                log_fields! {
                    "operation" => "list_pull_requests",
                    "error" => error,
                    "stateLength" => other.len(),
                },
            );
            return Err(error.to_string());
        }
    };
    let truncated = std::cell::Cell::new(false);
    run_reported(
        sink,
        buffer,
        "list_pull_requests",
        log_fields! { "state" => state },
        access,
        |target, client| {
            let path = format!(
                "/repos/{}/{}/pulls?state={state}&sort=updated&direction=desc",
                target.owner, target.repo
            );
            // A repository the token cannot see answers 404 as well; for a list
            // that means the token, not a missing pull request.
            let pages = read_pages(client, &target.secret, &path)
                .map_err(|failure| failure_error(failure, ERR_GITHUB_TOKEN_REJECTED))?;
            truncated.set(pages.truncated);
            let mut rows = pages
                .items
                .iter()
                .map(model::summary_from_json)
                .collect::<Option<Vec<_>>>()
                .ok_or_else(|| github_tokens::ERR_GITHUB_UNREACHABLE.to_string())?;
            // GitHub already answers newest first. Sorting again, stably, keeps
            // the order the contract states whatever the answer was.
            rows.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
            Ok(rows)
        },
        |rows| log_fields! { "count" => rows.len(), "truncated" => truncated.get() },
    )
}

/// GTC-FR-ZIHE: the header fields and the description of pull request `id`.
pub(crate) fn get_pull_request_detail_reported<S>(
    sink: &S,
    buffer: &'static LogBuffer,
    access: &PullRequestAccess<'_>,
    id: u64,
) -> Result<PullRequestDetail, String>
where
    S: LogSink + Clone + Send + 'static,
{
    run_reported(
        sink,
        buffer,
        "get_pull_request_detail",
        log_fields! { "number" => id },
        access,
        |target, client| {
            let path = format!("/repos/{}/{}/pulls/{id}", target.owner, target.repo);
            let body = client
                .get_json(&target.secret, &path)
                .map_err(|failure| failure_error(failure, ERR_PULL_REQUEST_NOT_FOUND))?;
            model::detail_from_json(&body)
                .ok_or_else(|| github_tokens::ERR_GITHUB_UNREACHABLE.to_string())
        },
        |detail| log_fields! { "state" => detail.state },
    )
}

/// GTC-FR-CKTM: the conversation and activity of pull request `id`, oldest
/// first.
///
/// Two reads feed it: the issue timeline, and the pull request's review
/// comments. The timeline carries review comments inside its `line-commented`
/// events when GitHub includes them, and the second read adds any it left out;
/// each comment appears once, by its id.
pub(crate) fn list_pull_request_timeline_reported<S>(
    sink: &S,
    buffer: &'static LogBuffer,
    access: &PullRequestAccess<'_>,
    id: u64,
) -> Result<PullRequestTimeline, String>
where
    S: LogSink + Clone + Send + 'static,
{
    run_reported(
        sink,
        buffer,
        "list_pull_request_timeline",
        log_fields! { "number" => id },
        access,
        |target, client| {
            let base = format!("/repos/{}/{}", target.owner, target.repo);
            let read = |path: String| {
                read_pages(client, &target.secret, &path)
                    .map_err(|failure| failure_error(failure, ERR_PULL_REQUEST_NOT_FOUND))
            };
            // Either read failing, on any page, fails the operation: a timeline
            // missing a part of itself is not reported as complete (GTC-FR-DWVY).
            let events = read(format!("{base}/issues/{id}/timeline"))?;
            let review_comments = read(format!("{base}/pulls/{id}/comments"))?;
            Ok(PullRequestTimeline {
                items: timeline::build_timeline(&events.items, &review_comments.items),
                truncated: events.truncated || review_comments.truncated,
            })
        },
        |timeline| {
            log_fields! { "itemCount" => timeline.items.len(), "truncated" => timeline.truncated }
        },
    )
}

/// The wait of a command that could not run its work.
fn join_error(error: tauri::Error) -> String {
    format!("{MSG_READ_FAILED}: {error}")
}

/// GTC-FR-GXUB: the pull requests of the primary GitHub remote, in one state.
#[project_scope_macros::project_scoped]
#[tauri::command]
pub async fn list_pull_requests(
    state: String,
    app: crate::runtime::AppHandle,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<Vec<PullRequestSummary>, String> {
    let root = project.require_root()?;
    let project_key = project.slot_key();
    // The managed state is resolved inside the closure: a `State` borrows the
    // invoke context and cannot cross onto another thread.
    crate::project_scope::context::spawn_blocking(move || {
        let store = app.state::<GlobalSettingsStore>();
        let tokens = app.state::<GithubTokens>();
        let access = PullRequestAccess {
            project: GithubAccess {
                root: &root,
                store: &store,
                tokens: &tokens,
                project_key: &project_key,
            },
            client: &HttpGithubPullRequests,
            given: None,
        };
        list_pull_requests_reported(&app, &logging::BUFFER, &access, &state)
    })
    .await
    .join_logged(&crate::logging::Unpublished, "git::pull_requests::list_pull_requests")
    .map_err(join_error)?
}

/// GTC-FR-ZIHE: one pull request's header fields and description.
#[project_scope_macros::project_scoped]
#[tauri::command]
pub async fn get_pull_request_detail(
    id: u64,
    app: crate::runtime::AppHandle,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<PullRequestDetail, String> {
    let root = project.require_root()?;
    let project_key = project.slot_key();
    crate::project_scope::context::spawn_blocking(move || {
        let store = app.state::<GlobalSettingsStore>();
        let tokens = app.state::<GithubTokens>();
        let access = PullRequestAccess {
            project: GithubAccess {
                root: &root,
                store: &store,
                tokens: &tokens,
                project_key: &project_key,
            },
            client: &HttpGithubPullRequests,
            given: None,
        };
        get_pull_request_detail_reported(&app, &logging::BUFFER, &access, id)
    })
    .await
    .join_logged(&crate::logging::Unpublished, "git::pull_requests::get_pull_request_detail")
    .map_err(join_error)?
}

/// GTC-FR-CKTM: one pull request's full conversation and activity.
#[project_scope_macros::project_scoped]
#[tauri::command]
pub async fn list_pull_request_timeline(
    id: u64,
    app: crate::runtime::AppHandle,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<PullRequestTimeline, String> {
    let root = project.require_root()?;
    let project_key = project.slot_key();
    crate::project_scope::context::spawn_blocking(move || {
        let store = app.state::<GlobalSettingsStore>();
        let tokens = app.state::<GithubTokens>();
        let access = PullRequestAccess {
            project: GithubAccess {
                root: &root,
                store: &store,
                tokens: &tokens,
                project_key: &project_key,
            },
            client: &HttpGithubPullRequests,
            given: None,
        };
        list_pull_request_timeline_reported(&app, &logging::BUFFER, &access, id)
    })
    .await
    .join_logged(&crate::logging::Unpublished, "git::pull_requests::list_pull_request_timeline")
    .map_err(join_error)?
}

/// GTC-FR-MMFM: open a pull request on the primary GitHub remote.
#[project_scope_macros::project_scoped]
#[tauri::command]
pub async fn create_pull_request(
    title: String,
    body: String,
    base: String,
    head: String,
    draft: bool,
    app: crate::runtime::AppHandle,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<CreatedPullRequest, String> {
    let root = project.require_root()?;
    let project_key = project.slot_key();
    crate::project_scope::context::spawn_blocking(move || {
        let store = app.state::<GlobalSettingsStore>();
        let tokens = app.state::<GithubTokens>();
        let access = PullRequestAccess {
            project: GithubAccess {
                root: &root,
                store: &store,
                tokens: &tokens,
                project_key: &project_key,
            },
            client: &HttpGithubPullRequests,
            given: None,
        };
        let request =
            create::NewPullRequest { title: &title, body: &body, base: &base, head: &head, draft };
        create::create_pull_request_reported(&app, &logging::BUFFER, &access, &request)
    })
    .await
    .join_logged(&crate::logging::Unpublished, "git::pull_requests::create_pull_request")
    .map_err(join_error)?
}

/// GTC-FR-ZHVO: link a pull request to the issues it resolves by closing
/// keywords in its description.
#[project_scope_macros::project_scoped]
#[tauri::command]
pub async fn link_pull_request_issues(
    number: u64,
    issues: Vec<PullRequestIssueRef>,
    app: crate::runtime::AppHandle,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<PullRequestLinkOutcome, String> {
    let root = project.require_root()?;
    let project_key = project.slot_key();
    crate::project_scope::context::spawn_blocking(move || {
        let store = app.state::<GlobalSettingsStore>();
        let tokens = app.state::<GithubTokens>();
        let access = PullRequestAccess {
            project: GithubAccess {
                root: &root,
                store: &store,
                tokens: &tokens,
                project_key: &project_key,
            },
            client: &HttpGithubPullRequests,
            given: None,
        };
        link::link_pull_request_issues_reported(&app, &logging::BUFFER, &access, number, &issues)
    })
    .await
    .join_logged(&crate::logging::Unpublished, "git::pull_requests::link_pull_request_issues")
    .map_err(join_error)?
}

/// GTC-FR-NEIW: what stands between a local branch and a pull request for it.
#[project_scope_macros::project_scoped]
#[tauri::command]
pub async fn get_pull_request_head_state(
    head: String,
    base: Option<String>,
    app: crate::runtime::AppHandle,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<create::PullRequestHeadState, String> {
    let root = project.require_root()?;
    crate::project_scope::context::spawn_blocking(move || {
        create::head_state_reported(&app, &logging::BUFFER, &root, &head, base.as_deref())
    })
    .await
    .join_logged(&crate::logging::Unpublished, "git::pull_requests::get_pull_request_head_state")
    .map_err(join_error)?
}

/// The managed state a stack command reads with, resolved on the worker thread.
fn with_access<T>(
    app: &crate::runtime::AppHandle,
    root: &std::path::Path,
    project_key: &str,
    work: impl FnOnce(&PullRequestAccess<'_>) -> T,
) -> T {
    let store = app.state::<GlobalSettingsStore>();
    let tokens = app.state::<GithubTokens>();
    let access = PullRequestAccess {
        project: GithubAccess { root, store: &store, tokens: &tokens, project_key },
        client: &HttpGithubPullRequests,
        given: None,
    };
    work(&access)
}

/// GTC-FR-TBQW: the stack of a branch.
#[project_scope_macros::project_scoped]
#[tauri::command]
pub async fn get_branch_stack(
    branch: String,
    app: crate::runtime::AppHandle,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<BranchStack, String> {
    let root = project.require_root()?;
    let project_key = project.slot_key();
    // GTC-FR-RNXK: a store that cannot be resolved is an empty record.
    let machine = project.require_store().ok();
    crate::project_scope::context::spawn_blocking(move || {
        with_access(&app, &root, &project_key, |access| {
            stack::get_branch_stack_reported(
                &app,
                &logging::BUFFER,
                access,
                machine.as_ref(),
                &branch,
            )
        })
    })
    .await
    .join_logged(&crate::logging::Unpublished, "git::pull_requests::get_branch_stack")
    .map_err(join_error)?
}

/// GTC-FR-LCYE / GTC-FR-OIMF: record a branch on top of a stack.
#[project_scope_macros::project_scoped]
#[tauri::command]
pub async fn add_branch_to_stack(
    branch: String,
    parent: String,
    app: crate::runtime::AppHandle,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<BranchStack, String> {
    let root = project.require_root()?;
    let project_key = project.slot_key();
    let machine = project.require_store().ok();
    crate::project_scope::context::spawn_blocking(move || {
        with_access(&app, &root, &project_key, |access| {
            stack::add_branch_to_stack_reported(
                &app,
                &logging::BUFFER,
                access,
                machine.as_ref(),
                &branch,
                &parent,
            )
        })
    })
    .await
    .join_logged(&crate::logging::Unpublished, "git::pull_requests::add_branch_to_stack")
    .map_err(join_error)?
}

/// GTC-FR-UYGD: create a pull request, then add it to the stack of its base.
#[project_scope_macros::project_scoped]
#[tauri::command]
pub async fn submit_pull_request_to_stack(
    title: String,
    body: String,
    base: String,
    head: String,
    draft: bool,
    app: crate::runtime::AppHandle,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<StackedPullRequest, String> {
    let root = project.require_root()?;
    let project_key = project.slot_key();
    let machine = project.require_store().ok();
    crate::project_scope::context::spawn_blocking(move || {
        with_access(&app, &root, &project_key, |access| {
            let request = create::NewPullRequest {
                title: &title,
                body: &body,
                base: &base,
                head: &head,
                draft,
            };
            stack::submit_pull_request_to_stack_reported(
                &app,
                &logging::BUFFER,
                access,
                machine.as_ref(),
                &request,
            )
        })
    })
    .await
    .join_logged(&crate::logging::Unpublished, "git::pull_requests::submit_pull_request_to_stack")
    .map_err(join_error)?
}
