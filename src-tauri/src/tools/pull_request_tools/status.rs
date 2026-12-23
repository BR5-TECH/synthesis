//! What a pull request answer holds: the state, the checks, and the state of the
//! reviews (PRT-FR-XQDN to PRT-FR-VGAQ). It holds no comment and no review text
//! (PRT-FR-JKWP).

use serde_json::{json, Map, Value};

use super::Actor;
use crate::git::pull_requests::client::{GithubFailure, GithubPullRequests};

/// How many pages of 100 check runs or statuses are read.
const CHECK_PAGES: usize = 10;

pub(super) fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or_default()
}

pub(super) fn nested<'a>(value: &'a Value, path: &[&str]) -> &'a str {
    path.iter()
        .try_fold(value, |value, key| value.get(key))
        .and_then(Value::as_str)
        .unwrap_or_default()
}

/// PRT-FR-ZZUX.
pub(super) fn acting_as(actor: &Actor) -> Value {
    match actor {
        Actor::App(slug) => json!({ "kind": "app", "name": format!("{slug}[bot]") }),
        Actor::Author(login) => json!({ "kind": "author", "name": login }),
    }
}

pub(crate) fn state_of(pull: &Value) -> &'static str {
    if pull.get("merged_at").is_some_and(|at| !at.is_null()) {
        "merged"
    } else if text(pull, "state") == "open" {
        "open"
    } else {
        "closed"
    }
}

/// Whether the head of `pull` is `branch` of the repository itself.
pub(super) fn is_of_branch(pull: &Value, branch: &str) -> bool {
    let head = nested(pull, &["head", "repo", "full_name"]).to_lowercase();
    let base = nested(pull, &["base", "repo", "full_name"]).to_lowercase();
    nested(pull, &["head", "ref"]) == branch && !head.is_empty() && head == base
}

/// PRT-FR-XQDN: the header fields of a pull request.
pub(super) fn header(pull: &Value, actor: &Actor) -> Map<String, Value> {
    let mergeable = match pull.get("mergeable").and_then(Value::as_bool) {
        Some(true) => "yes",
        Some(false) => "conflicts",
        None => "unknown",
    };
    let fields = json!({
        "acting_as": acting_as(actor),
        "number": pull.get("number"),
        "url": text(pull, "html_url"),
        "title": text(pull, "title"),
        "state": state_of(pull),
        "draft": pull.get("draft").and_then(Value::as_bool).unwrap_or(false),
        "head": nested(pull, &["head", "ref"]),
        "base": nested(pull, &["base", "ref"]),
        "head_commit": nested(pull, &["head", "sha"]),
        "mergeable": mergeable,
    });
    fields.as_object().cloned().unwrap_or_default()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Check {
    Passed,
    Failed,
    Pending,
    Skipped,
}

impl Check {
    fn name(self) -> &'static str {
        match self {
            Check::Passed => "passed",
            Check::Failed => "failed",
            Check::Pending => "pending",
            Check::Skipped => "skipped",
        }
    }
}

/// PRT-FR-BADS. A conclusion that this version does not know is no success.
fn run_check(run: &Value) -> Check {
    if text(run, "status") != "completed" {
        return Check::Pending;
    }
    match text(run, "conclusion") {
        "success" | "neutral" => Check::Passed,
        "skipped" => Check::Skipped,
        _ => Check::Failed,
    }
}

fn status_check(status: &Value) -> Check {
    match text(status, "state") {
        "success" => Check::Passed,
        "pending" => Check::Pending,
        _ => Check::Failed,
    }
}

/// Every page of the list under `key` of an object answer.
fn read_list(
    client: &dyn GithubPullRequests,
    secret: &str,
    path: &str,
    key: &str,
) -> Result<(Vec<Value>, bool), GithubFailure> {
    let mut all = Vec::new();
    for page in 1..=CHECK_PAGES {
        let answer = client.get_json(secret, &format!("{path}?per_page=100&page={page}"))?;
        let rows = answer.get(key).and_then(Value::as_array).ok_or(GithubFailure::Unreachable)?;
        all.extend(rows.iter().cloned());
        if rows.len() < 100 {
            return Ok((all, false));
        }
    }
    Ok((all, true))
}

/// One check of a commit, from either source of GitHub.
pub(crate) struct CheckRow {
    pub(crate) name: String,
    pub(crate) state: Check,
    pub(crate) url: Option<String>,
    /// The id of a check run, which is the job id of a GitHub Actions run.
    pub(crate) id: Option<u64>,
    /// The conclusion of a check run, or the state of a commit status.
    pub(crate) conclusion: String,
    /// Whether a check run is queued or in progress.
    pub(crate) running: bool,
}

/// The checks of one commit. `refused` counts the sources that the credential
/// cannot read, and `cut` says that rows were left out.
pub(crate) struct CheckRows {
    pub(crate) rows: Vec<CheckRow>,
    pub(crate) refused: usize,
    pub(crate) cut: bool,
}

/// PRT-FR-NGSI: every check of the commit `sha`. A source that the credential
/// cannot read is left out, and any other failure fails the call.
pub(crate) fn check_rows(
    client: &dyn GithubPullRequests,
    secret: &str,
    repository: &str,
    sha: &str,
) -> Result<CheckRows, GithubFailure> {
    let sources = [
        ("check-runs", "check_runs", "name", "html_url", run_check as fn(&Value) -> Check),
        ("status", "statuses", "context", "target_url", status_check),
    ];
    let mut found = CheckRows { rows: Vec::new(), refused: 0, cut: false };
    for (endpoint, key, name, url, read) in sources {
        let path = format!("{repository}/commits/{sha}/{endpoint}");
        match read_list(client, secret, &path, key) {
            Ok((rows, more)) => {
                found.cut |= more;
                let is_run = endpoint == "check-runs";
                found.rows.extend(rows.iter().map(|row| CheckRow {
                    name: text(row, name).to_string(),
                    state: read(row),
                    url: row.get(url).and_then(Value::as_str).map(str::to_string),
                    id: is_run.then(|| row.get("id").and_then(Value::as_u64)).flatten(),
                    conclusion: text(row, if is_run { "conclusion" } else { "state" }).to_string(),
                    running: is_run && matches!(text(row, "status"), "queued" | "in_progress"),
                }));
            }
            Err(GithubFailure::Rejected | GithubFailure::NotFound) => found.refused += 1,
            Err(other) => return Err(other),
        }
    }
    Ok(found)
}

/// PRT-FR-NGSI, PRT-FR-VZFG: the checks of the commit `sha`, as the pull request
/// answer holds them.
pub(super) fn checks(
    client: &dyn GithubPullRequests,
    secret: &str,
    repository: &str,
    sha: &str,
) -> Result<Value, GithubFailure> {
    let found = check_rows(client, secret, repository, sha)?;
    let has = |state| found.rows.iter().any(|row| row.state == state);
    let state = if found.refused == 2 {
        "unavailable"
    } else if has(Check::Failed) {
        "failing"
    } else if has(Check::Pending) {
        "pending"
    } else if found.rows.is_empty() {
        "none"
    } else {
        "passing"
    };
    let items: Vec<Value> = found
        .rows
        .iter()
        .map(|row| json!({ "name": row.name, "state": row.state.name(), "url": row.url }))
        .collect();
    Ok(json!({ "state": state, "partial": found.refused == 1 || found.cut, "items": items }))
}

/// PRT-FR-VGAQ: each reviewer once, with their newest decision. GitHub gives
/// the reviews oldest first.
pub(crate) fn decisions(reviews: &[Value]) -> Value {
    let mut newest: Vec<(String, &str)> = Vec::new();
    for review in reviews {
        let state = match text(review, "state") {
            "APPROVED" => "approved",
            "CHANGES_REQUESTED" => "changes_requested",
            "DISMISSED" => "dismissed",
            _ => continue,
        };
        let reviewer = author(review);
        newest.retain(|(name, _)| *name != reviewer);
        newest.push((reviewer, state));
    }
    newest
        .into_iter()
        .filter(|(_, state)| *state != "dismissed")
        .map(|(reviewer, state)| json!({ "reviewer": reviewer, "state": state }))
        .collect()
}

fn author(value: &Value) -> String {
    match nested(value, &["user", "login"]) {
        "" => "ghost".to_string(),
        login => login.to_string(),
    }
}
