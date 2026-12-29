//! One GitHub ticket that the author names (`RTK-read-ticket-tool.md`): its
//! address, its read, and its place in the plan.
//!
//! A ticket is an issue of the polling repository, in the delivery plan or not.
//! The read needs no delivery plan, only the repository and the token of the
//! project.

use tauri::{AppHandle, Runtime};

use super::adapter::{IssueAddress, TicketDetail, TicketRead};
use super::edits::external::issue_address;
use super::plan::issue_id;
use super::plan_fields::ticket_url;
use crate::delivery::DeliveryError;
use crate::factory::hld::TaskText;
use crate::factory::orchestrator::effects::LiveEffects;
use crate::factory::orchestrator::plan::PlanSource;
use crate::factory::orchestrator::snapshot::Snapshot;
use crate::flow_validation::model::Hierarchy;

/// RTK-FR-EDKU: what a person can write for a ticket.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TicketReference {
    Number(u64),
    Page { host: String, address: IssueAddress },
}

impl TicketReference {
    /// RTK-FR-EDKU: a number with or without `#`, or the address of an issue
    /// page. A query and a fragment of the address say nothing about the ticket.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let digits = text.strip_prefix('#').unwrap_or(text);
        if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
            return digits.parse().ok().filter(|n| *n > 0).map(Self::Number);
        }
        let page = text.split(['?', '#']).next().unwrap_or_default();
        let host = page.strip_prefix("https://")?.split('/').next()?;
        let address = issue_address(page, host)?;
        Some(Self::Page { host: host.to_ascii_lowercase(), address })
    }
}

/// Why a ticket was not read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TicketError {
    NoRepository,
    /// RTK-FR-WOLG.
    AnotherRepository,
    /// RTK-FR-ETSG.
    PullRequest,
    Missing,
    /// RTK-FR-QUIO.
    Unreadable,
}

/// Whether `error` can pass, so that the repository itself is not the fault.
fn can_pass(error: &DeliveryError) -> bool {
    [
        super::http::retry::ERR_RATE_LIMITED,
        super::http::retry::ERR_UNAVAILABLE,
        crate::github_polling::records::ERR_GITHUB_UNREACHABLE,
        crate::github_polling::records::ERR_REQUEST_FAILED,
    ]
    .contains(&error.code.as_str())
}

/// RTK-FR-TMLD, RTK-FR-WOLG, RTK-FR-ETSG: the ticket as GitHub holds it now. An
/// address of another repository sends no request.
pub(crate) fn read_ticket<R: Runtime>(
    app: &AppHandle<R>,
    reference: &TicketReference,
) -> Result<TicketDetail, TicketError> {
    let adapter = super::connect(app).map_err(|e| match can_pass(&e) {
        true => TicketError::Unreadable,
        false => TicketError::NoRepository,
    })?;
    let repository = adapter.repository();
    let number = match reference {
        TicketReference::Number(number) => *number,
        TicketReference::Page { host, address } => {
            let own = repository.is(&address.owner, &address.repo);
            if !own || !repository.host.eq_ignore_ascii_case(host) {
                return Err(TicketError::AnotherRepository);
            }
            address.number
        }
    };
    match adapter.read_ticket(number).map_err(|_| TicketError::Unreadable)? {
        // An issue that moved to another repository is no ticket of this one.
        TicketRead::Ticket(t) if !repository.is(&t.issue.owner, &t.issue.repo) => {
            Err(TicketError::AnotherRepository)
        }
        TicketRead::Ticket(ticket) => Ok(*ticket),
        TicketRead::PullRequest => Err(TicketError::PullRequest),
        TicketRead::Missing => Err(TicketError::Missing),
    }
}

/// RTK-FR-IRSE: where a ticket stands in the plan, and the tasks that deliver it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TicketPlace {
    /// The id and the Factory status of its plan item.
    pub item: Option<(String, String)>,
    /// The id and the name of each task.
    pub tasks: Vec<(String, String)>,
    /// RTK-FR-BXWM: the plan could not be read, so `item` is not known.
    pub unread: bool,
}

/// The plan item of a ticket: the issue itself, or the Flow item whose ticket
/// line names it (MPR-FR-VIAQ).
fn item_of(snapshot: &Snapshot, number: u64, url: &str) -> Option<String> {
    match &snapshot.plan.source {
        PlanSource::Github => {
            Some(issue_id(number)).filter(|id| snapshot.plan.item(id).is_some())
        }
        PlanSource::File { .. } => {
            let named = |d: &str| ticket_url(d).is_some_and(|u| u.eq_ignore_ascii_case(url));
            let items = &snapshot.plan.document.items;
            items.iter().find(|i| i.description.as_deref().is_some_and(named)).map(|i| i.id.clone())
        }
        PlanSource::None => None,
    }
}

/// RTK-FR-IRSE, PPT-FR-SQOK: the place of the ticket `number` at `url`. It makes no
/// read of the ticket.
pub(crate) fn place_of<R: Runtime>(app: &AppHandle<R>, number: u64, url: &str) -> TicketPlace {
    let mut place = TicketPlace::default();
    let mut ids: Vec<String> = Vec::new();
    match Snapshot::take(app, &LiveEffects) {
        Err(_) => place.unread = true,
        Ok(snapshot) => {
            if let Some(id) = item_of(&snapshot, number, url) {
                let hierarchy = Hierarchy::new(&snapshot.plan.document.items);
                let under = |item: &str| item == id || hierarchy.ancestors(item).contains(&&*id);
                for item in snapshot.view.items.iter().filter(|i| under(&i.item_id)) {
                    if let Some(TaskText::Task { task_id }) = &item.task_text {
                        ids.push(task_id.clone());
                    }
                }
                let waiting = snapshot.unpublished().into_iter();
                ids.extend(waiting.filter(|u| under(&u.feature_id)).map(|u| u.task_id));
                let status = snapshot.view.item(&id).map(|i| i.status);
                let status = status.and_then(|s| serde_json::to_value(s).ok());
                let status = status.and_then(|s| s.as_str().map(str::to_string));
                place.item = Some((id, status.unwrap_or_default()));
            }
        }
    }
    if let Ok(root) = crate::delivery::source::project_root(app) {
        let claimed = crate::tasks::github_shadow_tasks(&root).into_iter().filter(|t| {
            t.github_issue.as_ref().is_some_and(|l| l.issue_url.eq_ignore_ascii_case(url))
        });
        ids.extend(claimed.map(|t| t.id));
        let mut seen = std::collections::HashSet::new();
        ids.retain(|id| seen.insert(id.clone()));
        place.tasks = ids
            .into_iter()
            .filter_map(|id| {
                let name = crate::tasks::task_record(&root, &id).ok()?.name;
                Some((id, name))
            })
            .collect();
    }
    place
}

#[cfg(test)]
mod tests {
    use super::*;

    // RTK-FR-EDKU: the forms of a ticket that a person writes.
    #[test]
    fn a_ticket_is_named_by_its_number_or_its_page() {
        let page = |host: &str, repo: &str, number| {
            Some(TicketReference::Page {
                host: host.into(),
                address: IssueAddress { owner: "acme".into(), repo: repo.into(), number },
            })
        };
        for (text, expected) in [
            ("290", Some(TicketReference::Number(290))),
            (" #290 ", Some(TicketReference::Number(290))),
            ("https://github.com/acme/api.v2/issues/12", page("github.com", "api.v2", 12)),
            ("https://GitHub.com/acme/api/issues/12/", page("github.com", "api", 12)),
            (
                "https://github.com/acme/api/issues/12?x=1#issuecomment-9",
                page("github.com", "api", 12),
            ),
            ("https://git.acme.test/acme/api/issues/3", page("git.acme.test", "api", 3)),
            ("0", None),
            ("#", None),
            ("", None),
            ("the export ticket", None),
            ("http://github.com/acme/api/issues/12", None),
            ("https://github.com/acme/api/pull/12", None),
            ("https://github.com@evil.test/acme/api/issues/12", None),
            ("99999999999999999999999", None),
        ] {
            assert_eq!(TicketReference::parse(text), expected, "{text}");
        }
    }
}
