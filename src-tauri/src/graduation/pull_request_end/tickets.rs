//! RPR-FR-WPXG to RPR-FR-RGHX: the pull request of a run names the ticket that the run
//! delivers, so GitHub closes the ticket at the merge. The application closes none.

use super::gateway::{PullRequestGateway, Site};
use crate::git::pull_requests::link::PullRequestIssueRef;
use crate::graduation::GraduationRun;
use crate::log_fields;
use crate::logging::{self, Domain, BUFFER};

/// Name the ticket of `run` in the pull request `number`. A failure changes nothing of
/// the run (RPR-FR-RGHX): the pull request stands, and the author can close the ticket.
pub(super) fn link<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    gateway: &dyn PullRequestGateway<R>,
    site: &Site,
    run: &GraduationRun,
    number: u64,
) {
    // RPR-FR-VKOE: a run that only wrote an OpenSpec change built nothing yet, and the
    // run that applies the change has the task of that run.
    let Some(task_id) = crate::graduation::proof::source_task(app, run) else {
        return;
    };
    let Some(ticket) = crate::delivery::github::tickets::ticket_of_task(app, &task_id) else {
        return;
    };
    let issue =
        PullRequestIssueRef { owner: ticket.owner, repository: ticket.repo, number: ticket.number };
    let failed = match gateway.link_issues(app, site, number, &[issue]) {
        Ok(0) => None,
        Ok(_) => Some("issue_not_linked".to_string()),
        Err(error) => Some(super::loggable_code(&error)),
    };
    let domains = [Domain::Backend, Domain::Remote];
    let fields = log_fields! { "run_id" => run.id.clone(), "number" => number, "tickets" => 1 };
    match failed {
        None => {
            logging::log_info(app, &BUFFER, &domains, "pull request end named the ticket", fields)
        }
        Some(code) => {
            let mut fields = fields;
            fields.insert("code".to_string(), code.into());
            logging::log_warn(
                app,
                &BUFFER,
                &domains,
                "pull request end did not name the ticket",
                fields,
            );
        }
    }
}
