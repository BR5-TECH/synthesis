//! The read of one ticket (`RTK-read-ticket-tool.md` RTK-FR-TMLD, RTK-FR-WZYG):
//! an issue of the repository that needs no Project. The query asks for the
//! count of the comments, and never for a comment.

use serde_json::{json, Value};

use super::detail::{detail_fields, detail_of};
use super::{str_of, GithubTracker};
use crate::delivery::github::adapter::{TicketDetail, TicketRead};

/// RTK-FR-TMLD, RTK-FR-ETSG: what an `issueOrPullRequest` value is. The blockers
/// are the first page; the caller completes them. Pure.
pub(super) fn ticket_of(value: &Value) -> TicketRead {
    match value.get("__typename").and_then(Value::as_str) {
        Some("Issue") => {}
        Some("PullRequest") => return TicketRead::PullRequest,
        _ => return TicketRead::Missing,
    }
    let Some(issue) = detail_of(value, "") else { return TicketRead::Missing };
    let writer = value.get("author").map(|a| str_of(a, "login")).filter(|l| !l.is_empty());
    let comments = value.get("comments").and_then(|c| c.get("totalCount")).and_then(Value::as_u64);
    TicketRead::Ticket(Box::new(TicketDetail {
        issue,
        node_id: str_of(value, "id"),
        writer,
        comments: comments.unwrap_or(0),
    }))
}

impl GithubTracker {
    pub(super) fn ticket(&self, number: u64) -> Result<TicketRead, String> {
        let fields = detail_fields();
        let query = format!(
            "query($owner: String!, $name: String!, $number: Int!) {{ repository(owner: $owner, name: $name) {{ \
             issueOrPullRequest(number: $number) {{ __typename ... on Issue {{ {fields} \
             author {{ login }} comments {{ totalCount }} }} }} }} }}"
        );
        let repository = self.repo_query(&query, json!({ "number": number }))?;
        let value = repository.get("issueOrPullRequest").cloned().unwrap_or(Value::Null);
        let mut read = ticket_of(&value);
        if let TicketRead::Ticket(ticket) = &mut read {
            ticket.issue.blocked_by = self.all_blockers(&value)?;
        }
        Ok(read)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // RTK-FR-TMLD, RTK-FR-WZYG, RTK-FR-ETSG: an issue gives its writer and the count
    // of its comments. A pull request and a number that names nothing are told
    // apart.
    #[test]
    fn a_number_is_a_ticket_a_pull_request_or_nothing() {
        let issue = json!({
            "__typename": "Issue", "id": "I_7", "number": 7, "title": "Export hangs", "body": "Steps",
            "url": "https://github.com/acme/widgets/issues/7", "state": "OPEN",
            "repository": { "name": "widgets", "owner": { "login": "acme" } },
            "updatedAt": "2026-03-01T10:00:00Z", "author": { "login": "mira" },
            "comments": { "totalCount": 4 },
        });
        let TicketRead::Ticket(ticket) = ticket_of(&issue) else { panic!("no ticket") };
        assert_eq!((ticket.writer.as_deref(), ticket.comments), (Some("mira"), 4));
        assert_eq!((ticket.issue.number, ticket.issue.title.as_str()), (7, "Export hangs"));
        assert_eq!(ticket.node_id, "I_7");
        // The account of a writer can be gone.
        let mut ghost = issue.clone();
        ghost["author"] = Value::Null;
        let TicketRead::Ticket(ticket) = ticket_of(&ghost) else { panic!("no ticket") };
        assert_eq!(ticket.writer, None);
        assert_eq!(ticket_of(&json!({ "__typename": "PullRequest" })), TicketRead::PullRequest);
        assert_eq!(ticket_of(&Value::Null), TicketRead::Missing);
    }
}
