//! The two GraphQL reads of the ticket sync (TIX-FR-ALSW, TIX-FR-YWCB,
//! TIX-FR-GGWV).
//!
//! The trait makes the sync testable with no network. The production
//! implementation is the only part of this module that opens a socket. Both
//! reads take the secret, so no implementation keeps a credential.

use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};

use crate::http::HttpError;

/// TIX-FR-YQRB: the typed errors of a read.
pub const ERR_UNREACHABLE: &str = "github_unreachable";
pub const ERR_REQUEST_FAILED: &str = "github_request_failed";

const TIMEOUT: Duration = Duration::from_secs(30);

/// TIX non-functional requirements: the tickets of one request. GitHub permits
/// at most 100.
pub const PAGE_SIZE: usize = 100;

/// Why a read gave no page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SourceError {
    /// The time, in seconds since the Unix epoch, at which GitHub permits the
    /// next request.
    RateLimited(i64),
    /// The response is over the size limit of a response body.
    TooLarge,
    /// A typed error code.
    Failed(String),
}

/// The GraphQL points that are left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Budget {
    pub limit: i64,
    pub remaining: i64,
    pub reset_at: i64,
}

/// One ticket of a listing. It has no body.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listed {
    pub id: String,
    pub number: u64,
    pub title: String,
    pub state: String,
    pub issue_type: Option<String>,
    pub url: String,
    pub updated_at: String,
    pub edited_at: String,
}

/// The body of one ticket.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Body {
    pub id: String,
    pub body: String,
    pub edited_at: String,
}

/// Which tickets a listing asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Listing {
    /// TIX-FR-UOPK: every ticket, oldest first, so that a page does not move
    /// when a ticket changes.
    Full,
    /// TIX-FR-ALSW: the tickets updated at or after this time, oldest update
    /// first.
    Since(Option<String>),
}

#[derive(Clone, Debug, Default)]
pub struct Page {
    pub tickets: Vec<Listed>,
    pub next: Option<String>,
    /// The newest update time in the repository, on the first page only.
    pub newest_update: Option<String>,
    pub budget: Option<Budget>,
}

/// The repository that the tickets are read from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Repository {
    pub host: String,
    pub owner: String,
    pub name: String,
}

impl Repository {
    /// The identity that the store keeps. GitHub ignores the case of names.
    pub fn key(&self) -> String {
        format!("{}/{}/{}", self.host, self.owner, self.name).to_lowercase()
    }
}

/// The GitHub reads of the sync.
pub trait TicketSource: Send + Sync {
    fn list(
        &self,
        secret: &str,
        repository: &Repository,
        listing: &Listing,
        cursor: Option<&str>,
    ) -> Result<Page, SourceError>;

    /// The bodies of the tickets with these node ids, at most [`PAGE_SIZE`].
    /// A ticket that is gone gives no body.
    fn bodies(
        &self,
        secret: &str,
        ids: &[String],
    ) -> Result<(Vec<Body>, Option<Budget>), SourceError>;
}

/// The source that a test injects in place of GitHub.
pub struct TicketSourceSeam(pub Arc<dyn TicketSource>);

/// The reads against the GraphQL API of one host.
pub struct HttpSource {
    url: String,
}

impl HttpSource {
    pub fn for_host(host: &str) -> HttpSource {
        HttpSource { url: crate::github_tokens::github_graphql_url(host) }
    }

    fn graphql(&self, secret: &str, query: &str, variables: Value) -> Result<Value, SourceError> {
        let request = crate::http::Request::post(&self.url, TIMEOUT)
            .bearer(secret)
            .header("Accept", "application/vnd.github+json")
            .header("Content-Type", "application/json")
            .header("User-Agent", "synthesis")
            .header("GraphQL-Features", "issue_types")
            .json(&json!({ "query": query, "variables": variables }));
        let failed = |code: &str| SourceError::Failed(code.to_string());
        let response = match crate::github_gate::send(request) {
            Ok(response) => response,
            Err(HttpError::GithubLimited(until)) => {
                return Err(SourceError::RateLimited(until as i64))
            }
            // A server fault says nothing about the request, so the position of
            // a full pass stays (TIX-FR-QZAT).
            Err(HttpError::Status(status)) if status >= 500 => return Err(failed(ERR_UNREACHABLE)),
            Err(HttpError::Status(_)) => return Err(failed(ERR_REQUEST_FAILED)),
            Err(HttpError::TooLarge) => return Err(SourceError::TooLarge),
            Err(e) => {
                return Err(SourceError::Failed(
                    e.tls_wire().unwrap_or_else(|| ERR_UNREACHABLE.to_string()),
                ))
            }
        };
        let body = response.text().map_err(|_| failed(ERR_UNREACHABLE))?;
        let value: Value = serde_json::from_str(body).map_err(|_| failed(ERR_REQUEST_FAILED))?;
        data_of(value)
    }
}

/// The `data` of a response. A response with an error is a failure, so a
/// partial list never removes a ticket. A node that no longer resolves is the
/// one exception, because a deleted ticket must not stop the sync.
fn data_of(mut value: Value) -> Result<Value, SourceError> {
    let fatal = value.get("errors").and_then(Value::as_array).is_some_and(|errors| {
        errors.iter().any(|e| e.get("type").and_then(Value::as_str) != Some("NOT_FOUND"))
    });
    match value.get_mut("data").map(Value::take) {
        Some(data) if !fatal && !data.is_null() => Ok(data),
        _ => Err(SourceError::Failed(ERR_REQUEST_FAILED.to_string())),
    }
}

const LIST_QUERY: &str = "query($owner: String!, $name: String!, $cursor: String, \
$order: IssueOrderField!, $since: DateTime, $first: Int!, $withNewest: Boolean!) {
  rateLimit { limit remaining resetAt }
  repository(owner: $owner, name: $name) {
    newest: issues(first: 1, states: [OPEN, CLOSED], \
orderBy: {field: UPDATED_AT, direction: DESC}) @include(if: $withNewest) {
      nodes { updatedAt }
    }
    issues(first: $first, after: $cursor, states: [OPEN, CLOSED], \
orderBy: {field: $order, direction: ASC}, filterBy: {since: $since}) {
      pageInfo { hasNextPage endCursor }
      nodes { id number title state url updatedAt lastEditedAt issueType { name } }
    }
  }
}";

const BODIES_QUERY: &str = "query($ids: [ID!]!) {
  rateLimit { limit remaining resetAt }
  nodes(ids: $ids) { ... on Issue { id body lastEditedAt } }
}";

fn text(node: &Value, key: &str) -> String {
    node.get(key).and_then(Value::as_str).unwrap_or_default().to_string()
}

fn budget_of(data: &Value) -> Option<Budget> {
    let limit = data.get("rateLimit")?;
    Some(Budget {
        limit: limit.get("limit")?.as_i64()?,
        remaining: limit.get("remaining")?.as_i64()?,
        reset_at: chrono::DateTime::parse_from_rfc3339(limit.get("resetAt")?.as_str()?)
            .ok()?
            .timestamp(),
    })
}

/// The page that one listing response carries.
fn page_of(data: &Value) -> Result<Page, SourceError> {
    let missing = || SourceError::Failed(ERR_REQUEST_FAILED.to_string());
    let repository = data.get("repository").filter(|r| !r.is_null()).ok_or_else(missing)?;
    let issues = repository.get("issues").ok_or_else(missing)?;
    let nodes = issues.get("nodes").and_then(Value::as_array).ok_or_else(missing)?;
    let tickets = nodes
        .iter()
        .filter_map(|node| {
            Some(Listed {
                number: node.get("number")?.as_u64()?,
                id: text(node, "id"),
                title: text(node, "title"),
                state: text(node, "state").to_lowercase(),
                issue_type: node
                    .pointer("/issueType/name")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                url: text(node, "url"),
                updated_at: text(node, "updatedAt"),
                edited_at: text(node, "lastEditedAt"),
            })
        })
        .collect();
    let next = issues
        .pointer("/pageInfo/hasNextPage")
        .and_then(Value::as_bool)
        .unwrap_or(false)
        .then(|| issues.pointer("/pageInfo/endCursor").and_then(Value::as_str))
        .flatten()
        .map(str::to_string);
    Ok(Page {
        tickets,
        next,
        newest_update: repository
            .pointer("/newest/nodes/0/updatedAt")
            .and_then(Value::as_str)
            .map(str::to_string),
        budget: budget_of(data),
    })
}

fn bodies_of(data: &Value) -> Vec<Body> {
    data.get("nodes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|node| node.get("id").is_some())
        .map(|node| Body {
            id: text(node, "id"),
            body: text(node, "body"),
            edited_at: text(node, "lastEditedAt"),
        })
        .collect()
}

impl TicketSource for HttpSource {
    fn list(
        &self,
        secret: &str,
        repository: &Repository,
        listing: &Listing,
        cursor: Option<&str>,
    ) -> Result<Page, SourceError> {
        let (order, since) = match listing {
            Listing::Full => ("CREATED_AT", None),
            Listing::Since(since) => ("UPDATED_AT", since.as_deref()),
        };
        let data = self.graphql(
            secret,
            LIST_QUERY,
            json!({
                "owner": repository.owner,
                "name": repository.name,
                "cursor": cursor,
                "order": order,
                "since": since,
                "first": PAGE_SIZE,
                "withNewest": matches!(listing, Listing::Full) && cursor.is_none(),
            }),
        )?;
        page_of(&data)
    }

    fn bodies(
        &self,
        secret: &str,
        ids: &[String],
    ) -> Result<(Vec<Body>, Option<Budget>), SourceError> {
        let data = self.graphql(secret, BODIES_QUERY, json!({ "ids": ids }))?;
        Ok((bodies_of(&data), budget_of(&data)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::tests::{reply, Loopback};

    // TIX-FR-YWCB: a response over the size limit has its own error, which
    // makes the sync divide the request.
    #[test]
    fn a_response_over_the_size_limit_is_named() {
        let body = vec![b' '; crate::http::MAX_BODY_BYTES + 1];
        let server = Loopback::serve(vec![reply(200, &[], &body)]);
        let source = HttpSource { url: server.url("/graphql") };

        assert_eq!(source.bodies("secret", &["I_1".into()]), Err(SourceError::TooLarge));
        server.requests();
    }

    // TIX-FR-ORGM, TIX-FR-RZLD, TIX-FR-QCON: a listing and a body response
    // give the stored fields and the budget. A response with an error is a
    // failure, but a node that is gone is not.
    #[test]
    fn a_response_gives_the_fields_and_refuses_a_partial_one() {
        let data = data_of(json!({ "data": {
            "rateLimit": { "limit": 5000, "remaining": 4999, "resetAt": "1970-01-01T00:01:40Z" },
            "repository": {
                "newest": { "nodes": [{ "updatedAt": "2026-03-01T00:00:00Z" }] },
                "issues": {
                    "pageInfo": { "hasNextPage": true, "endCursor": "c1" },
                    "nodes": [{
                        "id": "I_1", "number": 7, "title": "Export fails", "state": "CLOSED",
                        "url": "https://github.com/o/r/issues/7",
                        "updatedAt": "2026-02-01T00:00:00Z", "lastEditedAt": null,
                        "issueType": { "name": "Bug" }
                    }]
                }
            }
        }}))
        .unwrap();
        let page = page_of(&data).unwrap();
        assert_eq!(page.next.as_deref(), Some("c1"));
        assert_eq!(page.newest_update.as_deref(), Some("2026-03-01T00:00:00Z"));
        assert_eq!(page.budget, Some(Budget { limit: 5000, remaining: 4999, reset_at: 100 }));
        let ticket = &page.tickets[0];
        assert_eq!((ticket.number, ticket.state.as_str()), (7, "closed"));
        assert_eq!(ticket.issue_type.as_deref(), Some("Bug"));
        assert_eq!(ticket.edited_at, "");

        let gone = data_of(json!({
            "data": { "nodes": [null, { "id": "I_2", "body": "b", "lastEditedAt": "t" }] },
            "errors": [{ "type": "NOT_FOUND" }]
        }))
        .unwrap();
        assert_eq!(
            bodies_of(&gone),
            vec![Body { id: "I_2".into(), body: "b".into(), edited_at: "t".into() }]
        );
        let partial = json!({ "data": { "repository": {} }, "errors": [{ "type": "FORBIDDEN" }] });
        assert_eq!(data_of(partial), Err(SourceError::Failed(ERR_REQUEST_FAILED.into())));
    }
}
