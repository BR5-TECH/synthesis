//! GDP-FR-LQWE, GDP-FR-WMQK: find an issue that an earlier create made, so
//! that no create is sent twice.
//!
//! A create can fail after GitHub made the issue: the answer was lost, or a
//! later write of the same edit failed. The lookup lists the issues of the
//! repository that the token's user created since an instant, and takes the
//! one with the exact title.

use serde_json::{json, Value};

use crate::github_polling::records::ERR_REQUEST_FAILED;

use super::retry::{Fault, Resend};
use super::*;

/// The pages of 100 issues one lookup reads at most.
const LOOKUP_PAGES: usize = 3;

impl GithubTracker {
    /// GDP-FR-LQWE: the login of the token's user, or `None` where the token
    /// cannot read it (a GitHub App token). Then the lookup takes the issues
    /// of every user.
    fn token_login(&self, resend: Resend) -> Result<Option<String>, Fault> {
        if let Some(login) = self.login.lock().ok().and_then(|l| l.clone()) {
            return Ok(Some(login));
        }
        let value = match self.resending("rest", resend, |_| self.rest_once("GET", "/user", &None))
        {
            Ok(value) => value,
            Err(fault) if fault.code == ERR_REQUEST_FAILED => return Ok(None),
            Err(fault) => return Err(fault),
        };
        let login = value.get("login").and_then(Value::as_str).map(str::to_string);
        if let (Some(login), Ok(mut slot)) = (&login, self.login.lock()) {
            *slot = Some(login.clone());
        }
        Ok(login)
    }

    /// GDP-FR-LQWE: the REST value of the newest issue with the exact title
    /// `title` that was created at `since` or later, and that is not one of
    /// the excluded issues, or `None`. `resend` is the resend rule of each read.
    pub(super) fn created_value(
        &self,
        title: &str,
        since: &str,
        resend: Resend,
    ) -> Result<Option<Value>, Fault> {
        let login = self.token_login(resend)?;
        let excluded: Vec<u64> =
            self.excluded.lock().map(|e| e.iter().copied().collect()).unwrap_or_default();
        for page in 1..=LOOKUP_PAGES {
            let mut query = format!(
                "{}/issues?state=all&sort=created&direction=desc&per_page=100&page={page}&since={since}",
                self.repo_path()
            );
            if let Some(login) = &login {
                query.push_str(&format!("&creator={login}"));
            }
            let list = self.resending("rest", resend, |_| self.rest_once("GET", &query, &None))?;
            let Some(issues) = list.as_array() else {
                return Err(Fault::new(ERR_REQUEST_FAILED));
            };
            if let Some(found) = matching(issues, title, since, &excluded) {
                return Ok(Some(found.clone()));
            }
            if issues.len() < 100 {
                break;
            }
        }
        Ok(None)
    }

    /// The issue of a REST issue value, as the create answer gives it.
    pub(super) fn rest_issue(&self, value: &Value) -> Option<TrackerIssue> {
        let number = value.get("number").and_then(Value::as_u64)?;
        if let (Some(id), Ok(mut ids)) = (value.get("id").and_then(Value::as_u64), self.ids.lock())
        {
            ids.insert(number, id);
        }
        Some(TrackerIssue {
            number,
            url: str_of(value, "html_url"),
            node_id: str_of(value, "node_id"),
            owner: self.repository.owner.clone(),
            repo: self.repository.name.clone(),
            title: str_of(value, "title"),
            body: str_of(value, "body"),
            state: str_of(value, "state").to_ascii_lowercase(),
            state_reason: None,
            issue_type: value
                .get("type")
                .and_then(|t| t.get("name"))
                .and_then(Value::as_str)
                .map(str::to_string),
            milestone: value.get("milestone").and_then(|m| m.get("number")).and_then(Value::as_u64),
            parent: None,
            blocked_by: Vec::new(),
            assignees: assignees_of(value),
            labels: value
                .get("labels")
                .and_then(Value::as_array)
                .map(|l| l.iter().map(|n| str_of(n, "name")).filter(|n| !n.is_empty()).collect())
                .unwrap_or_default(),
            updated_at: str_of(value, "updated_at"),
        })
    }

    /// GDP-FR-PKOL: record an issue that this adapter created.
    pub(super) fn remember(&self, issue: &TrackerIssue) {
        if let Ok(mut created) = self.created.lock() {
            created.insert(issue.number.to_string());
            created.insert(issue.node_id.clone());
        }
    }

    /// GDP-FR-WMQK, GDP-FR-LQWE: create the issue. A rate limit sends the
    /// create again, but only after a lookup finds no issue that an earlier
    /// attempt made. Any other failure after the request went out is
    /// `github_outcome_unknown`, and the create is not sent again.
    pub(super) fn create_once(&self, issue: &NewIssue) -> Result<TrackerIssue, String> {
        let mut payload = json!({ "title": issue.title, "body": issue.body });
        if let Some(t) = &issue.issue_type {
            payload["type"] = Value::String(t.clone());
        }
        if let Some(m) = issue.milestone {
            payload["milestone"] = Value::from(m);
        }
        if !issue.labels.is_empty() {
            payload["labels"] = json!(issue.labels);
        }
        let path = format!("{}/issues", self.repo_path());
        // GDP-FR-LQWE: the lookup reaches back a margin, so a clock of this
        // machine that runs ahead of GitHub's does not hide the issue.
        let since =
            crate::notes::format_rfc3339_utc(self.pacer.now() as i64 - retry::CLOCK_MARGIN_SECS);
        let payload = Some(payload);
        let value = self
            .resending("create_issue", Resend::OnRateLimit, |attempt| {
                if attempt > 1 {
                    // GDP-FR-CJVB: one read each, so the waits of the create
                    // bound the whole call.
                    if let Some(found) = self.created_value(&issue.title, &since, Resend::Never)? {
                        return Ok(found);
                    }
                }
                self.rest_once("POST", &path, &payload)
            })
            .map_err(|fault| match fault.code.as_str() {
                retry::ERR_UNAVAILABLE | ERR_GITHUB_UNREACHABLE => {
                    retry::ERR_OUTCOME_UNKNOWN.to_string()
                }
                _ => fault.wire(),
            })?;
        // GDP-FR-WMQK: a create whose answer cannot be read can have made the
        // issue, so its outcome is unknown.
        let created = self.rest_issue(&value).ok_or(retry::ERR_OUTCOME_UNKNOWN)?;
        self.remember(&created);
        Ok(created)
    }

    /// GDP-FR-LQWE: the issue with the exact title `title`, created by the
    /// token's user at `since` or later.
    pub(super) fn find_created(
        &self,
        title: &str,
        since: &str,
    ) -> Result<Option<TrackerIssue>, String> {
        let value = self.created_value(title, since, Resend::Always).map_err(|f| f.wire())?;
        Ok(value.and_then(|v| self.rest_issue(&v)))
    }
}

/// The newest issue of `issues` (newest first) that is not a pull request,
/// is not one of `excluded`, has the exact title `title`, and was created at
/// `since` or later. GitHub writes each instant as `YYYY-MM-DDTHH:MM:SSZ`, so
/// the text order is the time order. Pure.
pub fn matching<'a>(
    issues: &'a [Value],
    title: &str,
    since: &str,
    excluded: &[u64],
) -> Option<&'a Value> {
    issues.iter().find(|issue| {
        issue.get("pull_request").is_none()
            && !issue.get("number").and_then(Value::as_u64).is_some_and(|n| excluded.contains(&n))
            && issue.get("title").and_then(Value::as_str) == Some(title)
            && issue.get("created_at").and_then(Value::as_str).is_some_and(|at| at >= since)
    })
}
