//! The tracker edits `add_external_blocker` and `remove_external_blocker`
//! (`GDP-github-delivery-plan.md` GDP-FR-KIMT, GDP-FR-QGYY): a plan issue waits
//! for an issue outside the plan, of this repository or of another one.

use super::*;
use crate::delivery::github::adapter::IssueAddress;

fn refused(message: &str) -> DeliveryError {
    refusal(ERR_DEPENDENCY_REFUSED, message)
}

/// GDP-FR-KIMT: the issue that an address on `host` names, or `None`. A query,
/// a fragment, a credential, and a backslash are refused. Pure.
pub fn issue_address(url: &str, host: &str) -> Option<IssueAddress> {
    let rest = url.trim().strip_prefix("https://")?;
    if rest.contains(['?', '#', '@', '\\', '%']) || rest.chars().any(char::is_whitespace) {
        return None;
    }
    let parts: Vec<&str> = rest.trim_end_matches('/').split('/').collect();
    let [found_host, owner, repo, "issues", number] = parts[..] else { return None };
    let name_ok = |s: &str| {
        !s.is_empty()
            && !s.starts_with('.')
            && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    };
    let number_ok = !number.starts_with('0') && number.bytes().all(|b| b.is_ascii_digit());
    if !found_host.eq_ignore_ascii_case(host) || !name_ok(owner) || !name_ok(repo) || !number_ok {
        return None;
    }
    Some(IssueAddress {
        owner: owner.to_string(),
        repo: repo.to_string(),
        number: number.parse().ok()?,
    })
}

impl TrackerEdit<'_> {
    pub(super) fn set_external_blocker(
        &mut self,
        item_id: &str,
        url: &str,
        add: bool,
        updated_at: &str,
    ) -> Result<(), DeliveryError> {
        let PlanRef::Issue(blocked) = self.item(item_id)? else {
            return Err(refusal(
                ERR_MILESTONE_EDGE_UNSUPPORTED,
                "A milestone cannot block or be blocked.",
            ));
        };
        let address = issue_address(url, &self.read.repository.host).ok_or_else(|| {
            refusal(
                ERR_TRACKER_URL_REFUSED,
                "The address is not an issue on the GitHub host of this project.",
            )
        })?;
        let own = self.read.repository.is(&address.owner, &address.repo);
        if own && self.plan.document.items.iter().any(|i| i.id == issue_id(address.number)) {
            return Err(refusal(
                ERR_ALREADY_IN_PLAN,
                "The issue is part of the plan. Add an edge for it.",
            ));
        }
        self.check_fresh(PlanRef::Issue(blocked), updated_at)?;
        if add {
            // GDP-FR-QGYY: read it before the write, so a refusal writes nothing.
            let found = self.adapter.read_address(&address).map_err(|c| github_error(&c))?;
            if found.ok_or_else(not_found)?.state != "open" {
                return Err(refused("The issue is closed, so it blocks nothing."));
            }
        }
        self.with_refresh(&[PlanRef::Issue(blocked)], |e, w| {
            let done = match add {
                true => e.adapter.add_external_blocker(blocked, &address),
                false => e.adapter.remove_external_blocker(blocked, &address),
            };
            match done {
                Err(code) if code.ends_with("#422") => {
                    Err(refused("GitHub refused the relation between the two issues."))
                }
                other => w.run(other),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // GDP-FR-KIMT: only an issue address on the host of the repository names an
    // issue.
    #[test]
    fn an_issue_address_is_read_strictly() {
        let of = |url: &str| issue_address(url, "github.com").map(|a| (a.owner, a.repo, a.number));
        let issue = Some(("acme".to_string(), "api.v2".to_string(), 12));
        assert_eq!(of("https://github.com/acme/api.v2/issues/12"), issue);
        assert_eq!(of(" https://GitHub.com/acme/api.v2/issues/12/ "), issue);
        for refused in [
            "http://github.com/acme/api/issues/12",
            "https://example.com/acme/api/issues/12",
            "https://github.com@evil.test/acme/api/issues/12",
            "https://github.com/acme/api/pull/12",
            "https://github.com/acme/api/issues/012",
            "https://github.com/acme/api/issues/12?x=1",
            "https://github.com/../api/issues/12",
            "https://github.com/acme/api%2f/issues/12",
            "https://github.com/acme/api/issues/",
            "acme/api#12",
        ] {
            assert_eq!(of(refused), None, "{refused}");
        }
    }
}
