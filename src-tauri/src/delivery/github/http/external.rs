//! The requests of the external blockers (`GDP-github-delivery-plan.md`
//! GDP-FR-KIMT): an issue of any repository of the host as a blocker.

use serde_json::{json, Value};

use super::{str_of, GithubTracker, ERR_REQUEST_FAILED};
use crate::delivery::github::adapter::{IssueAddress, IssueLink};

impl GithubTracker {
    fn address_path(address: &IssueAddress) -> String {
        format!("/repos/{}/{}/issues/{}", address.owner, address.repo, address.number)
    }

    fn database_id_of(&self, address: &IssueAddress) -> Result<u64, String> {
        let value = self.rest("GET", &Self::address_path(address), None)?;
        value.get("id").and_then(Value::as_u64).ok_or_else(|| ERR_REQUEST_FAILED.to_string())
    }

    /// The issue at the address, or `None` where the token reads none. A pull
    /// request is no issue.
    pub(super) fn issue_at(&self, address: &IssueAddress) -> Result<Option<IssueLink>, String> {
        let value = match self.rest("GET", &Self::address_path(address), None) {
            Ok(value) => value,
            Err(code) if code.ends_with("#404") || code.ends_with("#410") => return Ok(None),
            Err(code) => return Err(code),
        };
        if value.get("pull_request").is_some_and(|p| !p.is_null()) {
            return Ok(None);
        }
        Ok(Some(IssueLink {
            owner: address.owner.clone(),
            repo: address.repo.clone(),
            number: address.number,
            url: str_of(&value, "html_url"),
            title: str_of(&value, "title"),
            state: str_of(&value, "state"),
        }))
    }

    pub(super) fn relate_external(
        &self,
        number: u64,
        blocker: &IssueAddress,
        add: bool,
    ) -> Result<(), String> {
        let id = self.database_id_of(blocker)?;
        let path = format!("{}/issues/{number}/dependencies/blocked_by", self.repo_path());
        match add {
            true => self.rest_settled("POST", &path, Some(json!({ "issue_id": id })), 422),
            false => self.rest_settled("DELETE", &format!("{path}/{id}"), None, 404),
        }
    }
}
