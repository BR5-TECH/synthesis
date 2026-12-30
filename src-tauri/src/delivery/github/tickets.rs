//! One GitHub ticket that the author names (`RTK-read-ticket-tool.md`): its
//! address, its read, and its place in the plan.
//!
//! A ticket is an issue of the polling repository, in the delivery plan or not.
//! The read needs no delivery plan, only the repository and the token of the
//! project.

use std::sync::Arc;

use tauri::{AppHandle, Runtime};

use super::adapter::{IssueAddress, OpenIssues, TicketDetail, TicketRead, TrackerAdapter};
use super::edits::external::issue_address;
use super::plan::{issue_id, parse_item_id, PlanRef};
use super::plan_fields::ticket_url;
use crate::delivery::DeliveryError;
use crate::factory::hld::TaskText;
use crate::factory::orchestrator::effects::LiveEffects;
use crate::factory::orchestrator::plan::PlanSource;
use crate::factory::orchestrator::snapshot::Snapshot;
use crate::flow_validation::model::{Hierarchy, Kind};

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

/// The adapter of the polling repository.
fn adapter_of<R: Runtime>(app: &AppHandle<R>) -> Result<Arc<dyn TrackerAdapter>, TicketError> {
    super::connect(app).map_err(|e| match can_pass(&e) {
        true => TicketError::Unreadable,
        false => TicketError::NoRepository,
    })
}

/// LUI-FR-WMBT, LUI-FR-XAUZ: the open issues of the repository as GitHub holds
/// them now.
pub(crate) fn open_issues<R: Runtime>(app: &AppHandle<R>) -> Result<OpenIssues, TicketError> {
    adapter_of(app)?.read_open_issues().map_err(|_| TicketError::Unreadable)
}

/// RTK-FR-TMLD, RTK-FR-WOLG, RTK-FR-ETSG: the ticket as GitHub holds it now. An
/// address of another repository sends no request.
pub(crate) fn read_ticket<R: Runtime>(
    app: &AppHandle<R>,
    reference: &TicketReference,
) -> Result<TicketDetail, TicketError> {
    let adapter = adapter_of(app)?;
    let repository = adapter.repository();
    let number = match reference {
        TicketReference::Number(number) => *number,
        TicketReference::Page { host, address } => {
            if !repository.is_page(host, address) {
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
        PlanSource::Github => Some(issue_id(number)).filter(|id| snapshot.plan.item(id).is_some()),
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

/// RPR-FR-DFKO: the ticket that the task `task_id` delivers: the issue of a claimed
/// task, or the one of the plan task or the plan defect that the task is the text of.
/// A feature is delivered by several tasks, so it is never one.
pub(crate) fn ticket_of_task<R: Runtime>(
    app: &AppHandle<R>,
    task_id: &str,
) -> Option<IssueAddress> {
    let root = crate::delivery::source::project_root(app).ok()?;
    if let Some(link) = crate::tasks::github_issue_link(&root, task_id) {
        return Some(IssueAddress {
            owner: link.repository_owner,
            repo: link.repository_name,
            number: link.issue_number,
        });
    }
    let snapshot = Snapshot::take(app, &LiveEffects).ok()?;
    let id = snapshot.plan_item_of(task_id)?;
    let item = snapshot.plan.item(&id).filter(|i| matches!(i.kind, Kind::Task | Kind::Defect))?;
    match &snapshot.plan.source {
        PlanSource::Github => {
            let Some(PlanRef::Issue(number)) = parse_item_id(&id) else { return None };
            let adapter = super::connect(app).ok()?;
            let of = adapter.repository();
            Some(IssueAddress { owner: of.owner.clone(), repo: of.name.clone(), number })
        }
        PlanSource::File { .. } => {
            let url = item.description.as_deref().and_then(ticket_url)?;
            // Only an issue of this repository: a merge closes the issue on this line.
            let adapter = super::connect(app).ok()?;
            match TicketReference::parse(url)? {
                TicketReference::Page { host, address } => {
                    adapter.repository().is_page(&host, &address).then_some(address)
                }
                TicketReference::Number(_) => None,
            }
        }
        PlanSource::None => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::delivery::github::tests::fake::Harness;
    use crate::delivery::settings::{DeliverySettings, DeliverySourceChoice};
    use crate::factory::orchestrator::ops_publish::attach_task;

    // RPR-FR-DFKO: a task that is the text of a plan task delivers its ticket, on GitHub
    // and through the ticket line of a Flow item. A task of a feature that is not in the
    // plan, and a task of nothing, deliver none.
    #[test]
    fn a_task_delivers_the_ticket_that_it_is_the_text_of() {
        let h = Harness::github_plan();
        let app = h.handle();
        crate::delivery::github::load_plan_impl(&app, true).unwrap();
        let task = |name: &str| {
            crate::tasks::create_task_impl(&h.root(), Some(name), None).unwrap().task.id
        };
        let attach = |item: &str, task: &str| {
            attach_task(&app, &crate::logging::BUFFER, &LiveEffects, item, task).unwrap();
        };
        let (text, open, alone) = (task("Text"), task("Open"), task("Alone"));
        attach("issue-3", &text);
        attach("issue-2", &open);
        let widgets =
            |number| Some(IssueAddress { owner: "acme".into(), repo: "widgets".into(), number });
        assert_eq!(ticket_of_task(&app, &text), widgets(3));
        assert_eq!(ticket_of_task(&app, &open), None, "a feature is no ticket of a task");
        assert_eq!(ticket_of_task(&app, &alone), None);

        let flow = |description: &str| {
            let text = format!(
                r#"{{ "version": 3, "items": [{{ "id": "d1", "kind": "defect", "name": "X", "draftId": "{alone}", "description": "{description}" }}], "edges": [] }}"#
            );
            h.write(".synthesis/plan.flow", &text);
        };
        h.save_delivery_settings(&DeliverySettings {
            source: DeliverySourceChoice::plan(),
            ..DeliverySettings::default()
        });
        flow("No ticket.");
        assert_eq!(ticket_of_task(&app, &alone), None);
        for (url, expected) in [
            ("https://github.com/acme/widgets/issues/290", widgets(290)),
            ("https://github.com/acme/gadgets/issues/290", None),
            ("https://github.example.com/acme/widgets/issues/290", None),
        ] {
            flow(&format!("Text.\\n\\nTicket: {url}"));
            assert_eq!(ticket_of_task(&app, &alone), expected, "{url}");
        }
    }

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
