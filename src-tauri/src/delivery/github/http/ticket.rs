//! The reads of tickets: issues of the repository that need no Project. One
//! ticket (`RTK-read-ticket-tool.md` RTK-FR-TMLD, RTK-FR-WZYG), whose query asks
//! for the count of the comments and never for a comment. And the open issues
//! (`LUI-list-unplanned-issues-tool.md`), whose query asks for no text and
//! nothing of the comments.

use serde_json::{json, Value};

use super::detail::{detail_fields, detail_of, plan_labels_of, PLAN_LABELS};
use super::{next_cursor, str_of, GithubTracker, PAGE_INFO};
use crate::delivery::github::adapter::{OpenIssue, OpenIssues, TicketDetail, TicketRead};
use crate::github_polling::records::ERR_REQUEST_FAILED;

/// LUI-FR-TVLO: the most pages of 100 open issues that one read takes.
const MAX_OPEN_ISSUE_PAGES: usize = 20;

fn open_issue_of(value: &Value) -> Option<OpenIssue> {
    let issue_type = value.get("issueType").map(|t| str_of(t, "name")).filter(|n| !n.is_empty());
    Some(OpenIssue {
        number: value.get("number")?.as_u64()?,
        url: str_of(value, "url"),
        title: str_of(value, "title"),
        issue_type,
        labels: plan_labels_of(value),
    })
}

/// LUI-FR-TVLO: the open issues of at most `max_pages` pages. `page` gives the
/// `issues` connection after a cursor, which is `null` for the first page. A
/// page with no `nodes`, or with the same cursor again, is an error, so a cut
/// list never reads as whole. Pure but for `page`.
fn open_issue_pages(
    max_pages: usize,
    mut page: impl FnMut(Value) -> Result<Value, String>,
) -> Result<OpenIssues, String> {
    let mut issues = Vec::new();
    let mut cursor = Value::Null;
    for _ in 0..max_pages {
        let connection = page(cursor.clone())?;
        let nodes = connection.get("nodes").and_then(Value::as_array).ok_or(ERR_REQUEST_FAILED)?;
        issues.extend(nodes.iter().filter_map(open_issue_of));
        let Some(next) = next_cursor(&connection)?.map(Value::String) else {
            return Ok(OpenIssues { issues, cut: false });
        };
        if next == cursor {
            return Err(ERR_REQUEST_FAILED.to_string());
        }
        cursor = next;
    }
    Ok(OpenIssues { issues, cut: true })
}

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
    pub(super) fn open_issues(&self) -> Result<OpenIssues, String> {
        // LUI-FR-WMBT, LUI-FR-PCUY: the open issues, the oldest first, with no
        // text and nothing of the comments.
        let query = format!(
            "query($owner: String!, $name: String!, $cursor: String) {{ repository(owner: $owner, name: $name) {{ \
             issues(first: 100, after: $cursor, states: [OPEN], orderBy: {{ field: CREATED_AT, direction: ASC }}) {{ \
             {PAGE_INFO} nodes {{ number url title issueType {{ name }} {PLAN_LABELS} }} }} }} }}"
        );
        open_issue_pages(MAX_OPEN_ISSUE_PAGES, |cursor| {
            let repository = self.repo_query(&query, json!({ "cursor": cursor }))?;
            Ok(repository.get("issues").cloned().unwrap_or(Value::Null))
        })
    }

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

    // LUI-FR-TVLO, LUI-FR-PCUY: the pages are read to the end or to the bound,
    // which `cut` says. A broken page fails the read.
    #[test]
    fn the_open_issues_are_read_page_by_page_to_a_bound() {
        let page = |number: u64, next: Option<&str>| {
            json!({
                "pageInfo": { "hasNextPage": next.is_some(), "endCursor": next },
                "nodes": [{
                    "number": number, "url": "u", "title": "T", "issueType": { "name": "Bug" },
                    "planLabels": { "nodes": [{ "name": "export" }] },
                }],
            })
        };
        for (max_pages, numbers, cut) in [(3, vec![1, 2], false), (1, vec![1], true)] {
            let mut pages = [page(1, Some("a")), page(2, None)].into_iter();
            let read = open_issue_pages(max_pages, |_| Ok(pages.next().unwrap())).unwrap();
            let found: Vec<u64> = read.issues.iter().map(|i| i.number).collect();
            assert_eq!((found, read.cut), (numbers, cut), "{max_pages}");
            assert_eq!(read.issues[0].issue_type.as_deref(), Some("Bug"));
            assert_eq!(read.issues[0].labels, ["export"]);
        }
        for broken in [Value::Null, page(1, Some("a"))] {
            assert!(open_issue_pages(3, |_| Ok(broken.clone())).is_err(), "{broken}");
        }
    }
}
