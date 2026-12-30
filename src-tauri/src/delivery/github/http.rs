//! The `github` tracker adapter (`GDP-github-delivery-plan.md` GDP-FR-UPXR,
//! GDP-FR-ZGJB).
//!
//! Reads go through GraphQL, page by page, so a Project of several hundred
//! issues takes a number of requests that grows with the pages and not with
//! the issues (GDP non-functional requirements). Writes of issues, milestones,
//! sub-issues, and blocked-by relations go through REST; Project item writes go
//! through GraphQL. Every request goes through `crate::http`, the one HTTP
//! path of the application (AAP-FR-DTJA), to the host of the polling
//! repository (GTS-FR-PDWB).
//!
//! Every error is a fixed code. A transport error never reaches a caller as
//! text, because the client's message can echo the request it made. The codes
//! are those of `GPP-github-polling.md` GPP-FR-SUFH and GDP-FR-MHKY:
//!
//! - `github_unreachable`: no answer, or an answer with no readable body.
//! - `github_rate_limited`, `github_unavailable`: a rate limit, or a 5xx. These
//!   and `github_unreachable` are temporary, and the request goes again
//!   (`retry`, GDP-FR-CJVB).
//! - `github_outcome_unknown`: a create with no answer (GDP-FR-WMQK).
//! - a TLS code of AAP-FR-PKWE: the server's certificate was refused.
//! - `github_request_failed`: any other 4xx answer (with its status after
//!   `#`), an answer that is not the expected JSON, a GraphQL error other than
//!   `NOT_FOUND`, a page that names its own cursor again, and a Project with
//!   more items than `MAX_ITEM_PAGES` pages hold (GDP-FR-BGIT: a cut list
//!   never reads as whole).
//! - `project_unavailable`: the Project node is not found or not readable.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};

use crate::github_polling::records::{
    ERR_GITHUB_UNREACHABLE, ERR_PROJECT_UNAVAILABLE, ERR_REQUEST_FAILED,
};

use super::adapter::*;
use detail::{PLAN_LABELS, PRIORITY_FIELD, PRIORITY_VALUE};

mod detail;
mod external;
mod found;
pub mod retry;
mod ticket;

use retry::{Answer, Fault, Resend};

/// The whole request budget of one call.
const TIMEOUT: Duration = Duration::from_secs(20);
/// The items of one Project page. Each item carries its relations, so a page
/// is smaller than the GraphQL maximum.
const ITEM_PAGE: usize = 50;
/// The most Project pages one read takes: 2 000 items.
const MAX_ITEM_PAGES: usize = 40;
/// The relations of one kind that one page reads for one issue.
const CONNECTION_SIZE: usize = 50;
const PAGE_INFO: &str = "pageInfo { hasNextPage endCursor }";
const LINK_FIELDS: &str = "number url title state repository { name owner { login } }";

/// The production connector.
pub struct HttpConnector;

impl TrackerConnector for HttpConnector {
    fn connect(&self, repository: &TrackerRepository, secret: &str) -> Arc<dyn TrackerAdapter> {
        Arc::new(GithubTracker::new(repository.clone(), secret.to_string()))
    }

    fn connect_logged(
        &self,
        repository: &TrackerRepository,
        secret: &str,
        log: retry::AttemptLog,
    ) -> Arc<dyn TrackerAdapter> {
        let mut tracker = GithubTracker::new(repository.clone(), secret.to_string());
        tracker.attempt_log = Some(log);
        Arc::new(tracker)
    }
}

/// The adapter of one GitHub repository, with the secret it sends.
pub struct GithubTracker {
    repository: TrackerRepository,
    secret: String,
    api: String,
    graphql: String,
    /// GitHub's numeric id of each issue, which the relation endpoints name.
    ids: Mutex<HashMap<u64, u64>>,
    /// GDP-FR-PKOL: the numbers and node ids of the issues this adapter
    /// created. GitHub can need a moment before other endpoints know them.
    created: Mutex<HashSet<String>>,
    /// GDP-FR-LQWE: the login of the token's user, once read.
    login: Mutex<Option<String>>,
    /// GDP-FR-LQWE: the issues that a lookup never takes, because other rows
    /// of the same batch hold them.
    excluded: Mutex<HashSet<u64>>,
    /// GDP-FR-CJVB: the clock, the sleep, and the random source of resends.
    pacer: Arc<dyn retry::Pacer>,
    /// GDP-FR-CZSY: where each failed attempt is reported.
    attempt_log: Option<retry::AttemptLog>,
    /// GDP-FR-UPXR: in a test, the transport that records each request and
    /// gives its answer, so no request leaves the process.
    #[cfg(test)]
    transport: Option<Arc<Mutex<tests::Recorder>>>,
}

impl GithubTracker {
    pub fn new(repository: TrackerRepository, secret: String) -> Self {
        Self {
            api: crate::github_tokens::github_api_base(&repository.host),
            graphql: crate::github_tokens::github_graphql_url(&repository.host),
            repository,
            secret,
            ids: Mutex::new(HashMap::new()),
            created: Mutex::new(HashSet::new()),
            login: Mutex::new(None),
            excluded: Mutex::new(HashSet::new()),
            pacer: Arc::new(retry::RealPacer),
            attempt_log: None,
            #[cfg(test)]
            transport: None,
        }
    }

    /// The answer to `request`, with any status. A body that is not UTF-8 is
    /// `HttpError::Body`.
    fn exchange(&self, request: crate::http::Request) -> Result<Answer, crate::http::HttpError> {
        #[cfg(test)]
        if let Some(transport) = &self.transport {
            return transport.lock().unwrap_or_else(|e| e.into_inner()).answer(request.test_view());
        }
        let (response, held_for) = crate::github_gate::exchange(request.statuses_as_responses())?;
        let headers = retry::READ_HEADERS
            .iter()
            .filter_map(|name| response.header(name).map(|v| (name.to_string(), v.to_string())))
            .collect();
        let body = response.text()?.to_string();
        Ok(Answer { status: response.status, headers, body, held_for })
    }

    /// GDP-FR-MHKY: one attempt. A 4xx or 5xx answer is a typed failure.
    /// A body that cannot be read is `HttpError::Body`, which the caller maps.
    fn attempt(
        &self,
        request: crate::http::Request,
    ) -> Result<Result<Answer, Fault>, crate::http::HttpError> {
        let answer = self.exchange(request)?;
        if answer.status >= 400 {
            return Ok(Err(retry::status_fault(&answer, self.pacer.now())));
        }
        Ok(Ok(answer))
    }

    /// Whether this adapter created the issue with the number or node id
    /// `key` (GDP-FR-PKOL).
    fn made(&self, key: &str) -> bool {
        self.created.lock().map(|c| c.contains(key)).unwrap_or(false)
    }

    fn request(&self, method: &str, url: &str) -> crate::http::Request {
        let call = match method {
            "GET" => crate::http::Request::get(url, TIMEOUT),
            "DELETE" => crate::http::Request::delete(url, TIMEOUT),
            "PATCH" => crate::http::Request::patch(url, TIMEOUT),
            _ => crate::http::Request::post(url, TIMEOUT),
        };
        call.bearer(&self.secret)
            .header("Accept", "application/vnd.github+json")
            .header("User-Agent", "synthesis")
    }

    /// GDP-FR-ZGJB: one GraphQL request to the GraphQL base of the host.
    fn graphql_request(&self, query: &str, variables: Value) -> crate::http::Request {
        let payload = json!({ "query": query, "variables": variables });
        self.request("POST", &self.graphql)
            .header("Content-Type", "application/json")
            .header("GraphQL-Features", "issue_types,sub_issues")
            .json(&payload)
    }

    /// One attempt of a GraphQL request: its whole answer.
    fn graphql_once(&self, query: &str, variables: &Value) -> Result<Value, Fault> {
        let answer = match self.attempt(self.graphql_request(query, variables.clone())) {
            Ok(Ok(answer)) => answer,
            Ok(Err(fault)) => return Err(fault),
            Err(crate::http::HttpError::Body) => return Err(Fault::new(ERR_GITHUB_UNREACHABLE)),
            Err(e) => return Err(retry::transport_fault(&e, self.pacer.now())),
        };
        let value: Value =
            serde_json::from_str(&answer.body).map_err(|_| Fault::new(ERR_REQUEST_FAILED))?;
        match retry::graphql_fault(&value, &answer, self.pacer.now()) {
            Some(fault) => Err(fault),
            None => Ok(value),
        }
    }

    /// The whole answer of one GraphQL request, sent again after a temporary
    /// failure (GDP-FR-CJVB). Every GraphQL request of the adapter is a read
    /// or a write with the same result when sent twice (GDP-FR-WMQK).
    fn graphql_raw(&self, query: &str, variables: Value) -> Result<Value, String> {
        self.resending("graphql", Resend::Always, |_| self.graphql_once(query, &variables))
            .map_err(|f| f.wire())
    }

    /// The `data` of one GraphQL request.
    fn graphql_data(&self, query: &str, variables: Value) -> Result<Value, String> {
        data_of(self.graphql_raw(query, variables)?)
    }

    /// The `repository` of a query whose variables name the bound repository.
    fn repo_query(&self, query: &str, mut variables: Value) -> Result<Value, String> {
        variables["owner"] = Value::String(self.repository.owner.clone());
        variables["name"] = Value::String(self.repository.name.clone());
        let data = self.graphql_data(query, variables)?;
        data.get("repository")
            .filter(|r| !r.is_null())
            .cloned()
            .ok_or_else(|| ERR_REQUEST_FAILED.into())
    }

    /// GDP-FR-ZGJB: one REST request to the REST base of the host. A `GET`,
    /// and a `DELETE` with no payload, send no body.
    fn rest_request(
        &self,
        method: &str,
        path: &str,
        payload: Option<Value>,
    ) -> crate::http::Request {
        let url = format!("{}{path}", self.api);
        let call = self
            .request(method, &url)
            .header("X-GitHub-Api-Version", crate::github_tokens::GITHUB_API_VERSION);
        match (method, payload) {
            ("GET", _) | ("DELETE", None) => call,
            (_, payload) => call
                .header("Content-Type", "application/json")
                .json(&payload.unwrap_or_else(|| json!({}))),
        }
    }

    /// One attempt of a REST request. An answer with no body reads as `null`.
    fn rest_once(&self, method: &str, path: &str, payload: &Option<Value>) -> Result<Value, Fault> {
        match self.attempt(self.rest_request(method, path, payload.clone())) {
            Ok(Ok(answer)) => Ok(serde_json::from_str(&answer.body).unwrap_or(Value::Null)),
            Ok(Err(fault)) => Err(fault),
            Err(crate::http::HttpError::Body) => Ok(Value::Null),
            Err(e) => Err(retry::transport_fault(&e, self.pacer.now())),
        }
    }

    /// One REST request that is a read, or a write with the same result when
    /// sent twice, sent again after a temporary failure (GDP-FR-WMQK).
    fn rest(&self, method: &str, path: &str, payload: Option<Value>) -> Result<Value, String> {
        self.rest_with(method, path, payload, Resend::Always).map_err(|f| f.wire())
    }

    /// GDP-FR-WMQK: a removal, or an add of a relation, that is sent again
    /// after a temporary failure. The first attempt can have reached GitHub
    /// with its answer lost, so on a later attempt the answer `settled` (a 404
    /// for a removal, a 422 for an add) means the write is done.
    fn rest_settled(
        &self,
        method: &str,
        path: &str,
        payload: Option<Value>,
        settled: u16,
    ) -> Result<(), String> {
        self.resending("rest", Resend::Always, |attempt| {
            match self.rest_once(method, path, &payload) {
                Err(fault) if attempt > 1 && fault.status == Some(settled) => Ok(Value::Null),
                other => other,
            }
        })
        .map(|_| ())
        .map_err(|f| f.wire())
    }

    /// One REST request with the resend rule `resend` (GDP-FR-WMQK).
    fn rest_with(
        &self,
        method: &str,
        path: &str,
        payload: Option<Value>,
        resend: Resend,
    ) -> Result<Value, Fault> {
        self.resending("rest", resend, |_| self.rest_once(method, path, &payload))
    }

    fn repo_path(&self) -> String {
        format!("/repos/{}/{}", self.repository.owner, self.repository.name)
    }

    fn database_id(&self, number: u64) -> Result<u64, String> {
        if let Some(id) = self.ids.lock().ok().and_then(|ids| ids.get(&number).copied()) {
            return Ok(id);
        }
        let value = self.rest("GET", &format!("{}/issues/{number}", self.repo_path()), None)?;
        let id = value.get("id").and_then(Value::as_u64).ok_or(ERR_REQUEST_FAILED)?;
        if let Ok(mut ids) = self.ids.lock() {
            ids.insert(number, id);
        }
        Ok(id)
    }

    /// Every blocker of the issue `value`: the first page and each page after.
    fn all_blockers(&self, value: &Value) -> Result<Vec<IssueLink>, String> {
        let Some(first) = value.get("blockedBy").filter(|c| !c.is_null()) else {
            return Ok(Vec::new());
        };
        let node_id = str_of(value, "id");
        let query = format!(
            "query($id: ID!, $after: String!) {{ node(id: $id) {{ ... on Issue {{ \
             blockedBy(first: {CONNECTION_SIZE}, after: $after) {{ nodes {{ {LINK_FIELDS} }} {PAGE_INFO} }} }} }} }}"
        );
        let nodes = all_nodes(first, |after| {
            let data = self.graphql_data(&query, json!({ "id": node_id, "after": after }))?;
            data.get("node")
                .and_then(|n| n.get("blockedBy"))
                .filter(|c| !c.is_null())
                .cloned()
                .ok_or_else(|| ERR_REQUEST_FAILED.to_string())
        })?;
        Ok(nodes.iter().filter_map(link_of).collect())
    }

    /// GDP-FR-BGIT: the Project read, with `graphql` for the answer of one
    /// GraphQL request. It takes at most `MAX_ITEM_PAGES` pages.
    fn read_project_with(
        &self,
        project_id: &str,
        mut graphql: impl FnMut(&str, Value) -> Result<Value, String>,
    ) -> Result<ProjectRead, String> {
        let fields = issue_fields();
        let query = format!(
            "query($id: ID!, $cursor: String) {{ node(id: $id) {{ ... on ProjectV2 {{ \
             id title shortDescription number url owner {{ ... on User {{ login }} ... on Organization {{ login }} }} \
             field(name: \"Status\") {{ ... on ProjectV2SingleSelectField {{ id options {{ id name }} }} }} \
             {PRIORITY_FIELD} \
             items(first: {ITEM_PAGE}, after: $cursor) {{ {PAGE_INFO} nodes {{ id \
             fieldValueByName(name: \"Status\") {{ ... on ProjectV2ItemFieldSingleSelectValue {{ name }} }} \
             {PRIORITY_VALUE} \
             content {{ __typename ... on Issue {{ {fields} }} }} }} }} }} }} }}"
        );
        read_project_pages(
            MAX_ITEM_PAGES,
            |cursor| graphql(&query, json!({ "id": project_id, "cursor": cursor })),
            |raw| self.all_blockers(raw),
        )
    }

    /// One issue of an answer, with every page of its blockers.
    fn complete_issue(&self, value: &Value) -> Result<Option<TrackerIssue>, String> {
        let Some(mut issue) = issue_of(value) else { return Ok(None) };
        issue.blocked_by = self.all_blockers(value)?;
        Ok(Some(issue))
    }
}

/// The `data` of one GraphQL answer. A `NOT_FOUND` error leaves its field
/// `null`; every other error, and an answer with no `data`, fail the request.
/// Pure.
pub fn data_of(value: Value) -> Result<Value, String> {
    let errors = value.get("errors").and_then(Value::as_array).cloned().unwrap_or_default();
    // GDP-FR-WFIC: a refusal of the access reads as the HTTP status of one.
    let refused = |e: &Value| {
        matches!(e.get("type").and_then(Value::as_str), Some("FORBIDDEN" | "INSUFFICIENT_SCOPES"))
    };
    if errors.iter().any(refused) {
        return Err(format!("{ERR_REQUEST_FAILED}#403"));
    }
    if errors.iter().any(|e| e.get("type").and_then(Value::as_str) != Some("NOT_FOUND")) {
        return Err(ERR_REQUEST_FAILED.to_string());
    }
    value.get("data").filter(|d| !d.is_null()).cloned().ok_or_else(|| ERR_REQUEST_FAILED.into())
}

fn issue_fields() -> String {
    format!(
        "id number url state stateReason title body updatedAt \
         repository {{ name owner {{ login }} }} issueType {{ name }} milestone {{ number }} \
         assignees(first: {ASSIGNEE_PAGE}) {{ nodes {{ login }} }} \
         {PLAN_LABELS} \
         parent {{ {LINK_FIELDS} }} \
         blockedBy(first: {CONNECTION_SIZE}) {{ nodes {{ {LINK_FIELDS} }} {PAGE_INFO} }}"
    )
}

/// GDP-FR-QGFO: GitHub lets an issue have at most 10 assignees, so one page
/// holds them all.
const ASSIGNEE_PAGE: usize = 10;

/// GDP-FR-QGFO: the assignee logins of an issue value. A GraphQL value holds
/// them in `assignees.nodes`, and a REST value in `assignees`. Pure.
pub fn assignees_of(value: &Value) -> Vec<String> {
    let list = value.get("assignees");
    list.and_then(|a| a.get("nodes"))
        .or(list)
        .and_then(Value::as_array)
        .map(|nodes| nodes.iter().map(|n| str_of(n, "login")).filter(|l| !l.is_empty()).collect())
        .unwrap_or_default()
}

const MILESTONE_FIELDS: &str = "number url title description dueOn state updatedAt createdAt";

fn str_of(value: &Value, key: &str) -> String {
    value.get(key).and_then(Value::as_str).unwrap_or_default().to_string()
}

/// The cursor of the page after `connection`, or `None` on the last page. A
/// next page with no cursor is an error, so a cut list never reads as whole.
pub fn next_cursor(connection: &Value) -> Result<Option<String>, String> {
    let info = connection.get("pageInfo");
    match info.and_then(|i| i.get("hasNextPage")).and_then(Value::as_bool) {
        Some(false) | None => Ok(None),
        Some(true) => info
            .and_then(|i| i.get("endCursor"))
            .and_then(Value::as_str)
            .filter(|c| !c.is_empty())
            .map(|c| Some(c.to_string()))
            .ok_or_else(|| ERR_REQUEST_FAILED.to_string()),
    }
}

/// Every node of a connection, page by page. A page that gives the same cursor
/// again is an error, so the read always ends.
pub fn all_nodes(
    first: &Value,
    mut next_page: impl FnMut(&str) -> Result<Value, String>,
) -> Result<Vec<Value>, String> {
    let nodes_of =
        |c: &Value| c.get("nodes").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut out = nodes_of(first);
    let mut cursor = next_cursor(first)?;
    while let Some(after) = cursor {
        let page = next_page(&after)?;
        out.extend(nodes_of(&page));
        cursor = next_cursor(&page)?;
        if cursor.as_deref() == Some(after.as_str()) {
            return Err(ERR_REQUEST_FAILED.to_string());
        }
    }
    Ok(out)
}

fn link_of(value: &Value) -> Option<IssueLink> {
    let repository = value.get("repository")?;
    Some(IssueLink {
        owner: repository.get("owner").map(|o| str_of(o, "login")).unwrap_or_default(),
        repo: str_of(repository, "name"),
        number: value.get("number")?.as_u64()?,
        url: str_of(value, "url"),
        title: str_of(value, "title"),
        state: str_of(value, "state").to_ascii_lowercase(),
    })
}

fn reason_of(text: &str) -> Option<StateReason> {
    Some(match text.to_ascii_uppercase().as_str() {
        "COMPLETED" => StateReason::Completed,
        "NOT_PLANNED" => StateReason::NotPlanned,
        "DUPLICATE" => StateReason::Duplicate,
        "REOPENED" => StateReason::Reopened,
        _ => return None,
    })
}

/// One issue of a GraphQL answer, with the first page of its blockers.
pub fn issue_of(value: &Value) -> Option<TrackerIssue> {
    if value.is_null() || value.get("number").is_none() {
        return None;
    }
    let link = link_of(value)?;
    Some(TrackerIssue {
        number: link.number,
        url: link.url,
        node_id: str_of(value, "id"),
        owner: link.owner,
        repo: link.repo,
        title: link.title,
        body: str_of(value, "body"),
        state: link.state,
        state_reason: value.get("stateReason").and_then(Value::as_str).and_then(reason_of),
        issue_type: value
            .get("issueType")
            .and_then(|t| t.get("name"))
            .and_then(Value::as_str)
            .map(str::to_string),
        milestone: value.get("milestone").and_then(|m| m.get("number")).and_then(Value::as_u64),
        parent: value.get("parent").filter(|p| !p.is_null()).and_then(link_of),
        blocked_by: value
            .get("blockedBy")
            .and_then(|c| c.get("nodes"))
            .and_then(Value::as_array)
            .map(|nodes| nodes.iter().filter_map(link_of).collect())
            .unwrap_or_default(),
        assignees: assignees_of(value),
        labels: detail::plan_labels_of(value),
        updated_at: str_of(value, "updatedAt"),
    })
}

/// One milestone of a GraphQL or REST answer. The due date keeps its
/// calendar date.
pub fn milestone_of(value: &Value) -> Option<TrackerMilestone> {
    if value.is_null() {
        return None;
    }
    let due = ["dueOn", "due_on"].iter().find_map(|k| value.get(*k).and_then(Value::as_str));
    let url = ["url", "html_url"].iter().map(|k| str_of(value, k)).find(|u| !u.is_empty());
    let updated =
        ["updatedAt", "updated_at"].iter().map(|k| str_of(value, k)).find(|u| !u.is_empty());
    let created =
        ["createdAt", "created_at"].iter().map(|k| str_of(value, k)).find(|u| !u.is_empty());
    Some(TrackerMilestone {
        number: value.get("number")?.as_u64()?,
        url: url.unwrap_or_default(),
        title: str_of(value, "title"),
        description: str_of(value, "description"),
        state: str_of(value, "state").to_ascii_lowercase(),
        due: due.and_then(|d| d.get(..10)).map(str::to_string),
        updated_at: updated.unwrap_or_default(),
        created_at: created.unwrap_or_default(),
    })
}

/// One page of a Project read: the Project with no items, the items of the
/// page with their raw issue values, and the cursor of the next page.
pub struct ProjectPage {
    pub project: ProjectRead,
    pub items: Vec<(ProjectItemRead, Value)>,
    pub next: Option<String>,
}

/// The Project fields of a `node` answer, with the items of one page.
pub fn project_of(response: &Value) -> Result<ProjectPage, String> {
    let node = response.get("data").and_then(|d| d.get("node")).filter(|n| !n.is_null());
    let Some(node) = node.filter(|n| n.get("title").is_some()) else {
        let types = crate::github_polling::client::error_types(response);
        let unavailable =
            types.iter().all(|t| t == "NOT_FOUND" || t == "FORBIDDEN" || t.is_empty());
        return Err(if unavailable { ERR_PROJECT_UNAVAILABLE } else { ERR_REQUEST_FAILED }.into());
    };
    let status_field = detail::status_field_of(node);
    let (items, next) = items_of(node.get("items"))?;
    Ok(ProjectPage {
        project: ProjectRead {
            node_id: str_of(node, "id"),
            title: str_of(node, "title"),
            short_description: str_of(node, "shortDescription"),
            owner_login: node.get("owner").map(|o| str_of(o, "login")).unwrap_or_default(),
            number: node.get("number").and_then(Value::as_u64).unwrap_or_default(),
            url: str_of(node, "url"),
            status_field,
            priority_field: detail::priority_field_of(node),
            items: Vec::new(),
        },
        items,
        next,
    })
}

/// Project items with the raw issue value of each.
type RawItems = Vec<(ProjectItemRead, Value)>;

/// The items of one page of a Project's `items` connection, with the raw
/// issue values, and the cursor of the next page.
fn items_of(connection: Option<&Value>) -> Result<(RawItems, Option<String>), String> {
    let Some(connection) = connection.filter(|c| !c.is_null()) else {
        return Err(ERR_REQUEST_FAILED.to_string());
    };
    let nodes = connection.get("nodes").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut out = Vec::new();
    for node in nodes {
        let content = node.get("content").cloned().unwrap_or(Value::Null);
        let kind = content.get("__typename").and_then(Value::as_str).unwrap_or_default();
        let parsed = match kind {
            "Issue" => issue_of(&content).map(ItemContent::Issue).unwrap_or(ItemContent::Draft),
            "PullRequest" => ItemContent::PullRequest,
            _ => ItemContent::Draft,
        };
        out.push((
            ProjectItemRead {
                item_id: str_of(&node, "id"),
                status: node
                    .get("fieldValueByName")
                    .and_then(|v| v.get("name"))
                    .and_then(Value::as_str)
                    .map(str::to_string),
                priority: detail::priority_value_of(&node),
                content: parsed,
            },
            content,
        ));
    }
    Ok((out, next_cursor(connection)?))
}

/// GDP-FR-BGIT: every item of a Project, page by page. `fetch_page` gives the
/// answer of the page after a cursor (`None` for the first page), and
/// `blockers` gives every blocker of one raw issue value.
///
/// A Project that has pages after `max_pages` is an error
/// (`github_request_failed`), so a cut item list never reads as whole and is
/// never stored as the read cache. The load then follows GDP-FR-GCJO: it
/// answers from the cache, marked stale, or it refuses. Pure over its inputs.
pub fn read_project_pages(
    max_pages: usize,
    mut fetch_page: impl FnMut(Option<&str>) -> Result<Value, String>,
    mut blockers: impl FnMut(&Value) -> Result<Vec<IssueLink>, String>,
) -> Result<ProjectRead, String> {
    let mut project: Option<ProjectRead> = None;
    let mut cursor: Option<String> = None;
    for _ in 0..max_pages {
        let response = fetch_page(cursor.as_deref())?;
        let page = project_of(&response)?;
        let mut items = Vec::new();
        for (mut item, raw) in page.items {
            if let ItemContent::Issue(issue) = &mut item.content {
                issue.blocked_by = blockers(&raw)?;
            }
            items.push(item);
        }
        match project.as_mut() {
            Some(p) => p.items.extend(items),
            None => project = Some(ProjectRead { items, ..page.project }),
        }
        match page.next {
            // A page that names its own cursor again would never end.
            Some(next) if cursor.as_deref() == Some(next.as_str()) => {
                return Err(ERR_REQUEST_FAILED.to_string());
            }
            Some(next) => cursor = Some(next),
            None => return project.ok_or_else(|| ERR_REQUEST_FAILED.to_string()),
        }
    }
    // Pages remain after the limit: the list is cut.
    Err(ERR_REQUEST_FAILED.to_string())
}

impl TrackerAdapter for GithubTracker {
    fn repository(&self) -> &TrackerRepository {
        &self.repository
    }

    fn read_project(&self, project_id: &str) -> Result<ProjectRead, String> {
        self.read_project_with(project_id, |query, variables| self.graphql_raw(query, variables))
    }

    fn read_milestones(&self) -> Result<Vec<TrackerMilestone>, String> {
        let query = format!(
            "query($owner: String!, $name: String!, $cursor: String) {{ repository(owner: $owner, name: $name) {{ \
             milestones(first: 100, after: $cursor, states: [OPEN, CLOSED]) {{ nodes {{ {MILESTONE_FIELDS} }} {PAGE_INFO} }} }} }}"
        );
        let first = self.repo_query(&query, json!({ "cursor": Value::Null }))?;
        let connection = first.get("milestones").cloned().unwrap_or(Value::Null);
        let nodes = all_nodes(&connection, |after| {
            let page = self.repo_query(&query, json!({ "cursor": after }))?;
            Ok(page.get("milestones").cloned().unwrap_or(Value::Null))
        })?;
        Ok(nodes.iter().filter_map(milestone_of).collect())
    }

    fn read_issue(&self, number: u64) -> Result<Option<TrackerIssue>, String> {
        let fields = issue_fields();
        let query = format!(
            "query($owner: String!, $name: String!, $number: Int!) {{ repository(owner: $owner, name: $name) {{ \
             issueOrPullRequest(number: $number) {{ __typename ... on Issue {{ {fields} }} }} }} }}"
        );
        let repository = self.repo_query(&query, json!({ "number": number }))?;
        let value = repository.get("issueOrPullRequest").cloned().unwrap_or(Value::Null);
        if value.get("__typename").and_then(Value::as_str) != Some("Issue") {
            return Ok(None);
        }
        self.complete_issue(&value)
    }

    fn read_milestone(&self, number: u64) -> Result<Option<TrackerMilestone>, String> {
        let query = format!(
            "query($owner: String!, $name: String!, $number: Int!) {{ repository(owner: $owner, name: $name) {{ \
             milestone(number: $number) {{ {MILESTONE_FIELDS} }} }} }}"
        );
        let repository = self.repo_query(&query, json!({ "number": number }))?;
        Ok(repository.get("milestone").and_then(milestone_of))
    }

    fn list_issue_types(&self) -> Result<Vec<String>, String> {
        let query =
            "query($owner: String!, $name: String!) { repository(owner: $owner, name: $name) { \
                     issueTypes(first: 100) { nodes { name isEnabled } } } }";
        let repository = self.repo_query(query, json!({}))?;
        Ok(repository
            .get("issueTypes")
            .and_then(|c| c.get("nodes"))
            .and_then(Value::as_array)
            .map(|nodes| {
                nodes
                    .iter()
                    .filter(|n| n.get("isEnabled").and_then(Value::as_bool) != Some(false))
                    .map(|n| str_of(n, "name"))
                    .filter(|name| !name.trim().is_empty())
                    .collect()
            })
            .unwrap_or_default())
    }

    fn create_issue(&self, issue: &NewIssue) -> Result<TrackerIssue, String> {
        self.create_once(issue)
    }

    fn find_created_issue(&self, title: &str, since: &str) -> Result<Option<TrackerIssue>, String> {
        self.find_created(title, since)
    }

    fn exclude_from_lookup(&self, numbers: &[u64]) {
        if let Ok(mut excluded) = self.excluded.lock() {
            excluded.extend(numbers.iter().copied());
        }
    }

    fn update_issue(&self, number: u64, change: &IssueChange) -> Result<(), String> {
        let mut payload = json!({});
        if let Some(title) = &change.title {
            payload["title"] = Value::String(title.clone());
        }
        if let Some(body) = &change.body {
            payload["body"] = Value::String(body.clone());
        }
        if let Some(t) = &change.issue_type {
            payload["type"] = Value::String(t.clone());
        }
        self.rest("PATCH", &format!("{}/issues/{number}", self.repo_path()), Some(payload))
            .map(|_| ())
    }

    fn set_parent(
        &self,
        number: u64,
        current: Option<&IssueLink>,
        parent: Option<u64>,
    ) -> Result<(), String> {
        let id = self.database_id(number)?;
        match (parent, current) {
            (Some(parent), _) => {
                // GDP-FR-PKOL: a 404 for an issue this adapter just created is
                // GitHub that does not know it yet.
                let fresh = self.made(&number.to_string());
                let path = format!("{}/issues/{parent}/sub_issues", self.repo_path());
                let payload = Some(json!({ "sub_issue_id": id, "replace_parent": true }));
                self.resending("rest", Resend::Always, |_| {
                    self.rest_once("POST", &path, &payload).map_err(|fault| {
                        if fresh && fault.status == Some(404) {
                            Fault { code: retry::ERR_UNAVAILABLE.into(), ..fault }
                        } else {
                            fault
                        }
                    })
                })
                .map(|_| ())
                .map_err(|f| f.wire())
            }
            (None, Some(current)) => self.rest_settled(
                "DELETE",
                &format!(
                    "/repos/{}/{}/issues/{}/sub_issue",
                    current.owner, current.repo, current.number
                ),
                Some(json!({ "sub_issue_id": id })),
                404,
            ),
            (None, None) => Ok(()),
        }
    }

    fn set_milestone(&self, number: u64, milestone: Option<u64>) -> Result<(), String> {
        let payload = json!({ "milestone": milestone });
        self.rest("PATCH", &format!("{}/issues/{number}", self.repo_path()), Some(payload))
            .map(|_| ())
    }

    fn add_blocked_by(&self, number: u64, blocker: u64) -> Result<(), String> {
        let id = self.database_id(blocker)?;
        self.rest_settled(
            "POST",
            &format!("{}/issues/{number}/dependencies/blocked_by", self.repo_path()),
            Some(json!({ "issue_id": id })),
            422,
        )
    }

    fn remove_blocked_by(&self, number: u64, blocker: u64) -> Result<(), String> {
        let id = self.database_id(blocker)?;
        self.rest_settled(
            "DELETE",
            &format!("{}/issues/{number}/dependencies/blocked_by/{id}", self.repo_path()),
            None,
            404,
        )
    }

    fn read_address(&self, address: &IssueAddress) -> Result<Option<IssueLink>, String> {
        self.issue_at(address)
    }

    fn add_external_blocker(&self, number: u64, blocker: &IssueAddress) -> Result<(), String> {
        self.relate_external(number, blocker, true)
    }

    fn remove_external_blocker(&self, number: u64, blocker: &IssueAddress) -> Result<(), String> {
        self.relate_external(number, blocker, false)
    }

    fn add_project_item(&self, project_id: &str, issue_node_id: &str) -> Result<String, String> {
        let query = "mutation($project: ID!, $content: ID!) { addProjectV2ItemById(input: \
                     { projectId: $project, contentId: $content }) { item { id } } }";
        // GDP-FR-PKOL: a `NOT_FOUND` for an issue this adapter just created is
        // GitHub that does not know it yet, so the request goes again.
        let fresh = self.made(issue_node_id);
        let variables = json!({ "project": project_id, "content": issue_node_id });
        self.resending("graphql", Resend::Always, |_| {
            let value = self.graphql_once(query, &variables)?;
            let item = data_of(value)
                .map_err(|code| Fault::new(&code))?
                .get("addProjectV2ItemById")
                .and_then(|a| a.get("item"))
                .and_then(|i| i.get("id"))
                .and_then(Value::as_str)
                .map(str::to_string);
            match item {
                Some(item) => Ok(item),
                None if fresh => Err(Fault::new(retry::ERR_UNAVAILABLE)),
                None => Err(Fault::new(ERR_REQUEST_FAILED)),
            }
        })
        .map_err(|f| f.wire())
    }

    fn remove_project_item(&self, project_id: &str, item_id: &str) -> Result<(), String> {
        let query = "mutation($project: ID!, $item: ID!) { deleteProjectV2Item(input: \
                     { projectId: $project, itemId: $item }) { deletedItemId } }";
        self.graphql_data(query, json!({ "project": project_id, "item": item_id })).map(|_| ())
    }

    fn create_milestone(&self, milestone: &NewMilestone) -> Result<TrackerMilestone, String> {
        let mut payload = json!({ "title": milestone.title, "description": milestone.description });
        if let Some(due) = &milestone.due {
            payload["due_on"] = due_on(Some(due));
        }
        // GDP-FR-WMQK: a create goes again after a rate limit only.
        let path = format!("{}/milestones", self.repo_path());
        let value =
            self.rest_with("POST", &path, Some(payload), Resend::OnRateLimit).map_err(|fault| {
                match fault.code.as_str() {
                    retry::ERR_UNAVAILABLE | ERR_GITHUB_UNREACHABLE => {
                        retry::ERR_OUTCOME_UNKNOWN.to_string()
                    }
                    _ => fault.wire(),
                }
            })?;
        milestone_of(&value).ok_or_else(|| ERR_REQUEST_FAILED.to_string())
    }

    fn update_milestone(&self, number: u64, change: &MilestoneChange) -> Result<(), String> {
        let mut payload = json!({});
        if let Some(title) = &change.title {
            payload["title"] = Value::String(title.clone());
        }
        if let Some(description) = &change.description {
            payload["description"] = Value::String(description.clone());
        }
        if let Some(due) = &change.due {
            payload["due_on"] = due_on(due.as_deref());
        }
        self.rest("PATCH", &format!("{}/milestones/{number}", self.repo_path()), Some(payload))
            .map(|_| ())
    }

    fn close_milestone(&self, number: u64) -> Result<(), String> {
        self.rest(
            "PATCH",
            &format!("{}/milestones/{number}", self.repo_path()),
            Some(json!({ "state": "closed" })),
        )
        .map(|_| ())
    }

    fn reopen_milestone(&self, number: u64) -> Result<(), String> {
        self.rest(
            "PATCH",
            &format!("{}/milestones/{number}", self.repo_path()),
            Some(json!({ "state": "open" })),
        )
        .map(|_| ())
    }

    fn read_milestone_open_issues(&self, number: u64) -> Result<Vec<u64>, String> {
        let query = format!(
            "query($owner: String!, $name: String!, $number: Int!, $cursor: String) {{ repository(owner: $owner, name: $name) {{ \
             milestone(number: $number) {{ issues(first: 100, after: $cursor, states: [OPEN]) {{ nodes {{ number }} {PAGE_INFO} }} }} }} }}"
        );
        let page = |cursor: Value| -> Result<Value, String> {
            let repository =
                self.repo_query(&query, json!({ "number": number, "cursor": cursor }))?;
            Ok(repository
                .get("milestone")
                .and_then(|m| m.get("issues"))
                .cloned()
                .unwrap_or(Value::Null))
        };
        let first = page(Value::Null)?;
        let nodes = all_nodes(&first, |after| page(json!(after)))?;
        Ok(nodes.iter().filter_map(|n| n.get("number").and_then(Value::as_u64)).collect())
    }

    fn close_issue(&self, number: u64, reason: CloseWith) -> Result<(), String> {
        let reason = match reason {
            CloseWith::Completed => "completed",
            CloseWith::NotPlanned => "not_planned",
        };
        let payload = json!({ "state": "closed", "state_reason": reason });
        self.rest("PATCH", &format!("{}/issues/{number}", self.repo_path()), Some(payload))
            .map(|_| ())
    }

    fn list_labels(&self) -> Result<Vec<String>, String> {
        self.labels()
    }

    fn read_status_field(&self, project_id: &str) -> Result<Option<StatusFieldRead>, String> {
        self.status_field(project_id)
    }

    fn read_issue_detail(
        &self,
        number: u64,
        project_id: &str,
    ) -> Result<Option<IssueDetail>, String> {
        self.issue_detail(number, project_id)
    }

    fn read_ticket(&self, number: u64) -> Result<TicketRead, String> {
        self.ticket(number)
    }

    fn read_open_issues(&self) -> Result<OpenIssues, String> {
        self.open_issues()
    }

    fn read_priority_field(&self, project_id: &str) -> Result<Option<StatusFieldRead>, String> {
        self.priority_field(project_id)
    }

    fn add_labels(&self, number: u64, labels: &[String]) -> Result<(), String> {
        self.labels_added(number, labels)
    }

    fn create_label(&self, name: &str) -> Result<(), String> {
        self.label_created(name)
    }

    fn list_assignable(&self) -> Result<Vec<String>, String> {
        self.assignable()
    }

    fn add_assignees(&self, number: u64, logins: &[String]) -> Result<(), String> {
        self.assignees_changed("POST", number, logins)
    }

    fn remove_assignees(&self, number: u64, logins: &[String]) -> Result<(), String> {
        self.assignees_changed("DELETE", number, logins)
    }

    fn remove_label(&self, number: u64, label: &str) -> Result<(), String> {
        self.label_removed(number, label)
    }

    fn set_project_status(
        &self,
        project_id: &str,
        item_id: &str,
        field_id: &str,
        option_id: &str,
    ) -> Result<(), String> {
        self.status_set(project_id, item_id, field_id, option_id)
    }
}

/// The `due_on` value REST takes for a calendar date. Noon UTC keeps the same
/// date in every time zone GitHub shows it in.
fn due_on(due: Option<&str>) -> Value {
    due.map_or(Value::Null, |d| Value::String(format!("{d}T12:00:00Z")))
}

#[cfg(test)]
pub(crate) mod tests;
