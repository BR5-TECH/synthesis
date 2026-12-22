//! What a pull request answer holds: the state, the checks, the reviews, and
//! the comments (PRT-FR-XQDN to PRT-FR-RBTZ).

use serde_json::{json, Map, Value};

use super::Actor;
use crate::git::pull_requests::client::{read_pages, GithubFailure, GithubPullRequests};

/// PRT-FR-RBTZ: the limits of one comments answer, in items and characters.
pub(super) const MAX_ITEMS: usize = 100;
pub(super) const MAX_TOTAL_CHARS: usize = 60_000;
pub(super) const MAX_TEXT_CHARS: usize = 4_000;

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

pub(super) fn state_of(pull: &Value) -> &'static str {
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
enum Check {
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

/// PRT-FR-NGSI, PRT-FR-VZFG: the checks of the commit `sha`. A source that the
/// credential cannot read is left out, and any other failure fails the call.
pub(super) fn checks(
    client: &dyn GithubPullRequests,
    secret: &str,
    repository: &str,
    sha: &str,
) -> Result<Value, GithubFailure> {
    let sources = [
        ("check-runs", "check_runs", "name", "html_url", run_check as fn(&Value) -> Check),
        ("status", "statuses", "context", "target_url", status_check),
    ];
    let mut items = Vec::new();
    let mut found = Vec::new();
    let (mut refused, mut cut) = (0, false);
    for (endpoint, key, name, url, read) in sources {
        let path = format!("{repository}/commits/{sha}/{endpoint}");
        match read_list(client, secret, &path, key) {
            Ok((rows, more)) => {
                cut |= more;
                for row in &rows {
                    let check = read(row);
                    found.push(check);
                    items.push(json!({
                        "name": text(row, name),
                        "state": check.name(),
                        "url": row.get(url).filter(|v| v.is_string()),
                    }));
                }
            }
            Err(GithubFailure::Rejected | GithubFailure::NotFound) => refused += 1,
            Err(other) => return Err(other),
        }
    }
    let state = if refused == 2 {
        "unavailable"
    } else if found.contains(&Check::Failed) {
        "failing"
    } else if found.contains(&Check::Pending) {
        "pending"
    } else if found.is_empty() {
        "none"
    } else {
        "passing"
    };
    Ok(json!({ "state": state, "partial": refused == 1 || cut, "items": items }))
}

/// PRT-FR-VGAQ: each reviewer once, with their newest decision. GitHub gives
/// the reviews oldest first.
pub(super) fn decisions(reviews: &[Value]) -> Value {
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

fn item(value: &Value, kind: &str, at: &str) -> Value {
    let mut fields = json!({
        "id": value.get("id"),
        "kind": kind,
        "author": author(value),
        "created_at": text(value, at),
        "body": text(value, "body"),
    });
    if kind == "review" {
        fields["review_state"] = Value::from(text(value, "state").to_lowercase());
    }
    if kind == "review_comment" {
        for (from, to) in [("path", "path"), ("line", "line"), ("in_reply_to_id", "in_reply_to")] {
            if let Some(found) = value.get(from).filter(|v| !v.is_null()) {
                fields[to] = found.clone();
            }
        }
    }
    fields
}

/// PRT-FR-AMGA, PRT-FR-RBTZ: the comments of a pull request, oldest first, and
/// whether something was left out.
pub(super) fn comments(
    client: &dyn GithubPullRequests,
    secret: &str,
    repository: &str,
    number: u64,
) -> Result<(Vec<Value>, bool), GithubFailure> {
    let plain = read_pages(client, secret, &format!("{repository}/issues/{number}/comments"))?;
    let reviews = read_pages(client, secret, &format!("{repository}/pulls/{number}/reviews"))?;
    let on_code = read_pages(client, secret, &format!("{repository}/pulls/{number}/comments"))?;
    let truncated = plain.truncated || reviews.truncated || on_code.truncated;
    let mut items: Vec<Value> =
        plain.items.iter().map(|c| item(c, "comment", "created_at")).collect();
    items.extend(
        reviews
            .items
            .iter()
            .filter(|r| !text(r, "body").trim().is_empty())
            .map(|r| item(r, "review", "submitted_at")),
    );
    items.extend(on_code.items.iter().map(|c| item(c, "review_comment", "created_at")));
    items.sort_by(|a, b| text(a, "created_at").cmp(text(b, "created_at")));
    let (kept, cut) = bounded(items);
    Ok((kept, truncated || cut))
}

/// The newest items that the limits allow.
pub(super) fn bounded(items: Vec<Value>) -> (Vec<Value>, bool) {
    let total = items.len();
    let mut kept = Vec::new();
    let (mut chars, mut cut) = (0, false);
    for mut item in items.into_iter().rev().take(MAX_ITEMS) {
        let body = text(&item, "body");
        let mut length = body.chars().count();
        if length > MAX_TEXT_CHARS {
            let short: String = body.chars().take(MAX_TEXT_CHARS).collect();
            item["body"] = Value::from(short);
            length = MAX_TEXT_CHARS;
            cut = true;
        }
        if chars + length > MAX_TOTAL_CHARS {
            break;
        }
        chars += length;
        kept.push(item);
    }
    cut |= kept.len() < total;
    kept.reverse();
    (kept, cut)
}
