//! The production reads of the watch (`AWK-assisted-work.md` AWK-FR-QZLN,
//! AWK-FR-AUXP, AWK-FR-IOWZ). No operation here writes to GitHub.

use std::path::Path;

use serde_json::Value;
use tauri::Manager;

use super::super::pull_request_end::gateway::{RemoteTips, Site, WatchAnswer};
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
    let agent = crate::implementation_agents::resolver::agent_to_check(
        app,
        &site.project_key,
        crate::implementation_agents::AgentRole::Work,
    )
    .is_ok();
    (!agent).then_some(super::NO_AGENT)
}

/// AWK-FR-AUXP: fetch, then answer the remote tips of the two branches.
pub(crate) fn fetch_tips<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    site: &Site,
    head: &str,
    base: &str,
) -> Result<RemoteTips, String> {
    fetch(app, site)?;
    remote_tips(&site.root, head, base)
}

/// RBU-FR-GSKJ: fetch, then answer the remote tip of one branch.
pub(crate) fn fetch_branch<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    site: &Site,
    branch: &str,
) -> Result<String, String> {
    fetch(app, site)?;
    let repo = crate::changes::open_repo(&site.root)?;
    let remote = crate::changes::primary_remote_name(&repo)
        .ok_or_else(|| crate::git::ERR_NO_REMOTE_CONFIGURED.to_string())?;
    repo.refname_to_id(&format!("refs/remotes/{remote}/{branch}"))
        .map(|oid| oid.to_string())
        .map_err(|_| "remote_branch_missing".to_string())
}

fn fetch<R: tauri::Runtime>(app: &tauri::AppHandle<R>, site: &Site) -> Result<(), String> {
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
    )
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

/// AWK-FR-EABR: whether a change of the branch can repair a check that ended with
/// `conclusion`, which is also the state of a commit status.
fn repairable(conclusion: &str) -> bool {
    matches!(conclusion, "failure" | "timed_out" | "startup_failure" | "error")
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
    let merge_state = text(&pull, &["mergeable_state"]);
    let mut read = PullRequestRead {
        head_sha: text(&pull, &["head", "sha"]),
        target_branch: text(&pull, &["base", "ref"]),
        mergeable: pull.get("mergeable").and_then(Value::as_bool),
        // GitHub does not document the words of this field, so an unknown one
        // starts nothing.
        behind: merge_state == "behind",
        blocked: merge_state == "blocked",
        merge_state,
        ..Default::default()
    };
    if state != "open" {
        return Ok(WatchAnswer { state: state.to_string(), read });
    }
    if read.head_sha.is_empty() || read.target_branch.is_empty() {
        return Err(crate::github_tokens::ERR_GITHUB_UNREACHABLE.to_string());
    }
    if read.behind || read.mergeable == Some(false) {
        let base = crate::git::pull_requests::protection::encode_branch(&read.target_branch);
        let branch = target.get(&format!("{}/branches/{base}", target.repository))?;
        read.target_tip = text(&branch, &["commit", "sha"]);
        // The tip is part of the key of a trigger, so an empty one is no answer.
        if read.target_tip.is_empty() {
            return Err(crate::github_tokens::ERR_GITHUB_UNREACHABLE.to_string());
        }
    }

    let checks =
        check_rows(target.client.as_ref(), &target.secret, &target.repository, &read.head_sha)
            .map_err(code)?;
    read.unreadable_checks = checks.refused > 0;
    read.check_count = checks.rows.len() as u32;
    read.checks_cut = checks.cut;
    read.pending_checks = checks.rows.iter().any(|row| row.state == Check::Pending);
    read.running_checks = checks.rows.iter().any(|row| row.running);
    let failed = checks.rows.into_iter().filter(|row| row.state == Check::Failed);
    let (repairable, others): (Vec<_>, Vec<_>) =
        failed.partition(|row| repairable(&row.conclusion));
    read.author_checks = !others.is_empty();
    read.failed_checks = repairable
        .into_iter()
        .map(|row| FailedCheck {
            name: row.name,
            conclusion: row.conclusion,
            url: row.url,
            job_id: row.id,
        })
        .collect();

    let (reviews, _) = target.pages(&format!("{}/pulls/{number}/reviews", target.repository))?;
    // The decisions are shown, and they start nothing (AWK-FR-QRUZ).
    let decisions = crate::tools::pull_request_tools::status::decisions(&reviews);
    let count = |state: &str| {
        let all = decisions.as_array().into_iter().flatten();
        all.filter(|decision| text(decision, &["state"]) == state).count()
    };
    read.approvals = count("approved") as u32;
    read.changes_requested = count("changes_requested") > 0;
    Ok(WatchAnswer { state: state.to_string(), read })
}

/// AWK-FR-IOWZ: the logs of the first checks. A log that cannot be read is empty.
/// A limit ends the reads, so that the attempt starts again later (AWK-FR-BKVP).
pub(crate) fn check_logs<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    site: &Site,
    number: u64,
    checks: &[FailedCheck],
) -> Result<Vec<String>, String> {
    if checks.is_empty() {
        return Ok(Vec::new());
    }
    let target = target(app, site)?;
    check_logs_of(&target, checks, |failure| {
        logging::log_warn(
            app,
            &BUFFER,
            &[Domain::Backend, Domain::Remote],
            "assisted work could not read the log of a check",
            log_fields! { "number" => number, "code" => failure },
        );
    })
}

fn check_logs_of(
    target: &Target,
    checks: &[FailedCheck],
    report: impl Fn(String),
) -> Result<Vec<String>, String> {
    let mut logs = Vec::new();
    for check in checks.iter().take(context::MAX_LOGS) {
        let log = check.job_id.map(|job| {
            target
                .client
                .get_text(&target.secret, &format!("{}/actions/jobs/{job}/logs", target.repository))
        });
        logs.push(match log {
            Some(Ok(log)) => log,
            Some(Err(failure @ GithubFailure::RateLimited(_))) => return Err(code(failure)),
            Some(Err(failure)) => {
                report(code(failure));
                String::new()
            }
            None => String::new(),
        });
    }
    Ok(logs)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// Answers each read by the end of its path, and notes it.
    struct Scripted {
        pull: Value,
        checks: Result<Value, GithubFailure>,
        statuses: Result<Value, GithubFailure>,
        logs: Vec<Result<String, GithubFailure>>,
        reads: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    }

    impl GithubPullRequests for Scripted {
        fn get_json(&self, _secret: &str, path: &str) -> Result<Value, GithubFailure> {
            let path = path.trim_start_matches("/repos/acme/platform/").split('?').next().unwrap();
            self.reads.lock().unwrap().push(path.to_string());
            match path {
                "pulls/5" => Ok(self.pull.clone()),
                "branches/release/1%23x" => Ok(json!({ "commit": { "sha": "t1" } })),
                "commits/h1/check-runs" => self.checks.clone(),
                "commits/h1/status" => self.statuses.clone(),
                "pulls/5/reviews" => Ok(json!([
                    { "state": "CHANGES_REQUESTED", "user": { "login": "lee" } },
                    { "state": "APPROVED", "user": { "login": "kim" } },
                ])),
                other => panic!("an unexpected read: {other}"),
            }
        }

        fn get_text(&self, _secret: &str, path: &str) -> Result<String, GithubFailure> {
            let mut reads = self.reads.lock().unwrap();
            reads.push(path.to_string());
            self.logs[reads.len() - 1].clone()
        }
    }

    impl Default for Scripted {
        fn default() -> Self {
            Scripted {
                pull: json!({ "state": "open", "mergeable": true, "head": { "sha": "h1" },
                              "base": { "ref": "release/1#x" } }),
                checks: runs(&[]),
                statuses: Ok(json!({ "statuses": [] })),
                logs: Vec::new(),
                reads: Default::default(),
            }
        }
    }

    fn target_of(client: Scripted) -> (Target, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
        let reads = std::sync::Arc::clone(&client.reads);
        let repository = "/repos/acme/platform".to_string();
        (Target { client: Box::new(client), secret: String::new(), repository }, reads)
    }

    /// One read of the pull request 5, with the paths that it asked for.
    fn read_of(client: Scripted) -> (Result<PullRequestRead, String>, Vec<String>) {
        let (target, reads) = target_of(client);
        let answer = watch_read_of(&target, 5).map(|answer| answer.read);
        let reads = reads.lock().unwrap().clone();
        (answer, reads)
    }

    fn runs(rows: &[(&str, &str, &str)]) -> Result<Value, GithubFailure> {
        let rows: Vec<Value> = rows
            .iter()
            .enumerate()
            .map(|(id, (name, status, conclusion))| {
                json!({ "id": id, "name": name, "status": status, "conclusion": conclusion })
            })
            .collect();
        Ok(json!({ "check_runs": rows }))
    }

    // AWK-FR-QZLN, AWK-FR-JXCD, AWK-FR-EDVC: one read takes the head, the present
    // base, the mergeability and the decisions. It reads the tip of the base only
    // where a trigger needs it.
    #[test]
    fn one_read_reports_the_pull_request() {
        for (merge, mergeable, behind, blocked, tip) in [
            (
                json!({ "mergeable": true, "mergeable_state": "clean" }),
                Some(true),
                false,
                false,
                "",
            ),
            (json!({ "mergeable": null, "mergeable_state": "unknown" }), None, false, false, ""),
            (
                json!({ "mergeable": true, "mergeable_state": "blocked" }),
                Some(true),
                false,
                true,
                "",
            ),
            (
                json!({ "mergeable": true, "mergeable_state": "behind" }),
                Some(true),
                true,
                false,
                "t1",
            ),
            (
                json!({ "mergeable": false, "mergeable_state": "dirty" }),
                Some(false),
                false,
                false,
                "t1",
            ),
        ] {
            let mut client = Scripted::default();
            for (key, value) in merge.as_object().unwrap() {
                client.pull[key] = value.clone();
            }
            let (read, reads) = read_of(client);
            let read = read.expect("read");
            assert_eq!(
                (read.head_sha.as_str(), read.target_branch.as_str()),
                ("h1", "release/1#x")
            );
            assert_eq!((read.mergeable, read.behind, read.blocked), (mergeable, behind, blocked));
            assert_eq!(read.target_tip, tip, "{merge}");
            assert_eq!(reads.len(), if tip.is_empty() { 4 } else { 5 }, "{merge}: {reads:?}");
            assert_eq!((read.approvals, read.changes_requested), (1, true));
            // FMR-FR-XANN, FMR-FR-SBHQ: the word of GitHub, and no check yet.
            assert_eq!(read.merge_state, merge["mergeable_state"].as_str().unwrap());
            assert_eq!((read.check_count, read.checks_cut), (0, false));
        }
    }

    // AWK-FR-EABR, AWK-FR-AGWF, AWK-FR-ABAJ, AWK-FR-HGPA: what each end of a check
    // means, from either source. A refused source is not "no failed check", and a
    // limit fails the read.
    #[test]
    fn the_checks_say_who_can_settle_them() {
        // What is found: repairable, for the author, pending, running, unreadable.
        let flags = |read: &PullRequestRead| {
            [
                !read.failed_checks.is_empty(),
                read.author_checks,
                read.pending_checks,
                read.running_checks,
                read.unreadable_checks,
            ]
        };
        for (status, conclusion, expected) in [
            ("completed", "success", [false, false, false, false, false]),
            ("completed", "failure", [true, false, false, false, false]),
            ("completed", "timed_out", [true, false, false, false, false]),
            ("completed", "startup_failure", [true, false, false, false, false]),
            ("completed", "cancelled", [false, true, false, false, false]),
            ("completed", "action_required", [false, true, false, false, false]),
            ("completed", "stale", [false, true, false, false, false]),
            ("queued", "", [false, false, true, true, false]),
            ("in_progress", "", [false, false, true, true, false]),
            ("waiting", "", [false, false, true, false, false]),
        ] {
            let checks = runs(&[("a", status, conclusion)]);
            let read = read_of(Scripted { checks, ..Default::default() }).0.expect("read");
            assert_eq!(flags(&read), expected, "{status} {conclusion}");
            assert!(read.failed_checks.iter().all(|c| c.job_id == Some(0)), "{conclusion}");
        }
        for (state, expected) in [
            ("success", [false, false, false, false, false]),
            ("failure", [true, false, false, false, false]),
            ("error", [true, false, false, false, false]),
            ("pending", [false, false, true, false, false]),
        ] {
            let statuses = Ok(json!({ "statuses": [{ "context": "a", "state": state }] }));
            let read = read_of(Scripted { statuses, ..Default::default() }).0.expect("read");
            assert_eq!(flags(&read), expected, "commit status {state}");
            assert!(read.failed_checks.iter().all(|c| c.job_id.is_none()), "{state}");
        }
        for refused in [GithubFailure::Rejected, GithubFailure::NotFound] {
            for client in [
                Scripted { checks: Err(refused.clone()), ..Default::default() },
                Scripted { statuses: Err(refused.clone()), ..Default::default() },
            ] {
                let read = read_of(client).0.expect("read");
                assert_eq!(flags(&read), [false, false, false, false, true], "{refused:?}");
            }
        }
        let limited = Err(GithubFailure::RateLimited(1));
        let read = read_of(Scripted { checks: limited, ..Default::default() }).0;
        assert!(read.unwrap_err().contains("rate_limited"));
    }

    // AWK-FR-IOWZ, AWK-FR-BKVP: at most five logs are read. One that cannot be read
    // is empty, and a limit ends the reads.
    #[test]
    fn the_logs_of_the_first_checks_are_read() {
        let log = |text: &str| Ok(text.to_string());
        let jobs = |ids: &[Option<u64>]| -> Vec<FailedCheck> {
            ids.iter().map(|id| FailedCheck { job_id: *id, ..Default::default() }).collect()
        };
        for (name, checks, logs, expected, reads) in [
            ("seven checks", jobs(&[Some(1); 7]), vec![log("l"); 7], Some(vec!["l"; 5]), 5),
            ("a commit status", jobs(&[None, Some(2)]), vec![log("l")], Some(vec!["", "l"]), 1),
            (
                "an expired log",
                jobs(&[Some(1), Some(2)]),
                vec![Err(GithubFailure::NotFound), log("l")],
                Some(vec!["", "l"]),
                2,
            ),
            (
                "a limit",
                jobs(&[Some(1), Some(2), Some(3)]),
                vec![log("l"), Err(GithubFailure::RateLimited(1))],
                None,
                2,
            ),
        ] {
            let (target, seen) = target_of(Scripted { logs, ..Default::default() });
            let found = check_logs_of(&target, &checks, |_| ()).ok();
            let expected = expected.map(|all| all.iter().map(|l| l.to_string()).collect());
            assert_eq!(found, expected, "{name}");
            assert_eq!(seen.lock().unwrap().len(), reads, "{name}");
        }
    }
}
