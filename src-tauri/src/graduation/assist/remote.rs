//! The production reads of the watch (`AWK-assisted-work.md` AWK-FR-QZLN,
//! AWK-FR-AUXP, AWK-FR-IOWZ). No operation here writes to GitHub.

use std::path::Path;

use serde_json::Value;
use tauri::Manager;

use super::super::pull_request_end::gateway::{MaintenanceTexts, RemoteTips, Site, WatchAnswer};
use super::super::*;
use super::context;
use crate::git::pull_requests::client::{
    read_pages, GithubFailure, GithubPullRequests, HttpGithubPullRequests,
};
use crate::project_scope::ProjectStores;
use crate::tools::pull_request_tools::status::{check_rows, Check};

const ERR_UNAVAILABLE: &str = "github_unavailable";

/// The typed code of a failed request. It holds no text of GitHub.
fn code(failure: GithubFailure) -> String {
    match failure {
        GithubFailure::NotFound => crate::git::pull_requests::ERR_PULL_REQUEST_NOT_FOUND.into(),
        GithubFailure::Rejected => crate::git::pull_requests::ERR_GITHUB_TOKEN_REJECTED.into(),
        GithubFailure::RateLimited(until) => crate::github_gate::limited_wire(until),
        _ => crate::github_tokens::ERR_GITHUB_UNREACHABLE.into(),
    }
}

/// Where one read goes. The secret exists only for the length of the call.
struct Target {
    client: Box<dyn GithubPullRequests>,
    secret: String,
    repository: String,
}

fn target<R: tauri::Runtime>(app: &tauri::AppHandle<R>, site: &Site) -> Result<Target, String> {
    let (Some(store), Some(tokens)) = (
        app.try_state::<crate::global_settings::GlobalSettingsStore>(),
        app.try_state::<crate::github_tokens::GithubTokens>(),
    ) else {
        return Err(ERR_UNAVAILABLE.to_string());
    };
    let remote = crate::git::pull_requests::locate_repository(&site.root, &store, &[])?;
    let secret = crate::github_tokens::resolve_github_token_secret(
        &store,
        &tokens,
        &site.project_key,
        &remote.host,
    )?;
    let client = HttpGithubPullRequests
        .for_host(&remote.host)
        .unwrap_or_else(|| Box::new(HttpGithubPullRequests));
    Ok(Target { client, secret, repository: format!("/repos/{}/{}", remote.owner, remote.repo) })
}

impl Target {
    fn get(&self, path: &str) -> Result<Value, String> {
        self.client.get_json(&self.secret, path).map_err(code)
    }

    fn pages(&self, path: &str) -> Result<(Vec<Value>, bool), String> {
        let pages = read_pages(self.client.as_ref(), &self.secret, path).map_err(code)?;
        Ok((pages.items, pages.truncated))
    }
}

/// AWK-FR-KRNE: `no_github_token` where the project resolves no token for its
/// GitHub remote, `no_agent` where no coding agent is configured.
pub(crate) fn unavailable<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    site: &Site,
) -> Option<&'static str> {
    let (Some(store), Some(tokens)) = (
        app.try_state::<crate::global_settings::GlobalSettingsStore>(),
        app.try_state::<crate::github_tokens::GithubTokens>(),
    ) else {
        return Some(super::NO_GITHUB_TOKEN);
    };
    let present =
        crate::git::pull_requests::locate_repository(&site.root, &store, &[]).is_ok_and(|remote| {
            crate::github_tokens::project_token_present(
                &store,
                &tokens,
                &site.project_key,
                &remote.host,
            )
        });
    if !present {
        return Some(super::NO_GITHUB_TOKEN);
    }
    let backend = super::super::stage_backends::stage_backend_of(&store, &site.project_key, "work");
    let agent = backend.is_some()
        || app.try_state::<crate::agentic::AgenticIntegrations>().is_some_and(|integrations| {
            crate::agentic::resolve_agentic_invocation(
                &store,
                &integrations,
                &site.project_key,
                Some("work"),
            )
            .is_ok()
        });
    (!agent).then_some(super::NO_AGENT)
}

/// AWK-FR-AUXP: fetch, then answer the remote tips of the two branches.
pub(crate) fn fetch_tips<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    site: &Site,
    head: &str,
    base: &str,
) -> Result<RemoteTips, String> {
    let (Some(store), Some(tokens), Some(registry)) = (
        app.try_state::<crate::global_settings::GlobalSettingsStore>(),
        app.try_state::<crate::github_tokens::GithubTokens>(),
        app.try_project_store::<crate::progress::ProgressRegistry>(),
    ) else {
        return Err(ERR_UNAVAILABLE.to_string());
    };
    crate::git::fetch_remote_branches(
        app,
        &BUFFER,
        &registry,
        &site.root,
        &store,
        &tokens,
        &site.project_key,
    )?;
    remote_tips(&site.root, head, base)
}

/// The tips of the remote-tracking refs of the primary remote.
fn remote_tips(root: &Path, head: &str, base: &str) -> Result<RemoteTips, String> {
    let repo = crate::changes::open_repo(root)?;
    let remote = crate::changes::primary_remote_name(&repo)
        .ok_or_else(|| crate::git::ERR_NO_REMOTE_CONFIGURED.to_string())?;
    let tip = |branch: &str| {
        repo.refname_to_id(&format!("refs/remotes/{remote}/{branch}"))
            .map(|oid| oid.to_string())
            .map_err(|_| "remote_branch_missing".to_string())
    };
    Ok(RemoteTips { head: tip(head)?, base: tip(base)? })
}

/// A branch name as one path part of a compare address.
fn path_part(branch: &str) -> String {
    branch.replace('%', "%25").replace('#', "%23").replace('?', "%3F")
}

/// AWK-FR-QZLN: one read of a pull request.
pub(crate) fn watch_read<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    site: &Site,
    number: u64,
) -> Result<WatchAnswer, String> {
    let target = target(app, site)?;
    watch_read_of(&target, number)
}

fn watch_read_of(target: &Target, number: u64) -> Result<WatchAnswer, String> {
    let pull = target.get(&format!("{}/pulls/{number}", target.repository))?;
    let state = crate::tools::pull_request_tools::status::state_of(&pull);
    let text = |value: &Value, path: &[&str]| {
        path.iter()
            .try_fold(value, |value, key| value.get(key))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    let mut read = PullRequestRead {
        head_sha: text(&pull, &["head", "sha"]),
        mergeable: pull.get("mergeable").and_then(Value::as_bool),
        blocked: text(&pull, &["mergeable_state"]) == "blocked",
        ..Default::default()
    };
    if state != "open" {
        return Ok(WatchAnswer { state: state.to_string(), read });
    }
    if read.head_sha.is_empty() {
        return Err(crate::github_tokens::ERR_GITHUB_UNREACHABLE.to_string());
    }
    let base = path_part(&text(&pull, &["base", "ref"]));
    let compare = target
        .get(&format!("{}/compare/{base}...{}?per_page=1", target.repository, read.head_sha))?;
    read.target_tip = text(&compare, &["base_commit", "sha"]);
    read.behind = compare.get("behind_by").and_then(Value::as_u64).is_some_and(|n| n > 0);

    let checks =
        check_rows(target.client.as_ref(), &target.secret, &target.repository, &read.head_sha)
            .map_err(code)?;
    read.pending_checks = checks.rows.iter().any(|row| row.state == Check::Pending);
    read.failed_checks = checks
        .rows
        .into_iter()
        .filter(|row| row.state == Check::Failed)
        .map(|row| FailedCheck {
            name: row.name,
            conclusion: row.conclusion,
            url: row.url,
            job_id: row.id,
        })
        .collect();

    let (reviews, _) = target.pages(&format!("{}/pulls/{number}/reviews", target.repository))?;
    let decisions = context::newest_decisions(&reviews);
    read.approvals = decisions.iter().filter(|d| d.state == "APPROVED").count() as u32;
    read.requested_changes = decisions
        .into_iter()
        .filter(|d| d.state == "CHANGES_REQUESTED")
        .map(|d| RequestedChange { review_id: d.id, author: d.author })
        .collect();
    Ok(WatchAnswer { state: state.to_string(), read })
}

/// AWK-FR-IOWZ: the log excerpts and the review texts of an attempt. A log that
/// cannot be read leaves its excerpt empty.
pub(crate) fn maintenance_texts<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    site: &Site,
    number: u64,
    checks: &[FailedCheck],
    reviews: bool,
) -> Result<MaintenanceTexts, String> {
    let target = target(app, site)?;
    let mut texts = MaintenanceTexts::default();
    for check in checks {
        let log = check.job_id.map(|job| {
            target
                .client
                .get_text(&target.secret, &format!("{}/actions/jobs/{job}/logs", target.repository))
        });
        texts.logs.push(match log {
            Some(Ok(log)) => log,
            Some(Err(failure)) => {
                logging::log_debug(
                    app,
                    &BUFFER,
                    &[Domain::Backend, Domain::Remote],
                    "assisted work could not read the log of a check",
                    log_fields! { "number" => number, "code" => code(failure) },
                );
                String::new()
            }
            None => String::new(),
        });
    }
    if reviews {
        let (all, cut) = target.pages(&format!("{}/pulls/{number}/reviews", target.repository))?;
        let (on_code, more) =
            target.pages(&format!("{}/pulls/{number}/comments", target.repository))?;
        texts.reviews = context::requested_reviews(&all);
        texts.comments = context::review_comments(&on_code);
        texts.truncated = cut || more;
    }
    Ok(texts)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// Answers each read by the part of its path.
    struct Scripted;

    impl GithubPullRequests for Scripted {
        fn get_json(&self, _secret: &str, path: &str) -> Result<Value, GithubFailure> {
            Ok(if path.contains("/compare/") {
                json!({"base_commit": {"sha": "t1"}, "behind_by": 2})
            } else if path.contains("/check-runs") {
                json!({"check_runs": [
                    {"name": "lint", "status": "completed", "conclusion": "failure", "id": 9},
                    {"name": "test", "status": "in_progress"},
                ]})
            } else if path.contains("/status") {
                json!({"statuses": []})
            } else if path.contains("/reviews") {
                json!([
                    {"id": 1, "state": "CHANGES_REQUESTED", "user": {"login": "kim"}},
                    {"id": 2, "state": "APPROVED", "user": {"login": "kim"}},
                    {"id": 3, "state": "CHANGES_REQUESTED", "user": {"login": "lee"}},
                    {"id": 4, "state": "COMMENTED", "user": {"login": "lee"}},
                ])
            } else {
                json!({"state": "open", "mergeable": false, "mergeable_state": "blocked",
                       "head": {"sha": "h1"}, "base": {"ref": "main"}})
            })
        }
    }

    // AWK-FR-QZLN: one read takes the head, the target tip, the mergeability,
    // the checks of the head and the newest decision of each reviewer.
    #[test]
    fn one_read_reports_the_pull_request() {
        let target = Target {
            client: Box::new(Scripted),
            secret: String::new(),
            repository: "/repos/acme/platform".to_string(),
        };

        let answer = watch_read_of(&target, 5).expect("read");

        assert_eq!(answer.state, "open");
        let read = answer.read;
        assert_eq!((read.head_sha.as_str(), read.target_tip.as_str()), ("h1", "t1"));
        assert_eq!((read.mergeable, read.behind, read.blocked), (Some(false), true, true));
        assert!(read.pending_checks);
        let failed: Vec<_> = read.failed_checks.iter().map(|c| (&*c.name, c.job_id)).collect();
        assert_eq!(failed, [("lint", Some(9))]);
        assert_eq!(read.approvals, 1);
        let asks: Vec<_> = read.requested_changes.iter().map(|c| c.review_id).collect();
        assert_eq!(asks, [3]);
    }
}
